// LOC-5/LOC-6 — the `scrobblers` kind: the page asks what this device scrobbles with
// (`op: list`), keeps a ListenBrainz sign-in (`keep`), forgets one (`forget`), starts Last.fm's
// sign-in (`lastfm`) or sets the way and tracking (`way`). Every op ends by delivering the same
// report — {type:'scrobblers', here:{listenbrainz, lastfm}, queued:<n>} — the report the page's
// Settings draws from (web/src/lib/scrobbles.svelte.ts:99). Unknown or missing `op`: the report
// answers and nothing changes.
//
// Last.fm's sign-in is presented through the `LastFmSignInPresenting` seam (production:
// ASWebAuthenticationSession, the sign-in URL with the callback `cratarr://connected/lastfm-device`
// and the callback scheme "cratarr" — no Info.plist URL type is needed and none may be added);
// a test injects a presenter that completes with its own token, so nothing is presented.

import AuthenticationServices
import Foundation
import WebKit

/// The seam Last.fm's sign-in page is presented through: the URL to open, and the token the
/// callback came back with (nil when it did not come back).
@MainActor
protocol LastFmSignInPresenting: AnyObject {
    func present(url: URL, completion: @escaping @MainActor (String?) -> Void)
}

/// The real presenter: ASWebAuthenticationSession, the callback scheme "cratarr". The session
/// is held strongly — the system drops an unretained one.
@MainActor
final class SystemLastFmPresenter: NSObject, LastFmSignInPresenting, ASWebAuthenticationPresentationContextProviding {
    private var session: ASWebAuthenticationSession?

    func present(url: URL, completion: @escaping @MainActor (String?) -> Void) {
        let handler: (URL?, Error?) -> Void = { callback, _ in
            let token = callback.flatMap {
                URLComponents(url: $0, resolvingAgainstBaseURL: false)?
                    .queryItems?.first(where: { $0.name == "token" })?.value
            }
            Task { @MainActor in
                completion(token)
            }
        }
        let session = ASWebAuthenticationSession(url: url, callbackURLScheme: "cratarr",
                                                 completionHandler: handler)
        session.presentationContextProvider = self
        self.session = session
        session.start()
    }

    func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        for scene in scenes {
            if let window = scene.windows.first(where: { $0.isKeyWindow }) ?? scene.windows.first {
                return window
            }
        }
        return ASPresentationAnchor()
    }
}

/// The `scrobblers` surface: the store, the presenter, and where the report goes. A test
/// injects its own deliver and presenter; the app's shared surface answers into the message's
/// web view.
@MainActor
final class ScrobblersSurface {
    let store: ScrobblersStore
    private let presenter: any LastFmSignInPresenting
    private let deliver: (@MainActor ([String: Any]) async -> Void)?
    /// Where the shared surface's answer goes — the message's own web view. Weak, like every
    /// surface's view: a dead view gets nothing.
    private weak var webView: WKWebView?

    init(store: ScrobblersStore, presenter: any LastFmSignInPresenting,
         deliver: (@MainActor ([String: Any]) async -> Void)? = nil) {
        self.store = store
        self.presenter = presenter
        self.deliver = deliver
    }

    /// The app's own surface: the secrets in the Keychain, the way in its own defaults suite,
    /// the who taken from the session identity.
    static let shared = ScrobblersSurface(
        store: ScrobblersStore(
            storeRoot: (try? Store.rootURL()) ?? FileManager.default.temporaryDirectory,
            defaults: UserDefaults(suiteName: "app.cratarr.scrobblers") ?? .standard,
            secrets: KeychainSecretStore(),
            who: { await DownloadsSurface.shared.identity.whoKey() },
            transport: URLSessionScrobbleTransport()),
        presenter: SystemLastFmPresenter())

    /// The page's message, answered: one op, then the same report for every op.
    func handle(_ body: String, in context: BridgeContext) async {
        if let view = context.webView { webView = view }
        var object: [String: Any] = [:]
        if let data = body.data(using: .utf8),
           let parsed = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] {
            object = parsed
        }
        switch object["op"] as? String {
        case "keep":
            if let token = object["token"] as? String {
                let name = object["name"] as? String ?? ""
                await store.keepListenBrainz(token: token, name: name)
                await store.flush()
            }
        case "forget":
            if let service = object["service"] as? String {
                await store.forget(service: service)
            }
        case "lastfm":
            if let key = object["key"] as? String, let secret = object["secret"] as? String {
                await store.lastFmPending(key: key, secret: secret)
                presentLastFm(key: key, in: context)
                return // the report follows when the sign-in comes back
            }
        case "way":
            let way = object["way"] as? String ?? "device"
            let tracking = object["tracking"] as? Bool ?? true
            await store.setWay(way, tracking: tracking)
            if tracking {
                await store.flush()
            }
        default:
            break // list, unknown, missing: the report answers, nothing changes
        }
        await deliverReport()
    }

    /// Last.fm's sign-in page, presented through the seam. On the token it comes back with, the
    /// pending key and secret are traded for a session, the session stored, a flush, and the
    /// report delivered — the same report as every op ends with.
    private func presentLastFm(key: String, in context: BridgeContext) {
        var parts = URLComponents(string: "https://www.last.fm/api/auth/")
        parts?.queryItems = [
            URLQueryItem(name: "api_key", value: key),
            URLQueryItem(name: "cb", value: "cratarr://connected/lastfm-device"),
        ]
        guard let url = parts?.url else { return }
        presenter.present(url: url) { [weak self] token in
            Task { @MainActor in
                guard let self else { return }
                if let token {
                    _ = await self.store.lastFmBack(token: token)
                    await self.store.flush()
                }
                if let view = context.webView { self.webView = view }
                await self.deliverReport()
            }
        }
    }

    private func deliverReport() async {
        let report = await store.report()
        if let deliver {
            await deliver(report)
        } else {
            guard let webView else { return }
            guard let data = try? JSONSerialization.data(withJSONObject: report),
                  let json = String(data: data, encoding: .utf8) else { return }
            try? await webView.evaluateJavaScript(
                "window.__cratarrDeliver(\(CratarrBridge.jsStringLiteral(fromJSON: json)));")
        }
    }
}

/// LOC-5 — the kind.
struct ScrobblersKind: AppKind {
    static let kind = "scrobblers"

    func handle(_ body: String, in context: BridgeContext) {
        let surface = context.scrobblers ?? ScrobblersSurface.shared
        Task { @MainActor in
            await surface.handle(body, in: context)
        }
    }
}
