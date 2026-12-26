// DEV-5/6 — `network-test` (app.svelte.ts:139 asks; the answer is read at :273-280): the page
// asks the app to reach each address it knows, and the app answers once about both — `local`
// and `public` are booleans, or JSON null where no address is set (the page maps any
// non-boolean to null itself), and `signedOut` says the public probe answered HTTP 401 —
// the app's own session statement, not a guess (Android MainActivity.kt:655-668).
//
// The probes go through the app's own fetch seam (`CookieProviding`, Web/Cookies.swift): the
// request carries the page's sign-in the same way TrackFetcher's requests do, so a 401 means
// this device's stored session is really refused, and `signedOut` is a real statement about
// the session — not "no answer". The two addresses are probed in parallel, each with a short
// timeout (3 s): the page's Settings shows "testing" until one answer arrives.

import Foundation

/// What one probe of one address came back with.
enum ProbeOutcome: Equatable, Sendable {
    case reachable
    case unreachable
    /// HTTP 401: the server answered, but refused this session.
    case unauthorized
}

/// The seam the handler probes through; the real prober is URLSession + the page's cookies,
/// a test injects its own answers.
protocol AddressProbing: Sendable {
    func probe(_ address: String) async -> ProbeOutcome
}

/// The answer dict from injected probe results. nil = the address is unset → JSON null.
enum NetworkTestAnswer {
    static func make(local: ProbeOutcome?, public publicProbe: ProbeOutcome?) -> [String: Any] {
        func value(_ outcome: ProbeOutcome?) -> Any {
            guard let outcome else { return NSNull() }
            return outcome == .reachable
        }
        return ["type": "network-test",
                "local": value(local),
                "public": value(publicProbe),
                "signedOut": publicProbe == .unauthorized]
    }
}

/// The real prober: one GET to the address itself, the page's cookies attached, 3 s to answer.
/// `@unchecked Sendable`: the cookie provider is handed in once and read-only afterwards.
final class HTTPAddressProber: AddressProbing, @unchecked Sendable {
    /// Where the page's sign-in comes from — the same seam every app-side fetch uses.
    let cookies: CookieProviding

    init(cookies: CookieProviding) {
        self.cookies = cookies
    }

    func probe(_ address: String) async -> ProbeOutcome {
        guard let url = URL(string: address) else { return .unreachable }
        var request = URLRequest(url: url)
        request.timeoutInterval = 3
        if let header = await cookies.cookieHeader(for: url) {
            request.setValue(header, forHTTPHeaderField: "Cookie")
        }
        guard let (_, response) = try? await URLSession.shared.data(for: request),
              let http = response as? HTTPURLResponse else { return .unreachable }
        if http.statusCode == 401 { return .unauthorized }
        return (200..<300).contains(http.statusCode) ? .reachable : .unreachable
    }
}

/// DEV-5/6 — the kind: both known addresses probed in parallel, one answer delivered on the
/// message's own web view.
struct NetworkTestKind: AppKind {
    static let kind = "network-test"

    func handle(_ body: String, in context: BridgeContext) {
        Task { @MainActor in
            let localAddress = Prefs.localAddress
            let publicAddress = Prefs.publicAddress
            let prober = context.prober ?? HTTPAddressProber(cookies: WebViewCookies())
            // Both addresses in parallel; nil = unset, no probe at all.
            var outcomes = await withTaskGroup(of: (Int, ProbeOutcome).self) { group in
                if let localAddress {
                    group.addTask { (0, await prober.probe(localAddress)) }
                }
                if let publicAddress {
                    group.addTask { (1, await prober.probe(publicAddress)) }
                }
                var answered: [Int: ProbeOutcome] = [:]
                for await (which, outcome) in group { answered[which] = outcome }
                return answered
            }
            let answer = NetworkTestAnswer.make(local: outcomes.removeValue(forKey: 0),
                                                public: outcomes.removeValue(forKey: 1))
            guard let webView = context.webView else { return }
            try? await webView.evaluateJavaScript(
                "window.__cratarrDeliver(\(CratarrBridge.jsStringLiteral(from: answer)));")
        }
    }
}
