// KPT-2/3/4/5/10 — the page's kept surface: the `kept` ask answered (the lists and how each
// stands), `kept-set` keeping or dropping one item, `kept-sync` syncing now under the
// schedule's rules, `kept-start-again` reading an unreadable list again, and the `kept`
// report re-emitted after every change (KPT-10).
//
// The store is `KeptStore` (Store/KeptStore.swift); this file is where the page's messages
// meet it. Every answer travels the way the `downloads` answer does: `__cratarrDeliver` on the
// message's own web view. Attribution uses the session identity — `SessionIdentity.whoKey()`,
// never a caller-supplied name — both for the new entry's `account` and for the `here` mark of
// the report's account shares.
//
// A kept change that alters downloads also re-emits `downloads`, through the downloads
// surface's own emit path — the page's other tab must not need to ask again.

import Foundation
import WebKit

/// One kept surface for one app: the store, the queue, the identity, the weather, and the
/// answering. The bridge knows nothing of kept lists — a context without a surface falls back
/// to the app's own instance, built like `DownloadsSurface.shared` (the resolved address, the
/// Store root, the web view's cookie jar). That fallback is the production wiring; a test
/// injects its own through the context.
@MainActor
final class KeptSurface {
    let store: KeptStore
    let manager: DownloadManager
    let serverBase: URL
    let identity: SessionIdentity
    let environment: any KeptEnvironment
    /// The downloads surface, re-used for the `downloads` re-emits (never duplicated here).
    let downloads: DownloadsSurface
    /// A kept sync in flight, from its start to its end — the report's `running`. While the
    /// list is unreadable nothing runs, so this stays false: the gate's "syncing" lie.
    private(set) var syncing = false
    /// The list name being synced, while one is; nil the rest of the time.
    private(set) var currentName: String?

    init(store: KeptStore, manager: DownloadManager, serverBase: URL,
         identity: SessionIdentity, environment: any KeptEnvironment,
         downloads: DownloadsSurface) {
        self.store = store
        self.manager = manager
        self.serverBase = serverBase
        self.identity = identity
        self.environment = environment
        self.downloads = downloads
    }

    /// The app's own surface. One per process, like `DownloadsSurface.shared` — and built ON
    /// it, so the two surfaces share one queue, one identity, one Store root.
    static let shared: KeptSurface = {
        let base = DownloadsSurface.shared.serverBase
        let root = (try? Store.rootURL()) ?? FileManager.default.temporaryDirectory
        return KeptSurface(
            store: KeptStore(storeRoot: root),
            manager: DownloadsSurface.shared.manager,
            serverBase: base,
            identity: DownloadsSurface.shared.identity,
            environment: DeviceKeptEnvironment(),
            downloads: DownloadsSurface.shared)
    }()

    /// The page's message, delivered the way `hello`'s reply is: a JS string literal into
    /// `__cratarrDeliver` on this web view. No view, no answer — nothing to deliver to.
    func emit(in context: BridgeContext) async {
        guard let webView = context.webView else { return }
        let who = await identity.whoKey()
        let message = KeptReport.message(
            store: store, jobs: manager.snapshot(), who: who,
            running: syncing && !store.unreadable, current: currentName,
            waiting: KeptReport.waitingReason(
                wifiOnly: store.document().wifiOnly,
                requireCharging: store.document().requireCharging,
                noExpensive: store.document().noExpensive,
                in: environment))
        guard let data = try? JSONSerialization.data(withJSONObject: message),
              let json = String(data: data, encoding: .utf8) else { return }
        try? await webView.evaluateJavaScript(
            "window.__cratarrDeliver(\(CratarrBridge.jsStringLiteral(fromJSON: json)));")
    }

    // MARK: - the kinds' bodies, re-parsed here (AppKind hands the RAW JSON STRING)

    /// `kept` — the ask, answered.
    func answer(in context: BridgeContext) async {
        await emit(in: context)
    }

