import XCTest

@testable import Cratarr

/// LOC-3/LOC-4 — the `device-plays` kind and its store: an empty store answers an empty array,
/// a recorded play is reported with `id`, `at` and `count`, the same id twice keeps one entry
/// with count 2 at the front, the list caps at 200, another account's plays are not this
/// account's, and an unreadable document answers empty.
///
/// House rules are `KeptTests.swift`'s: never `throw` and never `XCTUnwrap` (a failing assertion
/// on this suite hangs), never force-unwrap, never `await fulfillment`; the store gets a temp
/// directory and an injected who closure, so no real identity or Store root is touched.
@MainActor
final class DevicePlaysTests: XCTestCase {

    // MARK: - rigs

    /// The answer recorder: what `deliver` received, in order.
    private final class Recorder {
        var reports: [[String: Any]] = []

        func record(_ report: [String: Any]) {
            reports.append(report)
        }
    }

    /// The who the injected closure answers with, mutable so a test can change the account.
    private final class WhoBox: @unchecked Sendable {
        var who = "@ann"
    }

    private func makeRig(_ label: String) -> (PlayedHereStore, DevicePlaysSurface, WhoBox, Recorder, URL)? {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("cratarr.tests.deviceplays.\(label).\(UUID().uuidString)")
        guard (try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)) != nil else {
            XCTFail("could not make the test's directory")
            return nil
        }
        let whoBox = WhoBox()
        let recorder = Recorder()
        let store = PlayedHereStore(storeRoot: dir, who: { whoBox.who })
        let surface = DevicePlaysSurface(store: store) { report in
            recorder.record(report)
        }
        return (store, surface, whoBox, recorder, dir)
    }

    /// The `device-plays` answer, delivered into the recorder.
    private func answered(_ surface: DevicePlaysSurface, _ recorder: Recorder) async -> [String: Any]? {
        await surface.answer(in: BridgeContext(webView: nil, player: nil))
        var rounds = 0
        while recorder.reports.isEmpty && rounds < 100 {
            try? await Task.sleep(nanoseconds: 20_000_000)
            rounds += 1
        }
        return recorder.reports.first
    }

    /// The plays of an answer, as the page reads them.
    private func plays(_ report: [String: Any]?) -> [[String: Any]] {
        (report?["plays"] as? [[String: Any]]) ?? []
    }

    // MARK: - the tests

    /// LOC-3/LOC-4: an empty store answers the message with an empty array — always the array —
    /// and the kind has a live handler.
    func testAnEmptyStoreAnswersAnEmptyArrayAndTheKindIsLive() async {
        guard let (_, surface, _, recorder, _) = makeRig("empty") else { return }
        guard KindRegistry.handler(for: DevicePlaysKind.kind) != nil else {
            XCTFail("no live handler for \(DevicePlaysKind.kind)")
            return
        }
        let report = await answered(surface, recorder)
        guard (report?["type"] as? String) == "device-plays" else {
            XCTFail("the answer's type is \(String(describing: report?["type"]))")
            return
        }
        let list = plays(report)
        guard list.isEmpty else {
            XCTFail("an empty store answered \(list.count) plays")
            return
        }
    }

    /// LOC-4: a recorded play is reported with its id, when it was played, and a count.
    func testARecordedPlayIsReportedWithIdAtAndCount() async {
        guard let (store, surface, _, recorder, _) = makeRig("one") else { return }
        await store.record(id: "t1", at: 1_000)
        let report = await answered(surface, recorder)
        let list = plays(report)
        guard list.count == 1 else {
            XCTFail("the answer carries \(list.count) plays, expected one")
            return
        }
        let play = list[0]
        guard (play["id"] as? String) == "t1" else {
            XCTFail("the play's id is \(String(describing: play["id"]))")
            return
        }
        guard (play["at"] as? NSNumber)?.int64Value == 1_000 else {
            XCTFail("the play's at is \(String(describing: play["at"]))")
            return
        }
        guard (play["count"] as? NSNumber)?.intValue == 1 else {
            XCTFail("the play's count is \(String(describing: play["count"]))")
            return
        }
    }

    /// The same id twice: one entry, count 2, at the front (latest first).
    func testTheSameIdTwiceKeepsOneEntryWithCountTwoAtTheFront() async {
        guard let (store, _, _, _, _) = makeRig("twice") else { return }
        await store.record(id: "t1", at: 1_000)
        await store.record(id: "t2", at: 2_000)
        await store.record(id: "t1", at: 3_000)
        let list = await store.plays()
        guard list.count == 2 else {
            XCTFail("the list holds \(list.count) entries, expected two")
            return
        }
        guard list[0].id == "t1", list[0].at == 3_000, list[0].count == 2 else {
            XCTFail("the front entry is \(list[0])")
            return
        }
        guard list[1].id == "t2", list[1].count == 1 else {
            XCTFail("the second entry is \(list[1])")
            return
        }
    }

    /// The list caps at 200 (Android's PLAYED_HERE_MOST), the latest kept.
    func testTheListCapsAtTwoHundred() async {
        guard let (store, _, _, _, _) = makeRig("cap") else { return }
        for i in 0..<210 {
            await store.record(id: "t\(i)", at: Int64(1_000 + i))
        }
        for i in 0..<10 {
            await store.record(id: "later\(i)", at: Int64(5_000 + i))
        }
        let list = await store.plays()
        guard list.count == 200 else {
            XCTFail("the list holds \(list.count) entries, expected the cap of 200")
            return
        }
        guard list[0].id == "later9" else {
            XCTFail("the latest play is not at the front: \(list[0])")
            return
        }
        guard !list.contains(where: { $0.id == "t0" }) else {
            XCTFail("the oldest play survived the cap")
            return
        }
    }

    /// Plays are per account (the who key): another account's plays are not this account's.
    func testAnotherAccountsPlaysAreNotThisAccounts() async {
        guard let (store, _, whoBox, _, _) = makeRig("accounts") else { return }
        await store.record(id: "anns", at: 1_000)
        whoBox.who = "@joe"
        let joes = await store.plays()
        guard joes.isEmpty else {
            XCTFail("joe sees \(joes.count) of ann's plays")
            return
        }
        await store.record(id: "joes", at: 2_000)
        whoBox.who = "@ann"
        let anns = await store.plays()
        guard anns.count == 1, anns[0].id == "anns" else {
            XCTFail("ann sees \(anns.map { $0.id })")
            return
        }
    }

    /// An unreadable document decodes to empty — the answer is empty, never a crash. A FRESH
    /// store over a corrupted document is the one whose load meets the garbage.
    func testAnUnreadableDocumentAnswersEmpty() async {
        guard let (_, _, whoBox, recorder, dir) = makeRig("garbage") else { return }
        let docURL = dir.appendingPathComponent("played-here.json", isDirectory: false)
        guard (try? Data("this is not the document".utf8).write(to: docURL)) != nil else {
            XCTFail("could not write the garbage document")
            return
        }
        let store = PlayedHereStore(storeRoot: dir, who: { whoBox.who })
        let surface = DevicePlaysSurface(store: store) { report in
            recorder.record(report)
        }
        let report = await answered(surface, recorder)
        guard plays(report).isEmpty else {
            XCTFail("an unreadable document answered \(plays(report).count) plays")
            return
        }
    }
}
