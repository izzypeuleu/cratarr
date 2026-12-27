import JavaScriptCore
import WebKit
import XCTest

@testable import Cratarr

/// The page's console and its uncaught errors reaching the app's log (`PageConsole`).
///
/// The script half is evaluated in a `JSContext` with hand-built `window`/`console` fakes, so
/// the forwarding rules are judged in isolation; the handler and the reinstall are judged
/// against the real WebKit types. House rules are `KindsTests.swift`'s: never `throw`, never
/// `XCTUnwrap`, nothing that can hang — the fake console records synchronously, so every body
/// is deterministic.
final class PageConsoleTests: XCTestCase {

    // MARK: - the JS rig

    /// A context with the `window`, `console` and `__posted` seams the script touches, plus
    /// the posts recorded so far. `__consoleCalls` records what the page's own console was
    /// called with, so the page's own behaviour can be checked too.
    private func context(withHandler: Bool) -> JSContext? {
        guard let context = JSContext() else { return nil }
        context.evaluateScript("""
        var window = this;
        var __posted = [];
        var __consoleCalls = [];
        var console = {
          log: function () { __consoleCalls.push(['log', Array.prototype.slice.call(arguments)]); },
          info: function () { __consoleCalls.push(['info', Array.prototype.slice.call(arguments)]); },
          warn: function () { __consoleCalls.push(['warn', Array.prototype.slice.call(arguments)]); },
          error: function () { __consoleCalls.push(['error', Array.prototype.slice.call(arguments)]); },
          debug: function () { __consoleCalls.push(['debug', Array.prototype.slice.call(arguments)]); }
        };
        window.console = console;
        window.addEventListener = function (type, listener) {
          __listeners.push({ type: type, listener: listener });
        };
        var __listeners = [];
        var __handlers = {};
        """)
        if withHandler {
            context.evaluateScript("""
            window.webkit = { messageHandlers: {
              cratarrConsole: {
                postMessage: function (m) { __posted.push(m); }
              }
            } };
            """)
        }
        context.evaluateScript(PageConsole.userScript())
        return context
    }

    /// The `error`/`unhandledrejection` listeners the script registered, by type. The listener
    /// itself stays a `JSValue`, so it can be called back from Swift.
    private func listeners(_ context: JSContext, type: String) -> [JSValue] {
        guard let recorded = context.objectForKeyedSubscript("__listeners"),
              let length = recorded.forProperty("length"), length.isNumber else { return [] }
        let count = Int(length.toInt32())
        var found: [JSValue] = []
        for i in 0..<count {
            guard let entry = recorded.atIndex(i),
                  let kind = entry.forProperty("type") else { continue }
            if kind.toString() == type, let listener = entry.forProperty("listener") {
                found.append(listener)
            }
        }
        return found
    }

    /// The `__posted` entries as `(level, text)` pairs, out of the context.
    private func posted(_ context: JSContext) -> [(String, String)] {
        guard let raw = context.objectForKeyedSubscript("__posted").toArray() as? [[String: Any]] else {
            return []
        }
        return raw.compactMap { entry in
            guard let level = entry["level"] as? String,
                  let text = entry["text"] as? String else { return nil }
            return (level, text)
        }
    }

    // MARK: forwarding

    /// By default only `warn` and `error` are forwarded, with the joined text as posted.
    func testTheConsoleScriptForwardsWarnAndErrorToTheApp() {
        guard let context = context(withHandler: true) else {
            XCTFail("could not build the JSContext"); return
        }
        context.evaluateScript("console.warn('a'); console.error('b');")
        let posts = posted(context)
        guard posts.count == 2 else {
            XCTFail("expected two posts (warn, error), got \(posts.count): \(posts)"); return
        }
        guard posts[0].0 == "warn", posts[0].1 == "a" else {
            XCTFail("the first post is not warn:a — \(posts[0])"); return
        }
        guard posts[1].0 == "error", posts[1].1 == "b" else {
            XCTFail("the second post is not error:b — \(posts[1])"); return
        }
    }

    /// log/info/debug are NOT forwarded by default: a chatty page must not flood the log.
    func testTheConsoleScriptLeavesTheQuietLevelsUnpostedByDefault() {
        guard let context = context(withHandler: true) else {
            XCTFail("could not build the JSContext"); return
        }
        context.evaluateScript("console.log('l'); console.info('i'); console.debug('d');")
        let posts = posted(context)
        guard posts.isEmpty else {
            XCTFail("log/info/debug must not be forwarded by default, got \(posts)"); return
        }
    }

