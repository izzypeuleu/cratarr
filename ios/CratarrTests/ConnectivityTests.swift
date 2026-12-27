import UIKit
import WebKit
import XCTest

@testable import Cratarr

/// DEV-4…DEV-9 — lane B of S2: the `network` sender's mapper, the `network-test` probe and its
/// answer, the silent `battery` handler, the `keyboard` height arithmetic, and the `share`
/// sheet's presenter seam. Written red-first: the stubs these tests ran against answered the
/// wrong shape (or nothing at all) and every failing name below failed at runtime before the
/// implementation landed.
///
/// House rules are `KindsTests.swift`'s: never `throw` and never `XCTUnwrap`; the web-view
/// round trip polls the parked reply on the main queue with a runloop wait; no network — the
/// prober and the share presenter are injected, the monitor never starts, and nothing here
/// touches `NWPathMonitor`.
@MainActor
final class ConnectivityTests: XCTestCase {

    // MARK: - rigs

    private func freshPrefs(_ label: String) {
        guard let d = UserDefaults(suiteName: "cratarr.tests.connectivity.\(label).\(UUID().uuidString)") else {
            XCTFail("could not build a defaults suite"); return
        }
        Prefs.useDefaults(d)
    }

    /// A prober with canned answers, keyed by the address it was asked about. The calls are
    /// the test's evidence that both known addresses were probed — and the kind asks them **in
    /// parallel** (`NetworkTest.swift:78`), so the record is written from two tasks at once. It is
    /// kept under a lock for exactly that reason: a plain array lost one of every pair now and then
    /// (`ThreadSanitizer: Swift access race … FakeProber.probe`, and the whole suite red at random with
    /// "the prober was not asked about both known addresses", measured 2026-12-27).
    private final class FakeProber: AddressProbing, @unchecked Sendable {
        let answers: [String: ProbeOutcome]
        private let lock = NSLock()
        private var asked: [String] = []

        init(answers: [String: ProbeOutcome]) { self.answers = answers }

        func probe(_ address: String) async -> ProbeOutcome {
            lock.withLock { asked.append(address) }
            return answers[address] ?? .unreachable
        }

        var calls: [String] { lock.withLock { asked } }
    }

    /// A share presenter that records what it was handed.
    private final class RecordingPresenter: SharePresenting {
        struct Call: Equatable {
            let title: String?
            let text: String
            let fromNil: Bool
        }
        private(set) var calls: [Call] = []
        func present(title: String?, text: String, from presenting: UIViewController?) {
            calls.append(Call(title: title, text: text, fromNil: presenting == nil))
        }
    }

    private func pageHTML() -> String {
        """
        <!doctype html><html><body><script>
        window.__reply = null;
        CratarrApp.onmessage = function (m) { window.__reply = m.data; };
        </script></body></html>
        """
    }

    // MARK: DEV-4 — the `network` mapper

    func testAWifiPathReportsWifiOnlineAndValidated() {
        let message = NetStateMapper.message(from: NetPathDescription(
            interfaces: ["wifi"], satisfied: true, expensive: false))
        guard (message["kind"] as? String) == "wifi",
              (message["online"] as? Bool) == true,
              (message["validated"] as? Bool) == true,
              (message["type"] as? String) == "network" else {
            XCTFail("a satisfied Wi-Fi path mapped wrong: \(message)"); return
        }
    }

    func testAnUnsatisfiedPathReportsNoneAndOffline() {
        let message = NetStateMapper.message(from: NetPathDescription(
            interfaces: ["wifi"], satisfied: false, expensive: false))
        guard (message["kind"] as? String) == "none",
              (message["online"] as? Bool) == false,
              (message["validated"] as? Bool) == false else {
            XCTFail("an unsatisfied path mapped wrong: \(message)"); return
        }
    }

    func testACellularPathReportsCellular() {
        let message = NetStateMapper.message(from: NetPathDescription(
            interfaces: ["cellular"], satisfied: true, expensive: true))
        guard (message["kind"] as? String) == "cellular" else {
            XCTFail("a cellular path mapped wrong: \(message)"); return
        }
    }

    func testAWiredPathReportsEthernet() {
        let message = NetStateMapper.message(from: NetPathDescription(
            interfaces: ["wiredEthernet"], satisfied: true))
        guard (message["kind"] as? String) == "ethernet" else {
            XCTFail("a wired path mapped wrong: \(message)"); return
        }
    }

    func testAnUnmappedInterfaceReportsOther() {
        // A tunnel: iOS cannot see Android's `vpn`, `.other` is the honest word for it.
        let message = NetStateMapper.message(from: NetPathDescription(
            interfaces: ["other"], satisfied: true))
        guard (message["kind"] as? String) == "other" else {
            XCTFail("an .other path mapped wrong: \(message)"); return
        }
    }

    // MARK: DEV-5/6 — the `network-test` answer

