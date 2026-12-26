// S5 — the library index kept on this device, so a car or a sleeping WebView still has it with
// the server gone: bytes on disk per account, the rule-driven look that fetches and keeps them,
// and the `device-index` report the page reads. The Android twin is `DeviceIndex.kt`; on iOS the
// covers are kept as ONE file exactly like the other parts (the page splits its frames itself
// when it reads), and there is no worker here: the looks come from whoever asks. What to do, and
// what each answer and each set of bytes came to, are the rule's (`index::sync` through UniFFI,
// the one the page asks), so this only fetches, keeps and tells.

import Foundation

/// The four parts a device keeps, as Android's `INDEX_PARTS`: the address fetched whole, and the
/// feed asked when the log says something moved. `own` has no feed — it is fetched whole when it
/// has stood a while (`stale`).
struct IndexedDef {
    var name: String
    var kind: SyncKind
    var whole: String
    var feed: String
    var stale: Bool = false
}

let INDEX_PARTS: [IndexedDef] = [
    IndexedDef(name: "index", kind: .index, whole: "/api/index", feed: "/api/index/changes"),
    IndexedDef(name: "sounds", kind: .sounds, whole: "/api/index/sounds", feed: "/api/index/sounds/changes"),
    IndexedDef(name: "covers", kind: .covers, whole: "/api/index/covers", feed: "/api/index/covers/changes"),
    IndexedDef(name: "own", kind: .own, whole: "/api/index/own", feed: "/api/index/own", stale: true),
]

/// What a fetch brought: its status (nil: no answer at all), and its bytes where it had any.
struct IndexFetched {
    var status: Int?
    var bytes: Data?
}

/// How a part stands as kept: where it stands, when it last stood where Cratarr does (ms), the
/// version of the app that wrote it, and how its fetching stands (`started` is each start's own,
/// and not kept).
struct IndexStands {
    var rev: Int64?
    var at: Int64?
    var wants: UInt32?
    var part: SyncPart
}

/// A part as the page is told it.
struct IndexFacts {
    var whole: Bool
    var stopped: Bool
    var paused: Bool
    var asks: Bool
}

/// The kept files, under a root directory: each account's in a folder of its own, named by the
/// percent-encoded account key (`@name` or `-`). Bytes first, then their word: a stop between the
/// two leaves bytes ahead of their word, which a feed refuses, and a whole mends.
struct IndexFiles {
    private let root: URL

    init(root: URL) {
        self.root = root
    }

    private func folder(_ who: String) -> URL {
        let encoded = who.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? who
        return root.appendingPathComponent(encoded, isDirectory: true)
    }

    /// One part's bytes for `who`: `<root>/<enc who>/<name>.bin`.
    func bytes(_ who: String, name: String) -> URL {
        folder(who).appendingPathComponent("\(name).bin", isDirectory: false)
    }

    private func standing(_ who: String, name: String) -> URL {
        folder(who).appendingPathComponent("\(name).json", isDirectory: false)
    }

    /// How a part stands; nil where nothing is, or it cannot be read: this is a copy of what
    /// Cratarr holds, and a whole mends it.
    func stands(_ who: String, name: String) -> IndexStands? {
        let file = standing(who, name: name)
        guard let data = try? Data(contentsOf: file),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            return nil
        }
        func number(_ key: String) -> Int64? {
            (object[key] as? NSNumber)?.int64Value
        }
        func unsigned(_ key: String) -> UInt32? {
            (object[key] as? NSNumber)?.uint32Value
        }
        guard let whole = (object["whole"] as? NSNumber)?.boolValue,
              let stopped = (object["stopped"] as? NSNumber)?.boolValue else {
            return nil
        }
        let part = SyncPart(whole: whole, stopped: stopped,
                            lost: unsigned("lost") ?? 0, failed: unsigned("failed") ?? 0,
                            tried: number("tried"), started: 0)
        return IndexStands(rev: number("rev"), at: number("at"), wants: unsigned("wants"), part: part)
    }

    /// Keeps how a part stands, and new `bytes` if it has any: bytes first, atomically (written
    /// aside, then put in its place in one step). Throws where they cannot be written; what was
    /// there stays whole.
    func keep(_ who: String, name: String, stands: IndexStands, bytes: Data?) throws {
        try FileManager.default.createDirectory(at: folder(who), withIntermediateDirectories: true)
        if let bytes {
            try replace(self.bytes(who, name: name), data: bytes)
        }
        let p = stands.part
        let text: [String: Any] = [
            "rev": stands.rev ?? NSNull(),
            "at": stands.at ?? NSNull(),
            "wants": stands.wants ?? NSNull(),
            "whole": p.whole,
            "stopped": p.stopped,
            "lost": p.lost,
            "failed": p.failed,
            "tried": p.tried ?? NSNull(),
        ]
        let data = try JSONSerialization.data(withJSONObject: text)
        try replace(standing(who, name: name), data: data)
    }

    /// `file` holds `data`, whole or not at all: written aside, then put in its place in one step.
    private func replace(_ file: URL, data: Data) throws {
        let aside = file.deletingLastPathComponent()
            .appendingPathComponent("\(file.lastPathComponent).new", isDirectory: false)
        try data.write(to: aside, options: .atomic)
        let manager = FileManager.default
        if manager.fileExists(atPath: file.path) {
            do {
                _ = try manager.replaceItemAt(file, withItemAt: aside)
            } catch {
                try? manager.removeItem(at: aside)
                throw error
            }
        } else {
            do {
                try manager.moveItem(at: aside, to: file)
            } catch {
                try? manager.removeItem(at: aside)
                throw error
            }
        }
    }
}

