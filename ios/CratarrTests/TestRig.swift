import Network
import WebKit
import XCTest

@testable import Cratarr

/// The test rig the bridge kinds' tests share: a transport that never starts a transfer, a
/// loopback server serving one page of HTML, and the page rig around a real WKWebView speaking
/// the `CratarrApp` port through the shim. KindsTests and KeptTests held byte-identical copies
/// of all three (the reviewer's S2 follow-up ask); this file is the one copy, behaviour
/// unchanged — the injecting handler dispatches exactly the kinds whose surface a test owns,
/// and everything else is forwarded to the real bridge.
enum TestRig {

    /// A transport for tests that never start a transfer (enqueue/remove/report only): any
    /// attempt fails loudly instead of touching a network.
    final class NoTransport: DownloadTransporting, @unchecked Sendable {
        func run(_ request: URLRequest,
                 onHead: @escaping @Sendable (DownloadResponseHead) throws -> Void,
                 onBodyFile: @escaping @Sendable (URL) throws -> Void) async throws {
            throw URLError(.unsupportedURL)
        }
    }

    // MARK: - the page rig

    /// A page on a loopback server with the bridge's shim installed. A surface the test owns is
    /// injected the way the app would wire it: the kinds that belong to it are dispatched with a
    /// context carrying it, so `.shared` (the machine's real identity and Store root) is never
    /// touched by a test. Every other kind goes to the real bridge.
    @MainActor
    private final class InjectedKinds: NSObject, WKScriptMessageHandler {
        private let bridge: CratarrBridge
        private let downloads: DownloadsSurface?
        private let kept: KeptSurface?
        private let prober: (any AddressProbing)?
        private let share: (any SharePresenting)?
        private let export: (any ExportSaving)?

        init(bridge: CratarrBridge, downloads: DownloadsSurface?, kept: KeptSurface?,
             prober: (any AddressProbing)?, share: (any SharePresenting)?,
             export: (any ExportSaving)?) {
            self.bridge = bridge
            self.downloads = downloads
            self.kept = kept
            self.prober = prober
            self.share = share
            self.export = export
        }

        func userContentController(_ userContentController: WKUserContentController,
                                   didReceive message: WKScriptMessage) {
            guard let body = message.body as? String,
                  let data = body.data(using: .utf8),
                  let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
                  let kind = object["type"] as? String else { return }
            if kind == NetworkTestKind.kind {
                NetworkTestKind().handle(
                    body, in: BridgeContext(webView: message.webView, player: nil, prober: prober))
                return
            }
            if let share, kind == ShareKind.kind {
                ShareKind().handle(
                    body, in: BridgeContext(webView: message.webView, player: nil, share: share))
                return
            }
            if let export, kind == ExportSaveKind.kind {
                ExportSaveKind().handle(
                    body, in: BridgeContext(webView: message.webView, player: nil, export: export))
                return
            }
            if let downloads, Self.isDownloads(kind: kind) {
                let context = BridgeContext(webView: message.webView, player: nil, downloads: downloads)
                switch kind {
                case DownloadsKind.kind: DownloadsKind().handle(body, in: context)
                case DownloadKind.kind: DownloadKind().handle(body, in: context)
                case DownloadRemoveKind.kind: DownloadRemoveKind().handle(body, in: context)
                case AccountDownloadsRemoveKind.kind: AccountDownloadsRemoveKind().handle(body, in: context)
                default: break
                }
                return
            }
            if let kept, Self.isKept(kind: kind) {
                let context = BridgeContext(webView: message.webView, player: nil, kept: kept)
                switch kind {
                case KeptKind.kind: KeptKind().handle(body, in: context)
                case KeptSetKind.kind: KeptSetKind().handle(body, in: context)
                case KeptSyncKind.kind: KeptSyncKind().handle(body, in: context)
                case KeptStartAgainKind.kind: KeptStartAgainKind().handle(body, in: context)
                default: break
                }
                return
            }
            bridge.userContentController(userContentController, didReceive: message)
        }

        private static func isDownloads(kind: String) -> Bool {
            kind == DownloadsKind.kind || kind == DownloadKind.kind
                || kind == DownloadRemoveKind.kind || kind == AccountDownloadsRemoveKind.kind
        }

        private static func isKept(kind: String) -> Bool {
            kind == KeptKind.kind || kind == KeptSetKind.kind
                || kind == KeptSyncKind.kind || kind == KeptStartAgainKind.kind
        }
    }

    /// The rig a test holds: the web view, the waits, and nothing else. Built through
    /// `TestRig.page(...)` so the injecting handler is wired before the page loads.
    @MainActor
    final class PageRig {
        let webView: WKWebView
        private let server: LoopbackServer
        private let bridge: CratarrBridge

