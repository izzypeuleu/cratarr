import XCTest

@testable import Cratarr

/// LOC-1/LOC-2 — the `location` kind: a plain ask answers the place when there is one and
/// answers without numbers when there is not, `op: "ask"` asks CoreLocation for permission
/// first, a refused permission answers no numbers and prompts nobody again, and the kind has a
/// live handler.
///
/// House rules are `KeptTests.swift`'s: never `throw` and never `XCTUnwrap` (a failing assertion
/// on this suite hangs), never force-unwrap, never `await fulfillment`; the finder is a fake
/// behind the `PlaceFinding` seam, so CoreLocation is never started in a test.
@MainActor
final class LocationKindsTests: XCTestCase {

    // MARK: - rigs

    /// The answer recorder: what `deliver` received, in order.
    private final class Recorder {
        var reports: [[String: Any]] = []

        func record(_ report: [String: Any]) {
            reports.append(report)
        }
    }

    /// The fake finder: a canned place, and whether a permission ask ends refused. It counts
    /// the asks, so a test can hold "a plain ask prompts nobody" to the code.
    private final class FakeFinder: PlaceFinding {
        var permissionAsks = 0
        var refused = false
        var place: (lat: Double, lon: Double)? = (lat: 52.1, lon: 4.9)

        func askPermission() async {
            permissionAsks += 1
            if refused { place = nil }
        }

        func place() async -> (lat: Double, lon: Double)? {
            place
        }
    }

    private func makeRig(_ label: String) -> (LocationSurface, FakeFinder, Recorder)? {
        let finder = FakeFinder()
        let recorder = Recorder()
        let surface = LocationSurface(finder: finder) { report in
            recorder.record(report)
        }
        return (surface, finder, recorder)
    }

    /// Waits until `done` holds, bounded: the kind answers in its own task, so the test polls
    /// the recorded evidence instead of awaiting the task (never `await fulfillment`).
    private func waitUntil(_ done: () -> Bool) async {
        var rounds = 0
        while !done() && rounds < 100 {
            try? await Task.sleep(nanoseconds: 20_000_000)
            rounds += 1
        }
    }

    // MARK: - the tests

    /// LOC-1/LOC-2: a plain ask with a place answers `lat` and `lon` — and prompts nobody.
    func testAPlainAskWithAPlaceAnswersLatAndLonOnThePage() async {
        guard let (surface, finder, recorder) = makeRig("plainplace") else { return }
        await surface.answer(body: "{\"type\":\"location\"}", in: BridgeContext(webView: nil, player: nil))
        await waitUntil { recorder.reports.count == 1 }
        guard recorder.reports.count == 1 else {
            XCTFail("a plain ask answered \(recorder.reports.count) times")
            return
        }
        guard finder.permissionAsks == 0 else {
            XCTFail("a plain ask prompted for permission \(finder.permissionAsks) times")
            return
        }
        let report = recorder.reports[0]
        guard (report["type"] as? String) == "location" else {
            XCTFail("the answer's type is \(String(describing: report["type"]))")
            return
        }
        guard ((report["lat"] as? NSNumber)?.doubleValue).flatMap({ $0 == 52.1 ? $0 : nil }) != nil else {
            XCTFail("the answer's lat is \(String(describing: report["lat"]))")
            return
        }
        guard ((report["lon"] as? NSNumber)?.doubleValue).flatMap({ $0 == 4.9 ? $0 : nil }) != nil else {
            XCTFail("the answer's lon is \(String(describing: report["lon"]))")
            return
        }
    }

    /// LOC-2: no place (the app may not or cannot say) answers the message with NO numbers —
    /// the page reads any non-number as no place.
    func testAPlainAskWithNoPlaceAnswersTheMessageWithoutNumbers() async {
        guard let (surface, finder, recorder) = makeRig("plainempty") else { return }
        finder.place = nil
        await surface.answer(body: "{\"type\":\"location\"}", in: BridgeContext(webView: nil, player: nil))
        await waitUntil { recorder.reports.count == 1 }
        guard recorder.reports.count == 1 else {
            XCTFail("a plain ask answered \(recorder.reports.count) times")
            return
        }
        let keys = Set(recorder.reports[0].keys)
        guard keys == ["type"] else {
            XCTFail("the answer without a place carries \(keys.sorted()), expected only `type`")
            return
        }
    }

    /// LOC-1: the owner tapped the switch — `op: "ask"` asks the finder for permission, then
    /// answers.
    func testTheOwnersTapAsksForPermissionThenAnswers() async {
        guard let (surface, finder, recorder) = makeRig("ask") else { return }
        await surface.answer(body: "{\"type\":\"location\",\"op\":\"ask\"}", in: BridgeContext(webView: nil, player: nil))
        await waitUntil { recorder.reports.count == 1 }
        guard finder.permissionAsks == 1 else {
            XCTFail("the tap asked for permission \(finder.permissionAsks) times, expected once")
            return
        }
        guard recorder.reports.count == 1,
              (recorder.reports[0]["lat"] as? NSNumber) != nil,
              (recorder.reports[0]["lon"] as? NSNumber) != nil else {
            XCTFail("after the ask the answer is \(recorder.reports.last ?? [:])")
            return
        }
    }

    /// LOC-1: a refused permission answers no numbers — and a later plain ask answers without
    /// asking again.
    func testARefusedPermissionAnswersNoNumbersAndAsksNothingAgain() async {
        guard let (surface, finder, recorder) = makeRig("refused") else { return }
        finder.refused = true
        await surface.answer(body: "{\"type\":\"location\",\"op\":\"ask\"}", in: BridgeContext(webView: nil, player: nil))
        await waitUntil { recorder.reports.count == 1 }
        guard recorder.reports.count == 1, Set(recorder.reports[0].keys) == ["type"] else {
            XCTFail("a refused permission answered \(recorder.reports.last ?? [:])")
            return
        }
        await surface.answer(body: "{\"type\":\"location\"}", in: BridgeContext(webView: nil, player: nil))
        await waitUntil { recorder.reports.count == 2 }
        guard finder.permissionAsks == 1 else {
            XCTFail("the refused permission was asked \(finder.permissionAsks) times")
            return
        }
        guard recorder.reports.count == 2, Set(recorder.reports[1].keys) == ["type"] else {
            XCTFail("the ask after a refusal answered \(recorder.reports.last ?? [:])")
            return
        }
    }

    /// LOC-1: the kind has a live handler, and a message through it reaches the surface's
    /// deliver.
    func testTheLocationKindHasALiveHandlerAndAnswersThroughIt() async {
        guard let (surface, _, recorder) = makeRig("handler") else { return }
        guard KindRegistry.handler(for: LocationKind.kind) != nil else {
            XCTFail("no live handler for \(LocationKind.kind)")
            return
        }
        let context = BridgeContext(webView: nil, player: nil, location: surface)
        LocationKind().handle("{\"type\":\"location\"}", in: context)
        await waitUntil { recorder.reports.count == 1 }
        guard recorder.reports.count == 1 else {
            XCTFail("the kind delivered \(recorder.reports.count) answers")
            return
        }
    }
}