    /// With no message handler registered the script must not throw and must post nothing —
    /// the page keeps working in whatever else loads it.
    func testTheConsoleScriptIsSilentWhenTheAppRegistersNoHandler() {
        guard let context = context(withHandler: false) else {
            XCTFail("could not build the JSContext"); return
        }
        context.evaluateScript("console.error('nobody is listening');")
        let posts = posted(context)
        guard posts.isEmpty else {
            XCTFail("no handler must mean no posts, got \(posts)"); return
        }
        // And the wrap must not have broken the page's own console either.
        let calls = context.objectForKeyedSubscript("__consoleCalls").toArray() ?? []
        guard (calls as? [Any])?.count == 1 else {
            XCTFail("the page's own console.error did not run: \(calls)"); return
        }
    }

    /// The page's own console keeps working: the original function is still called, first.
    func testTheConsoleScriptKeepsThePagesOwnConsoleWorking() {
        guard let context = context(withHandler: true) else {
            XCTFail("could not build the JSContext"); return
        }
        context.evaluateScript("console.warn('page saw this');")
        let calls = (context.objectForKeyedSubscript("__consoleCalls").toArray() as? [[Any]]) ?? []
        guard calls.count == 1, let level = calls[0].first as? String, level == "warn",
              let args = calls[0].last as? [Any], (args.first as? String) == "page saw this" else {
            XCTFail("the page's own console.warn was not called through: \(calls)"); return
        }
    }

    /// Objects are JSON.stringified, strings pass through as they are.
    func testTheConsoleScriptJoinsStringsAndObjectsIntoOneText() {
        guard let context = context(withHandler: true) else {
            XCTFail("could not build the JSContext"); return
        }
        context.evaluateScript("console.warn('state', {a: 1}, [2]);")
        let posts = posted(context)
        guard posts.count == 1, posts[0].1 == "state {\"a\":1} [2]" else {
            XCTFail("the arguments were not joined — \(posts)"); return
        }
    }

    /// A joined text longer than 2000 characters is cut and the cut is marked.
    func testTheConsoleScriptTruncatesAVeryLongText() {
        guard let context = context(withHandler: true) else {
            XCTFail("could not build the JSContext"); return
        }
        context.evaluateScript("console.warn(new Array(3001).join('x'));")
        let posts = posted(context)
        guard posts.count == 1 else {
            XCTFail("expected one post, got \(posts.count)"); return
        }
        let text = posts[0].1
        guard text.count == 2000 + "…[truncated]".count, text.hasSuffix("…[truncated]") else {
            XCTFail("a 3000-character text was not cut at 2000 with a mark (len \(text.count))")
            return
        }
    }

    // MARK: the error paths

    /// The `error` listener path: what an exception inside a click handler produces. JSContext
    /// has no timer loop, so `setTimeout(..., 0)` never fires here; the listener is therefore
    /// called directly with the event object, which proves the script registered it and what
    /// it posts — NOT that a real WKWebView delivers a real uncaught error to it. That half
    /// is only provable in the app itself, where the line shows up in the log.
    func testTheConsoleScriptForwardsAnUncaughtError() {
        guard let context = context(withHandler: true) else {
            XCTFail("could not build the JSContext"); return
        }
        let errors = listeners(context, type: "error")
        guard errors.count == 1 else {
            XCTFail("the script did not register exactly one error listener"); return
        }
        // Fire the listener the way the DOM would: one event object with the four fields.
        context.evaluateScript("""
        __firedEvent = { message: 'Uncaught Error: boom', filename: 'http://app.example/page.js',
                         lineno: 12, colno: 34, preventDefault: function () {} };
        """)
        errors[0].call(withArguments: [context.objectForKeyedSubscript("__firedEvent") as Any])
        let posts = posted(context)
        guard posts.count == 1, posts[0].0 == "error" else {
            XCTFail("the error listener did not post one error — \(posts)"); return
        }
        guard posts[0].1.contains("boom") else {
            XCTFail("the posted text does not name the error: \(posts[0].1)"); return
        }
        guard posts[0].1.contains("12:34") else {
            XCTFail("the posted text does not name the line and column: \(posts[0].1)"); return
        }
    }

