import SwiftUI
import WebKit

/// The spike's shell (P0.5): one `WKWebView` showing the server's own page, so that the measurements have something
/// to run inside. The real shell learns its address on first run (P2.6) and gains `window.CratarrApp` (P2.4); this
/// one does neither on purpose. Its whole job is to answer P0.9 — does Cratarr's page load over plain http from a
/// LAN address inside an app, and does the page notice it is in one.
struct WebShell: UIViewRepresentable {
    /// Where this Cratarr lives, handed in by `CratarrApp` from `CratarrConfig` — never hard-coded here, so the
    /// repository carries no machine's address.
    let server: URL

    /// The page asks `navigator.userAgent.includes('CratarrApp/')` —
    /// web/src/lib/settings/SpotifyPart.svelte and web/src/lib/settings/ListeningPart.svelte
    /// (`web/src/lib/app.svelte.ts` only checks `window.CratarrApp`). Android appends
    /// ` (name=<player>)` after `CratarrApp/<version>` (MainActivity.kt), so anything parsing
    /// this string must not assume the version token ends it. Appending through this
    /// configuration property is the public way; reading `userAgent` off a web view is not.
    private static let agentName = "CratarrApp/0.1"

    func makeUIView(context: Context) -> WKWebView {
        let configuration = WKWebViewConfiguration()
        // The page's player has to be able to start without a tap, as the Android app arranges (decision 0031).
        configuration.mediaTypesRequiringUserActionForPlayback = []
        configuration.allowsInlineMediaPlayback = true
        // Persistent, so IndexedDB and localStorage survive a relaunch — P0.9's second half.
        configuration.websiteDataStore = .default()
        configuration.applicationNameForUserAgent = Self.agentName

        // P2.4 + P2.5: the `window.CratarrApp` port and the origin trust gate. The user content
        // controller holds its message handlers *weakly*, so the bridge must outlive the web view —
        // it lives on the coordinator, which is the representable's own strong reference holder.
        let bridge = CratarrBridge(server: server)
        configuration.userContentController.addUserScript(CratarrBridge.userScript(server: server))
        configuration.userContentController.add(bridge, name: CratarrBridge.handlerName)
        context.coordinator.bridge = bridge

        let view = WKWebView(frame: .zero, configuration: configuration)
        view.navigationDelegate = context.coordinator
        view.load(URLRequest(url: server))
        return view
    }

    func updateUIView(_ view: WKWebView, context: Context) {}

    func makeCoordinator() -> Coordinator { Coordinator() }

    /// Reports what a load did through `NSLog`, so a measurement is read from the unified log — on a device as
    /// well as in the simulator — instead of from squinting at a screen. P0.7 is decided by exactly this log.
    final class Coordinator: NSObject, WKNavigationDelegate {
        /// The bridge lives here, not in a `makeUIView` local: `WKUserContentController` keeps its
        /// registered message handlers weakly, and a local variable is the classic no-op bug.
        var bridge: CratarrBridge?

        /// What the *page* sees as the user agent, read back out of the web view.
        ///
        /// P0.9's second half asks whether the page notices it is inside the app: it looks for `CratarrApp/` in
        /// `navigator.userAgent`. Setting that string (above) and it actually arriving are two different claims,
        /// and this is the cheap one to check — it needs no sign-in.
        private func reportUserAgent(_ webView: WKWebView) {
            webView.evaluateJavaScript("navigator.userAgent") { value, error in
                if let error {
                    NSLog("[Cratarr spike] userAgent unreadable: %@", error.localizedDescription)
                    return
                }
                NSLog("[Cratarr spike] userAgent: %@", value as? String ?? "(not a string)")
            }
        }

        func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
            NSLog("[Cratarr spike] loaded %@", webView.url?.absoluteString ?? "?")
            reportUserAgent(webView)
        }

        func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: any Error) {
            NSLog("[Cratarr spike] failed %@: %@",
                  webView.url?.absoluteString ?? "?", error.localizedDescription)
        }

        func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: any Error) {
            NSLog("[Cratarr spike] could not start %@: %@",
                  Self.attempted(webView.url), error.localizedDescription)
        }

        /// The provisional failure carries no URL on the web view, only what was attempted.
        private static func attempted(_ url: URL?) -> String { url?.absoluteString ?? "the address" }
    }
}

/// Shown when the build was not told where the server is. A blank web view would be indistinguishable from a
/// server that is down, and telling those two apart is what P0.9 is about.
struct MissingAddressView: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("No server address")
                .font(.title2.bold())
            Text("This build has no `CRATARR_SERVER_URL`. Build it with the address of your own Cratarr:")
                .font(.callout)
            Text("xcodebuild … CRATARR_SERVER_URL=http://your-server:8082")
                .font(.system(.caption, design: .monospaced))
                .textSelection(.enabled)
        }
        .padding(24)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .center)
    }
}
