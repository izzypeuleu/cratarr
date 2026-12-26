import Network
import WebKit
import XCTest

@testable import Cratarr

/// P2.4 + P2.5 — the `window.CratarrApp` port and the origin trust gate.
///
/// House rules for this target (each learned the hard way on this simulator):
/// - never `throw` and never `XCTUnwrap` — a thrown error here hangs CoreSymbolication for 10+
///   minutes, so every failure path is `guard ... else { XCTFail; return }`;
/// - never `await fulfillment(of:)` — awaiting on the main queue stalls the queue WKWebView
///   delivers through, so the round-trip test is non-async and uses runloop-based `wait(for:)`.
@MainActor
final class BridgeTests: XCTestCase {

    // MARK: - a) the reply payload

    func testAppMessageHasEveryGuardedFieldWithItsType() {
        let message = CratarrBridge.appMessage()
        // The page type-guards every field of the `app` message (app.svelte.ts:209-272); the
        // answer carries them all, with the types the guards name.
        guard let type = message["type"] as? String, type == "app" else {
            XCTFail("type must be the string \"app\"")
            return
        }
        guard message["version"] is String else {
            XCTFail("version must be a string")
            return
        }
        guard message["player"] is String else {
            XCTFail("player must be a string")
            return
        }
        guard message["stayReady"] is Bool, message["batteryAllowed"] is Bool,
              message["downloadQuality"] is String, message["mobileData"] is String,
              message["downloadOverMobile"] is Bool, message["syncBudgetGb"] is Int64,
              message["syncOnlyCharging"] is Bool, message["levelling"] is Bool,
              message["levelUnknown"] is String else {
            XCTFail("the settings fields must carry the page's types, got \(message)")
            return
        }
    }

    // MARK: - b) the origin trust gate

    /// WKSecurityOrigin has no public initializer on iOS, so the gate is checked through the same
    /// (scheme, host, port) triple the origin wrapper forwards into.
    private func checkGate(scheme: String, host: String, port: Int,
                           server: URL, expected: Bool, label: String) {
        let trusted = CratarrBridge.isTrusted(scheme: scheme, host: host, port: port, server: server)
        guard trusted == expected else {
            XCTFail("\(label): expected \(expected), got \(trusted)")
            return
        }
    }

    func testOriginGate() {
        guard let server = URL(string: "http://cratarr.home:8082/") else {
            XCTFail("could not build server URL")
            return
        }
        checkGate(scheme: "http", host: "cratarr.home", port: 8082,
                  server: server, expected: true, label: "the configured server is accepted")
        checkGate(scheme: "http", host: "cratarr.other", port: 8082,
                  server: server, expected: false, label: "a different host is rejected")
        checkGate(scheme: "http", host: "cratarr.home", port: 9000,
                  server: server, expected: false, label: "a different port is rejected")
        checkGate(scheme: "https", host: "cratarr.home", port: 8082,
                  server: server, expected: false, label: "a different scheme is rejected")
        checkGate(scheme: "file", host: "localhost", port: 0,
                  server: server, expected: false, label: "a file origin is rejected")
    }

    func testOriginGateDefaultPorts() {
        guard let http80 = URL(string: "http://server.example/"),
              let https443 = URL(string: "https://server.example/") else {
            XCTFail("could not build default-port URLs")
            return
        }
        checkGate(scheme: "http", host: "server.example", port: 0,
                  server: http80, expected: true, label: "absent ports compare by scheme default (http)")
        checkGate(scheme: "https", host: "server.example", port: 443,
                  server: https443, expected: true, label: "explicit default equals absent port (https)")
        checkGate(scheme: "https", host: "server.example", port: 0,
                  server: http80, expected: false, label: "https default does not equal http default")
    }

    // MARK: - c) the round trip in a real WKWebView

    /// Serves one HTML page on 127.0.0.1 so the page's origin matches the bridge's configured
    /// server — the round trip must pass through the real trust gate, not around it.

    // MARK: - c) the two edge cases the port exists for

