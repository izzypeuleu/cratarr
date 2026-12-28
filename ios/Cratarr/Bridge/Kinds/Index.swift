// S5 — the bridge half of the device index: the page's `index-look` and `index-again` asks
// answered, and the `device-index` report delivered the way every app→page answer travels
// (`__cratarrDeliver` + a JS string literal). The decisions are the core's (`Store/DeviceIndex.swift`,
// the rule's through UniFFI); this file is only the wiring: who, network, metered-permission,
// the fetch, and the web view the report goes to. Android's half of this is `DeviceIndex.kt`
// plus its WorkManager worker; iOS has no worker here — the looks come from whoever asks
// (the page's ask, and the ONE first look this surface schedules when the page's shell is up).

import Foundation
import Network
import WebKit

// MARK: - the network's answer

/// The network as the rule reads it, from one `NWPathMonitor` started with the surface.
/// Offline is `.off`; a path the system calls expensive or that runs over cellular is
/// `.metered`; the rest is `.free`. The monitor answers on its own queue, so the last answer
/// is kept behind a lock and read from anywhere.
final class IndexNetWatch: @unchecked Sendable {
    private let monitor = NWPathMonitor()
    private let lock = NSLock()
    private var current: SyncNetwork = .free

    /// The last answer the system gave. Before the first one, free — the honest default on a
    /// device that has not yet been told otherwise.
    var network: SyncNetwork {
        lock.lock()
        defer { lock.unlock() }
        return current
    }

    func start() {
        monitor.pathUpdateHandler = { [weak self] path in
            let value: SyncNetwork
            if path.status != .satisfied {
                value = .off
            } else if path.isExpensive || path.usesInterfaceType(.cellular) {
                value = .metered
            } else {
                value = .free
            }
            self?.lock.lock()
            self?.current = value
            self?.lock.unlock()
        }
        monitor.start(queue: DispatchQueue(label: "cratarr.indexnet"))
    }
}

// MARK: - the surface

/// One index surface for one app: the `DeviceIndex` and the answering. The bridge knows nothing
/// of the index — a context without a surface falls back to the app's own instance, built on
/// `DownloadsSurface.shared` (the resolved address, the session identity, the web view's cookie
/// jar). That fallback is the production wiring; a test injects its own through the context.
@MainActor
final class IndexSurface {
    private let index: DeviceIndex
    /// Where the report goes. Weak, like every surface's view: a dead view gets nothing.
    private weak var webView: WKWebView?
    /// What to do with a built report. Production delivers into `webView`; a test records.
    private let deliver: @MainActor ([String: Any]) async -> Void
    /// The app→page queue, handed in by the shell at `start`: the report the FIRST look makes
    /// may exist before the page's shim does, and the queue holds it until the page can take it.
    /// Weak like the view: a dead shell takes its queue with it.
    private weak var deliveries: PageDeliveries?
    /// The report in flight. Kept so two emissions cannot interleave out of order — the next
    /// waits for the previous to have been handed over.
    private var lastEmit: Task<Void, Never>?
    /// The one scheduled first look, cancelled if `start` runs again.
    private var firstLook: Task<Void, Never>?

    /// The test seam: a built `DeviceIndex` and where its reports go.
    init(index: DeviceIndex, deliver: @escaping @MainActor ([String: Any]) async -> Void) {
        self.index = index
        self.deliver = deliver
    }

    /// The app's own surface. One per process, built ON `DownloadsSurface.shared`, so the
    /// identity (and its `/api/me` reads) are the one sign-in the app has.
    static let shared: IndexSurface = {
        let base = DownloadsSurface.shared.serverBase
        let root = ((try? Store.rootURL()) ?? FileManager.default.temporaryDirectory)
            .appendingPathComponent("device-index", isDirectory: true)
        let watch = IndexNetWatch()
        watch.start()
        let cookies = WebViewCookies()
        let index = DeviceIndex(
            files: IndexFiles(root: root),
            who: { await DownloadsSurface.shared.identity.whoKey() },
            network: { watch.network },
            mobile: { IndexSurface.mobile(fromPrefs: Prefs.pagePrefs) },
            open: { path in await IndexSurface.fetch(path, base: base, cookies: cookies) })
        return IndexSurface(index: index) { report in
            guard let data = try? JSONSerialization.data(withJSONObject: report),
                  let json = String(data: data, encoding: .utf8) else { return }
            // Through the queue: the first look's report is exactly the kind of report the
            // launch defect lost — made on the app's own clock, before the shim may exist.
            IndexSurface.shared.deliveries?.deliver(json)
        }
    }()

