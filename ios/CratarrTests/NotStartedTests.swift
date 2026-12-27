// P3.4 — a play that does not start says so, and the queue holds where it failed.
//
// The contract is Android's (`NotStarted.kt`, `PagePlayer.kt:210`) read by the page
// (`web/src/lib/didNotStart.ts`): the report's `notStarted` part is `{seq, reason, why, track}`,
// one line per play, held until a play starts; the page says it once, keyed by `seq`.
//
// What is proven here, in the order the row's gate names it: a track the fetcher refuses is
// REPORTED (with the code the page knows) and NOT skipped (the queue stays where it failed, the
// state says paused, nothing was scheduled), and the next track plays normally when the page asks
// for it. Then the mapping from a fetch failure to the page's codes, the `seq` rule, and the one
// case that says nothing: a play the caller abandoned.
//
// The fetcher is the seam (`TrackFetching`) so the failures are the ones the real fetcher throws —
// `AudioFetchTests` proves a real 404 becomes `TrackFetchError.badStatus(404)`, a real cut-short
// body becomes `.truncated`; this file composes that with the report.
//
// House rules: never throw, never XCTUnwrap, never force-unwrap in a test body.

import AVFoundation
import XCTest

@testable import Cratarr

final class NotStartedTests: XCTestCase {

    // MARK: - doubles

    /// The fetcher, with the failure written down: `failures` maps `source/id` to what the real
    /// fetcher would throw for it, and a track not named there is stored to disk as fetched.
    private final class ScriptedFetcher: TrackFetching {
        var failures: [String: Error] = [:]
        private(set) var fetched: [String] = []

        func fetch(source: String, id: String,
                   serverBase: URL, storeRoot: URL) async throws -> TrackFetchResult {
            let key = "\(source)/\(id)"
            fetched.append(key)
            if let failure = failures[key] { throw failure }
            guard let url = Store.fileURL(root: storeRoot, source: source, id: id) else {
                throw TrackFetchError.cannotPlaceInStore(source: source, id: id)
            }
            try FileManager.default.createDirectory(at: url.deletingLastPathComponent(),
                                                    withIntermediateDirectories: true)
            FileManager.default.createFile(atPath: url.path, contents: Data([0, 0, 0, 0]))
            // D5: a finished fetch records the file's total beside it (4 bytes).
            try? Store.recordComplete(root: storeRoot, source: source, id: id, total: 4)
            return TrackFetchResult(fileURL: url, bytesOnDisk: 4, bytesWrittenThisCall: 4,
                                    ranged: true, resumed: false)
        }
    }

    /// The output, without an engine: it records what it was asked, and never opens a file.
    private final class FakeOutput: AudioOutput {
        private(set) var plays: [[URL]] = []
        private(set) var stops = 0
        private(set) var levels: [Double] = []
        var durationMs: Double? = 200_000
        func setLevel(_ factor: Double) { levels.append(factor) }
        func play(urls: [URL]) -> String? { plays.append(urls); return nil }
        func append(urls: [URL]) -> String? { return nil }
        func stop() { stops += 1 }
        func pause() {}
        func resume() -> Bool { return false }
        @discardableResult func seek(toMs: Double) -> Bool { return true }
        func currentDurationMs() -> Double? { return durationMs }
    }

    private final class ReportBox {
        var items: [String] = []
        var last: [String: Any]? {
            guard let json = items.last, let data = json.data(using: .utf8) else { return nil }
            return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        }
        var lastNotStarted: [String: Any]? { last?["notStarted"] as? [String: Any] }
    }

    /// The reporter's clock, moved by hand: its 1 Hz cadence is decided by these numbers, never by
    /// a sleep.
    private final class TimeBox {
        var t: TimeInterval = 0
    }

    /// A controller with an empty Store: a queue op fetches through the scripted fetcher, which is
    /// where the failure comes from. Levelling is off (no gain source) so nothing else is in play.
    private func makeRig(fetcher: ScriptedFetcher)
        -> (controller: AudioController, output: FakeOutput, reports: ReportBox, clock: TimeBox, reporter: PlayerReporter, root: URL) {
        let root = FileManager.default.temporaryDirectory
            .appendingPathComponent("app.cratarr.ios.tests.notstarted." + UUID().uuidString,
                                    isDirectory: true)
        try? FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let reports = ReportBox()
        let clock = TimeBox()
        let reporter = PlayerReporter(now: { clock.t }, sink: { json in reports.items.append(json) })
        reporter.isVisible = true
        let output = FakeOutput()
        let base = URL(string: "http://127.0.0.1:9") ?? URL(fileURLWithPath: "/dev/null")
        let controller = AudioController(output: output, fetcher: fetcher, serverBase: base,
                                         storeRoot: root, reporter: reporter)
        return (controller, output, reports, clock, reporter, root)
    }

    private func queueOp(_ tracks: [[String: String]], play: Bool = true) -> [String: Any] {
        ["type": "player", "op": "queue", "play": play, "tracks": tracks]
    }

