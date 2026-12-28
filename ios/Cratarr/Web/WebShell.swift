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

    /// The app's playback owner (S1). nil keeps the old shell shape — a page that talks to no audio.
    /// The model outlives this view; it is created once per launch and only *attached* here.
    var playback: PlaybackModel? = nil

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
        let deliveries = PageDeliveries(server: server)
        let bridge = CratarrBridge(server: server, deliveries: deliveries)
        // S1: the page's player messages go to the model's audio. Weak on purpose — the model
        // outlives this web view, not the other way round.
        bridge.playerRouter = { [weak playback] body in
            await playback?.handlePageJSON(body)
        }
        configuration.userContentController.addUserScript(CratarrBridge.userScript(server: server))
        // DEV-3: the page's stored settings into `localStorage` before its own script runs
        // (Android's keepPagePrefs, MainActivity.kt:981-995). `PagePrefsKind` re-installs the
        // same script on the live web view after every page-prefs change.
        configuration.userContentController.addUserScript(
            WKUserScript(source: PagePrefsRestore.script(prefs: Prefs.pagePrefs,
                                                         who: Prefs.pagePrefsWho,
                                                         mine: Prefs.pagePrefsOf(Prefs.pagePrefsWho ?? "nobody")),
                         injectionTime: .atDocumentStart, forMainFrameOnly: true))
        configuration.userContentController.add(bridge, name: CratarrBridge.handlerName)
        // The page's console (warn/error) and its uncaught errors into the app's log — the same
        // weak-handler trap as the bridge: this handler must be held on the coordinator too.
        let console = PageConsoleHandler(server: server)
        configuration.userContentController.addUserScript(
            WKUserScript(source: PageConsole.userScript(),
                         injectionTime: .atDocumentStart, forMainFrameOnly: true))
        configuration.userContentController.add(console, name: PageConsole.handlerName)
        context.coordinator.bridge = bridge
        context.coordinator.pageConsole = console
        context.coordinator.playback = playback
        context.coordinator.deliveries = deliveries

        let view = WKWebView(frame: .zero, configuration: configuration)
        view.navigationDelegate = context.coordinator
        deliveries.attach(view)
        // DEV-4/DEV-8: the `network` and `keyboard` senders, started with the page and stopped
        // at dismantle. Both deliver app→page through the queue, only on change — a report made
        // before the page's shim exists is held, not thrown away.
        let netState = NetStateMonitor()
        netState.start(webView: view, deliveries: deliveries)
        context.coordinator.netState = netState
        let keyboard = KeyboardObserver()
        keyboard.start(webView: view, deliveries: deliveries)
        context.coordinator.keyboard = keyboard
        // S5: the device index's first look and its report, started with the page.
        IndexSurface.shared.start(view, deliveries: deliveries)
        playback?.pageDidAppear(in: view, deliveries: deliveries)
        playback?.startClock()
        view.load(URLRequest(url: server))
        return view
    }

    func updateUIView(_ view: WKWebView, context: Context) {}

    /// The view is gone (the shell was replaced or the scene closed): reporting stops, and the
    /// page reference is dropped so no report is delivered into a dead web view.
    static func dismantleUIView(_ view: WKWebView, coordinator: Coordinator) {
        coordinator.netState?.stop()
        coordinator.keyboard?.stop()
        coordinator.playback?.pageDidDisappear()
        // The one scheduled first look goes with the shell: it must not fire into nothing.
        IndexSurface.shared.stop()
    }

    func makeCoordinator() -> Coordinator { Coordinator() }

    /// Reports what a load did through `NSLog`, so a measurement is read from the unified log — on a device as
    /// well as in the simulator — instead of from squinting at a screen. P0.7 is decided by exactly this log.
    final class Coordinator: NSObject, WKNavigationDelegate {
        /// The bridge lives here, not in a `makeUIView` local: `WKUserContentController` keeps its
        /// registered message handlers weakly, and a local variable is the classic no-op bug.
        var bridge: CratarrBridge?

        /// The page-console handler, held here for the same reason as the bridge above.
        var pageConsole: PageConsoleHandler?

        /// The playback owner, held weakly: it is the app's (`PlaybackModel.shared`), created once
        /// per launch — the coordinator only needs it while the view exists.
        weak var playback: PlaybackModel?

        /// DEV-4/DEV-8: the app→page senders, held here so they outlive `makeUIView`'s scope
        /// (and can be stopped at dismantle).
        var netState: NetStateMonitor?
        var keyboard: KeyboardObserver?

        /// The app→page delivery queue, held here for the same reason as the bridge above.
        var deliveries: PageDeliveries?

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
            // A finished load is proof only on the server's own origin: a redirect or an error
            // page elsewhere carries no shim, and the queue refuses it (`pageLoaded` re-checks).
            deliveries?.pageLoaded(webView.url)
            reportUserAgent(webView)
        }

        func webView(_ webView: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) {
            // The page that proved ready is going away: reports hold again until the next one.
            deliveries?.pageWillLoad()
        }

        func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: any Error) {
            NSLog("[Cratarr spike] failed %@: %@",
                  webView.url?.absoluteString ?? "?", error.localizedDescription)
            // The attempted load failed: whatever page is showing now is the one that decides.
            deliveries?.pageLoaded(webView.url)
        }

        func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: any Error) {
            NSLog("[Cratarr spike] could not start %@: %@",
                  Self.attempted(webView.url), error.localizedDescription)
            // A provisional navigation that fails leaves the old page in place: if that page is
            // the server's own, its shim is still in and reports need not stay held.
            deliveries?.pageLoaded(webView.url)
        }

        /// The provisional failure carries no URL on the web view, only what was attempted.
        private static func attempted(_ url: URL?) -> String { url?.absoluteString ?? "the address" }
    }
}
