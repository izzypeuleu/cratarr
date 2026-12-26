// LOC-3/LOC-4 — the store of what this device played here: per account (the who key, "@name"
// or "-"), one entry per track id with when it was last played and how often, latest first,
// capped at 200 (Android's PLAYED_HERE_MOST, Plays.kt:27). The document lives in the Store
// root (`<root>/played-here.json`), rewritten atomically after every change like KeptStore's,
// and an unreadable document decodes to empty — an answer of no plays, never a crash.
//
// PARK-1: nothing in the app calls record(id:at:) yet — the phone's own library is parked
// (PARK-1, decision 0052), so no play is ever made here. The writer sits ready for the day
// local mode lands; do not invent a caller.

import Foundation

/// One entry of the played-here document: the track, when it was last played here (epoch ms),
/// and how often.
public struct PlayedEntry: Codable, Equatable, Sendable {
    public var id: String
    public var at: Int64
    public var count: Int

    public init(id: String, at: Int64, count: Int) {
        self.id = id
        self.at = at
        self.count = count
    }
}

/// The whole document as it is persisted: each account's own list, keyed by the who string.
struct PlayedHereDocument: Codable, Equatable, Sendable {
    var byWho: [String: [PlayedEntry]] = [:]
}

public final class PlayedHereStore: @unchecked Sendable {
    /// The list's cap: Android keeps the same number of plays (PLAYED_HERE_MOST).
    public static let cap = 200

    private let docURL: URL
    /// Whose the plays are, at the moment of a read or a write — the session identity's key in
    /// production (`DownloadsSurface.shared.identity.whoKey()`); a test injects its own.
    private let who: @Sendable () async -> String
    private let lock = NSLock()
    private var doc = PlayedHereDocument()

    public init(storeRoot: URL, who: @escaping @Sendable () async -> String) {
        self.docURL = storeRoot.appendingPathComponent("played-here.json", isDirectory: false)
        self.who = who
        load()
    }

    /// One play made here, attributed to the who the closure answers with. PARK-1: nothing in
    /// the app calls this yet (the phone's own library is parked); it exists for the writer
    /// local mode will wire.
    public func record(id: String, at: Int64) async {
        let key = await who()
        record(id: id, at: at, who: key)
    }

    /// The locked half of `record(id:at:)` — the who already known, so no lock spans an await.
    func record(id: String, at: Int64, who key: String) {
        lock.lock()
        defer { lock.unlock() }
        var list = doc.byWho[key] ?? []
        if let at2 = list.firstIndex(where: { $0.id == id }) {
            list[at2].at = at
            list[at2].count += 1
        } else {
            list.append(PlayedEntry(id: id, at: at, count: 1))
        }
        list.sort { $0.at == $1.at ? $0.id > $1.id : $0.at > $1.at }
        doc.byWho[key] = Array(list.prefix(Self.cap))
        persistLocked()
    }

    /// The account's plays, latest first — the answer's `plays`, or nil who for the closure's.
    public func plays(who key: String? = nil) async -> [PlayedEntry] {
        let theWho: String
        if let key {
            theWho = key
        } else {
            theWho = await who()
        }
        return playsOf(theWho)
    }

    /// The locked half — a synchronous function, so no lock call sits in an async body.
    func playsOf(_ key: String) -> [PlayedEntry] {
        lock.lock()
        defer { lock.unlock() }
        return doc.byWho[key] ?? []
    }

    // MARK: - persistence

    private func load() {
        lock.lock()
        defer { lock.unlock() }
        guard let data = try? Data(contentsOf: docURL) else {
            // No document yet is not an unreadable document: the list is simply empty.
            doc = PlayedHereDocument()
            return
        }
        guard let decoded = try? JSONDecoder().decode(PlayedHereDocument.self, from: data) else {
            // An unreadable document decodes to empty, never a crash — the page's answer is
            // simply no plays.
            doc = PlayedHereDocument()
            return
        }
        doc = decoded
    }

    /// Must be called with `lock` held.
    private func persistLocked() {
        guard let data = try? JSONEncoder().encode(doc) else { return }
        try? data.write(to: docURL, options: .atomic)
    }
}