    /// A reply that lands before the page has assigned `onmessage` must survive: the shim buffers
    /// it and flushes on set. Dropping it would look like an app that never answered.
    func testReplyIsBufferedUntilOnmessageIsAssigned() {
        let html = """
        <!doctype html><html><body><script>
        window.__reply = null;
        CratarrApp.postMessage('{"type":"hello"}');
        setTimeout(function () {
          CratarrApp.onmessage = function (m) { window.__reply = m.data; };
        }, 120);
        </script></body></html>
        """
        guard let reply = run(page: html) else {
            XCTFail("page never received the buffered reply")
            return
        }
        guard reply.contains("\"app\"") else {
            XCTFail("buffered reply should be the app message, got: \(reply)")
            return
        }
    }

    /// Assigning `onmessage = null` while a reply is queued used to push it straight back into the
    /// queue and spin the JS main thread forever. The page must stay responsive.
    func testClearingOnmessageWithAQueuedReplyDoesNotHang() {
        let html = """
        <!doctype html><html><body><script>
        window.__alive = false;
        window.__flushed = null;
        // `postMessage` crosses WebKit IPC asynchronously, so a reply sent from the native side is
        // NOT in `pending` yet on the next statement — a test written that way would pass against
        // the old spinning shim. Deliver straight into the queue, synchronously, instead: this is
        // exactly the state (`pending` non-empty, no handler) that used to loop forever.
        window.__cratarrDeliver('{"type":"app","version":"0","player":"p","stayReady":false}');
        CratarrApp.onmessage = null;
        setTimeout(function () {
          CratarrApp.onmessage = function (m) { window.__flushed = m.data; };
          window.__alive = true;
        }, 120);
        </script></body></html>
        """
        guard let alive = run(page: html, probe: "window.__alive") else {
            XCTFail("the web view stopped answering: the shim spun")
            return
        }
        guard alive == "true" else {
            XCTFail("page should still be running after being handed null, got \(alive)")
            return
        }
        // Being handed null must not destroy a queued reply: the later handler still gets it.
        guard let flushed = evaluate("window.__flushed", in: requireWebView(), untilSet: true),
              flushed.contains("app") else {
            XCTFail("the queued reply was lost when onmessage was set to null")
            return
        }
    }

    /// P2.5 taken literally: a page from another origin gets no port at all, not a port whose
    /// messages are silently dropped.
    func testForeignOriginGetsNoPort() {
        guard let trusted = LoopbackServer.make(html: "<!doctype html><html><body>trusted</body></html>"),
              let foreign = LoopbackServer.make(html: """
              <!doctype html><html><body><script>
              window.__hasPort = (typeof window.CratarrApp !== 'undefined');
              </script></body></html>
              """) else {
            XCTFail("could not start loopback servers")
            return
        }
        trusted.start(); foreign.start()
        defer { trusted.stop(); foreign.stop() }
        waitForPort(trusted); waitForPort(foreign)
        guard trusted.port != 0, foreign.port != 0,
              let trustedURL = URL(string: "http://127.0.0.1:\(trusted.port)/"),
              let foreignURL = URL(string: "http://127.0.0.1:\(foreign.port)/") else {
            XCTFail("loopback server never bound a port")
            return
        }
        let bridge = CratarrBridge(server: trustedURL)
        self.bridge = bridge
        let configuration = WKWebViewConfiguration()
        configuration.userContentController.addUserScript(CratarrBridge.userScript(server: trustedURL))
        configuration.userContentController.add(bridge, name: CratarrBridge.handlerName)
        let webView = WKWebView(frame: CGRect(x: 0, y: 0, width: 320, height: 480),
                                configuration: configuration)
        self.webView = webView
        let loaded = XCTestExpectation(description: "foreign page loaded")
        webView.navigationDelegate = self
        roundTrip = RoundTrip(loaded: loaded, navigated: nil, reply: { _ in })
        webView.load(URLRequest(url: foreignURL))
        wait(for: [loaded], timeout: 10)

        guard let hasPort = evaluate("window.__hasPort", in: webView) else {
            XCTFail("could not read the probe from the foreign page")
            return
        }
        guard hasPort == "false" else {
            XCTFail("a foreign origin must get no port, got __hasPort = \(hasPort)")
            return
        }
    }