    /// `mobile` — the page's own answer about fetching the index on metered connections, read
    /// from the page's stored settings (`Prefs.pagePrefs`): `yes`/`no`, anything else unasked
    /// (Android's `mobileNow`, `DeviceIndex.kt:124`).
    static func mobile(fromPrefs prefs: String?) -> SyncMobile {
        guard let data = prefs?.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let value = object["indexMobile"] as? String else {
            return .unasked
        }
        return value == "yes" ? .yes : value == "no" ? .no : .unasked
    }

    /// The real fetch: one GET, the page's sign-in attached, 60 s to answer. A thrown error is
    /// "no answer at all", not a status — that is the core's `.lost`, and no failure of its own.
    private static func fetch(_ path: String, base: URL,
                              cookies: any CookieProviding & Sendable) async -> IndexFetched {
        guard let url = URL(string: path, relativeTo: base) else {
            return IndexFetched(status: nil, bytes: nil)
        }
        var request = URLRequest(url: url)
        request.timeoutInterval = 60
        if let header = await cookies.cookieHeader(for: url) {
            request.setValue(header, forHTTPHeaderField: "Cookie")
        }
        guard let (data, response) = try? await URLSession.shared.data(for: request),
              let http = response as? HTTPURLResponse else {
            return IndexFetched(status: nil, bytes: nil)
        }
        let status = http.statusCode
        let body = (200..<300).contains(status) && status != 204 ? data : nil
        return IndexFetched(status: status, bytes: body)
    }

    /// The page's shell is up: what is on disk is reported at once, and ONE first look is
    /// scheduled after the rule's first-seconds wait (iOS has no WorkManager; this task is
    /// cancelled if the shell starts again). The view is held weakly — it outlives us, not
    /// the other way round.
    func start(_ view: WKWebView?, deliveries: PageDeliveries?) {
        self.webView = view
        self.deliveries = deliveries
        index.startAnew()
        firstLook?.cancel()
        lastEmit = Task { await self.emit() }
        firstLook = Task { @MainActor in
            try? await Task.sleep(nanoseconds: UInt64(syncFirstAfterMs()) * 1_000_000)
            guard !Task.isCancelled else { return }
            await self.lookAndEmit(told: false)
        }
    }

    /// The shell is gone: the scheduled first look must not fire into nothing — cancelled here,
    /// beside the other stops the dismantle does.
    func stop() {
        firstLook?.cancel()
        firstLook = nil
    }

    /// `index-look` — one look, `told` saying the log already said something moved.
    func look(told: Bool, in context: BridgeContext) async {
        if let view = context.webView { webView = view }
        await lookAndEmit(told: told)
    }

    /// `index-again` — the person's tap: what stopped tries again, then the report follows.
    func tryAgain(in context: BridgeContext) async {
        if let view = context.webView { webView = view }
        await index.tryAgain()
        await emitInOrder()
    }

    private func lookAndEmit(told: Bool) async {
        await index.look(told: told)
        await emitInOrder()
    }

    /// The report, built and handed over — through the last emission, never across it.
    private func emitInOrder() async {
        let previous = lastEmit
        let task = Task {
            await previous?.value
            await self.emit()
        }
        lastEmit = task
        await task.value
    }

    private func emit() async {
        let report = await index.reportJSON()
        await deliver(report)
    }
}

// MARK: - the kinds

/// `index-look` — the page asks for one look; `told` (default false) says the log already said
/// rows or sounds moved. The body is re-parsed here, where the handler runs (the raw string
/// crosses into `handle`, never a parsed dictionary).
struct IndexLookKind: AppKind {
    static let kind = "index-look"

    init() {}

    func handle(_ body: String, in context: BridgeContext) {
        let surface = context.index ?? IndexSurface.shared
        Task { @MainActor in
            var told = false
            if let data = body.data(using: .utf8),
               let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] {
                told = object["told"] as? Bool ?? false
            }
            await surface.look(told: told, in: context)
        }
    }
}

/// `index-again` — what stopped tries again, and the report follows.
struct IndexAgainKind: AppKind {
    static let kind = "index-again"

    init() {}

    func handle(_ body: String, in context: BridgeContext) {
        let surface = context.index ?? IndexSurface.shared
        Task { @MainActor in
            await surface.tryAgain(in: context)
        }
    }
}
