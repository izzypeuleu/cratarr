// The app-side mirror of the page shim's own buffer. Measured 2026-12-28 00:39 (iPhone 17,
// iOS 27.3): launching the app logs exactly one
// `runJavaScriptInFrameInScriptWorld: Request to run JavaScript failed with error
// TypeError: undefined is not a function` 1.3 s after launch — the surfaces that start with
// the page (the NetState monitor, the keyboard observer, the index's first look, the playback
// clock) call `window.__cratarrDeliver(...)` on their own clock, and the shim that defines
// that function is installed at document start but does not exist yet. The report is lost,
// and NetState/Keyboard latch `lastDelivered` before the call, so the page never learns the
// first network state at all. The page-side mirror — the shim buffers replies until
// `onmessage` is set (CratarrBridge.scriptSource) — is already in place; this queue is the
// same honesty on the app's side: a report made before the page can take it is held, not
// thrown away, and delivered in order once the page says it is ready.

import Foundation
import WebKit

@MainActor
final class PageDeliveries {
    private weak var webView: WKWebView?
    private var pending: [(type: String, json: String)] = []
    private(set) var isReady = true

    func attach(_ view: WKWebView) {
        webView = view
    }

    func deliver(_ json: String) {
        // PASS-THROUGH SHAPE (commit 1 of 2): the queue is not built yet. Today's behaviour is
        // exactly this — run the call whatever the page is doing — and the tests in
        // PageDeliveriesTests.swift are RED against it on purpose.
        guard isReady, let webView else { return }
        webView.evaluateJavaScript(
            "window.__cratarrDeliver(\(CratarrBridge.jsStringLiteral(fromJSON: json)));")
    }

    func pageReady() {}

    func pageWillLoad() {}
}
