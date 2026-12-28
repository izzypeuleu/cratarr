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
    /// The one origin whose page carries the shim. A navigation that finishes somewhere else —
    /// a captive portal, a redirect, an error page — must not be taken as proof of readiness.
    private let server: URL
    private weak var webView: WKWebView?
    /// The reports waiting for a page that can take them. The mirror of the shim's own
    /// `pending`: one entry per kind, the newest of each wins (a report is a current fact,
    /// not an event), oldest dropped past 32 so a page that never loads cannot grow the queue.
    private var pending: [(type: String, json: String)] = []
    private(set) var isReady = false

    init(server: URL) {
        self.server = server
    }

    func attach(_ view: WKWebView) {
        webView = view
    }

    func deliver(_ json: String) {
        // No view, or a view whose page has not proved it can take a report yet: hold it. A
        // report dropped here is a report the page never learns, which was the defect.
        guard isReady, let webView else {
            hold(json)
            return
        }
        run(json, in: webView)
    }

    /// A page message reached the bridge from the trusted origin — the shim provably exists, so
    /// what was held flushes and later reports go live.
    func pageProved() {
        goLive()
    }

    /// A navigation finished. Only a page on the server's own origin carries the shim; a
    /// redirect or an error page on another origin is not a page that can take a report, and
    /// flushing into it would throw exactly the TypeError this queue exists to prevent.
    /// `url` is the web view's own after the load, which is nil on some failures — no proof.
    func pageLoaded(_ url: URL?) {
        guard let url, let scheme = url.scheme, let host = url.host,
              CratarrBridge.isTrusted(scheme: scheme, host: host, port: url.port ?? 0, server: server)
        else { return }
        goLive()
    }

    /// A new navigation started: the shim of the page that proved ready is going away, so
    /// reports hold again. `pending` is kept on purpose — those reports are current facts,
    /// and the page that loads next is the one that needs them.
    func pageWillLoad() {
        isReady = false
    }

    /// Ready, and what was held goes now — unless there is no view yet, in which case it stays.
    private func goLive() {
        isReady = true
        guard let webView else { return }
        let held = pending
        pending = []
        for entry in held {
            run(entry.json, in: webView)
        }
    }

    private func hold(_ json: String) {
        let kind = Self.type(of: json) ?? ""
        if let index = pending.firstIndex(where: { $0.type == kind }) {
            pending[index].json = json
        } else {
            pending.append((kind, json))
        }
        if pending.count > 32 {
            pending.removeFirst(pending.count - 32)
        }
    }

    private func run(_ json: String, in webView: WKWebView) {
        webView.evaluateJavaScript(
            "window.__cratarrDeliver(\(CratarrBridge.jsStringLiteral(fromJSON: json)));")
    }

    /// The kind a held report collapses on: the JSON's own `type`.
    private static func type(of json: String) -> String? {
        guard let data = json.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            return nil
        }
        return object["type"] as? String
    }
}
