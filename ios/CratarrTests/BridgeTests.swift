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

    func testAppMessageHasExactlyTheFourGuardedFields() {
        let message = CratarrBridge.appMessage()
        guard message.count == 4 else {
            XCTFail("app message should carry exactly type/version/player/stayReady, got \(message.keys)")
            return
        }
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
        guard let stayReady = message["stayReady"] as? Bool, stayReady == false else {
            XCTFail("stayReady must be the boolean false")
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
        configuration.userContentController.addUserScript(CratarrBridge.userScript())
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
        self.server?.stop()
    }

    /// Test-case-local state the callbacks need (this target avoids async test bodies, so no
    /// task-local storage).
    private struct RoundTrip {
        let loaded: XCTestExpectation
        let navigated: XCTestExpectation
        let reply: (String?) -> Void
    }

    private var roundTrip: RoundTrip?
}

extension BridgeTests: WKNavigationDelegate {
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        roundTrip?.loaded.fulfill()
        pollForReply(attempt: 0)
    }

    /// The reply lands asynchronously after `hello`; poll the parked value on the main queue,
    /// which is the queue WKWebView delivers through — no cross-queue waiting.
    private func pollForReply(attempt: Int) {
        guard attempt < 50 else {
            roundTrip?.reply(nil)
            roundTrip?.navigated.fulfill()
            return
        }
        webView?.evaluateJavaScript("window.__reply") { value, _ in
            if let value = value as? String, !value.isEmpty {
                self.roundTrip?.reply(value)
                self.roundTrip?.navigated.fulfill()
            } else {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) {
                    self.pollForReply(attempt: attempt + 1)
                }
            }
        }
    }
}
