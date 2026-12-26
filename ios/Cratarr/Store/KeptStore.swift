// KPT-2/3/4/5/10 — the kept store: the persisted list of what this device keeps in step
// (albums, playlists, crates, artists — decision 0038), the bytes budget, the schedule's rules,
// and the report the page's Downloads tab draws from.
//
// The document lives next to the download queue (`<root>/kept.json`, the same root
// `downloads.json` uses), rewritten atomically after every change and reloaded on init. The
// queue document decodes a silent empty when its file is unreadable (`DownloadManager.swift`,
// loadQueue) — the kept list must NOT: a list that cannot be read sets `unreadable`, and
// nothing is kept in step until `startAgain()` reads it again. The page's own words
// (`kept.svelte.ts`): an unreadable list "takes nothing until it starts again".
//
// Budget: BYTES. nil = unlimited, refuse nothing. When set, an item whose file would push the
// used bytes past it is refused at sync time — counted into that item's `over_budget`, with an
// error string the page can show.
//
// Rules: the document carries optional `wifiOnly` / `requireCharging` (nil = no rule — S2's
// settings will set them; nothing is invented). The sync evaluates an INJECTABLE environment
// (`KeptEnvironment`): the production default reads NWPathMonitor and the battery state
// best-effort; a test injects fixed values. No network → waiting `network`; wifiOnly and not
// on Wi-Fi → `wifi`; requireCharging and not charging → `charging`; else run.

import Foundation
import Network
import UIKit

/// One entry of the kept document. Everything here survives a relaunch; `account` is the
/// session identity's key (`@name`, or `-`) at the moment the page said keep, the same shape a
/// download job carries.
public struct KeptEntry: Codable, Equatable, Sendable {
    public var kind: String
    public var source: String
    public var id: String
    public var name: String
    /// When it was kept (epoch ms): the budget shrinks the one kept longest ago first.
    public var since: Int64
    public var account: String?
    /// Set at a sync that refused this item's file on the budget; sticky until the next sync
    /// judges it again.
    public var budgetRefused: Bool?

    /// The page's key of a kept item (`keptKey`): `kind:source/id`.
    public var key: String { "\(kind):\(source)/\(id)" }
    /// The download job this item keeps: the queue's own key.
    public var jobKey: String { "\(source)/\(id)" }

    public init(kind: String, source: String, id: String, name: String,
                since: Int64, account: String?, budgetRefused: Bool? = nil) {
        self.kind = kind
        self.source = source
        self.id = id
        self.name = name
        self.since = since
        self.account = account
        self.budgetRefused = budgetRefused
    }
}

/// The whole document as it is persisted. The rule fields are optional on purpose: S2's
/// settings will set them, and until then there is no rule.
struct KeptDocument: Codable, Equatable, Sendable {
    var items: [KeptEntry] = []
    /// The bytes budget across the device. nil = unlimited.
    var budgetBytes: Int64?
    var wifiOnly: Bool?
    var requireCharging: Bool?
    /// The `mobileData: none` rule (D5): downloads are refused on an expensive interface
    /// entirely, whatever else is allowed. nil = no rule.
    var noExpensive: Bool?
}

/// What the schedule needs to know about right now. Injectable so a test holds the weather
/// still; the production value reads the path monitor and the battery best-effort.
public protocol KeptEnvironment: Sendable {
    var hasNetwork: Bool { get }
    var isWifi: Bool { get }
    var isExpensive: Bool { get }
    var isCharging: Bool { get }
}

/// Fixed values, for a test.
public struct FixedKeptEnvironment: KeptEnvironment {
    public let hasNetwork: Bool
    public let isWifi: Bool
    public let isExpensive: Bool
    public let isCharging: Bool

    public init(hasNetwork: Bool = true, isWifi: Bool = true,
                isExpensive: Bool = false, isCharging: Bool = true) {
        self.hasNetwork = hasNetwork
        self.isWifi = isWifi
        self.isExpensive = isExpensive
        self.isCharging = isCharging
    }
}

/// The device as it is: the path monitor's current path for the network, the battery state for
/// charging. Best-effort by design — a value that cannot be read answers the permissive side,
/// so the schedule never holds work on a guess.
public struct DeviceKeptEnvironment: KeptEnvironment {
    private let monitor = NWPathMonitor()

    public init() {
        monitor.start(queue: DispatchQueue(label: "app.cratarr.kept.path"))
    }