/// The looks themselves, with nothing of the platform in them: as lib/deviceSync's, which keeps
/// its bytes in a browser. All the decisions are the rule's (`cratarr_rules_ffi`); this fetches,
/// keeps and tells. One look runs at a time (a small task chain), and a `who` that changes
/// mid-look stops it.
@MainActor
final class DeviceIndex {
    private let files: IndexFiles
    private let who: () async -> String
    private let network: () -> SyncNetwork
    private let mobile: () -> SyncMobile
    private let open: (String) async -> IndexFetched
    private let now: () -> Int64

    /// When this start began, and how each part stands in it.
    private var started: Int64
    private var parts: [String: SyncPart] = [:]
    /// What the last look left, by part name; empty before one (the report then reads the disk).
    private var facts: [String: IndexFacts] = [:]
    /// The account the in-memory `parts`/`facts` belong to. They are keyed by part name only, so
    /// a `who` that changes must drop them first (review finding: otherwise the next account
    /// inherits the previous one's `SyncPart` and reports its stops as its own).
    private var partsWho: String?
    /// The looks, one after another.
    private var chain: Task<Void, Never>?

    /// Fetches for one part at one look: "start again", then its whole.
    private static let turns = 3

    init(files: IndexFiles,
         who: @escaping () async -> String,
         network: @escaping () -> SyncNetwork,
         mobile: @escaping () -> SyncMobile,
         open: @escaping (String) async -> IndexFetched,
         now: @escaping () -> Int64 = { Int64(Date().timeIntervalSince1970 * 1000) }) {
        self.files = files
        self.who = who
        self.network = network
        self.mobile = mobile
        self.open = open
        self.now = now
        self.started = now()
    }

    /// This start's clock resets, and the in-memory parts are dropped: what went wrong is
    /// forgotten, and what is on disk is taken up as this new start finds it.
    func startAnew() {
        started = now()
        parts.removeAll()
        facts.removeAll()
    }

    /// One look over all four parts, on the chain. `told`: the log said rows or sounds moved, and
    /// need not be asked.
    func look(told: Bool) async {
        await onChain { await self.lookNow(told: told) }
    }

    /// The person's tap: what stopped tries again, and looks now.
    func tryAgain() async {
        await onChain {
            for (name, part) in self.parts where part.stopped {
                self.parts[name] = SyncPart(whole: part.whole, stopped: false, lost: part.lost,
                                            failed: part.failed, tried: part.tried, started: part.started)
            }
            await self.lookNow(told: false)
        }
    }

    private func onChain(_ work: @escaping @MainActor () async -> Void) async {
        let previous = chain
        let task = Task { @MainActor in
            await previous?.value
            await work()
        }
        chain = task
        await task.value
    }

    // MARK: - the report

    /// The `device-index` dictionary: `at`/`rev` from the kept index's stands, `covers` from the
    /// kept covers', `metered` from the network now, and `parts` the four-minus-own as the page
    /// reads them. Before a look has run in this process, the parts come from the disk; a part
    /// with nothing on disk is left out — only what was actually kept is reported, never a fake 0.
    func reportJSON() async -> [String: Any] {
        let whoNow = await who()
        if partsWho != whoNow {
            // The parts in memory were another account's look: they are its stops and losses,
            // not this one's (review finding) — take the disk instead.
            parts.removeAll()
            facts.removeAll()
            partsWho = whoNow
        }
        let index = files.stands(whoNow, name: "index")
        let covers = files.stands(whoNow, name: "covers")
        var reported: [String: IndexFacts]
        if facts.isEmpty {
            reported = [:]
            for def in INDEX_PARTS where def.name != "own" {
                guard let kept = files.stands(whoNow, name: def.name) else { continue }
                reported[def.name] = IndexFacts(whole: kept.part.whole, stopped: kept.part.stopped,
                                                paused: false, asks: false)
            }
        } else {
            reported = facts
        }
        let partList = INDEX_PARTS.filter { $0.name != "own" }.compactMap { def -> [String: Any]? in
            guard let fact = reported[def.name] else { return nil }
            // From the last look, as the facts already hold it. From the disk: it was not
            // fetching when this process last saw it, and nothing here says it is now.
            let paused = fact.paused
            return ["whole": fact.whole, "stopped": fact.stopped, "paused": paused, "asks": fact.asks]
        }
        return [
            "type": "device-index",
            "at": index?.at ?? NSNull(),
            "rev": index?.rev ?? NSNull(),
            "covers": covers?.rev ?? NSNull(),
            "metered": network() == .metered,
            "parts": partList,
        ]
    }