    // MARK: - helpers for the tests above

    /// Loads a page whose script records `window.__reply`, and returns it once set.
    private func run(page html: String, probe: String = "window.__reply") -> String? {
        guard let server = LoopbackServer.make(html: html) else { return nil }
        server.start()
        defer { server.stop() }
        waitForPort(server)
        guard server.port != 0, let pageURL = URL(string: "http://127.0.0.1:\(server.port)/") else { return nil }
        let bridge = CratarrBridge(server: pageURL)
        self.bridge = bridge
        let configuration = WKWebViewConfiguration()
        configuration.userContentController.addUserScript(CratarrBridge.userScript(server: pageURL))
        configuration.userContentController.add(bridge, name: CratarrBridge.handlerName)
        let webView = WKWebView(frame: CGRect(x: 0, y: 0, width: 320, height: 480),
                                configuration: configuration)
        self.webView = webView
        let loaded = XCTestExpectation(description: "page loaded")
        webView.navigationDelegate = self
        roundTrip = RoundTrip(loaded: loaded, navigated: nil, reply: { _ in })
        webView.load(URLRequest(url: pageURL))
        wait(for: [loaded], timeout: 10)
        return evaluate(probe, in: webView, untilSet: true)
    }

    /// Plain sleep: a semaphore on the main actor blocks the very queue these callbacks run on.
    private func waitForPort(_ server: LoopbackServer) {
        var attempts = 0
        while server.port == 0 && attempts < 40 {
            RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
            attempts += 1
        }
    }

    /// Evaluates a probe, polling a few times so a value the page sets in a later tick is seen.
    /// Uses a runloop-based `wait(for:)`, never a semaphore: `evaluateJavaScript` calls back on the
    /// main queue, so blocking the main thread here deadlocks exactly the way `await fulfillment`
    /// does. Learned by hanging this very test.
    private func evaluate(_ script: String, in webView: WKWebView, untilSet: Bool = false) -> String? {
        var value: String?
        for _ in 0..<30 {
            let read = XCTestExpectation(description: "evaluate \(script)")
            webView.evaluateJavaScript("String(\(script))") { result, _ in
                value = result as? String
                read.fulfill()
            }
            wait(for: [read], timeout: 2)
            if !untilSet || (value != nil && value != "null" && value != "false") { break }
            RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
        }
        return value
    }

    private final class LoopbackServer: @unchecked Sendable {
        private let listener: NWListener
        private let queue = DispatchQueue(label: "cratarr.tests.loopback")
        private(set) var port: UInt16 = 0

        private init(listener: NWListener) {
            self.listener = listener
        }

        static func make(html: String) -> LoopbackServer? {
            guard let listener = try? NWListener(using: NWParameters.tcp) else { return nil }
            let server = LoopbackServer(listener: listener)
            listener.newConnectionHandler = { connection in server.serve(connection: connection, html: html) }
            listener.stateUpdateHandler = { [weak server] state in
                if case .ready = state {
                    server?.port = listener.port?.rawValue ?? 0
                }
            }
            return server
        }

        func start() {
            listener.start(queue: queue)
        }

        func stop() {
            listener.cancel()
        }

        private func serve(connection: NWConnection, html: String) {
            connection.start(queue: queue)
            connection.receive(minimumIncompleteLength: 1, maximumLength: 65536) { _, _, _, error in
                if error == nil {
                    let body = Data(html.utf8)
                    let head = Data(("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n" +
                                     "Content-Length: \(body.count)\r\nConnection: close\r\n\r\n").utf8)
                    connection.send(content: head + body, completion: .contentProcessed { _ in
                        connection.cancel()
                    })
                } else {
                    connection.cancel()
                }
            }
        }
    }