    public var hasNetwork: Bool { monitor.currentPath.status == .satisfied }
    public var isWifi: Bool {
        let path = monitor.currentPath
        return path.usesInterfaceType(.wifi) && !path.isExpensive
    }
    public var isExpensive: Bool { monitor.currentPath.isExpensive }
    public var isCharging: Bool {
        // `UIDevice` is MainActor-confined; the schedule judges this on the main actor, but
        // the property stays callable from anywhere: main reads it directly, anyone else
        // hops over. The type keeps its Sendable conformance.
        if Thread.isMainThread {
            return MainActor.assumeIsolated { Self.batteryCharging() }
        }
        return DispatchQueue.main.sync { Self.batteryCharging() }
    }

    @MainActor
    private static func batteryCharging() -> Bool {
        UIDevice.current.isBatteryMonitoringEnabled = true
        let state = UIDevice.current.batteryState
        return state == .charging || state == .full
    }
}

/// The kept document over the Store layout — the same durability the download queue has, with
/// the one difference that matters: an unreadable document is SAID, not silently dropped.
public final class KeptStore: @unchecked Sendable {
    private let docURL: URL
    private let lock = NSLock()
    private var doc: KeptDocument
    /// The document on disk could not be decoded. Nothing is kept in step until
    /// `startAgain()` reads it again; the report says so instead of showing an empty list.
    public private(set) var unreadable: Bool

    public init(storeRoot: URL) {
        self.docURL = storeRoot.appendingPathComponent("kept.json", isDirectory: false)
        self.unreadable = false
        self.doc = KeptDocument()
        load()
    }

    /// The entries as they were kept, oldest first — the order the budget shrinks them in.
    public func entries() -> [KeptEntry] {
        lock.lock()
        defer { lock.unlock() }
        return doc.items.sorted { $0.since == $1.since ? $0.key < $1.key : $0.since < $1.since }
    }

    /// The document's own facts (budget, rules), for the report and the sync.
    func document() -> KeptDocument {
        lock.lock()
        defer { lock.unlock() }
        return doc
    }

    /// `kept-set`: keep one item (attributed with the session identity's key at THIS keep) or
    /// drop it. Refused while the list is unreadable — the page already holds its own side
    /// back, and the app must not write into a document it cannot read.
    @discardableResult
    public func set(kind: String, source: String, id: String, name: String,
                    on: Bool, account: String?) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        guard !unreadable else { return false }
        if on {
            guard Store.pathComponents(source: source, id: id) != nil else { return false }
            if let at = doc.items.firstIndex(where: { $0.key == "\(kind):\(source)/\(id)" }) {
                doc.items[at].name = name
                doc.items[at].account = account
            } else {
                doc.items.append(KeptEntry(kind: kind, source: source, id: id, name: name,
                                           since: Int64(Date().timeIntervalSince1970 * 1000),
                                           account: account))
            }
        } else {
            doc.items.removeAll { $0.key == "\(kind):\(source)/\(id)" }
        }
        persistLocked()
        return true
    }

    /// The budget, in bytes. nil = unlimited.
    public func setBudget(_ bytes: Int64?) {
        lock.lock()
        defer { lock.unlock() }
        doc.budgetBytes = bytes
        persistLocked()
    }

    /// The schedule's network rules, as the device's settings hold them (S2 DEV-2). nil lifts
    /// the rule; `true` holds the work while it applies.
    public func setWifiOnly(_ on: Bool?) {
        lock.lock()
        defer { lock.unlock() }
        doc.wifiOnly = on
        persistLocked()
    }

    public func setRequireCharging(_ on: Bool?) {
        lock.lock()
        defer { lock.unlock() }
        doc.requireCharging = on
        persistLocked()
    }

    /// `mobileData: none` — nothing downloads on an expensive interface at all.
    public func setNoExpensive(_ on: Bool?) {
        lock.lock()
        defer { lock.unlock() }
        doc.noExpensive = on
        persistLocked()
    }

    /// `kept-start-again`: read the document again. What is on the device stays; when the file
    /// decodes now (or was never the problem), the list is live again. Returns whether the list
    /// is readable after the attempt.
    @discardableResult
    public func startAgain() -> Bool {
        load()
        return !unreadable
    }

    /// A sync's verdict on one item's budget. Internal: the surface writes it, the report reads it.
    func setBudgetRefused(jobKey: String, refused: Bool) {
        lock.lock()
        defer { lock.unlock() }
        guard let at = doc.items.firstIndex(where: { $0.jobKey == jobKey }) else { return }
        doc.items[at].budgetRefused = refused
        persistLocked()
    }

    // MARK: - persistence

    private func load() {
        lock.lock()
        defer { lock.unlock() }
        guard let data = try? Data(contentsOf: docURL) else {
            // No document yet is not an unreadable document: the list is simply empty.
            unreadable = false
            doc = KeptDocument()
            return
        }
        guard let decoded = try? JSONDecoder().decode(KeptDocument.self, from: data) else {
            // NEVER a silent empty: the page must see that the list cannot be read.
            unreadable = true
            doc = KeptDocument()
            return
        }
        unreadable = false
        doc = decoded
    }

    /// Must be called with `lock` held.
    private func persistLocked() {
        guard let data = try? JSONEncoder().encode(doc) else { return }
        try? data.write(to: docURL, options: .atomic)
    }
}

