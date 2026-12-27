// P3.6 — a seek inside a track plays from the place asked, and never passes the track over.
//
// The lesson is the web player's (`66a31634`, `ffe3f9d7`): a seek inside an MP3 started the stream a
// frame or two BELOW the place asked, iOS's media stack held nothing there, and of 25 seeks 22
// never played and 7 passed the track over. The native analogue is the frame a scheduled segment
// starts from, so the proof here is in two halves:
//
//  - the placement (`SeekPlacement.frame`), on its own: never below the asked frame (a floor puts
//    the sound before the ask with the clock ahead of it), never at or past the item's end (a
//    segment of no length passes the track over), never negative;
//  - the player, on a REAL MP3 from the repository (`CratarrTests/Fixtures/tone-vbr.mp3`, a 6 s
//    sine at 44.1 kHz, VBR — `ffmpeg -f lavfi -i "sine=frequency=440:duration=6:sample_rate=44100"
//    -ac 2 -c:a libmp3lame -q:a 9 -write_xing 1`): 25 seeks, every one scheduling exactly one
//    segment that starts inside the asked window, and the item never skipped.
//
// The row's own gate is a listening test — "25 seeks, 25 play", the owner's, in ios/QA.md — and it
// stays there: what is proven here is the arithmetic and the schedule, not an ear.
//
// House rules: never throw, never XCTUnwrap, never force-unwrap in a test body.

import AVFoundation
import XCTest

@testable import Cratarr

final class SeekTests: XCTestCase {

    // MARK: - doubles

    /// The output, without an engine: it records the seeks it was asked for and every schedule it
    /// was given, so "a seek does not restart the item" is a count, not a guess.
    private final class FakeOutput: AudioOutput {
        private(set) var plays: [[URL]] = []
        private(set) var seeks: [Double] = []
        private(set) var levels: [Double] = []
        var durationMs: Double? = 200_000
        func setLevel(_ factor: Double) { levels.append(factor) }
        func play(urls: [URL]) -> String? { plays.append(urls); return nil }
        func append(urls: [URL]) -> String? { return nil }
        func stop() {}
        func pause() {}
        func resume() -> Bool { return false }
        @discardableResult func seek(toMs: Double) -> Bool { seeks.append(toMs); return true }
        func currentDurationMs() -> Double? { return durationMs }
    }

    /// A fetcher that answers every ask with a refusal and counts them: if a seek reached the
    /// network, the track would fail and the count would move.
    private final class RefusingFetcher: TrackFetching {
        private(set) var asked: [String] = []
        func fetch(source: String, id: String,
                   serverBase: URL, storeRoot: URL) async throws -> TrackFetchResult {
            asked.append("\(source)/\(id)")
            throw TrackFetchError.badStatus(404)
        }
    }

    private final class ReportBox {
        var items: [String] = []
        var last: [String: Any]? {
            guard let json = items.last, let data = json.data(using: .utf8) else { return nil }
            return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        }
    }

    // MARK: - helpers

    /// The MP3 fixture, from the test bundle (xcodegen copies the folder's resources).
    private func mp3Fixture() -> URL? {
        Bundle(for: SeekTests.self).url(forResource: "tone-vbr", withExtension: "mp3")
    }

