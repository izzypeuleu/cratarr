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

    /// The player messages' onward path, installed by the shell (S1). A `{type: "player", …}`
    /// message that passes the trust gate goes here and nowhere else; every other kind keeps the
    /// behaviour it had (the `hello` reply; anything else dropped). The raw body string travels,
    /// not the parsed object: `String` is Sendable, a `[String: Any]` parsed in this handler is
    /// not, and it must not cross into the router's task. nil = no audio behind this bridge, and
    /// player messages are dropped exactly as before S1.
    var playerRouter: ((String) async -> Void)?
    /// The last player message handed to the router. The next one waits for it, so the page's
    /// messages take their turn in the order it sent them: the router suspends while it fetches, and
    /// a `pause`/`stop` overtaking a `queue` there is how stopped audio comes back (the `queue`'s own
    /// `play` runs after the stop). WebKit calls this handler on the main thread, in order, so this
    /// property is confined to it and the chain starts in the order the messages arrived.
    private var pendingPlayerMessage: Task<Void, Never>?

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
    static func scriptSource(server: URL) -> String {
        """
    (function () {
        // P2.5, taken literally: a page from another origin gets no port at all. Installing one
        // whose messages the native side then drops would also make `inApp` true on a page that is
        // not the app's page (the page decides by `window.CratarrApp`), which is a lie.
        if (location.origin !== '\(Self.jsEscaped(Self.origin(of: server)))') { return; }
        if (window.CratarrApp) { return; }
        var handler = null;
        var pending = [];
        var app = {};
        Object.defineProperty(app, 'onmessage', {
            get: function () { return handler; },
            set: function (fn) {
                handler = fn;
                if (typeof handler !== 'function') { return; }
                var queued = pending;
                pending = [];
                for (var i = 0; i < queued.length; i += 1) { handler({ data: queued[i] }); }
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
    }

    /// Installed at document start so `hello` can be sent before the page's own scripts run.
    /// Main frame only — injecting into every frame would hand the port to third-party origins.
    static func userScript(server: URL) -> WKUserScript {
        WKUserScript(source: scriptSource(server: server),
                     injectionTime: .atDocumentStart,
                     forMainFrameOnly: true)
    }

    /// The origin goes into a JS string literal, so a quote or a backslash in it must not close it.
    static func jsEscaped(_ text: String) -> String {
        text.replacingOccurrences(of: "\\", with: "\\\\")
            .replacingOccurrences(of: "'", with: "\\'")
            .replacingOccurrences(of: "\n", with: "")
            .replacingOccurrences(of: "\r", with: "")
    }

    /// What a browser calls the origin: `scheme://host`, plus the port only when it is not the
    /// scheme's default (`location.origin` omits `:80` and `:443`, so comparing anything else
    /// would never match).
    static func origin(of url: URL) -> String {
        let scheme = (url.scheme ?? "").lowercased()
        // `URL.host` strips the brackets an IPv6 literal needs in a URL and in location.origin.
        var host = (url.host ?? "").lowercased()
        if host.contains(":"), !host.hasPrefix("[") { host = "[\(host)]" }
        var origin = "\(scheme)://\(host)"
        if let port = url.port, port != Self.effectivePort(scheme: scheme, port: 0) {
            origin += ":\(port)"
        }
        return origin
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
        // A malformed server URL has no host, and "" == "" would otherwise trust an empty origin.
        guard let serverHost = server.host, !serverHost.isEmpty, !host.isEmpty else { return false }
        guard host.lowercased() == serverHost.lowercased() else { return false }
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
        // The shim is main-frame only, but `webkit.messageHandlers.cratarr` is reachable from any
        // frame that has it: without this, a subframe could speak as if it were the page.
        guard message.frameInfo.isMainFrame else { return }
        guard isTrustedOrigin(message.frameInfo.securityOrigin) else {
            NSLog("[Cratarr bridge] dropped message from untrusted origin %@://%@:%d",
                  message.frameInfo.securityOrigin.protocol,
                  message.frameInfo.securityOrigin.host,
                  message.frameInfo.securityOrigin.port)
            return
        }
        guard let body = message.body as? String,
              let data = body.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            return
        }
        if (object["type"] as? String) == "hello" {
            guard let webView = message.webView else { return }
            webView.evaluateJavaScript("window.__cratarrDeliver(\(Self.jsStringLiteral(from: Self.appMessage())));")
            return
        }
        // S1: a player message goes to the audio. The gate above already named the origin; the
        // router is async (`handle` fetches over the network), so it runs on its own task, and it
        // re-parses the body there — the parsed dictionary must not cross the isolation boundary.
        if (object["type"] as? String) == "player", let router = playerRouter {
            let previous = pendingPlayerMessage
            pendingPlayerMessage = Task {
                await previous?.value
                await router(body)
            }
        }
    }

    /// The reply travels as a JS *string literal* argument, because `__cratarrDeliver` hands the
    /// page `{ data: <string> }` — the WebMessagePort shape.
    static func jsStringLiteral(from object: [String: Any]) -> String {
        guard let data = try? JSONSerialization.data(withJSONObject: object),
              let json = String(data: data, encoding: .utf8) else { return "''" }
        return jsStringLiteral(fromJSON: json)
    }

    /// The same literal, around JSON the app already produced (the player report). Identical
    /// rules: backslash and quote escaped, line endings dropped, JS string terminators escaped.
    static func jsStringLiteral(fromJSON json: String) -> String {
        var literal = "'"
        for character in json {
            switch character {
            case "\\": literal += "\\\\"
            case "'": literal += "\\'"
            case "\n": literal += "\\n"
            case "\r": literal += "\\r"
            case "\u{2028}": literal += "\\u2028"
            case "\u{2029}": literal += "\\u2029"
            default: literal.append(character)
            }
        }
        return literal + "'"
    }
}
