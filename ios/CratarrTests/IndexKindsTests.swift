import XCTest

@testable import Cratarr

/// S5 — the bridge half of the device index: an `index-look` runs the core and delivers the
/// `device-index` report, an `index-again` clears what stopped and delivers after it, the
/// report carries the parts and the kept revs, and both kinds have live handlers.
///
/// House rules are `KeptTests.swift`'s: never `throw` and never `XCTUnwrap` (a failing assertion
/// on this suite hangs), never force-unwrap, never `await fulfillment`; no network and no real
/// web view — the fetch is a fake over the repository's real index fixture, and the report is
/// recorded through the surface's test seam.
@MainActor
final class IndexKindsTests: XCTestCase {

    // MARK: - rigs

    /// The report recorder: what `deliver` received, in order.
    private final class Recorder {
        var reports: [[String: Any]] = []

        func record(_ report: [String: Any]) {
            reports.append(report)
        }
    }

    /// The fake fetch, as `DeviceIndexTests`' rig: hits recorded, answers matched by prefix.
    private final class Rig {
        var hits: [String] = []
        var answers: [(prefix: String, fetched: IndexFetched)] = []
        var who = "@ann"
        var tick: Int64 = 120_000 // past the rule's first-seconds wait

        func hit(_ path: String) -> IndexFetched {
            hits.append(path)
            for (prefix, fetched) in answers where path.hasPrefix(prefix) {
                return fetched
            }
            return IndexFetched(status: nil, bytes: nil)
        }

        func count(_ path: String) -> Int {
            hits.filter { $0 == path }.count
        }
    }