    /// The kept index bytes and their `at`, for the page's read path later.
    func keptIndex() async -> (bytes: Data, at: Int64)? {
        let whoNow = await who()
        // Nobody is signed in (or `/api/me` could not be read): nothing was ever kept for `-`.
        guard !whoNow.isEmpty, whoNow != "-" else { return nil }
        let file = files.bytes(whoNow, name: "index")
        guard let bytes = try? Data(contentsOf: file), let stands = files.stands(whoNow, name: "index"),
              let at = stands.at else {
            return nil
        }
        return (bytes, at)
    }

    // MARK: - one look

    private func lookNow(told: Bool) async {
        let whoNow = await who()
        // A look asks nothing for nobody: `-` is signed out, or `/api/me` could not be read —
        // fetching then would store four parts under `<root>/-/` (Android guards the same way,
        // `DeviceIndex.kt:187`, `who != Who.NONE`).
        guard !whoNow.isEmpty, whoNow != "-" else { return }
        if partsWho != whoNow {
            // The parts in memory were another account's look (review finding): drop them
            // before this one reads or writes them.
            parts.removeAll()
            facts.removeAll()
            partsWho = whoNow
        }
        var moved = told
        if !moved {
            moved = await self.moved(who: whoNow)
        }
        for def in INDEX_PARTS {
            // Covers' feed builds nothing, and asking it is what sets the maker going: it is
            // asked at every look. `own` is the stale one and asks nothing of the log.
            _ = await bringUp(def, who: whoNow, told: moved || def.name == "covers")
        }
    }

    /// What the log says of the rows held: one small answer, where their feeds are each a whole
    /// build. Nothing held: nothing to ask.
    private func moved(who: String) async -> Bool {
        guard let rev = files.stands(who, name: INDEX_PARTS[0].name)?.rev else { return false }
        let got = await open("/api/changes?since=0&kinds=index&index=\(rev)")
        guard let bytes = got.bytes,
              let object = (try? JSONSerialization.jsonObject(with: bytes)) as? [String: Any],
              let index = object["index"] as? [String: Any] else {
            return false
        }
        return (index["changed"] as? NSNumber)?.boolValue == true
    }

    /// One part as far as it goes now: what it was last told to do. Bounded at `turns` fetches.
    private func bringUp(_ def: IndexedDef, who: String, told: Bool) async -> SyncStep {
        var turn = 0
        while true {
            let whoNow = await self.who()
            if whoNow != who { return .rest }
            let kept = files.stands(who, name: def.name) ?? Self.nothing
            let part = partOf(def, kept: kept)
            let step: SyncStep = def.stale
                ? syncStepStale(part: part, network: network(), mobile: mobile(), took: kept.at, now: now())
                : syncStep(part: part, network: network(), mobile: mobile(), told: told, now: now())
            if step != .whole && step != .changes || turn == Self.turns {
                facts[def.name] = IndexFacts(whole: parts[def.name]?.whole ?? part.whole,
                                             stopped: parts[def.name]?.stopped ?? part.stopped,
                                             paused: syncPaused(part: part), asks: isAsk(step))
                return step
            }
            let got: Got
            if def.kind == .covers && step == .changes {
                got = await coversChanges(def: def, who: who, kept: kept)
            } else if step == .whole {
                got = await whole(def)
            } else {
                got = await changes(def, who: who, kept: kept)
            }
            // Another account came meanwhile: what was fetched is the one before's.
            let afterWho = await self.who()
            if afterWho != who { return .rest }
            let after = syncAfter(part: part, outcome: got.outcome, now: now())
            parts[def.name] = after
            let stands = IndexStands(rev: got.rev ?? kept.rev, at: got.at ?? kept.at,
                                     wants: syncVersion(kind: def.kind), part: after)
            var wrote = false
            do {
                try files.keep(who, name: def.name, stands: stands, bytes: got.bytes)
                wrote = true
            } catch {
                wrote = false
            }
            facts[def.name] = IndexFacts(whole: after.whole, stopped: after.stopped,
                                         paused: syncPaused(part: after), asks: false)
            if got.outcome == .took && wrote { return .rest }
            // The storage refused it: nothing was taken, and a fetch at once would only be refused again.
            if got.outcome == .took {
                let rolledBack = syncAfter(part: part, outcome: .failed, now: now())
                parts[def.name] = rolledBack
                // The facts follow the rollback: what is on disk is not what was fetched.
                facts[def.name] = IndexFacts(whole: rolledBack.whole, stopped: rolledBack.stopped,
                                             paused: syncPaused(part: rolledBack), asks: false)
            }
            turn += 1
        }
    }