    func testReachableAddressesAnswerTrueWithNoSignOut() {
        let answer = NetworkTestAnswer.make(local: .reachable, public: .reachable)
        guard (answer["local"] as? Bool) == true,
              (answer["public"] as? Bool) == true,
              (answer["signedOut"] as? Bool) == false,
              (answer["type"] as? String) == "network-test" else {
            XCTFail("two reachable addresses mapped wrong: \(answer)"); return
        }
    }

    func testAnUnsetAddressAnswersNull() {
        let answer = NetworkTestAnswer.make(local: nil, public: .reachable)
        guard answer["local"] is NSNull, (answer["public"] as? Bool) == true else {
            XCTFail("an unset local address must answer null: \(answer)"); return
        }
    }

    func testAPublicProbeAnswered401AnswersSignedOut() {
        let answer = NetworkTestAnswer.make(local: .reachable, public: .unauthorized)
        guard (answer["public"] as? Bool) == false,
              (answer["signedOut"] as? Bool) == true else {
            XCTFail("a 401 public probe must answer signedOut: \(answer)"); return
        }
    }

    func testUnreachableAddressesAnswerFalse() {
        let answer = NetworkTestAnswer.make(local: .unreachable, public: .unreachable)
        guard (answer["local"] as? Bool) == false,
              (answer["public"] as? Bool) == false,
              (answer["signedOut"] as? Bool) == false else {
            XCTFail("unreachable addresses mapped wrong: \(answer)"); return
        }
    }