    // MARK: - a. reported, and holding

    /// A refused track is a play that did not start: the page hears the code and the track, the queue
    /// stays on it, nothing is scheduled, and no sound is left running.
    func testARefusedTrackIsReportedAndTheQueueHolds() async {
        let fetcher = ScriptedFetcher()
        fetcher.failures["src/bad"] = TrackFetchError.badStatus(404)
        let rig = makeRig(fetcher: fetcher)
        defer { try? FileManager.default.removeItem(at: rig.root) }
        let tracks = [["source": "src", "id": "bad"], ["source": "src", "id": "good"]]

        await rig.controller.handle(queueOp(tracks))

        guard let report = rig.reports.last else { XCTFail("no report reached the page"); return }
        XCTAssertEqual(report["index"] as? Int, 0, "the queue held where it failed")
        XCTAssertEqual(report["paused"] as? Bool, true, "nothing plays, and the report does not claim it does")
        XCTAssertEqual((report["queue"] as? [[String: Any]])?.count, 2, "the failed item is not skipped")
        XCTAssertTrue(report["error"] is String, "the page's own red line still names the failure")

        guard let line = report["notStarted"] as? [String: Any] else {
            XCTFail("the report carries no notStarted part"); return
        }
        XCTAssertEqual(line["seq"] as? Int, 1, "the first play that did not start")
        XCTAssertEqual(line["reason"] as? String, "stream-refused", "Cratarr answered and refused")
        XCTAssertEqual(line["why"] as? String, "Cratarr answered 404", "what it said")
        XCTAssertEqual(line["track"] as? String, "src/bad", "which track blocked the play")

        XCTAssertEqual(rig.output.plays.count, 0, "no schedule was built over a failed fetch")
        XCTAssertGreaterThan(rig.output.stops, 0, "and no old sound is left running")
        XCTAssertEqual(rig.controller.state.index, 0, "the state stays on the failed item")
        XCTAssertTrue(rig.controller.state.paused, "and says paused, which is the truth")
    }

    /// The play after it is untouched by the hold: the next track fetches and schedules, the line
    /// goes with it, and a `play` then sounds it. (`next` keeps the play state — PlayerOps' decision
    /// in S1, mirroring ExoPlayer's seekToNextMediaItem — so a held player that presses next is
    /// positioned on the next track and still paused; `play` is what starts it. The row's gate is
    /// that the dead track does not wedge the queue, and that is a schedule, not a guess.)
    func testTheNextTrackAfterAHoldIsScheduledRatherThanWedgeTheQueue() async {
        let fetcher = ScriptedFetcher()
        fetcher.failures["src/bad"] = TrackFetchError.badStatus(404)
        let rig = makeRig(fetcher: fetcher)
        defer { try? FileManager.default.removeItem(at: rig.root) }
        let tracks = [["source": "src", "id": "bad"], ["source": "src", "id": "good"]]

        await rig.controller.handle(queueOp(tracks))
        await rig.controller.handle(["type": "player", "op": "next"])

        XCTAssertEqual(rig.controller.state.index, 1, "the page moved on, and the app followed")
        XCTAssertEqual(fetcher.fetched, ["src/bad", "src/good"],
                       "the dead track was not retried before the one the page asked for")
        XCTAssertEqual(rig.output.plays.count, 1, "exactly one schedule was built")
        guard let played = rig.output.plays.first?.first else { XCTFail("nothing was scheduled"); return }
        XCTAssertTrue(played.path.contains("good"), "the track that did not fail: \(played.path)")
        guard let afterNext = rig.reports.last else { XCTFail("no report"); return }
        XCTAssertTrue(afterNext["notStarted"] is NSNull, "a play started: the line is gone")
        XCTAssertTrue(afterNext["error"] is NSNull, "and so is the error it came with")

        await rig.controller.handle(["type": "player", "op": "play"])
        XCTAssertFalse(rig.controller.state.paused, "play starts the track the page moved to")
        guard let afterPlay = rig.reports.last else { XCTFail("no report"); return }
        XCTAssertEqual(afterPlay["index"] as? Int, 1, "and it is the next track")
        XCTAssertEqual(afterPlay["paused"] as? Bool, false, "the page hears it playing")
    }

    /// The page dedupes by `seq`, so every play that does not start gets a new one, and the line
    /// stands between reports (a tick does not re-number it).
    func testEveryFailedPlayGetsItsOwnSeqAndAReportRepeatingItKeepsIt() async {
        let fetcher = ScriptedFetcher()
        fetcher.failures["src/bad"] = TrackFetchError.badStatus(404)
        let rig = makeRig(fetcher: fetcher)
        defer { try? FileManager.default.removeItem(at: rig.root) }
        let tracks = [["source": "src", "id": "bad"]]

        await rig.controller.handle(queueOp(tracks))
        XCTAssertEqual(rig.reports.lastNotStarted?["seq"] as? Int, 1, "first play")

        // A tick between reports: held, not re-numbered — the page must not say it twice.
        rig.clock.t = 5
        rig.reporter.tick(state: rig.controller.state, durationMs: 200_000)
        XCTAssertEqual(rig.reports.lastNotStarted?["seq"] as? Int, 1, "the same line, still standing")

        await rig.controller.handle(queueOp(tracks))
        XCTAssertEqual(rig.reports.lastNotStarted?["seq"] as? Int, 2, "a second play, a second line")
        XCTAssertTrue(rig.output.plays.isEmpty, "and still nothing was scheduled")
    }