    private func isAsk(_ step: SyncStep) -> Bool {
        if case .ask = step { return true }
        return false
    }

    /// A part as this start takes it from what is kept.
    private func partOf(_ def: IndexedDef, kept: IndexStands) -> SyncPart {
        if let held = parts[def.name] { return held }
        let stood = SyncPart(whole: kept.part.whole, stopped: kept.part.stopped, lost: kept.part.lost,
                             failed: kept.part.failed, tried: kept.part.tried, started: started)
        let anew: SyncPart
        if kept.wants == syncVersion(kind: def.kind) {
            anew = syncAnew(part: stood, now: started)
        } else {
            // What another version kept begins whole: this one may not read its bytes.
            anew = syncAnewByAnother(part: stood, now: started)
        }
        parts[def.name] = anew
        return anew
    }

    /// What a fetch came to, and what of a part is kept for it.
    private struct Got {
        var outcome: SyncOutcome
        var bytes: Data? = nil
        var rev: Int64? = nil
        var at: Int64? = nil
    }

    private func whole(_ def: IndexedDef) async -> Got {
        let got = await open(def.whole)
        if let ended = syncAnswer(status: got.status.map(UInt16.init), whole: true) {
            return Got(outcome: ended)
        }
        guard let bytes = got.bytes else { return Got(outcome: .lost) }
        let taken = syncTakeWhole(kind: def.kind, bytes: bytes)
        if taken.outcome == .took {
            return Got(outcome: .took, bytes: bytes, rev: taken.rev, at: now())
        }
        return Got(outcome: taken.outcome)
    }

    private func changes(_ def: IndexedDef, who: String, kept: IndexStands) async -> Got {
        let file = files.bytes(who, name: def.name)
        guard let rev = kept.rev, FileManager.default.fileExists(atPath: file.path) else {
            return Got(outcome: .startAgain)
        }
        let got = await open("\(def.feed)?since=\(rev)")
        if let ended = syncAnswer(status: got.status.map(UInt16.init), whole: false) {
            return ended == .took ? Got(outcome: ended, at: now()) : Got(outcome: ended)
        }
        guard let feed = got.bytes else { return Got(outcome: .lost) }
        guard let held = try? Data(contentsOf: file) else { return Got(outcome: .lost) }
        let taken = syncTakeChanges(kind: def.kind, kept: held, feed: feed)
        if taken.outcome == .took {
            return Got(outcome: .took, bytes: taken.bytes, rev: taken.rev, at: now())
        }
        return Got(outcome: taken.outcome)
    }

    /// The covers' changes step, for `def.kind == .covers` only: the rule reads only the feed's
    /// 16-byte head and brings back no bytes (`device_index.rs`, `SyncKind::Covers`), so
    /// applying it as the other parts are would write the new rev into `covers.json` while
    /// `covers.bin` still holds the old bundle — an index that answers a stale rev as if it
    /// were current. A feed that says the covers moved costs the whole bundle, and only then.
    private func coversChanges(def: IndexedDef, who: String, kept: IndexStands) async -> Got {
        let file = files.bytes(who, name: def.name)
        guard let rev = kept.rev, FileManager.default.fileExists(atPath: file.path) else {
            return Got(outcome: .startAgain)
        }
        let got = await open("\(def.feed)?since=\(rev)")
        if let ended = syncAnswer(status: got.status.map(UInt16.init), whole: false) {
            // A non-nil answer means no bytes to read; `.took` is the feed saying nothing moved.
            return ended == .took ? Got(outcome: .took, rev: kept.rev, at: kept.at) : Got(outcome: ended)
        }
        guard let feed = got.bytes else { return Got(outcome: .lost) }
        // The head alone is what the rule reads of a covers feed.
        let taken = syncTakeChanges(kind: .covers, kept: Data(), feed: Data(feed.prefix(16)))
        if taken.outcome != .took { return Got(outcome: taken.outcome) }
        guard let feedRev = taken.rev, feedRev != rev else {
            // The feed says nothing moved: what is kept stands.
            return Got(outcome: .took, rev: kept.rev, at: kept.at)
        }
        // Something moved, and a delta cannot be applied to one blob: the whole bundle it is.
        return await whole(def)
    }

    private static let nothing = IndexStands(rev: nil, at: nil, wants: nil,
                                             part: SyncPart(whole: true, stopped: false, lost: 0,
                                                            failed: 0, tried: nil, started: 0))
}