    /// A mono PCM WAV of a sine, written through `AVAudioFile` itself. No audio is committed for
    /// this: the file lives in a temp dir and dies with the test.
    private func writeSineWav(at url: URL, sampleRate: Double, frames: Int64) -> Bool {
        let settings: [String: Any] = [
            AVFormatIDKey: kAudioFormatLinearPCM,
            AVSampleRateKey: sampleRate,
            AVNumberOfChannelsKey: 1,
            AVLinearPCMBitDepthKey: 16,
            AVLinearPCMIsFloatKey: false,
            AVLinearPCMIsBigEndianKey: false,
            AVLinearPCMIsNonInterleaved: true,
        ]
        guard let file = try? AVAudioFile(forWriting: url, settings: settings) else { return false }
        let format = file.processingFormat
        guard let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 4096) else { return false }
        var written: Int64 = 0
        while written < frames {
            let n = min(4096, frames - written)
            buffer.frameLength = AVAudioFrameCount(n)
            if let ch = buffer.floatChannelData?[0] {
                for i in 0..<Int(n) {
                    let t = Double(written + Int64(i)) / sampleRate
                    ch[i] = Float(0.4 * sin(2 * Double.pi * 440 * t))
                }
            }
            do { try file.write(from: buffer) } catch { return false }
            written += n
        }
        return true
    }

    // MARK: - a. the placement, on its own

    /// 25 windows across an item whose length is an ESTIMATE a few frames short of the truth — the
    /// MP3 case (a VBR header's frame count, never the decoded length): every placement is at or
    /// after the frame asked for, at most one frame after it, and inside the item.
    func testTwentyFivePlacementsAreInsideTheAskedWindowAndInsideTheItem() {
        // 6 s at 44.1 kHz, and an estimate 1152 frames (one MPEG frame) short of it.
        let rate = 44_100.0
        let truth: AVAudioFramePosition = 264_600
        let estimate = truth - 1_152
        var checked = 0
        for i in 0..<25 {
            let ms = Double(i) / 24.0 * (Double(estimate) / rate * 1000.0) * 0.999
            let placed = SeekPlacement.frame(forMs: ms, length: estimate, rate: rate)
            let asked = ms / 1000.0 * rate
            XCTAssertGreaterThanOrEqual(Double(placed), asked - 1e-6,
                                        "seek \(i) to \(ms) ms placed at \(placed), before the ask")
            XCTAssertLessThanOrEqual(Double(placed), asked + 1,
                                     "seek \(i) to \(ms) ms placed at \(placed), past the window")
            XCTAssertLessThan(placed, estimate,
                              "seek \(i) to \(ms) ms placed at the end: the item would be passed over")
            checked += 1
        }
        XCTAssertEqual(checked, 25, "all 25 seeks were placed")
    }

    /// An ask at or past the end is clamped INSIDE the item: the last frame plays and the queue goes
    /// on afterwards. A seek that scheduled nothing would take the track with it.
    /// `isFinite` is not enough: a finite ask far past the item is still past `Int64.max`, and
    /// `AVAudioFramePosition(1e20)` traps at runtime instead of answering a frame.
    func testAFiniteAskBeyondTheItemIsTheLastFrameNotATrap() {
        let length: AVAudioFramePosition = 4_410_000
        for ms in [1e20, Double.greatestFiniteMagnitude, 1e308] {
            let frame = SeekPlacement.frame(forMs: ms, length: length, rate: 44_100)
            XCTAssertEqual(frame, length - 1, "\(ms) ms is the item's last frame, not a crash")
        }
    }

    func testAnAskAtOrPastTheEndStaysInsideTheItem() {
        let length: AVAudioFramePosition = 264_600
        for ms in [132_300.0, 6_000.0, 9_999.0] {
            let placed = SeekPlacement.frame(forMs: ms, length: length, rate: 44_100.0)
            XCTAssertLessThan(placed, length, "\(ms) ms must not schedule a segment of no length")
            XCTAssertGreaterThanOrEqual(placed, 0)
        }
        XCTAssertEqual(SeekPlacement.frame(forMs: 6_000.0, length: length, rate: 44_100.0),
                       length - 1, "the ask past the end lands on the last frame")
    }

    /// Nothing to place: a non-finite or negative ask is frame 0 (the player refuses or clamps it
    /// before this is reached, and an item of no length has nothing inside it).
    func testAPlaceThatCannotExistStartsAtTheTop() {
        XCTAssertEqual(SeekPlacement.frame(forMs: .nan, length: 1000, rate: 44_100.0), 0)
        XCTAssertEqual(SeekPlacement.frame(forMs: .infinity, length: 1000, rate: 44_100.0), 0)
        XCTAssertEqual(SeekPlacement.frame(forMs: -50, length: 1000, rate: 44_100.0), 0)
        XCTAssertEqual(SeekPlacement.frame(forMs: 50, length: 0, rate: 44_100.0), 0)
        XCTAssertEqual(SeekPlacement.frame(forMs: 50, length: 1000, rate: 0), 0)
    }

    /// A completion is not always a track's end. `player.stop()` — the way every replaced schedule
    /// begins — flushes the node's queue, and the node then reports the segment scheduled right after
    /// that flush as played back within a buffer or two. Measured on the simulator, 2026-12-26: a
    /// seek's own segment (4 241 401 frames, 96 s) reported 49 ms after it was scheduled, the queue
    /// moved on to the next track, and the page's clock fell back to 0:00 — which is what the owner
    /// saw as "clicking the waveform does not seek".
    ///
    /// The rule is a comparison of the node's own clock, so it is proven here without an engine: half
    /// of a segment is far above a flush and far below a real end.
    func testAFlushedSegmentIsNotHeardAndARealEndIs() {
        // A flush: nothing, or a buffer or two, out of a 96-second segment.
        XCTAssertFalse(GaplessQueuePlayer.boundaryIsHeard(played: 0, of: 4_241_401))
        XCTAssertFalse(GaplessQueuePlayer.boundaryIsHeard(played: 2_048, of: 4_241_401))
        // The node's one-buffer negative artefact is not a boundary either.
        XCTAssertFalse(GaplessQueuePlayer.boundaryIsHeard(played: -1_024, of: 4_241_401))
        // A real end: every frame of the segment, and exactly half as the comparison's own edge.
        XCTAssertTrue(GaplessQueuePlayer.boundaryIsHeard(played: 4_241_401, of: 4_241_401))
        XCTAssertTrue(GaplessQueuePlayer.boundaryIsHeard(played: 2_120_700, of: 4_241_401))
        // A segment of no length cannot have been heard, so it is never a boundary.
        XCTAssertFalse(GaplessQueuePlayer.boundaryIsHeard(played: 0, of: 0))
    }

    // MARK: - b. the player, on a real MP3

    /// 25 seeks inside a real MP3: each one schedules the item again from a frame inside the asked
    /// window, and the schedule never loses the item (which is what "passed the track over" was).
    func testTwentyFiveSeeksInsideAnMP3LandInTheAskedWindowAndPassNothingOver() {
        guard let url = mp3Fixture() else {
            XCTFail("Fixtures/tone-vbr.mp3 is not in the test bundle"); return
        }
        guard let file = try? AVAudioFile(forReading: url) else {
            XCTFail("AVAudioFile cannot read the MP3 fixture in this runtime"); return
        }
        let length = file.length
        let rate = file.processingFormat.sampleRate
        XCTAssertGreaterThan(length, 0, "the fixture has frames")
        XCTAssertGreaterThan(rate, 0, "the fixture has a sample rate")

        let player = GaplessQueuePlayer()
        defer { player.stop() }
        if let failure = player.play(urls: [url]) {
            XCTFail("the player refused the MP3 fixture: \(failure)"); return
        }
        check(player: player, length: length, rate: rate)
    }

    /// The half of the test above that needs the player: 25 seeks, each one scheduling the item
    /// from inside the asked window.
    private func check(player: GaplessQueuePlayer, length: AVAudioFramePosition, rate: Double) {
        let durationMs = Double(length) / rate * 1000.0
        var widened = 0
        for i in 0..<25 {
            // Spread across the track, away from both ends: 5% to 90% of it.
            let ms = (0.05 + 0.85 * Double(i) / 24.0) * durationMs
            let before = player.scheduledOffsets.count
            guard player.seek(toMs: ms) else {
                XCTFail("seek \(i) to \(ms) ms was refused"); return
            }
            XCTAssertEqual(player.scheduledOffsets.count, before + 1,
                           "seek \(i) scheduled exactly one segment: the item is not passed over")
            guard let placed = player.scheduledOffsets.last else {
                XCTFail("seek \(i) left no place to read"); return
            }
            let asked = ms / 1000.0 * rate
            XCTAssertGreaterThanOrEqual(Double(placed), asked - 1e-6,
                                        "seek \(i) to \(ms) ms placed at \(placed), before the ask")
            XCTAssertLessThanOrEqual(Double(placed), asked + 1,
                                     "seek \(i) to \(ms) ms placed at \(placed), past the window")
            XCTAssertLessThan(placed, length,
                              "seek \(i) to \(ms) ms placed at the end: the track would be passed over")
            widened += 1
        }
        XCTAssertEqual(widened, 25, "25 seeks, 25 placements")
    }

    /// The same 25 seeks on a PCM file, where the length is exact: the placement is the asked
    /// frame itself, so the MP3 half above is not the only geometry this is proven on.
    func testSeeksInsideAPCMFileLandOnTheAskedFrame() {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("app.cratarr.ios.tests.seek." + UUID().uuidString,
                                    isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let url = dir.appendingPathComponent("sine.wav")
        guard writeSineWav(at: url, sampleRate: 44_100.0, frames: 88_200) else {
            XCTFail("could not write the fixture"); return
        }
        guard let file = try? AVAudioFile(forReading: url) else {
            XCTFail("the fixture is unreadable"); return
        }
        let player = GaplessQueuePlayer()
        defer { player.stop() }
        guard player.play(urls: [url]) == nil else { XCTFail("play failed"); return }

        for i in 0..<25 {
            let ms = Double(i) * 40.0
            let before = player.scheduledOffsets.count
            guard player.seek(toMs: ms) else { XCTFail("seek \(i) refused"); return }
            XCTAssertEqual(player.scheduledOffsets.count, before + 1)
            guard let placed = player.scheduledOffsets.last else { XCTFail("no place"); return }
            let asked = AVAudioFramePosition((ms / 1000.0 * file.processingFormat.sampleRate).rounded())
            XCTAssertEqual(placed, asked, "an exact length places the ask itself (seek \(i))")
        }
    }

    // MARK: - c. the wiring: a seek acts on the schedule, never on the network

    /// A seek inside the playing track moves the audio and nothing else: the item is not fetched
    /// again, the queue is not re-scheduled from its start, and the state carries the asked place.
    func testASeekInsideATrackDoesNotRefetchOrRestartIt() async {
        let root = FileManager.default.temporaryDirectory
            .appendingPathComponent("app.cratarr.ios.tests.seekwire." + UUID().uuidString,
                                    isDirectory: true)
        try? FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        if let url = Store.fileURL(root: root, source: "src", id: "a") {
            try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(),
                                                     withIntermediateDirectories: true)
            FileManager.default.createFile(atPath: url.path, contents: Data([0, 0, 0, 0]))
            // D5: the seed models a finished download, so it records its total (4 bytes).
            try? Store.recordComplete(root: root, source: "src", id: "a", total: 4)
        }
        let fetcher = RefusingFetcher()
        let reports = ReportBox()
        let reporter = PlayerReporter(now: { 0 }, sink: { json in reports.items.append(json) })
        reporter.isVisible = true
        let output = FakeOutput()
        let base = URL(string: "http://127.0.0.1:9") ?? URL(fileURLWithPath: "/dev/null")
        let controller = AudioController(output: output, fetcher: fetcher, serverBase: base,
                                         storeRoot: root, reporter: reporter)

        await controller.handle(["type": "player", "op": "queue", "play": true,
                                 "tracks": [["source": "src", "id": "a"],
                                            ["source": "src", "id": "b"]]])
        // S0: the queue op fetches only the item that plays. "src/a" is already on disk, so nothing
        // is asked for up front — and the play starts on the file that is there.
        XCTAssertEqual(fetcher.asked, [], "the queue op asks for nothing: its item is already stored")
        XCTAssertEqual(output.plays.count, 1, "the stored item was scheduled")

        await controller.handle(["type": "player", "op": "seek", "positionMs": 12_345.0])

        XCTAssertEqual(fetcher.asked, [], "a seek asks the network for nothing")
        XCTAssertEqual(output.seeks, [12_345.0], "the ask reached the audio")
        XCTAssertEqual(output.plays.count, 1, "and nothing was scheduled from the top")
        XCTAssertEqual(controller.state.positionMs, 12_345.0, "the state carries the asked place")

        // The fetcher is reachable from here — the TAIL is where it is asked now: "src/b" is not on
        // disk, so the prefetch refuses it, and a second seek still asks the network for nothing.
        let refusal = await controller.prefetch(1)
        XCTAssertNotNil(refusal, "the missing tail item is refused")
        XCTAssertEqual(fetcher.asked, ["src/b"], "the tail is what the network is asked for")
        await controller.handle(["type": "player", "op": "seek", "positionMs": 1_000.0])
        XCTAssertEqual(fetcher.asked, ["src/b"], "and a seek still asks for nothing")
    }
}