    /// `kept-set` — keep one item on the device, attributed with the session identity, or drop
    /// it (its download job with it). A fresh report follows either way (KPT-10); a keep that
    /// enqueued also moves the downloads list, so the downloads report follows too.
    func set(body: String, in context: BridgeContext) async {
        guard let data = body.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let kind = object["kind"] as? String,
              let source = object["source"] as? String,
              let id = object["id"] as? String,
              let on = object["on"] as? Bool else { return }
        let name = object["name"] as? String ?? id
        if on {
            let who = await identity.whoKey()
            if store.set(kind: kind, source: source, id: id, name: name, on: true, account: who) {
                manager.enqueue(source: source, id: id, serverBase: serverBase,
                                account: who, name: name)
                manager.start()
            }
        } else {
            // S1 simplification: dropping a keep removes its file unconditionally — even a
            // file a previous session downloaded. Android's KeptHolds (a file held by more
            // than one thing) is the named follow-up; until holders exist, nothing on this
            // device survives the drop of its only keep.
            if store.set(kind: kind, source: source, id: id, name: name, on: false, account: nil) {
                manager.remove(ids: ["\(source)/\(id)"])
            }
        }
        await emit(in: context)
        if on { await downloads.emit(in: context) }
    }

    /// `kept-sync` — sync now, the schedule's rules still holding. Held back, nothing runs and
    /// the report says why (`waiting`); running, every item not already on the device is
    /// enqueued unless the budget refuses it — and a refusal names the budget, into that
    /// item's `error`. The job's start and end are each said in a report (`running`), so the
    /// page's pill never shows a sync that is not running; while the list is unreadable,
    /// nothing runs at all.
    func sync(in context: BridgeContext) async {
        guard !store.unreadable else {
            await emit(in: context)
            return
        }
        let document = store.document()
        let held = KeptReport.waitingReason(wifiOnly: document.wifiOnly,
                                            requireCharging: document.requireCharging,
                                            noExpensive: document.noExpensive,
                                            in: environment)
        if held == nil {
            let who = await identity.whoKey()
            let jobs = manager.snapshot()
            var used = jobs.reduce(Int64(0)) { $0 + $1.bytesOnDisk }
            let budget = document.budgetBytes
            for entry in store.entries() {
                if currentName == nil { currentName = entry.name }
                let job = jobs.first { $0.key == entry.jobKey }
                guard job?.state != .done else {
                    store.setBudgetRefused(jobKey: entry.jobKey, refused: false)
                    continue
                }
                let needed = job?.totalBytes ?? 0
                if let budget, used + needed > budget {
                    store.setBudgetRefused(jobKey: entry.jobKey, refused: true)
                } else {
                    store.setBudgetRefused(jobKey: entry.jobKey, refused: false)
                    manager.enqueue(source: entry.source, id: entry.id, serverBase: serverBase,
                                    account: entry.account ?? who, name: entry.name)
                    // The room shrinks as the pass accepts: a refusal later in the loop must
                    // count what this pass already took, not only what was on the device.
                    used += needed
                }
            }
            syncing = true
            await emit(in: context)
            manager.start()
            // `start` only sets the queue going; waiting for it to go idle is what makes the
            // trailing report true — `running:false` only once nothing is in flight.
            await manager.waitUntilIdle()
            syncing = false
            currentName = nil
        }
        await emit(in: context)
        await downloads.emit(in: context)
    }

    /// `kept-start-again` — the list read again; what is on the device stays. The report that
    /// follows says whether the list can be read now.
    func startAgain(in context: BridgeContext) async {
        store.startAgain()
        await emit(in: context)
    }
}

// MARK: - the four kinds

/// `kept` — the page asks for the lists and how each stands; answered on arrival, and again
/// after every change (KPT-10).
struct KeptKind: AppKind {
    static let kind = "kept"

    init() {}

    func handle(_ body: String, in context: BridgeContext) {
        let surface = context.kept ?? KeptSurface.shared
        Task { await surface.answer(in: context) }
    }
}

/// `kept-set` — keep or drop one item: `kind`, `source`, `id`, `name`, `on`.
struct KeptSetKind: AppKind {
    static let kind = "kept-set"

    init() {}

    func handle(_ body: String, in context: BridgeContext) {
        let surface = context.kept ?? KeptSurface.shared
        Task { await surface.set(body: body, in: context) }
    }
}

/// `kept-sync` — sync now, the schedule's rules (Wi-Fi, charging) still holding.
struct KeptSyncKind: AppKind {
    static let kind = "kept-sync"

    init() {}

    func handle(_ body: String, in context: BridgeContext) {
        let surface = context.kept ?? KeptSurface.shared
        Task { await surface.sync(in: context) }
    }
}

/// `kept-start-again` — a list that could not be read, read again.
struct KeptStartAgainKind: AppKind {
    static let kind = "kept-start-again"

    init() {}

    func handle(_ body: String, in context: BridgeContext) {
        let surface = context.kept ?? KeptSurface.shared
        Task { await surface.startAgain(in: context) }
    }
}
