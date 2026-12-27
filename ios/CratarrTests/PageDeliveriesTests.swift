// The red tests for the app→page delivery mirror (`PageDeliveries`): a report the app makes
// on its own clock BEFORE the page's shim exists must be held and delivered once the page is
// ready, not thrown away. Measured 2026-12-28 00:39: one
// `TypeError: undefined is not a function` per launch, 1.3 s in, and the first network state
// never reaches the page because the monitor latches before the call fails.
//
// House rules (BridgeTests.swift): never `throw`, never `XCTUnwrap` — `guard … else { XCTFail(); return }`;
// never `await fulfillment` — runloop polling only.

import WebKit
import XCTest

@testable import Cratarr

@MainActor
final class PageDeliveriesTests: XCTestCase {

    // MARK: - the rig: a loopback page whose script collects every app→page payload

    /// The page: the bridge's shim is installed as a user script by the rig; the page assigns
    /// `onmessage` and pushes every payload into `window.__got`, so a test can read what the
    /// page actually received.
    private static let pageHTML = """
    <!doctype html><html><body><script>
    window.__got = [];
    CratarrApp.onmessage = function (e) { window.__got.push(String(e.data)); };
    </script></body></html>
    """

    /// One loopback page, one web view with the shim, one `PageDeliveries` attached to it.
    @MainActor
    private final class Rig {
        let server: TestRig.LoopbackServer
        let webView: WKWebView
        let deliveries: PageDeliveries
        let pageURL: URL

        init?() {
            guard let server = TestRig.LoopbackServer.make(html: PageDeliveriesTests.pageHTML) else {
                return nil
            }
            self.server = server
            server.start()
            var attempts = 0
            while server.port == 0 && attempts < 40 {
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
                attempts += 1
            }
            guard server.port != 0,
                  let pageURL = URL(string: "http://127.0.0.1:\(server.port)/") else {
                server.stop()
                return nil
            }
            self.pageURL = pageURL
            let configuration = WKWebViewConfiguration()
            configuration.userContentController.addUserScript(CratarrBridge.userScript(server: pageURL))
            webView = WKWebView(frame: CGRect(x: 0, y: 0, width: 320, height: 480),
                                configuration: configuration)
            deliveries = PageDeliveries()
            deliveries.attach(webView)
        }

        func loadPage() {
            webView.load(URLRequest(url: pageURL))
        }

        /// The loaded page itself, not the initial `about:blank` (whose `readyState` is already
        /// "complete" — the same trap `TestRig.PageRig.waitLoaded` names).
        func waitLoaded() -> Bool {
            for _ in 0..<60 {
                if let href = read("location.href"), href.hasPrefix("http://127.0.0.1:"),
                   read("document.readyState") == "complete" { return true }
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
            }
            return false
        }

        func got() -> [String] {
            guard let raw = read("JSON.stringify(window.__got || [])"),
                  let data = raw.data(using: .utf8),
                  let list = (try? JSONSerialization.jsonObject(with: data)) as? [String] else {
                return []
            }
            return list
        }

        func waitForGot(atLeast minimum: Int) -> [String] {
            for _ in 0..<60 {
                if got().count >= minimum { return got() }
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
            }
            return got()
        }

        /// Nothing arrived in a short poll — the queue held it instead of running it at once.
        func gotNothingYet() -> Bool {
            for _ in 0..<10 {
                if !got().isEmpty { return false }
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
            }
            return got().isEmpty
        }

