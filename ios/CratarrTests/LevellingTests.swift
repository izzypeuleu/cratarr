// P3.5 — levelling: the rule, the ask, and the application.
//
// The rule is the shared one (`server/rules/src/level.rs`), and the proof that this app's copy is
// not a variant of its own is `shared/rules.json`: the hand table the page, the app and the server
// all check their own implementation against. So the rows below are read from the repository's own
// file, not restated here — a row added for the crate fails here the day it is added.
//
// The second half is the wiring: the gain is asked for the playing track, the answer is applied as
// a factor at the track's start, held to its end (LV1), never above unity, and a failed ask plays
// the track as an unmeasured one without keeping the failure (LV5).
//
// House rules: never throw, never XCTUnwrap, never force-unwrap in a test body.

import AVFoundation
import XCTest

@testable import Cratarr

final class LevellingTests: XCTestCase {

    // MARK: - doubles

    /// The output, without an engine: it records the factor it was asked to apply.
    private final class FakeOutput: AudioOutput {
        private(set) var levels: [Double] = []
        var level: Double { levels.last ?? 1 }
        var durationMs: Double? = 200_000
        func setLevel(_ factor: Double) { levels.append(factor) }
        func play(urls: [URL]) -> String? { return nil }
        func append(urls: [URL]) -> String? { return nil }
        func stop() {}
        func pause() {}
        func resume() -> Bool { return false }
        @discardableResult func seek(toMs: Double) -> Bool { return true }
        func currentDurationMs() -> Double? { return durationMs }
    }

    /// A gain source with its answers written down by the test: `answers` maps `source/id` to the
    /// server's figure, an absent key is a failed ask (nil), and every ask is counted.
    private final class FakeGains: GainSource, @unchecked Sendable {
        private let lock = NSLock()
        private var askedKeys: [String] = []
        var answers: [String: Downs] = [:]

        var asked: [String] { lock.withLock { askedKeys } }

        func downs(source: String, id: String, serverBase: URL) async -> Downs? {
            let key = "\(source)/\(id)"
            lock.withLock { askedKeys.append(key) }
            return answers[key]
        }
    }

    private final class ReportBox {
        var items: [String] = []
        var last: [String: Any]? {
            guard let json = items.last, let data = json.data(using: .utf8) else { return nil }
            return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        }
        var lastLevelDb: Double? { last?["levelDb"] as? Double }
    }