    private func makeRig(_ label: String) -> (DeviceIndex, Rig, Recorder, BridgeContext)? {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("cratarr.tests.indexkinds.\(label).\(UUID().uuidString)")
        guard (try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)) != nil else {
            XCTFail("could not make the test's directory")
            return nil
        }
        let rig = Rig()
        let recorder = Recorder()
        let index = DeviceIndex(
            files: IndexFiles(root: dir),
            who: { rig.who },
            network: { .free },
            mobile: { .unasked },
            open: { path in rig.hit(path) },
            now: { rig.tick })
        let surface = IndexSurface(index: index) { report in
            recorder.record(report)
        }
        let context = BridgeContext(webView: nil, player: nil, index: surface)
        // The rule waits a while after this start began before fetching: the clock moves past
        // that wait AFTER the index was built (its `started` was read then).
        rig.tick += 60_000
        return (index, rig, recorder, context)
    }

    /// The whole index, straight from the repository's vectors.
    private func fixture(_ name: String) -> Data? {
        guard let url = Bundle(for: DeviceIndexTests.self)
            .url(forResource: name, withExtension: "bin"),
            let data = try? Data(contentsOf: url) else {
            XCTFail("the fixture \(name).bin is not in the test bundle")
            return nil
        }
        return data
    }

    /// The whole fixture with its version word (bytes 4..8, little-endian) pushed past what
    /// this build of the rule reads: a file another version wrote.
    private func fixtureOfANewerVersion(_ name: String) -> Data? {
        guard let data = fixture(name) else { return nil }
        var bytes = [UInt8](data)
        guard bytes.count >= 8 else {
            XCTFail("the fixture \(name).bin is too short to carry a version word")
            return nil
        }
        let version = UInt32(bytes[4]) | (UInt32(bytes[5]) << 8) | (UInt32(bytes[6]) << 16) | (UInt32(bytes[7]) << 24)
        let newer = version &+ 1
        bytes[4] = UInt8(newer & 0xff)
        bytes[5] = UInt8((newer >> 8) & 0xff)
        bytes[6] = UInt8((newer >> 16) & 0xff)
        bytes[7] = UInt8((newer >> 24) & 0xff)
        return Data(bytes)
    }

    /// Waits until `done` holds, bounded: the kinds answer in their own tasks, so the test
    /// polls the recorded evidence instead of awaiting the task (never `await fulfillment`).
    private func waitUntil(_ done: () -> Bool) async {
        var rounds = 0
        while !done() && rounds < 100 {
            try? await Task.sleep(nanoseconds: 20_000_000)
            rounds += 1
        }
    }

    // MARK: - the tests

    /// IDX-1: an `index-look` with `told: true` runs one look against the fake, and the report
    /// reaches the recorder as a `device-index` carrying the fetched whole's rev.
    func testALookAsksForWhatMovedAndEmitsTheDeviceIndex() async {
        guard let (index, rig, recorder, context) = makeRig("look"),
              let whole = fixture("index-whole") else { return }
        rig.answers.append((prefix: "/api/index", fetched: IndexFetched(status: 200, bytes: whole)))
        guard let rev = syncTakeWhole(kind: .index, bytes: whole).rev else {
            XCTFail("the rule read no rev out of the repository's own fixture")
            return
        }
        IndexLookKind().handle("{\"told\":true}", in: context)
        await waitUntil { recorder.reports.count == 1 }
        guard recorder.reports.count == 1 else {
            XCTFail("one look emitted \(recorder.reports.count) reports")
            return
        }
        guard rig.count("/api/index") >= 1 else {
            XCTFail("the look fetched nothing: \(rig.hits)")
            return
        }
        let report = await index.reportJSON()
        guard (report["rev"] as? NSNumber)?.int64Value == rev else {
            XCTFail("the kept rev is \(String(describing: report["rev"])), expected \(rev)")
            return
        }
        guard (recorder.reports[0]["type"] as? String) == "device-index" else {
            XCTFail("the delivered report is not a device-index: \(recorder.reports[0])")
            return
        }
        guard (recorder.reports[0]["rev"] as? NSNumber)?.int64Value == rev else {
            XCTFail("the delivered rev is \(String(describing: recorder.reports[0]["rev"])), expected \(rev)")
            return
        }
    }

    /// IDX-2: after a fetch of newer-version bytes stopped the part, `index-again` clears it
    /// and fetches again — and a report follows it.
    func testAnIndexAgainTriesWhatStoppedAndEmits() async {
        guard let (_, rig, recorder, context) = makeRig("again"),
              let newer = fixtureOfANewerVersion("index-whole") else { return }
        rig.answers.append((prefix: "/api/index", fetched: IndexFetched(status: 200, bytes: newer)))
        IndexLookKind().handle("{\"told\":false}", in: context)
        await waitUntil { rig.count("/api/index") == 1 && recorder.reports.count == 1 }
        guard rig.count("/api/index") == 1, recorder.reports.count == 1 else {
            XCTFail("the stopping look fetched \(rig.count("/api/index")) times and emitted \(recorder.reports.count) reports: \(rig.hits)")
            return
        }
        IndexAgainKind().handle("{}", in: context)
        await waitUntil { rig.count("/api/index") == 2 && recorder.reports.count == 2 }
        guard rig.count("/api/index") == 2 else {
            XCTFail("index-again did not fetch the stopped part again: \(rig.hits)")
            return
        }
        guard recorder.reports.count == 2 else {
            XCTFail("index-again emitted \(recorder.reports.count) reports, expected one after the first look")
            return
        }
    }

    /// IDX-3: the emitted dictionary has exactly the keys the page reads, `type` is
    /// `device-index`, and each kept part carries the four booleans.
    func testTheDeviceIndexReportCarriesThePartsAndTheKeptRevs() async {
        guard let (_, rig, recorder, context) = makeRig("report"),
              let whole = fixture("index-whole") else { return }
        rig.answers.append((prefix: "/api/index", fetched: IndexFetched(status: 200, bytes: whole)))
        IndexLookKind().handle("{\"told\":true}", in: context)
        await waitUntil { recorder.reports.count == 1 }
        guard recorder.reports.count == 1 else {
            XCTFail("the look emitted \(recorder.reports.count) reports")
            return
        }
        let report = recorder.reports[0]
        let keys = Set(report.keys)
        let wanted: Set<String> = ["type", "at", "rev", "covers", "metered", "parts"]
        guard keys == wanted else {
            XCTFail("the report's keys are \(keys.sorted()), expected \(wanted.sorted())")
            return
        }
        guard report["type"] as? String == "device-index" else {
            XCTFail("the report's type is \(String(describing: report["type"]))")
            return
        }
        guard report["at"] is NSNumber else {
            XCTFail("the report has no `at`: \(String(describing: report["at"]))")
            return
        }
        let parts = (report["parts"] as? [[String: Any]]) ?? []
        guard parts.count == 3 else {
            XCTFail("the report's parts are \(parts.count), expected three (index, sounds, covers)")
            return
        }
        for part in parts {
            let partKeys = Set(part.keys)
            let partWanted: Set<String> = ["whole", "stopped", "paused", "asks"]
            guard partKeys == partWanted else {
                XCTFail("a part's keys are \(partKeys.sorted()), expected \(partWanted.sorted())")
                return
            }
            for key in partWanted where !(part[key] is Bool) {
                XCTFail("the part's \(key) is not a boolean: \(String(describing: part[key]))")
                return
            }
        }
    }

    /// Both index kinds have live handlers, and the generated table carries them.
    func testTheIndexKindsHaveLiveHandlers() {
        for kind in ["index-look", "index-again"] {
            guard KindRegistry.handler(for: kind) != nil else {
                XCTFail("no live handler for \(kind)")
                return
            }
            guard KindTable.implemented.contains(kind) else {
                XCTFail("KindTable.implemented does not carry \(kind)")
                return
            }
        }
    }
}