        private func read(_ script: String) -> String? {
            // Synchronous-looking read over the web view's own evaluation, spun through the
            // runloop until it answers or the poll runs out.
            for _ in 0..<60 {
                var answer: String?
                var done = false
                webView.evaluateJavaScript(script) { value, _ in
                    answer = value as? String
                    done = true
                }
                while !done {
                    RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01))
                }
                if let answer { return answer }
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
            }
            return nil
        }

        func stop() { server.stop() }
    }

    // MARK: - the tests

    func testADeliveryBeforeThePageIsReadyIsHeldAndArrivesInOrderWhenItIs() {
        guard let rig = Rig() else { XCTFail("the loopback rig did not come up"); return }
        rig.deliveries.deliver(#"{"type":"network","kind":"wifi"}"#)
        rig.deliveries.deliver(#"{"type":"keyboard","height":120}"#)
        rig.loadPage()
        guard rig.waitLoaded() else { XCTFail("the page never loaded"); return }
        // Not yet: the page cannot take a report before the shell says it is ready.
        guard rig.gotNothingYet() else {
            XCTFail("a report made before the page was ready ran at once, not held: \(rig.got())")
            return
        }
        rig.deliveries.pageReady()
        let got = rig.waitForGot(atLeast: 2)
        XCTAssertEqual(got, [#"{"type":"network","kind":"wifi"}"#, #"{"type":"keyboard","height":120}"#],
                       "the held reports must arrive in order, not replaced or dropped")
    }

    func testTwoReportsOfOneKindBeforeThePageIsReadyArriveAsTheNewest() {
        guard let rig = Rig() else { XCTFail("the loopback rig did not come up"); return }
        rig.deliveries.deliver(#"{"type":"network","kind":"wifi"}"#)
        rig.deliveries.deliver(#"{"type":"network","kind":"cellular"}"#)
        rig.loadPage()
        guard rig.waitLoaded() else { XCTFail("the page never loaded"); return }
        rig.deliveries.pageReady()
        let got = rig.waitForGot(atLeast: 1)
        XCTAssertEqual(got, [#"{"type":"network","kind":"cellular"}"#],
                       "two reports of one kind collapse into the newest, which is the current fact")
        rig.stop()
    }

    func testADeliveryAfterThePageIsReadyRunsAtOnce() {
        guard let rig = Rig() else { XCTFail("the loopback rig did not come up"); return }
        rig.loadPage()
        guard rig.waitLoaded() else { XCTFail("the page never loaded"); return }
        rig.deliveries.pageReady()
        rig.deliveries.deliver(#"{"type":"keyboard","height":80}"#)
        let got = rig.waitForGot(atLeast: 1)
        XCTAssertEqual(got, [#"{"type":"keyboard","height":80}"#],
                       "a report made after the page is ready must not queue behind anything")
        rig.stop()
    }

    func testANewNavigationHoldsDeliveriesAgain() {
        guard let rig = Rig() else { XCTFail("the loopback rig did not come up"); return }
        rig.loadPage()
        guard rig.waitLoaded() else { XCTFail("the page never loaded"); return }
        rig.deliveries.pageReady()
        rig.deliveries.pageWillLoad()
        rig.deliveries.deliver(#"{"type":"keyboard","height":40}"#)
        // The old page is still there, so an unqueued delivery would run at once and be lost
        // with it on navigation. Held means: nothing arrived yet.
        guard rig.gotNothingYet() else {
            XCTFail("a report made after pageWillLoad ran into the old page instead of being held")
            return
        }
        rig.deliveries.pageReady()
        let got = rig.waitForGot(atLeast: 1)
        XCTAssertEqual(got, [#"{"type":"keyboard","height":40}"#],
                       "the report held across the navigation arrives once the page is ready again")
        rig.stop()
    }

    func testAHeldReportReallyReachesThePage() {
        // The real WebKit proof: the shim from `CratarrBridge.userScript`, a delivery made
        // while the web view is still on `about:blank`, and the payload read back out of the
        // loaded page — the same shape the launch defect lost.
        guard let rig = Rig() else { XCTFail("the loopback rig did not come up"); return }
        rig.deliveries.deliver(#"{"type":"network","kind":"wifi"}"#)
        rig.loadPage()
        guard rig.waitLoaded() else { XCTFail("the page never loaded"); return }
        rig.deliveries.pageReady()
        let got = rig.waitForGot(atLeast: 1)
        XCTAssertEqual(got, [#"{"type":"network","kind":"wifi"}"#],
                       "the report held before the shim existed must land in the page's onmessage")
        rig.stop()
    }
}
