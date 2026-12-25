import UIKit
import WebKit

/// P2.4 — the app side of the `window.CratarrApp` port, and P2.5 — the origin trust gate.
///
/// The page (web/src/lib/app.svelte.ts) treats `window.CratarrApp` as a WebMessagePort: it calls
/// `postMessage(string)` and assigns `onmessage`, reading replies as `event.data`. Android gets that
/// port natively from `WebMessagePort`; WebKit has no such object, so this class installs a JS shim
/// (at document start, main frame only) that presents the same shape over a WKScriptMessageHandler.
///
/// A page says `{"type":"hello"}` when it becomes the app's page; the answer is the `app` message.
/// Only the four fields the page type-guards today (type/version/player/stayReady) are sent — the
/// page degrades gracefully on missing fields, and later phases own the rest.
final class CratarrBridge: NSObject, WKScriptMessageHandler {

    /// The message-handler name, i.e. `window.webkit.messageHandlers.<name>`.
    static let handlerName = "cratarr"

    /// Where the trusted server lives. Anything not from this origin is dropped.
    private let server: URL

    init(server: URL) {
        self.server = server
    }

    // MARK: - The shim

    /// Defines `window.CratarrApp` (postMessage + onmessage) and `window.__cratarrDeliver`, the one
    /// direction the native side may call into the page.
    ///
    /// Defensive on purpose: the app's `hello` reply can land before the page has assigned
    /// `onmessage`, so `__cratarrDeliver` buffers replies with no handler and flushes them on set —
    /// a reply must never be dropped silently. Main frame only: a frame from another origin must
    /// not even see the port.
    static let scriptSource = """
    (function () {
        if (window.CratarrApp) { return; }
        var handler = null;
        var pending = [];
        var app = {};
        Object.defineProperty(app, 'onmessage', {
            get: function () { return handler; },
            set: function (fn) {
                handler = fn;
                while (pending.length > 0) { deliver(pending.shift()); }
            },
            configurable: true,
            enumerable: true
        });
        app.postMessage = function (m) {
            window.webkit.messageHandlers.cratarr.postMessage(String(m));
        };
        function deliver(json) {
            if (typeof handler === 'function') { handler({ data: json }); }
            else { pending.push(json); }
        }
        window.__cratarrDeliver = deliver;
        Object.defineProperty(window, 'CratarrApp', {
            value: app,
            writable: false,
            configurable: false
        });
    })();
    """

    /// Installed at document start so `hello` can be sent before the page's own scripts run.
    /// Main frame only — injecting into every frame would hand the port to third-party origins.
    static func userScript() -> WKUserScript {
        WKUserScript(source: scriptSource, injectionTime: .atDocumentStart, forMainFrameOnly: true)
    }

    // MARK: - P2.5: the origin trust gate

    /// Only the configured server may talk to the bridge: same scheme (http/https), same host, same
    /// port, with each scheme's default standing in for an absent one.
    func isTrustedOrigin(_ origin: WKSecurityOrigin) -> Bool {
        Self.isTrusted(origin: origin, server: server)
    }

    static func isTrusted(origin: WKSecurityOrigin, server: URL) -> Bool {
        // WKSecurityOrigin has no public initializer on iOS, so the decision itself lives on a plain
        // (scheme, host, port) triple that the tests can exercise directly.
        Self.isTrusted(scheme: origin.protocol, host: origin.host ?? "", port: origin.port, server: server)
    }

    static func isTrusted(scheme: String, host: String, port: Int, server: URL) -> Bool {
        let serverScheme = (server.scheme ?? "").lowercased()
        guard serverScheme == "http" || serverScheme == "https" else { return false }
        guard scheme.lowercased() == serverScheme else { return false }
        guard host.lowercased() == (server.host ?? "").lowercased() else { return false }
        return Self.effectivePort(scheme: scheme, port: port)
            == Self.effectivePort(scheme: serverScheme, port: server.port ?? 0)
    }

    /// WKSecurityOrigin reports 0 for a default port; a URL reports nil. Both mean the scheme's own.
    static func effectivePort(scheme: String, port: Int) -> Int {
        if port > 0 { return port }
        return scheme.lowercased() == "https" ? 443 : 80
    }

    // MARK: - The reply

    /// The `app` message, exactly the four fields the page type-guards today
    /// (web/src/lib/app.svelte.ts:204-215). The page reads later fields itself once later phases
    /// send them; this reply does not invent them.
    static func appMessage() -> [String: Any] {
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0"
        // No player preferences exist yet (P2.6 owns naming the player), so the device name stands
        // in until there is something real to read.
        let player = UIDevice.current.name
        return [
            "type": "app",
            "version": version,
            "player": player,
            "stayReady": false,
        ]
    }

    // MARK: - WKScriptMessageHandler

    func userContentController(_ userContentController: WKUserContentController,
                               didReceive message: WKScriptMessage) {
        guard isTrustedOrigin(message.frameInfo.securityOrigin) else {
            NSLog("[Cratarr bridge] dropped message from untrusted origin %@://%@:%d",
                  message.frameInfo.securityOrigin.protocol,
                  message.frameInfo.securityOrigin.host,
                  message.frameInfo.securityOrigin.port)
            return
        }
        guard let body = message.body as? String,
              let data = body.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              (object["type"] as? String) == "hello" else {
            return
        }
        guard let webView = message.webView else { return }
        webView.evaluateJavaScript("window.__cratarrDeliver(\(Self.jsStringLiteral(from: Self.appMessage())));")
    }

    /// The reply travels as a JS *string literal* argument, because `__cratarrDeliver` hands the
    /// page `{ data: <string> }` — the WebMessagePort shape.
    static func jsStringLiteral(from object: [String: Any]) -> String {
        guard let data = try? JSONSerialization.data(withJSONObject: object),
              let json = String(data: data, encoding: .utf8) else { return "''" }
        var literal = "'"
        for character in json {
            switch character {
            case "\\": literal += "\\\\"
            case "'": literal += "\\'"
            case "\n": literal += "\\n"
            case "\r": literal += "\\r"
            default: literal.append(character)
            }
        }
        return literal + "'"
    }
}