    /// The page registers `onmessage`, says hello, and parks the reply where we can read it.
    private static let page = """
    <!doctype html><html><body><script>
    window.__reply = null;
    CratarrApp.onmessage = function (m) { window.__reply = m.data; };
    CratarrApp.postMessage('{"type":"hello"}');
    </script></body></html>
    """

    private var bridge: CratarrBridge?
    private var webView: WKWebView?
    private var server: LoopbackServer?

    /// A page that sets `onmessage` and says hello receives an `app` reply. Real WKWebView, real
    /// user script, real trust gate — runloop `wait(for:)`, never an `await` on the main queue.
    func testRoundTripRepliesWithAppMessage() {
        guard let server = LoopbackServer.make(html: Self.page) else {
            XCTFail("could not start loopback server")
            return
        }
        self.server = server
        server.start()
        defer { server.stop() }
        // Wait for the listener to pick a port before building URLs from it.
        let portReady = DispatchSemaphore(value: 0)
        var attempts = 0
        while server.port == 0 && attempts < 40 {
            _ = portReady.wait(timeout: .now() + 0.05)
            attempts += 1
        }
        guard server.port != 0 else {
            XCTFail("loopback server never bound a port")
            return
        }

        let serverURL = URL(string: "http://127.0.0.1:\(server.port)/")
        guard let pageURL = serverURL else {
            XCTFail("could not build page URL")
            return
        }

        let bridge = CratarrBridge(server: pageURL)
        self.bridge = bridge
        let configuration = WKWebViewConfiguration()
        configuration.userContentController.addUserScript(CratarrBridge.userScript(server: pageURL))
        configuration.userContentController.add(bridge, name: CratarrBridge.handlerName)
        let webView = WKWebView(frame: CGRect(x: 0, y: 0, width: 320, height: 480),
                                configuration: configuration)
        self.webView = webView

        let loaded = XCTestExpectation(description: "page loaded")
        let navigated = XCTestExpectation(description: "app reply delivered")
        var reply: String?
        webView.navigationDelegate = self
        roundTrip = RoundTrip(loaded: loaded, navigated: navigated, reply: { reply = $0 })
        webView.load(URLRequest(url: pageURL))
        wait(for: [loaded, navigated], timeout: 10)

        guard let data = reply?.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            XCTFail("page never received a parseable reply, got: \(reply ?? "nil")")
            return
        }
        guard (object["type"] as? String) == "app" else {
            XCTFail("reply type must be \"app\", got: \(object)")
            return
        }
    }

    /// Test-case-local state the callbacks need (this target avoids async test bodies, so no
    /// task-local storage).
    private struct RoundTrip {
        let loaded: XCTestExpectation
        /// Nothing waits on the reply in the edge-case tests, so this is optional.
        let navigated: XCTestExpectation?
        let reply: (String?) -> Void
    }

    private var roundTrip: RoundTrip?

    /// Nothing outlives its test: the web view, the bridge and the expectations are per-test.
    override func tearDown() {
        roundTrip = nil
        webView = nil
        bridge = nil
        server = nil
        super.tearDown()
    }

    private func requireWebView() -> WKWebView {
        guard let webView else { fatalError("no web view in this test") }
        return webView
    }
}

extension BridgeTests: WKNavigationDelegate {
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        roundTrip?.loaded.fulfill()
        // Only the round-trip tests wait for a reply; polling from every test fired 50 useless
        // evaluates on tests that never read `window.__reply`.
        if roundTrip?.navigated != nil { pollForReply(attempt: 0) }
    }

    /// The reply lands asynchronously after `hello`; poll the parked value on the main queue,
    /// which is the queue WKWebView delivers through — no cross-queue waiting.
    private func pollForReply(attempt: Int) {
        guard attempt < 50 else {
            roundTrip?.reply(nil)
            roundTrip?.navigated?.fulfill()
            return
        }
        webView?.evaluateJavaScript("window.__reply") { value, _ in
            if let value = value as? String, !value.isEmpty {
                self.roundTrip?.reply(value)
                self.roundTrip?.navigated?.fulfill()
            } else {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) {
                    self.pollForReply(attempt: attempt + 1)
                }
            }
        }
    }
}