/// The `kept` message the page reads (kept.svelte.ts:12-53), built pure so the shape is held to
/// its own test. Every field the page's handler names is carried — an answer missing one is a
/// field the page reads as a default and shows as a fact.
enum KeptReport {
    /// Why the schedule holds the work back now, from the document's rules and the environment:
    /// no network → `network`; wifiOnly and not on Wi-Fi → `wifi`; requireCharging and not
    /// charging → `charging`; otherwise nothing holds it. The network rule is judged first —
    /// no connection holds the work whatever the other rules say.
    static func waitingReason(wifiOnly: Bool?, requireCharging: Bool?, noExpensive: Bool? = nil,
                              in env: any KeptEnvironment) -> String? {
        if !env.hasNetwork { return "network" }
        if noExpensive == true && env.isExpensive { return "network" }
        if wifiOnly == true && !(env.isWifi && !env.isExpensive) { return "wifi" }
        if requireCharging == true && !env.isCharging { return "charging" }
        return nil
    }

    /// One kept item as the page's KeptItem. The counts come from the download job this item
    /// keeps: an S1 kept item is one job (`kept-set` enqueues it), so `total`/`done`/`failed`
    /// and `over_budget` are counts over that one job.
    static func item(_ entry: KeptEntry, job: DownloadJob?, budget: Int64?) -> [String: Any] {
        var kept: [String: Any] = [
            "key": entry.key,
            "kind": entry.kind,
            "source": entry.source,
            "id": entry.id,
            "name": entry.name,
            "since": entry.since,
            "bytes": job?.bytesOnDisk ?? Int64(0),
        ]
        var total = 0
        var done = 0
        var failed = 0
        var over = 0
        var state = "waiting"
        var error: String? = nil
        if let job {
            total = 1
            switch job.state {
            case .done:
                done = 1
                state = "done"
            case .running:
                state = "syncing"
            case .pending:
                state = "waiting"
            case .failed:
                failed = 1
                state = "error"
                error = job.lastError
            }
        }
        if entry.budgetRefused == true {
            over = 1
            state = "error"
            // The gate: a refusal carries a reason the page can show.
            if let budget {
                error = "over the budget of \(budget) bytes"
            } else {
                error = "over the budget"
            }
        }
        kept["total"] = total
        kept["done"] = done
        kept["failed"] = failed
        kept["over_budget"] = over
        kept["state"] = state
        kept["error"] = error ?? NSNull()
        return kept
    }

    /// The whole message. `used` is the bytes on the device in all (kept and downloaded); each
    /// account's share counts the files it holds (a file two hold counts in both, here as it
    /// falls out of the jobs' own attribution). `who` — the session identity's key — says which
    /// account is `here`.
    static func message(store: KeptStore, jobs: [DownloadJob], who: String,
                        running: Bool, current: String?, waiting: String?) -> [String: Any] {
        let document = store.document()
        let byKey = Dictionary(jobs.map { ($0.key, $0) }, uniquingKeysWith: { a, _ in a })
        let items = store.entries().map { item($0, job: byKey[$0.jobKey], budget: document.budgetBytes) }
        let used = jobs.reduce(Int64(0)) { $0 + $1.bytesOnDisk }
        var shares: [String: Int64] = [:]
        for job in jobs {
            let key = job.account ?? "-"
            shares[key] = (shares[key] ?? 0) + job.bytesOnDisk
        }
        let accounts: [[String: Any]]
        if who == "-" {
            // Signed out, the page shows no shares at all — the whole array is skipped, the
            // way Android skips it (Kept.kt:605). The jobs' `-` attribution stays internal.
            accounts = []
        } else {
            // The page's words: the bare name (SyncPart.svelte:49 shows the string raw, and
            // sends it back verbatim), no `-` entry — Android Kept.kt:606-607. `here` is
            // compared in KEY form, before the strip.
            accounts = shares.keys.sorted().compactMap { key -> [String: Any]? in
                guard key != "-" else { return nil }
                let name = key.hasPrefix("@") ? String(key.dropFirst()) : key
                return ["account": name, "bytes": shares[key] ?? Int64(0), "here": key == who]
            }
        }
        return [
            "type": "kept",
            "items": items,
            "used": used,
            "budget": document.budgetBytes ?? NSNull(),
            "accounts": accounts,
            "waiting": waiting ?? NSNull(),
            "current": current ?? NSNull(),
            "running": running,
            "unreadable": store.unreadable,
        ]
    }
}