    /// The stack, not only the sentence: `event.error` is the thrown Error, and its `stack` is the
    /// one field that names the code that threw. A duplicate key in a `{#each}` is rethrown from
    /// Svelte's runtime, so `message` and `filename:lineno` both point at the bundled runtime and
    /// say nothing about the component — measured 2026-12-27 on the More music sheet, where the
    /// app's log carried `each_key_duplicate at …/Icon-…js:1:10095` and no caller at all. The
    /// listener has the Error in hand; dropping its stack is why that crash could not be placed.
    func testAnUncaughtErrorCarriesItsStack() {
        guard let context = context(withHandler: true) else {
            XCTFail("could not build the JSContext"); return
        }
        let errors = listeners(context, type: "error")
        guard errors.count == 1 else {
            XCTFail("the script did not register exactly one error listener"); return
        }
        // A real event: the message and the location, as WebKit fills them, plus the Error the
        // page threw — whose stack names the caller the other two fields cannot.
        context.evaluateScript("""
        __firedEvent = (function () {
          var thrown = new Error('https://svelte.dev/e/each_key_duplicate');
          thrown.stack = 'Error: https://svelte.dev/e/each_key_duplicate\\n' +
            '    at each (http://app.example/assets/chunk.js:1:10095)\\n' +
            '    at MoreMusicSheet (http://app.example/assets/chunk.js:5:61)';
          return { message: String(thrown), filename: 'http://app.example/assets/chunk.js',
                   lineno: 1, colno: 10095, error: thrown, preventDefault: function () {} };
        })();
        """)
        errors[0].call(withArguments: [context.objectForKeyedSubscript("__firedEvent") as Any])
        let posts = posted(context)
        guard posts.count == 1, posts[0].0 == "error" else {
            XCTFail("the error listener did not post one error — \(posts)"); return
        }
        guard posts[0].1.contains("MoreMusicSheet") else {
            XCTFail("the posted text does not carry the stack's caller — \(posts[0].1)"); return
        }
    }

    /// The other stack shape: JavaScriptCore/WebKit stacks are `fn@url:line:col` and omit the
    /// message, so the stack does not contain `event.message` — the location sentence and the
    /// stack must both survive into one line (#125 review, Minor).
    func testAnUncaughtErrorKeepsItsLocationWhenTheStackDoesNotRepeatIt() {
        guard let context = context(withHandler: true) else {
            XCTFail("could not build the JSContext"); return
        }
        let errors = listeners(context, type: "error")
        guard errors.count == 1 else {
            XCTFail("the script did not register exactly one error listener"); return
        }
        context.evaluateScript("""
        __firedEvent = { message: 'Uncaught Error: boom', filename: 'http://app.example/assets/chunk.js',
                         lineno: 1, colno: 10095,
                         error: { stack: 'each@http://app.example/assets/chunk.js:5:61\\nMoreMusicSheet@http://app.example/assets/chunk.js:9:12' },
                         preventDefault: function () {} };
        """)
        errors[0].call(withArguments: [context.objectForKeyedSubscript("__firedEvent") as Any])
        let posts = posted(context)
        guard posts.count == 1, posts[0].0 == "error" else {
            XCTFail("the error listener did not post one error — \(posts)"); return
        }
        guard posts[0].1.contains("http://app.example/assets/chunk.js:1:10095") else {
            XCTFail("the posted text dropped the location sentence — \(posts[0].1)"); return
        }
        guard posts[0].1.contains("each@") else {
            XCTFail("the posted text dropped the stack's caller — \(posts[0].1)"); return
        }
    }

    /// An empty `event.message` must not make `indexOf('')` claim the stack repeats it: the
    /// location sentence has to survive alongside the stack (#125 review, Minor; red before
    /// the guard).
    func testAnUncaughtErrorWithNoMessageStillNamesItsLocation() {
        guard let context = context(withHandler: true) else {
            XCTFail("could not build the JSContext"); return
        }
        let errors = listeners(context, type: "error")
        guard errors.count == 1 else {
            XCTFail("the script did not register exactly one error listener"); return
        }
        context.evaluateScript("""
        __firedEvent = { message: '', filename: 'http://app.example/page.js',
                         lineno: 12, colno: 34,
                         error: { stack: 'each@http://app.example/page.js:5:61' },
                         preventDefault: function () {} };
        """)
        errors[0].call(withArguments: [context.objectForKeyedSubscript("__firedEvent") as Any])
        let posts = posted(context)
        guard posts.count == 1, posts[0].0 == "error" else {
            XCTFail("the error listener did not post one error — \(posts)"); return
        }
        guard posts[0].1.contains("http://app.example/page.js:12:34") else {
            XCTFail("an empty message dropped the location sentence — \(posts[0].1)"); return
        }
        guard posts[0].1.contains("each@") else {
            XCTFail("the posted text dropped the stack's caller — \(posts[0].1)"); return
        }
    }

