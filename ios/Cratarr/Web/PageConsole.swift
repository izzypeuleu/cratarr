// The page's own console and its uncaught JavaScript errors, forwarded into the app's log.
// Four probes of the "More music" sheet measured that it opens in a standalone browser but
// not inside this app's web view — and every attempt to see why died on the same wall: the
// app forwards nothing the page's JavaScript says, so an exception inside the page is
// invisible. This is the window: `console.warn`/`console.error` and the `error`/
// `unhandledrejection` events reach the unified log as `[Cratarr page] …` lines. Only warn
// and error are forwarded by default, so a chatty page cannot flood the log.

import Foundation
import WebKit

enum PageConsole {
    /// The `WKScriptMessageHandler` name the script posts through.
    static let handlerName = "cratarrConsole"

    /// A self-contained IIFE, injected at document start on the main frame only. It wraps the
    /// console functions (all five when `allLevels`, otherwise only `warn` and `error`), and
    /// registers `error` and `unhandledrejection` listeners — the paths an exception inside a
    /// click handler actually produces. The original console function is always called first,
    /// so the page's own behaviour does not change, and every entry point is wrapped in
    /// try/catch: a throwing observer script would break the very page it is meant to watch.
    /// When the app registers no handler, the script does nothing at all.
    static func userScript(allLevels: Bool = false) -> String {
        let levels = allLevels
            ? "[\"log\",\"info\",\"warn\",\"error\",\"debug\"]"
            : "[\"warn\",\"error\"]"
        return """
        (function () {
          try {
            var handlers = (window.webkit && window.webkit.messageHandlers) || null;
            var port = handlers && handlers.cratarrConsole ? handlers.cratarrConsole : null;
            if (!port) { return; }
            var format = function (v) {
              var s;
              try {
                if (v instanceof Error) {
                  // A browser's `stack` usually starts with `name: message` (V8), and then the stack
                  // alone is the whole line; some engines' does not (`fn@url:line:col`,
                  // JavaScriptCore/WebKit), and then the sentence is kept and the stack appended so
                  // the caller is never lost. An empty message never counts as repeated.
                  var msg = String(v.message || '');
                  var stack = String(v.stack || '');
                  var nameAndMessage = String(v.name) + ': ' + msg;
                  s = !stack ? nameAndMessage : ((msg && stack.indexOf(msg) >= 0) ? stack : nameAndMessage + '\\n' + stack);
                }
                else if (typeof v === 'string') { s = v; }
                else { s = JSON.stringify(v); }
              } catch (e) { s = String(v); }
              try { if (s === undefined) { s = String(v); } } catch (e2) { s = '[unprintable]'; }
              try { if (s === undefined) { s = '[unprintable]'; } } catch (e3) {}
              return s;
            };
            var join = function (args) {
              var parts = [];
              for (var i = 0; i < args.length; i++) {
                parts.push(format(args[i]));
              }
              var text = parts.join(' ');
              if (text.length > 2000) { text = text.slice(0, 2000) + '…[truncated]'; }
              return text;
            };
            var send = function (level, args) {
              try {
                var h = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.cratarrConsole;
                if (!h) { return; }
                h.postMessage({ level: level, text: join(args) });
              } catch (e) {}
            };
            var levels = \(levels);
            for (var i = 0; i < levels.length; i++) {
              (function (level) {
                var original = console[level];
                console[level] = function () {
                  try {
                    if (original) { original.apply(console, arguments); }
                  } catch (e) {}
                  send(level, arguments);
                };
              })(levels[i]);
            }
            window.addEventListener('error', function (event) {
              try {
                var msg = String(event.message || '');
                var text = msg + ' at ' + String(event.filename || '?')
                    + ':' + String(event.lineno || 0) + ':' + String(event.colno || 0);
                try {
                  // The thrown Error's own stack is the only field that names the code behind the
                  // throw: an error rethrown by a framework keeps that framework's message and the
                  // runtime's location, and loses its caller everywhere else (a duplicate key in a
                  // Svelte `{#each}` reports `each_key_duplicate` at the bundled runtime and nowhere
                  // else, measured 2026-12-27). The event carries the Error; without its stack the
                  // line is a fact with no place in it. A stack that already repeats the message
                  // (V8) replaces the sentence, a stack that does not (JavaScriptCore/WebKit) is
                  // appended, and an empty message never counts as repeated.
                  var thrown = event.error;
                  var stack = thrown && thrown.stack ? String(thrown.stack) : '';
                  if (stack) { text = (msg && stack.indexOf(msg) >= 0) ? stack : text + '\\n' + stack; }
                } catch (e2) {}
                send('error', [text]);
              } catch (e) {}
            });
            window.addEventListener('unhandledrejection', function (event) {
              try {
                var reason = event.reason;
                var text;
                try { text = format(reason); } catch (e) { text = '[unprintable]'; }
                if (text === undefined) { text = '[unprintable]'; }
                send('error', ['unhandled rejection: ' + text]);
              } catch (e) {}
            });
          } catch (e) {}
        })();
        """
    }

    /// One log line out of a posted body: `"[Cratarr page] <level>: <text>"`, the text capped
    /// at 2000 characters with the same `…[truncated]` marker the JS side appends — the JS cut
    /// happens before the post, so the Swift cut would otherwise strip the marker it had just
    /// added. A wrong handler name, a subframe, a malformed body, an unknown level or an empty
    /// text makes no line at all. Pure, so the handler's decisions are testable without a real
    /// `WKScriptMessage`.
    static func line(name: String, isMainFrame: Bool, body: Any) -> String? {
        guard name == handlerName, isMainFrame,
              let object = body as? [String: Any],
              let level = object["level"] as? String,
              ["log", "info", "warn", "error", "debug"].contains(level),
              let text = object["text"] as? String, !text.isEmpty else { return nil }
        let capped = text.count > 2000 ? String(text.prefix(2000)) + "…[truncated]" : text
        return "[Cratarr page] \(level): \(capped)"
    }
}

/// The app half of the window: the controller hands the posted bodies here and each one is
/// written as a log line. The sink is injectable so a test can read what would be written.
/// Held by the WebShell's coordinator — `WKUserContentController` keeps its message handlers
/// *weakly*, so a local variable is the classic silent no-op.
final class PageConsoleHandler: NSObject, WKScriptMessageHandler {
    /// The server the page must come from — the same trust rule the bridge applies, because
    /// registering the handler exposes `cratarrConsole` to every frame on the page.
    private let server: URL

    init(server: URL) {
        self.server = server
    }

    /// Where the line goes. `NSLog` by default: the unified log, on a device as well as in
    /// the simulator.
    var write: (String) -> Void = { NSLog("%@", $0) }

    func userContentController(_ userContentController: WKUserContentController,
                               didReceive message: WKScriptMessage) {
        // The script is injected main-frame only, but `cratarrConsole` is reachable from any
        // frame that has it: without this, a subframe could speak as if it were the page.
        guard message.frameInfo.isMainFrame else { return }
        guard CratarrBridge.isTrusted(origin: message.frameInfo.securityOrigin, server: server) else {
            NSLog("[Cratarr page] dropped message from untrusted origin %@://%@:%d",
                  message.frameInfo.securityOrigin.protocol,
                  message.frameInfo.securityOrigin.host,
                  message.frameInfo.securityOrigin.port)
            return
        }
        guard let line = PageConsole.line(name: message.name,
                                          isMainFrame: message.frameInfo.isMainFrame,
                                          body: message.body) else { return }
        write(line)
    }
}