    // MARK: - b. the codes, from the errors the real fetcher throws

    /// The page's own vocabulary (`APP_REASONS`): a refusal is `stream-refused` with what the server
    /// said, an unreachable server is `stream-unreached`, bytes that cannot be played are the
    /// player's failure, and a track that cannot name a file is the app's.
    func testAFetchFailureIsTranslatedToTheCodesThePageKnows() {
        func said(_ error: Error) -> (String, String) {
            let answer = NotStarted.reason(for: error)
            return (answer.reason.rawValue, answer.why)
        }

        XCTAssertEqual(said(TrackFetchError.badStatus(404)).0, "stream-refused")
        XCTAssertEqual(said(TrackFetchError.badStatus(404)).1, "Cratarr answered 404")
        XCTAssertEqual(said(TrackFetchError.cannotResume(416)).0, "stream-refused",
                       "the range was refused: the stream is the server's refusal")
        XCTAssertEqual(said(TrackFetchError.truncated(expected: 10, got: 4)).0, "player-error",
                       "the bytes arrived and cannot be played")
        XCTAssertEqual(said(TrackFetchError.badContentRange("bytes 5-9/10")).0, "player-error")
        XCTAssertEqual(said(TrackFetchError.undeclaredLength).0, "player-error")
        XCTAssertEqual(said(TrackFetchError.cannotPlaceInStore(source: "a", id: "../b")).0, "app")
        XCTAssertEqual(said(URLError(.cannotConnectToHost)).0, "stream-unreached")
        XCTAssertEqual(said(URLError(.cannotConnectToHost)).1, "Cratarr did not answer",
                       "Android's words for a hold")
        XCTAssertEqual(said(URLError(.timedOut)).0, "stream-unreached")

        let track = PlayerTrack(source: "src", id: "a", name: "Aurora", albumID: "42")
        let line = NotStarted.of(TrackFetchError.badStatus(404), track: track, seq: 7)
        XCTAssertEqual(line.seq, 7)
        XCTAssertEqual(line.track, "src/a", "the identity the page logs")
        XCTAssertEqual(line.name, "Aurora", "named where the page named it")
        XCTAssertEqual(line.record, "42", "and its record")
        XCTAssertEqual(line.json["track"] as? String, "src/a")
        XCTAssertTrue(line.json["why"] is String)
    }

    /// The line is the shape Android's `json()` writes — the page reads `seq`, `reason`, `why`,
    /// `track`, and falls back on the play it was starting for `name`/`record`.
    func testTheLineCarriesEveryKeyAndTheContractAlreadyListsTheField() {
        let line = NotStarted(seq: 3, reason: .streamRefused, why: "Cratarr answered 404",
                              track: "src/a", name: nil, record: nil)
        XCTAssertEqual(Set(line.json.keys),
                       ["seq", "reason", "why", "track", "name", "record"],
                       "every key Android's json() puts, null where unknown")

        guard let url = Bundle(for: NotStartedTests.self).url(forResource: "app", withExtension: "json"),
              let data = try? Data(contentsOf: url),
              let spec = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let types = spec["types"] as? [String: Any],
              let player = types["player"] as? [String: Any],
              let fields = player["fields"] as? [String] else {
            XCTFail("protocol/app.json is not in the test bundle"); return
        }
        XCTAssertTrue(fields.contains("notStarted"),
                      "the page parses this key: it is a field of types.player")
        XCTAssertTrue(fields.contains("levelDb"), "and P3.5's levelDb is one too")
    }

    // MARK: - c. the case that says nothing

    /// A play the caller abandoned was not refused: the sound stops, the state holds, and the page
    /// is not told that something "did not start" — it is the one who cancelled.
    func testACancelledPlayStopsAndSaysNothing() async {
        let fetcher = ScriptedFetcher()
        fetcher.failures["src/a"] = CancellationError()
        let rig = makeRig(fetcher: fetcher)
        defer { try? FileManager.default.removeItem(at: rig.root) }

        await rig.controller.handle(queueOp([["source": "src", "id": "a"]]))

        guard let report = rig.reports.last else { XCTFail("no report"); return }
        XCTAssertTrue(report["notStarted"] is NSNull, "an abandoned play is not a play that did not start")
        XCTAssertTrue(report["error"] is NSNull, "and it is not an error either")
        XCTAssertEqual(report["paused"] as? Bool, true, "nothing plays, and the report says so")
        XCTAssertEqual(rig.output.plays.count, 0, "nothing was scheduled")
    }
}
