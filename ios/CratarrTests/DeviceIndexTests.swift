import XCTest

@testable import Cratarr

/// S5 — the library index kept on the device: a first look fetches the whole and keeps it, a
/// told look asks the changes feed and keeps what it brings, a lost connection waits and is no
/// failure, bytes of a newer version stop their part until the person tries again, each
/// account's files are its own, and the report says only what was actually kept — a device with
/// nothing kept is reported empty, never as a zero.
///
/// House rules are `KeptTests.swift`'s: never `throw` and never `XCTUnwrap` (a failing assertion
/// on this suite hangs), never `await fulfillment`; no network — the fetch is a fake over the
/// repository's real index fixtures, and the rule itself is the generated bindings, so the bytes
/// are never invented by hand.
@MainActor
final class DeviceIndexTests: XCTestCase {

    // MARK: - rigs

    /// The fake fetch: paths hit are recorded, and answers are matched by prefix. The defaults
    /// serve the real fixtures for the index whole and its changes feed, and "nothing changed"
    /// for the log.
    private final class Rig {
        var hits: [String] = []
        var answers: [(prefix: String, fetched: IndexFetched)] = []
        var who = "@ann"
        var tick: Int64 = 20_000

        func hit(_ path: String) -> IndexFetched {
            hits.append(path)
            for (prefix, fetched) in answers where path.hasPrefix(prefix) {
                return fetched
            }
            return IndexFetched(status: nil, bytes: nil)
        }

        /// Hits of a path exactly (the parts' addresses share prefixes).
        func count(_ path: String) -> Int {
            hits.filter { $0 == path }.count
        }
    }

