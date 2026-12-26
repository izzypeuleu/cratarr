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
        // RED STUB: load() does not run yet.
    }

    /// The entries as they were kept, oldest first — the order the budget shrinks them in.
    public func entries() -> [KeptEntry] {
        [] // RED STUB
    }

    /// The document's own facts (budget, rules), for the report and the sync.
    func document() -> KeptDocument {
        KeptDocument() // RED STUB
    }

    /// `kept-set`: keep one item (attributed with the session identity's key at THIS keep) or
    /// drop it. Refused while the list is unreadable — the page already holds its own side
    /// back, and the app must not write into a document it cannot read.
    @discardableResult
    public func set(kind: String, source: String, id: String, name: String,
                    on: Bool, account: String?) -> Bool {
        false // RED STUB
    }

    /// The budget, in bytes. nil = unlimited.
    public func setBudget(_ bytes: Int64?) {
        // RED STUB
    }

    /// `kept-start-again`: read the document again. What is on the device stays; when the file
    /// decodes now (or was never the problem), the list is live again. Returns whether the list
    /// is readable after the attempt.
    @discardableResult
    public func startAgain() -> Bool {
        false // RED STUB
    }

    /// A sync's verdict on one item's budget. Internal: the surface writes it, the report reads it.
    func setBudgetRefused(jobKey: String, refused: Bool) {
        // RED STUB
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
    static func waitingReason(wifiOnly: Bool?, requireCharging: Bool?,
                              in env: any KeptEnvironment) -> String? {
        nil // RED STUB
    }

    /// One kept item as the page's KeptItem. The counts come from the download job this item
    /// keeps: an S1 kept item is one job (`kept-set` enqueues it), so `total`/`done`/`failed`
    /// and `over_budget` are counts over that one job.
    static func item(_ entry: KeptEntry, job: DownloadJob?, budget: Int64?) -> [String: Any] {
        ["type": "kept"] // RED STUB
    }

    /// The whole message. `used` is the bytes on the device in all (kept and downloaded); each
    /// account's share counts the files it holds (a file two hold counts in both, here as it
    /// falls out of the jobs' own attribution). `who` — the session identity's key — says which
    /// account is `here`.
    static func message(store: KeptStore, jobs: [DownloadJob], who: String,
                        running: Bool, current: String?, waiting: String?) -> [String: Any] {
        ["type": "kept"] // RED STUB
    }
}
