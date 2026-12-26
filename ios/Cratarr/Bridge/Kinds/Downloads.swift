// STUB (RED) — the page's Downloads surface. Same public API as the implementation, empty
// behaviour: the handlers answer nothing, the report is always empty, the manager members the
// tests touch are compile-present but do nothing. The GREEN commit replaces this file whole.

import Foundation
import WebKit

/// Where the signed-in account's name comes from. Stub: answers nobody.
protocol MeFetching: Sendable {
    func name(cookieHeader: String?, serverBase: URL) async -> String?
}

struct HTTPMeFetcher: MeFetching {
    init() {}

    func name(cookieHeader: String?, serverBase: URL) async -> String? {
        return nil
    }
}

/// The app's session identity. Stub: a fixed who, or nobody's.
@MainActor
final class SessionIdentity {
    private let fixedWho: String?
    private let cookies: (any CookieProviding & Sendable)?
    private let serverBase: URL
    private let fetcher: MeFetching

    init(cookies: (any CookieProviding & Sendable)? = nil,
                fetcher: MeFetching = HTTPMeFetcher(), serverBase: URL) {
        self.fixedWho = nil
        self.cookies = cookies
        self.serverBase = serverBase
        self.fetcher = fetcher
    }

    init(fixedWho: String?) {
        self.fixedWho = fixedWho
        self.cookies = nil
        self.serverBase = URL(string: "http://127.0.0.1:1/")!
        self.fetcher = HTTPMeFetcher()
    }

    func whoKey() async -> String {
        return fixedWho ?? "-"
    }
}

/// The `downloads` message the page reads. Stub: always the empty report.
enum DownloadsReport {
    static func track(_ job: DownloadJob) -> [String: Any] {
        return [:]
    }

    static func message(jobs: [DownloadJob], who: String) -> [String: Any] {
        return [
            "type": "downloads",
            "tracks": [[String: Any]](),
            "bytes": 0,
            "who": who,
        ]
    }
}

/// One downloads surface for one app. Stub: nothing is answered, nothing is enqueued or removed.
@MainActor
final class DownloadsSurface {
    let manager: DownloadManager
    let serverBase: URL
    let identity: SessionIdentity

    init(manager: DownloadManager, serverBase: URL, identity: SessionIdentity) {
        self.manager = manager
        self.serverBase = serverBase
        self.identity = identity
    }

    static let shared: DownloadsSurface = {
        let resolution = AppAddress.resolve(
            stored: Prefs.preferredAddress(),
            buildSetting: CratarrConfig.serverURL?.absoluteString)
        let base: URL
        switch resolution {
        case .use(let address):
            base = ServerAddress.url(address) ?? CratarrConfig.serverURL ?? Bundle.main.bundleURL
        case .askUser:
            base = CratarrConfig.serverURL ?? Bundle.main.bundleURL
        }
        let root = (try? Store.rootURL()) ?? FileManager.default.temporaryDirectory
        return DownloadsSurface(
            manager: DownloadManager(storeRoot: root),
            serverBase: base,
            identity: SessionIdentity(cookies: WebViewCookies(), fetcher: HTTPMeFetcher(),
                                      serverBase: base))
    }()

    func emit(in context: BridgeContext) async {
        return
    }

    func answer(in context: BridgeContext) async {
        return
    }

    func download(body: String, in context: BridgeContext) async {
        return
    }

    func remove(body: String, in context: BridgeContext) async {
        return
    }

    func accountRemove(body: String, in context: BridgeContext) async {
        return
    }
}

// MARK: - the four kinds (registered nowhere yet: no live handler answers them)

/// `downloads` — stub: the ask is dropped.
struct DownloadsKind: AppKind {
    static let kind = "downloads"

    init() {}

    func handle(_ body: String, in context: BridgeContext) {
        return
    }
}

/// `download` — stub: nothing is enqueued.
struct DownloadKind: AppKind {
    static let kind = "download"

    init() {}

    func handle(_ body: String, in context: BridgeContext) {
        return
    }
}

/// `download-remove` — stub: nothing is removed.
struct DownloadRemoveKind: AppKind {
    static let kind = "download-remove"

    init() {}

    func handle(_ body: String, in context: BridgeContext) {
        return
    }
}

/// `account-downloads-remove` — stub: nothing is removed.
struct AccountDownloadsRemoveKind: AppKind {
    static let kind = "account-downloads-remove"

    init() {}

    func handle(_ body: String, in context: BridgeContext) {
        return
    }
}