    private func makeIndex(_ label: String) -> (DeviceIndex, Rig, URL)? {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("cratarr.tests.deviceindex.\(label).\(UUID().uuidString)")
        guard (try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)) != nil else {
            XCTFail("could not make the test's directory")
            return nil
        }
        let rig = Rig()
        let index = DeviceIndex(
            files: IndexFiles(root: dir),
            who: { rig.who },
            network: { .free },
            mobile: { .unasked },
            open: { path in rig.hit(path) },
            now: { rig.tick },
        )
        return (index, rig, dir)
    }

    /// A whole index and its changes feed, straight from the repository's vectors.
    private func fixture(_ name: String) -> Data? {
        guard let url = Bundle(for: DeviceIndexTests.self)
            .url(forResource: name, withExtension: "bin"),
            let data = try? Data(contentsOf: url) else {
            XCTFail("the fixture \(name).bin is not in the test bundle")
            return nil
        }
        return data
    }

    /// The whole fixture with its version word (bytes 4..8, little-endian) pushed past what this
    /// build of the rule reads: a file another version wrote.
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

    /// The rev the rule reads out of the whole fixture — the same number the report must carry.
    private func revOf(_ whole: Data) -> Int64? {
        syncTakeWhole(kind: .index, bytes: whole).rev
    }

    /// A look that fetches, past the rule's first-seconds wait.
    private func firstLook(_ index: DeviceIndex, rig: Rig) async {
        rig.tick += 60_000
        await index.look(told: false)
    }

    /// The `parts` array of a report, as dictionaries.
    private func partsOf(_ report: [String: Any]) -> [[String: Any]] {
        (report["parts"] as? [[String: Any]]) ?? []
    }

    // MARK: - the looks

    /// Nothing held: the look fetches `/api/index`, keeps its bytes, and the report carries the
    /// rev of the fetched whole and an `at`.
    func testTheFirstLookFetchesTheWholeIndexAndKeepsIt() async {
        guard let (index, rig, _) = makeIndex("first"), let whole = fixture("index-whole") else { return }
        rig.answers.append((prefix: "/api/index", fetched: IndexFetched(status: 200, bytes: whole)))
        guard let rev = revOf(whole) else { return }
        await firstLook(index, rig: rig)
        guard let kept = (await index.keptIndex()) else {
            XCTFail("the first look kept no index"); return
        }
        guard kept.bytes == whole else {
            XCTFail("the kept bytes are not the fetched whole (\(kept.bytes.count) of \(whole.count))"); return
        }
        guard kept.at != nil else {
            XCTFail("the kept index has no `at`"); return
        }
        let report = await index.reportJSON()
        guard (report["type"] as? String) == "device-index" else {
            XCTFail("the report is not a device-index: \(report)"); return
        }
        guard (report["rev"] as? NSNumber)?.int64Value == rev else {
            XCTFail("the report's rev is \(String(describing: report["rev"])), expected \(rev)"); return
        }
        guard report["at"] is NSNumber else {
            XCTFail("the report has no `at`"); return
        }
        // All four-minus-own parts are reported after a look, in INDEX_PARTS order; the index
        // part holds its whole (`whole` false = it no longer needs one) and is not stopped.
        let parts = partsOf(report)
        guard parts.count == 3 else {
            XCTFail("the report's parts are \(parts), expected three"); return
        }
        guard (parts[0]["stopped"] as? Bool) == false else {
            XCTFail("the index part is stopped: \(parts[0])"); return
        }
    }

    /// Index bytes already kept: a told look asks `/api/index/changes?since=<rev>` and NOT
    /// `/api/index` again, and the kept bytes/rev after it are the changes-applied ones.
    func testAToldLookAsksTheChangesFeedAndKeepsWhatItBrings() async {
        guard let (index, rig, _) = makeIndex("told"),
              let whole = fixture("index-whole"), let changes = fixture("index-changes") else { return }
        rig.answers.append(contentsOf: [
            (prefix: "/api/index/changes?since=", fetched: IndexFetched(status: 200, bytes: changes)),
            (prefix: "/api/index", fetched: IndexFetched(status: 200, bytes: whole)),
        ])
        guard let first = revOf(whole) else { return }
        await firstLook(index, rig: rig)
        guard let taken = revOf(whole) != nil ? Optional(syncTakeChanges(kind: .index, kept: whole, feed: changes)) : nil,
              taken.outcome == .took, let newRev = taken.rev, let newBytes = taken.bytes else {
            XCTFail("the rule refused the feed the test itself serves"); return
        }
        guard rig.count("/api/index") == 1 else {
            XCTFail("the whole was fetched \(rig.count("/api/index")) times before the told look"); return
        }
        rig.tick += 60_000
        await index.look(told: true)
        guard rig.count("/api/index") == 1 else {
            XCTFail("the told look fetched the whole again"); return
        }
        guard rig.hits.contains("/api/index/changes?since=\(first)") else {
            XCTFail("the told look asked \(rig.hits), expected the feed since \(first)"); return
        }
        guard let kept = (await index.keptIndex()) else {
            XCTFail("the told look left no kept index"); return
        }
        guard kept.bytes == newBytes else {
            XCTFail("the kept bytes after the feed are not the changes-applied ones"); return
        }
        let report = await index.reportJSON()
        guard (report["rev"] as? NSNumber)?.int64Value == newRev else {
            XCTFail("the report's rev is \(String(describing: report["rev"])), expected \(newRev)"); return
        }
    }

    /// `open` answers status nil: the part is NOT stopped, and the kept bytes are untouched.
    func testALostConnectionWaitsAndIsNotAFailure() async {
        guard let (index, rig, _) = makeIndex("lost"),
              let whole = fixture("index-whole"), let changes = fixture("index-changes") else { return }
        rig.answers.append(contentsOf: [
            (prefix: "/api/index/changes?since=", fetched: IndexFetched(status: nil, bytes: nil)),
            (prefix: "/api/index", fetched: IndexFetched(status: 200, bytes: whole)),
        ])
        await firstLook(index, rig: rig)
        guard let keptBefore = (await index.keptIndex()) else {
            XCTFail("the whole was not kept before the lost look"); return
        }
        rig.tick += 60_000
        await index.look(told: true)
        let report = await index.reportJSON()
        let parts = partsOf(report)
        guard parts.count == 3 else {
            XCTFail("the report's parts are \(parts)"); return
        }
        guard (parts[0]["stopped"] as? Bool) == false else {
            XCTFail("a lost connection stopped the part"); return
        }
        guard (parts[0]["whole"] as? Bool) == false else {
            XCTFail("the part no longer holds its whole: \(parts[0])"); return
        }
        guard let keptAfter = (await index.keptIndex()), keptAfter.bytes == keptBefore.bytes else {
            XCTFail("the kept bytes were touched by a lost connection"); return
        }
        _ = changes
    }

    /// The fetch answers bytes whose version word is newer than the rule reads: the part comes
    /// out stopped, and a second look does not fetch it again.
    func testABytesFromANewerVersionStopThatPart() async {
        guard let (index, rig, _) = makeIndex("version"),
              let newer = fixtureOfANewerVersion("index-whole") else { return }
        rig.answers.append((prefix: "/api/index", fetched: IndexFetched(status: 200, bytes: newer)))
        await firstLook(index, rig: rig)
        guard rig.count("/api/index") == 1 else {
            XCTFail("the whole was not fetched"); return
        }
        let report = await index.reportJSON()
        let parts = partsOf(report)
        guard parts.count == 3, (parts[0]["stopped"] as? Bool) == true else {
            XCTFail("newer-version bytes did not stop the part: \(parts)"); return
        }
        guard (await index.keptIndex()) == nil else {
            XCTFail("refused bytes were kept"); return
        }
        rig.tick += 60_000
        await index.look(told: true)
        guard rig.count("/api/index") == 1 else {
            XCTFail("a stopped part was fetched again: \(rig.hits)"); return
        }
    }

    /// After a version stop, `tryAgain()` clears it and the next look fetches again.
    func testAnIndexAgainClearsWhatStoppedAndLooksNow() async {
        guard let (index, rig, _) = makeIndex("again"),
              let newer = fixtureOfANewerVersion("index-whole") else { return }
        rig.answers.append((prefix: "/api/index", fetched: IndexFetched(status: 200, bytes: newer)))
        await firstLook(index, rig: rig)
        rig.tick += 60_000
        await index.look(told: true)
        guard rig.count("/api/index") == 1 else {
            XCTFail("the stop itself fetched more than once: \(rig.hits)"); return
        }
        await index.tryAgain()
        guard rig.count("/api/index") == 2 else {
            XCTFail("after tryAgain the part was not fetched again: \(rig.hits)"); return
        }
        let report = await index.reportJSON()
        let parts = partsOf(report)
        guard parts.count == 3, (parts[0]["stopped"] as? Bool) == true else {
            XCTFail("trying again against the same newer bytes did not stop it again: \(parts)"); return
        }
    }

    /// Who `@ann` keeps its bytes in its own folder; a look for `@bob` never reads or writes
    /// `@ann`'s files (the two paths differ, and ann's bytes survive a bob look).
    func testEachAccountKeepsItsOwnIndex() async {
        guard let (index, rig, root) = makeIndex("accounts"),
              let whole = fixture("index-whole") else { return }
        rig.answers.append((prefix: "/api/index", fetched: IndexFetched(status: 200, bytes: whole)))
        await firstLook(index, rig: rig)
        let annBytes = IndexFiles(root: root).bytes("@ann", name: "index")
        guard (try? Data(contentsOf: annBytes)) != nil else {
            XCTFail("@ann's index is not at \(annBytes.path)"); return
        }
        let annJson = annBytes.deletingPathExtension().appendingPathExtension("json")
        let bobBytes = IndexFiles(root: root).bytes("@bob", name: "index")
        guard bobBytes.path != annBytes.path, bobBytes.deletingPathExtension().appendingPathExtension("json").path != annJson.path else {
            XCTFail("the two accounts' files share a path"); return
        }
        let annsBytes = try? Data(contentsOf: annBytes)
        rig.who = "@bob"
        rig.tick += 60_000
        await index.look(told: true)
        guard rig.count("/api/index") == 2 else {
            XCTFail("@bob's look did not fetch its own whole: \(rig.hits)"); return
        }
        guard let bobsBytes = try? Data(contentsOf: bobBytes), bobsBytes == whole else {
            XCTFail("@bob's index was not kept in @bob's own folder"); return
        }
        guard let stillAnns = try? Data(contentsOf: annBytes), stillAnns == annsBytes, annsBytes != nil else {
            XCTFail("@ann's bytes did not survive @bob's look"); return
        }
    }

    /// A device with nothing kept reports `at`/`rev`/`covers` as NSNull and `parts` empty — the
    /// honest report, not a zero.
    func testTheReportSaysWhatWasKeptAndLeavesAnEmptyDeviceEmpty() async {
        guard let (index, rig, _) = makeIndex("empty") else { return }
        let report = await index.reportJSON()
        guard (report["type"] as? String) == "device-index" else {
            XCTFail("the report is not a device-index: \(report)"); return
        }
        guard report["at"] is NSNull, report["rev"] is NSNull, report["covers"] is NSNull else {
            XCTFail("an empty device reported \([report["at"], report["rev"], report["covers"]]), expected nulls"); return
        }
        guard (report["metered"] as? Bool) == false else {
            XCTFail("the report's metered is not the injected network"); return
        }
        let parts = partsOf(report)
        guard parts.isEmpty else {
            XCTFail("an empty device reported parts: \(parts)"); return
        }
    }
}