    /// The whole kind, end to end over the page rig: both known addresses probed (through the
    /// injected prober, no network), one answer delivered on the message's own web view.
    func testTheNetworkTestAnswerReachesThePageOnItsWebView() {
        freshPrefs("roundtrip")
        try? Prefs.setLocalAddress("http://nas.example:8080")
        try? Prefs.setPublicAddress("https://cratarr.example")
        let prober = FakeProber(answers: [
            "http://nas.example:8080": .reachable,
            "https://cratarr.example": .unauthorized,
        ])
        guard let rig = TestRig.page(html: pageHTML(), prober: prober) else {
            XCTFail("could not start the page rig"); return
        }
        defer { rig.tearDown() }
        guard rig.waitLoaded() else {
            XCTFail("the page never loaded"); return
        }
        rig.send("{\"type\":\"network-test\"}")
        guard let reply = rig.waitForReply(containing: "\"network-test\"") else {
            XCTFail("the page never received the network-test answer"); return
        }
        guard let data = reply.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            XCTFail("the answer is not JSON: \(reply)"); return
        }
        guard (object["local"] as? Bool) == true,
              (object["public"] as? Bool) == false,
              (object["signedOut"] as? Bool) == true else {
            XCTFail("the answer shape is wrong: \(object)"); return
        }
        // signedOut must follow the 401 on the public address specifically.
        guard (object["signedOut"] as? Bool) == true else {
            XCTFail("the refused public probe did not answer signedOut: \(object)"); return
        }
        guard prober.calls.contains("http://nas.example:8080"),
              prober.calls.contains("https://cratarr.example") else {
            XCTFail("the prober was not asked about both known addresses: \(prober.calls)"); return
        }
    }

    /// The kind probes its two known addresses **in parallel** (`NetworkTest.swift:78`), so the recorder is asked
    /// from two tasks at once — and its record is the evidence a test reads. A record that can lose one of a pair is
    /// a suite that goes red at random: measured 2026-12-27 on `5a172718`, the whole unit suite read 434 passed / 1
    /// failed with "the prober was not asked about both known addresses", while this class alone passed — and that
    /// reply's own shape (`local` true, `public` false, `signedOut` true) proved both probes *had* run.
    ///
    /// Repeated, because one racy pair can pass by luck: 1000 rounds is the number this test uses to make the old
    /// record fail nearly every run without hammering the heap the way 256 at once did (measured: that version
    /// killed the test process instead of failing an assertion).
    func testTheProberRecordsBothAsksOnEveryOneOfManyParallelPairs() async {
        let pairs = 1000
        for round in 0..<pairs {
            let prober = FakeProber(answers: [:])
            await withTaskGroup(of: Void.self) { group in
                group.addTask { _ = await prober.probe("http://probe.example/a") }
                group.addTask { _ = await prober.probe("http://probe.example/b") }
            }
            // The file's house style (above): a `guard` and an `XCTFail`, never a thrown or unwrapped
            // failure — and here it also stops at the first lost pair instead of reporting a thousand.
            let recorded = prober.calls.sorted()
            guard recorded == ["http://probe.example/a", "http://probe.example/b"] else {
                XCTFail("round \(round): both asks must be recorded, or the suite goes red at random: \(recorded)")
                return
            }
        }
    }

    // MARK: DEV-7 — `battery`

    /// iOS has no battery-optimisation answer and the protocol has no `battery` reply: the
    /// handler takes both the plain ask and Android's `op: settings` and answers nothing.
    func testBatteryAnswersNothingAndDoesNotCrash() {
        guard let rig = TestRig.page(html: pageHTML()) else {
            XCTFail("could not start the page rig"); return
        }
        defer { rig.tearDown() }
        guard rig.waitLoaded() else {
            XCTFail("the page never loaded"); return
        }
        rig.send("{\"type\":\"battery\"}")
        rig.send("{\"type\":\"battery\",\"op\":\"settings\"}")
        guard rig.waitForReply(containing: "\"battery\"") == nil else {
            XCTFail("battery must answer nothing (no reply exists in the protocol)"); return
        }
    }

    // MARK: DEV-9 — `share`

    /// What the presenter is handed: the title as the subject and the text as the shared
    /// string — the rig's web view has no window, so the real presenter would do nothing;
    /// the injected one records.
    func testShareHandsTheTitleAndTextToThePresenter() {
        let presenter = RecordingPresenter()
        guard let rig = TestRig.page(html: pageHTML(), share: presenter) else {
            XCTFail("could not start the page rig"); return
        }
        defer { rig.tearDown() }
        guard rig.waitLoaded() else {
            XCTFail("the page never loaded"); return
        }
        rig.send("{\"type\":\"share\",\"title\":\"A record\",\"text\":\"artist – title\\nhttps://cratarr.example/r/1\"}")
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.2))
        guard presenter.calls.count == 1 else {
            XCTFail("the share message reached no presenter: \(presenter.calls)"); return
        }
        guard presenter.calls[0].title == "A record",
              presenter.calls[0].text == "artist – title\nhttps://cratarr.example/r/1" else {
            XCTFail("the presenter was handed the wrong share: \(presenter.calls)"); return
        }
    }

    /// No web view in the context (the page is gone): nothing is presented, nothing crashes.
    func testShareWithoutAWebViewPresentsNothing() {
        let presenter = RecordingPresenter()
        ShareKind().handle(
            "{\"type\":\"share\",\"title\":\"t\",\"text\":\"x\"}",
            in: BridgeContext(webView: nil, player: nil, share: presenter))
        guard presenter.calls.isEmpty else {
            XCTFail("a share with no web view must present nothing: \(presenter.calls)"); return
        }
    }

    // MARK: DEV-8 — the `keyboard` height

    func testTheKeyboardHeightIsTheWindowGapAboveItsFrame() {
        // A keyboard whose top edge sits 200pt below the top of an 800pt window.
        guard KeyboardHeight.height(keyboardFrameInWindow: CGRect(x: 0, y: 600, width: 390, height: 300),
                                    windowHeight: 800) == 200 else {
            XCTFail("the window gap above the keyboard frame is wrong"); return
        }
        // A frame taller than the remaining window must not answer past the top.
        guard KeyboardHeight.height(keyboardFrameInWindow: CGRect(x: 0, y: 700, width: 390, height: 300),
                                    windowHeight: 800) == 100 else {
            XCTFail("a frame past the window's top must clamp to the window"); return
        }
    }

    func testADismissedKeyboardAtTheWindowBottomAddsNoHeight() {
        guard KeyboardHeight.height(keyboardFrameInWindow: CGRect(x: 0, y: 800, width: 390, height: 300),
                                    windowHeight: 800) == 0 else {
            XCTFail("a keyboard at the window's bottom edge must add no height"); return
        }
        guard KeyboardHeight.height(keyboardFrameInWindow: CGRect(x: 0, y: 900, width: 390, height: 300),
                                    windowHeight: 800) == 0 else {
            XCTFail("a keyboard fully below the window must add no height"); return
        }
    }

    /// The end frame arrives in SCREEN coordinates (`UIKeyboardFrameEndUserInfoKey`): the pure
    /// conversion must go through the screen's space, so a window that sits away from the
    /// origin still measures the gap above its own bottom edge.
    func testTheKeyboardHeightConvertsAFrameFromScreenCoordinates() {
        // A window parked away from the screen's origin: its bottom edge sits at screen y 920.
        let windowFrame = CGRect(x: 40, y: 120, width: 390, height: 800)
        guard KeyboardHeight.height(keyboardFrameOnScreen: CGRect(x: 0, y: 720, width: 390, height: 300),
                                    windowFrame: windowFrame) == 200 else {
            XCTFail("a screen-space frame was not measured through the window's own position"); return
        }
        guard KeyboardHeight.height(keyboardFrameOnScreen: CGRect(x: 0, y: 920, width: 390, height: 300),
                                    windowFrame: windowFrame) == 0 else {
            XCTFail("a dismissal at the window's bottom edge in screen space must add no height"); return
        }
    }

    // MARK: the registry

    /// The page→app kinds lane B adds are registered; `network` and `keyboard` are app→page
    /// ONLY — the page never sends them, so a handler row for them would be a lie.
    func testAppToPageOnlyKindsHaveNoHandlerRows() {
        guard KindRegistry.handler(for: "network-test") != nil,
              KindRegistry.handler(for: "battery") != nil,
              KindRegistry.handler(for: "share") != nil else {
            XCTFail("the page→app kinds of lane B are not registered"); return
        }
        guard KindRegistry.handler(for: "network") == nil,
              KindRegistry.handler(for: "keyboard") == nil else {
            XCTFail("network and keyboard are app→page only and must have no handler rows"); return
        }
    }
}