    /// The `unhandledrejection` path: a rejected promise nobody awaited, stringified.
    func testTheConsoleScriptForwardsAnUnhandledRejection() {
        guard let context = context(withHandler: true) else {
            XCTFail("could not build the JSContext"); return
        }
        let rejections = listeners(context, type: "unhandledrejection")
        guard rejections.count == 1 else {
            XCTFail("the script did not register exactly one unhandledrejection listener"); return
        }
        context.evaluateScript("__firedRejection = { reason: 'fetch failed' };")
        rejections[0].call(withArguments: [context.objectForKeyedSubscript("__firedRejection") as Any])
        let posts = posted(context)
        guard posts.count == 1, posts[0].0 == "error" else {
            XCTFail("the rejection listener did not post one error — \(posts)"); return
        }
        guard posts[0].1.contains("fetch failed") else {
            XCTFail("the posted text does not name the reason: \(posts[0].1)"); return
        }
    }

    /// An `Error` argument keeps its message: it has non-enumerable `message`/`name`/`stack`,
    /// so a plain `JSON.stringify` would make it `"{}"` and hide the one thing this window
    /// exists to surface.
    func testAnErrorArgumentKeepsItsMessage() {
        guard let context = context(withHandler: true) else {
            XCTFail("could not build the JSContext"); return
        }
        context.evaluateScript("console.error('boom', new Error('fetch failed'));")
        let posts = posted(context)
        guard posts.count == 1, posts[0].0 == "error" else {
            XCTFail("the error call did not post one error — \(posts)"); return
        }
        guard posts[0].1.contains("fetch failed") else {
            XCTFail("the Error lost its message — \(posts[0].1)"); return
        }
        guard !posts[0].1.contains("{}") else {
            XCTFail("the Error serialised to an empty object — \(posts[0].1)"); return
        }
    }

    /// A JavaScriptCore/WebKit stack does not repeat the message (`fn@url:line:col`), so the
    /// `format` helper's `indexOf(message)` check fails and the caller was dropped — the same
    /// defect the `error` listener had (#125), in the sibling window. The message and the
    /// caller must both survive (#128 review, Minor M1; red before the fix).
    func testAnErrorArgumentKeepsItsStackWhenTheStackOmitsTheMessage() {
        guard let context = context(withHandler: true) else {
            XCTFail("could not build the JSContext"); return
        }
        context.evaluateScript("""
        __thrown = new Error('fetch failed');
        __thrown.name = 'Error';
        __thrown.stack = 'each@http://app.example/assets/chunk.js:5:61';
        console.error('boom', __thrown);
        """)
        let posts = posted(context)
        guard posts.count == 1, posts[0].0 == "error" else {
            XCTFail("the error call did not post one error — \(posts)"); return
        }
        guard posts[0].1.contains("fetch failed") else {
            XCTFail("the Error lost its message — \(posts[0].1)"); return
        }
        guard posts[0].1.contains("each@") else {
            XCTFail("the posted text dropped the stack's caller — \(posts[0].1)"); return
        }
        guard !posts[0].1.contains("{}") else {
            XCTFail("the Error serialised to an empty object — \(posts[0].1)"); return
        }
    }

    /// Same rule on the rejection path: a rejected `Error` keeps its message, not `"{}"`.
    func testAnUnhandledErrorRejectionKeepsItsMessage() {
        guard let context = context(withHandler: true) else {
            XCTFail("could not build the JSContext"); return
        }
        let rejections = listeners(context, type: "unhandledrejection")
        guard rejections.count == 1 else {
            XCTFail("the script did not register exactly one unhandledrejection listener"); return
        }
        context.evaluateScript("__firedRejection = { reason: new Error('fetch failed') };")
        rejections[0].call(withArguments: [context.objectForKeyedSubscript("__firedRejection") as Any])
        let posts = posted(context)
        guard posts.count == 1, posts[0].0 == "error" else {
            XCTFail("the rejection listener did not post one error — \(posts)"); return
        }
        guard posts[0].1.contains("unhandled rejection:"),
              posts[0].1.contains("fetch failed") else {
            XCTFail("the rejected Error lost its message — \(posts[0].1)"); return
        }
        guard !posts[0].1.contains("{}") else {
            XCTFail("the rejected Error serialised to an empty object — \(posts[0].1)"); return
        }
    }

