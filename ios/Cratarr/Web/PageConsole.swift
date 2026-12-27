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
            var join = function (args) {
              var parts = [];
              for (var i = 0; i < args.length; i++) {
                var a = args[i];
                var s;
                try { s = (typeof a === 'string') ? a : JSON.stringify(a); }
                catch (e) { s = String(a); }
                if (s === undefined) { s = String(a); }
                parts.push(s);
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
                send('error', [String(event.message) + ' at ' + String(event.filename || '?')
                    + ':' + String(event.lineno || 0) + ':' + String(event.colno || 0)]);
              } catch (e) {}
            });
            window.addEventListener('unhandledrejection', function (event) {
              try {
                var reason = event.reason;
                var text;
                try { text = (typeof reason === 'string') ? reason : JSON.stringify(reason); }
                catch (e) { text = String(reason); }
                if (text === undefined) { text = String(reason); }
                send('error', ['unhandled rejection: ' + text]);
              } catch (e) {}
            });
          } catch (e) {}
        })();
        """
    }

    /// One log line out of a posted `[String: Any]` body: `"[Cratarr page] <level>: <text>"`,
    /// the text capped at 2000 characters. Anything malformed — not a dictionary, no usable
    /// level or an empty text — makes no line at all.
    static func line(from body: Any) -> String? {
        guard let object = body as? [String: Any],
              let level = object["level"] as? String, !level.isEmpty,
              let text = object["text"] as? String, !text.isEmpty else { return nil }
        let capped = text.count > 2000 ? String(text.prefix(2000)) : text
        return "[Cratarr page] \(level): \(capped)"
    }
}

/// The app half of the window: the controller hands the posted bodies here and each one is
/// written as a log line. The sink is injectable so a test can read what would be written.
/// Held by the WebShell's coordinator — `WKUserContentController` keeps its message handlers
/// *weakly*, so a local variable is the classic silent no-op.
final class PageConsoleHandler: NSObject, WKScriptMessageHandler {
    /// Where the line goes. `NSLog` by default: the unified log, on a device as well as in
    /// the simulator.
    var write: (String) -> Void = { NSLog("%@", $0) }

    func userContentController(_ userContentController: WKUserContentController,
                               didReceive message: WKScriptMessage) {
        guard message.name == PageConsole.handlerName,
              let line = PageConsole.line(from: message.body) else { return }
        write(line)
    }
}