        init?(page html: String, downloads: DownloadsSurface? = nil, kept: KeptSurface? = nil,
              prober: (any AddressProbing)? = nil, share: (any SharePresenting)? = nil,
              export: (any ExportSaving)? = nil) {
            guard let server = LoopbackServer.make(html: html) else { return nil }
            self.server = server
            server.start()
            var attempts = 0
            while server.port == 0 && attempts < 40 {
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
                attempts += 1
            }
            guard server.port != 0, let pageURL = URL(string: "http://127.0.0.1:\(server.port)/") else {
                server.stop(); return nil
            }
            bridge = CratarrBridge(server: pageURL)
            let configuration = WKWebViewConfiguration()
            configuration.userContentController.addUserScript(CratarrBridge.userScript(server: pageURL))
            configuration.userContentController.add(
                InjectedKinds(bridge: bridge, downloads: downloads, kept: kept,
                              prober: prober, share: share, export: export),
                name: CratarrBridge.handlerName)
            webView = WKWebView(frame: CGRect(x: 0, y: 0, width: 320, height: 480),
                                configuration: configuration)
            webView.load(URLRequest(url: pageURL))
        }

        func waitLoaded() -> Bool {
            // `document.readyState` is already "complete" on the initial about:blank, so the
            // wait must also require the loopback page itself before the first send: a send
            // issued on about:blank runs where the shim never installed and is lost.
            for _ in 0..<60 {
                if let href = read("location.href"), href.hasPrefix("http://127.0.0.1:"),
                   read("document.readyState") == "complete" { return true }
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
            }
            return false
        }

        func waitForReply(containing needle: String) -> String? {
            for _ in 0..<60 {
                if let reply = read("window.__reply"), reply.contains(needle) { return reply }
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
            }
            return read("window.__reply")
        }

        /// The page's answers when it collects them in `window.__replies` (an array): waited for
        /// until at least `minimum` have landed, then read whole.
        func waitForReplies(atLeast minimum: Int) -> [String]? {
            for _ in 0..<60 {
                if let replies = replies(), replies.count >= minimum { return replies }
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
            }
            return replies()
        }

        private func replies() -> [String]? {
            guard let raw = read("JSON.stringify(window.__replies || [])"),
                  let data = raw.data(using: .utf8),
                  let list = (try? JSONSerialization.jsonObject(with: data)) as? [String] else { return nil }
            return list
        }

        func send(_ body: String) {
            _ = read("CratarrApp.postMessage(\(Self.jsLiteral(body)))")
        }

        func waitForKeptReports(atLeast minimum: Int) -> Bool {
            for _ in 0..<120 {
                if keptReplies().count >= minimum { return true }
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
            }
            return keptReplies().count >= minimum
        }

        func keptReplies() -> [String] {
            guard let raw = read("JSON.stringify(window.__kept || [])"),
                  let data = raw.data(using: .utf8),
                  let replies = (try? JSONSerialization.jsonObject(with: data)) as? [String] else {
                return []
            }
            return replies
        }

        func read(_ script: String) -> String? {
            var value: String?
            let done = XCTestExpectation(description: "read \(script)")
            webView.evaluateJavaScript(script) { result, _ in
                value = result as? String
                done.fulfill()
            }
            XCTWaiter().wait(for: [done], timeout: 2)
            return value
        }

        func tearDown() {
            webView.stopLoading()
            server.stop()
        }

        private static func jsLiteral(_ raw: String) -> String {
            let escaped = raw
                .replacingOccurrences(of: "\\", with: "\\\\")
                .replacingOccurrences(of: "'", with: "\\'")
            return "'\(escaped)'"
        }
    }

    /// A rig with the downloads kinds answered by a surface the test owns.
    @MainActor
    static func page(html: String, downloads: DownloadsSurface) -> PageRig? {
        PageRig(page: html, downloads: downloads)
    }

    /// A rig with the kept kinds answered by a surface the test owns.
    @MainActor
    static func page(html: String, kept: KeptSurface) -> PageRig? {
        PageRig(page: html, kept: kept)
    }

    /// A rig with the `network-test` prober the test owns (no network).
    @MainActor
    static func page(html: String, prober: any AddressProbing) -> PageRig? {
        PageRig(page: html, prober: prober)
    }

    /// A rig with the share presenter the test owns.
    @MainActor
    static func page(html: String, share: any SharePresenting) -> PageRig? {
        PageRig(page: html, share: share)
    }

    /// A rig with the export-save seam the test owns.
    @MainActor
    static func page(html: String, export: any ExportSaving) -> PageRig? {
        PageRig(page: html, export: export)
    }

    /// A rig with no injection at all (a kind answered straight from the registry).
    @MainActor
    static func page(html: String) -> PageRig? {
        PageRig(page: html)
    }

    // MARK: - the loopback server

    final class LoopbackServer: @unchecked Sendable {
        private let listener: NWListener
        private let queue: DispatchQueue
        private(set) var port: UInt16 = 0

        private init(listener: NWListener, queue: DispatchQueue) {
            self.listener = listener
            self.queue = queue
        }

        static func make(html: String, queueLabel: String = "cratarr.tests.loopback") -> LoopbackServer? {
            guard let listener = try? NWListener(using: NWParameters.tcp) else { return nil }
            let server = LoopbackServer(listener: listener,
                                        queue: DispatchQueue(label: queueLabel))
            listener.newConnectionHandler = { connection in server.serve(connection: connection, html: html) }
            listener.stateUpdateHandler = { [weak server] state in
                if case .ready = state { server?.port = listener.port?.rawValue ?? 0 }
            }
            return server
        }

        func start() { listener.start(queue: queue) }
        func stop() { listener.cancel() }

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
}