    /// A controller whose queue is already on disk, so no fetch happens: the file's presence is the
    /// fetcher's own "already stored" answer and nothing here needs a server.
    private func makeRig(gains: FakeGains,
                         tracks: [[String: Any]]) -> (controller: AudioController,
                                                      output: FakeOutput,
                                                      reports: ReportBox,
                                                      root: URL) {
        let root = FileManager.default.temporaryDirectory
            .appendingPathComponent("app.cratarr.ios.tests.levelling." + UUID().uuidString,
                                    isDirectory: true)
        try? FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        for track in tracks {
            guard let source = track["source"] as? String, let id = track["id"] as? String,
                  let url = Store.fileURL(root: root, source: source, id: id) else { continue }
            try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(),
                                                     withIntermediateDirectories: true)
            FileManager.default.createFile(atPath: url.path, contents: Data([0, 0, 0, 0]))
            // D5: the seed models a finished download, so it records its total (4 bytes).
            try? Store.recordComplete(root: root, source: source, id: id, total: 4)
        }
        let reports = ReportBox()
        let reporter = PlayerReporter(now: { 0 }, sink: { json in reports.items.append(json) })
        reporter.isVisible = true
        let output = FakeOutput()
        let base = URL(string: "http://127.0.0.1:9") ?? URL(fileURLWithPath: "/dev/null")
        let controller = AudioController(output: output, fetcher: TrackFetcher(), serverBase: base,
                                         storeRoot: root, reporter: reporter, gains: gains)
        return (controller, output, reports, root)
    }

    private func queueOp(_ tracks: [[String: Any]], play: Bool = true) -> [String: Any] {
        ["type": "player", "op": "queue", "play": play, "tracks": tracks]
    }

    private func op(_ name: String, _ extra: [String: Any] = [:]) -> [String: Any] {
        var message: [String: Any] = ["type": "player", "op": name]
        for (key, value) in extra { message[key] = value }
        return message
    }

    /// The shared table, as the repository has it: `level.level` and `level.album_wise`.
    private func sharedTable() -> [String: Any]? {
        guard let url = Bundle(for: LevellingTests.self).url(forResource: "rules", withExtension: "json") else {
            XCTFail("shared/rules.json is not in the test bundle (ios/project.yml must copy it)")
            return nil
        }
        guard let data = try? Data(contentsOf: url),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let level = object["level"] as? [String: Any] else {
            XCTFail("shared/rules.json is not the level table this test expects")
            return nil
        }
        return level
    }

    // MARK: - a. the rule, against the shared table

    /// Every row of `shared/rules.json`'s `level` table: the factor, the dB shown and whether the
    /// level is a measured one. This is the table the crate's own tests use, so a copy that answers
    /// differently fails here before it can reach a track.
    func testTheRuleAnswersEveryRowOfTheSharedTable() {
        guard let level = sharedTable(), let rows = level["level"] as? [[String: Any]] else { return }
        let rules = RulesLevel()
        var checked = 0
        for row in rows {
            let name = row["row"] as? String ?? "?"
            guard let albumWise = row["album_wise"] as? Bool,
                  let unknown = row["unknown"] as? String,
                  let factor = row["factor"] as? Double,
                  let shown = row["shown_db"] as? Double,
                  let known = row["known"] as? Bool else {
                XCTFail("row \(name) is not shaped as the table says"); return
            }
            let answer = rules.level(trackDown: row["track"] as? Double,
                                     albumDown: row["album"] as? Double,
                                     albumWise: albumWise,
                                     typical: unknown == "typical")
            XCTAssertEqual(answer.factor, factor, accuracy: 1e-9, "row \(name): the factor")
            XCTAssertEqual(answer.shownDB, shown, accuracy: 1e-9, "row \(name): the dB shown")
            XCTAssertEqual(answer.known, known, "row \(name): whether it is measured")
            checked += 1
        }
        XCTAssertEqual(checked, rows.count, "every row was read")
        XCTAssertGreaterThanOrEqual(checked, 11, "the shared table's level rows")
    }

    /// Every row of the `album_wise` table: unshuffled, and a neighbour no lane put there of the
    /// same album — nothing else.
    func testAlbumOrderAnswersEveryRowOfTheSharedTable() {
        guard let level = sharedTable(), let rows = level["album_wise"] as? [[String: Any]] else { return }
        let rules = RulesLevel()
        func neighbour(_ value: Any?) -> TrackNeighbour? {
            guard let object = value as? [String: Any] else { return nil }
            return TrackNeighbour(album: object["album"] as? String, lane: object["lane"] as? Bool ?? false)
        }
        var checked = 0
        for row in rows {
            let name = row["row"] as? String ?? "?"
            guard let shuffled = row["shuffled"] as? Bool, let inOrder = row["in_order"] as? Bool else {
                XCTFail("row \(name) is not shaped as the table says"); return
            }
            let answer = rules.albumWise(album: row["album"] as? String,
                                         prev: neighbour(row["prev"]),
                                         next: neighbour(row["next"]),
                                         shuffled: shuffled)
            XCTAssertEqual(answer, inOrder, "row \(name): in its album's order")
            checked += 1
        }
        XCTAssertEqual(checked, rows.count, "every row was read")
    }

    /// The server's answer: only the two "down" figures are a player's to apply. A positive figure
    /// is not a down (the rule only lowers) and reads as not measured; the raw ReplayGain figures a
    /// player has no business applying are ignored.
    func testTheServersAnswerIsReadAsDownsAndNothingElse() {
        let answer = Downs.of(json: [
            "trackDown": -3.27, "albumDown": -5.0,
            "trackGain": -1.0, "trackPeak": 0.9, "albumGain": -6.5, "albumPeak": 0.99,
        ])
        XCTAssertEqual(answer.track, -3.27)
        XCTAssertEqual(answer.album, -5.0)

        let raising = Downs.of(json: ["trackDown": 2.0, "albumDown": NSNull()])
        XCTAssertNil(raising.track, "a positive figure is not a level: the player only lowers")
        XCTAssertNil(raising.album, "null is not measured")

        let empty = Downs.of(json: [:])
        XCTAssertNil(empty.track)
        XCTAssertNil(empty.album)

        let huge = Downs.of(json: ["trackDown": Double.infinity])
        XCTAssertNil(huge.track, "not a number a player can apply")
    }

    // MARK: - b. the application

    /// A track's own gain is asked for at its start and applied; the page is told what it plays at.
    func testTheTracksGainIsAskedForAndAppliedAtItsStart() async {
        let gains = FakeGains()
        gains.answers["src/a"] = Downs(track: -6.0, album: -3.0)
        let rig = makeRig(gains: gains, tracks: [["source": "src", "id": "a", "name": "Aurora"]])
        defer { try? FileManager.default.removeItem(at: rig.root) }

        await rig.controller.handle(queueOp([["source": "src", "id": "a", "name": "Aurora"]]))

        XCTAssertEqual(gains.asked, ["src/a"], "one ask, for the track that plays")
        // One track, so no album to play in order: the track's own figure.
        XCTAssertEqual(rig.output.level, pow(10.0, -6.0 / 20.0), accuracy: 1e-9,
                       "the applied factor is the answer's dB")
        XCTAssertEqual(rig.reports.lastLevelDb ?? 0, -6.0, accuracy: 1e-9,
                       "the page hears what it is turned down by")
    }

    /// An album playing in its own order takes the album's figure — a quiet interlude stays quiet —
    /// and the same answer decides once, at the start.
    func testAnAlbumInItsOwnOrderTakesTheAlbumsFigure() async {
        let gains = FakeGains()
        gains.answers["src/a"] = Downs(track: -6.0, album: -3.0)
        gains.answers["src/b"] = Downs(track: -2.0, album: -3.0)
        let tracks = [["source": "src", "id": "a", "album_id": "42"],
                      ["source": "src", "id": "b", "album_id": "42"]]
        let rig = makeRig(gains: gains, tracks: tracks)
        defer { try? FileManager.default.removeItem(at: rig.root) }

        await rig.controller.handle(queueOp(tracks))

        XCTAssertEqual(rig.output.level, pow(10.0, -3.0 / 20.0), accuracy: 1e-9,
                       "the album's -3 dB, not the track's -6: its album plays in order")
    }

    /// LV1: the level is decided at the track's start and held to its end. A queue change around it
    /// does not move the level under a sounding track, and a new track does.
    func testTheLevelIsHeldToTheEndOfTheTrackAndDecidedAgainForTheNext() async {
        let gains = FakeGains()
        gains.answers["src/a"] = Downs(track: -6.0)
        gains.answers["src/b"] = Downs(track: -12.0)
        let tracks = [["source": "src", "id": "a"], ["source": "src", "id": "b"]]
        let rig = makeRig(gains: gains, tracks: tracks)
        defer { try? FileManager.default.removeItem(at: rig.root) }

        await rig.controller.handle(queueOp(tracks))
        let afterStart = rig.output.levels.count
        XCTAssertEqual(afterStart, 1, "one decision at the start")

        // The page sends its queue again around the same track (the ops that rebuild the schedule
        // do exactly this): the level of the sounding track must not move.
        await rig.controller.handle(queueOp(tracks))
        XCTAssertEqual(rig.output.levels.count, afterStart, "a queue change is not a new track")
        XCTAssertEqual(rig.output.level, pow(10.0, -6.0 / 20.0), accuracy: 1e-9, "still -6 dB")

        await rig.controller.handle(op("next"))
        XCTAssertEqual(rig.output.level, pow(10.0, -12.0 / 20.0), accuracy: 1e-9,
                       "the next track's own level")
        XCTAssertEqual(gains.asked, ["src/a", "src/b"], "each track asked for once")
    }

    /// The player can only lower: an answer at 0 dB, or one that would raise the volume, is applied
    /// as unity — never above it.
    func testTheAppliedLevelIsNeverAboveUnity() async {
        let gains = FakeGains()
        gains.answers["src/a"] = Downs(track: 0.0, album: 0.0)
        let rig = makeRig(gains: gains, tracks: [["source": "src", "id": "a"]])
        defer { try? FileManager.default.removeItem(at: rig.root) }

        await rig.controller.handle(queueOp([["source": "src", "id": "a"]]))

        XCTAssertEqual(rig.output.level, 1.0, "unity, never louder")
        XCTAssertEqual(rig.reports.lastLevelDb ?? -1, 0.0, accuracy: 1e-9, "0 dB shown")
    }

    /// A failed ask (LV5) plays the track as an unmeasured one — a typical level, so it does not
    /// stand out — and is not kept: the next start asks again.
    /// A level is decided at a track's START (LV1), and a track boundary is a start: the next item's
    /// gain is asked for and applied as the queue moves to it. Without it a three-track queue played
    /// track 2 at track 1's gain, because no start was ever seen for track 2.
    func testATrackBoundaryDecidesTheNextTracksLevel() async {
        let gains = FakeGains()
        gains.answers = ["src/a": Downs(track: 3.0), "src/b": Downs(track: -6.0)]
        let tracks = [["source": "src", "id": "a"], ["source": "src", "id": "b"]]
        let rig = makeRig(gains: gains, tracks: tracks)
        defer { try? FileManager.default.removeItem(at: rig.root) }

        await rig.controller.handle(queueOp(tracks))
        XCTAssertEqual(gains.asked, ["src/a"], "the first start asks its own track")

        await rig.controller.finish(epoch: 0, sliceIndex: 0)

        XCTAssertEqual(rig.controller.state.index, 1, "the boundary moved the queue")
        XCTAssertEqual(gains.asked, ["src/a", "src/b"], "and the new track's level was decided")
        XCTAssertEqual(rig.reports.lastLevelDb ?? 0, -6.0, accuracy: 1e-9, "item 1's own level")
        XCTAssertEqual(rig.output.level, pow(10.0, -6.0 / 20.0), accuracy: 1e-9,
                       "and it is what the node's volume was set to")
    }

    func testAFailedAskPlaysTheTrackAsTypicalAndIsAskedAgain() async {
        let gains = FakeGains()   // no answers: every ask fails
        let tracks = [["source": "src", "id": "a"], ["source": "src", "id": "b"]]
        let rig = makeRig(gains: gains, tracks: tracks)
        defer { try? FileManager.default.removeItem(at: rig.root) }

        await rig.controller.handle(queueOp(tracks))
        XCTAssertEqual(rig.output.level, pow(10.0, -6.0 / 20.0), accuracy: 1e-9,
                       "a typical track's level (UNKNOWN_DB)")
        XCTAssertEqual(rig.reports.lastLevelDb ?? 0, -6.0, accuracy: 1e-9, "shown as -6.0 dB")

        // The same track, started again — not a different one: a queue that comes back to `src/a`
        // must ask again, or a track whose ask failed is never measured for the rest of the session.
        await rig.controller.handle(queueOp([tracks[0]]))
        XCTAssertEqual(gains.asked, ["src/a", "src/a"], "the failure was not kept: the restart asked again")

    }

    /// The device's choice for unmeasured tracks: "as it is" leaves the track at unity instead of a
    /// typical level, and a change of that choice is a reason to decide again at the next start.
    func testUntouchedIsUnityForAnUnmeasuredTrack() async {
        let gains = FakeGains()
        let tracks = [["source": "src", "id": "a"]]
        let rig = makeRig(gains: gains, tracks: tracks)
        defer { try? FileManager.default.removeItem(at: rig.root) }
        rig.controller.unknownIsTypical = false

        await rig.controller.handle(queueOp(tracks))

        XCTAssertEqual(rig.output.level, 1.0, "played as it is: no level invented")
        XCTAssertEqual(rig.reports.lastLevelDb ?? -1, 0.0, accuracy: 1e-9, "0 dB")
    }

    /// Levelling off (no gain source) is no level at all: nothing is asked, the factor stands at
    /// unity and the page hears 0 dB — a level the app does not have is not reported.
    func testWithoutAGainSourceNothingIsAskedAndNothingIsApplied() async {
        let reports = ReportBox()
        let reporter = PlayerReporter(now: { 0 }, sink: { json in reports.items.append(json) })
        reporter.isVisible = true
        let root = FileManager.default.temporaryDirectory
            .appendingPathComponent("app.cratarr.ios.tests.levelling.off." + UUID().uuidString,
                                    isDirectory: true)
        defer { try? FileManager.default.removeItem(at: root) }
        if let url = Store.fileURL(root: root, source: "src", id: "a") {
            try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(),
                                                     withIntermediateDirectories: true)
            FileManager.default.createFile(atPath: url.path, contents: Data([0, 0, 0, 0]))
            // D5: the seed models a finished download, so it records its total (4 bytes).
            try? Store.recordComplete(root: root, source: "src", id: "a", total: 4)
        }
        let output = FakeOutput()
        let base = URL(string: "http://127.0.0.1:9") ?? URL(fileURLWithPath: "/dev/null")
        let controller = AudioController(output: output, fetcher: TrackFetcher(), serverBase: base,
                                         storeRoot: root, reporter: reporter)

        await controller.handle(queueOp([["source": "src", "id": "a"]]))

        XCTAssertEqual(output.levels, [1.0], "the level is unity, applied once")
        guard let report = reports.last else { XCTFail("no report"); return }
        XCTAssertEqual(report["levelDb"] as? Double ?? -1, 0.0, accuracy: 1e-9,
                       "0 dB: nothing turns this track down")
    }
}