    // MARK: the app-side line

    /// `[Cratarr page] <level>: <text>` — the shape every page-console log line has.
    func testTheLineNamesTheLevelAndTheText() {
        guard let line = PageConsole.line(name: PageConsole.handlerName, isMainFrame: true,
                                          body: ["level": "error", "text": "boom at 12:34"]) else {
            XCTFail("a well-formed body made no line"); return
        }
        guard line == "[Cratarr page] error: boom at 12:34" else {
            XCTFail("the line is not level-then-text: \(line)"); return
        }
    }

    /// Anything malformed makes no line: no text, a non-dictionary body, an empty text.
    func testAMalformedBodyMakesNoLine() {
        for body in ["a string", 42, ["level": "error"], ["text": "no level"],
                     ["level": "warn", "text": ""], ["level": "", "text": "x"]] {
            guard PageConsole.line(name: PageConsole.handlerName, isMainFrame: true,
                                   body: body) == nil else {
                XCTFail("a malformed body \(body) made a line"); return
            }
        }
    }

    /// A subframe's post makes no line: only the page's own main frame may speak.
    func testASubframeMessageMakesNoLine() {
        guard PageConsole.line(name: PageConsole.handlerName, isMainFrame: false,
                               body: ["level": "error", "text": "from a subframe"]) == nil else {
            XCTFail("a subframe message made a line"); return
        }
    }

    /// A level outside the five the script knows makes no line: an arbitrary prefix could
    /// otherwise smuggle newlines (or anything else) into the log line. All five known
    /// levels still make their line.
    func testAnUnknownLevelMakesNoLine() {
        for level in ["trace", "error\nextra", "ERROR", ""] {
            guard PageConsole.line(name: PageConsole.handlerName, isMainFrame: true,
                                   body: ["level": level, "text": "x"]) == nil else {
                XCTFail("an unknown level \(level) made a line"); return
            }
        }
        for level in ["log", "info", "warn", "error", "debug"] {
            guard PageConsole.line(name: PageConsole.handlerName, isMainFrame: true,
                                   body: ["level": level, "text": "x"]) != nil else {
                XCTFail("a known level \(level) made no line"); return
            }
        }
    }

    /// A very long text comes back capped at 2000 characters, with the same truncation
    /// marker the JS side appends — the marker must survive into the final log line.
    func testAVeryLongTextComesBackCapped() {
        let long = String(repeating: "x", count: 5000)
        guard let line = PageConsole.line(name: PageConsole.handlerName, isMainFrame: true,
                                          body: ["level": "warn", "text": long]) else {
            XCTFail("a well-formed long body made no line"); return
        }
        let text = String(line.dropFirst("[Cratarr page] warn: ".count))
        guard text.count == 2000 + "…[truncated]".count else {
            XCTFail("the text was not capped at 2000 + the marker, got \(text.count)"); return
        }
        guard line.hasSuffix("…[truncated]") else {
            XCTFail("the line does not say it was cut"); return
        }
    }

    /// The handler's only decisions — guard the name, format the body — are the two above
    /// (`testTheLineNamesTheLevelAndTheText`, `testAMalformedBodyMakesNoLine`); a
    /// `WKScriptMessage` cannot be built outside a real page load, so it is exercised as a
    /// whole only in the app.

    // MARK: the wiring

    /// A page-prefs reinstall must not silently delete the console script: it is a
    /// document-start script too, and `removeAllUserScripts()` drops everything.
    func testAReinstallKeepsTheConsoleScript() {
        let view = WKWebView(frame: .zero, configuration: WKWebViewConfiguration())
        PagePrefsRestore.reinstall("try {}", in: view)
        let scripts = view.configuration.userContentController.userScripts
        guard scripts.contains(where: { $0.source == PageConsole.userScript() }) else {
            XCTFail("the reinstall lost the console script; sources: \(scripts.map { $0.source })")
            return
        }
    }
}
