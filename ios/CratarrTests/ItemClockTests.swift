// The clock the page is shown: the position and the place a pause holds belong to the item that is
// PLAYING, not to the queue.
//
// Measured before this file existed, on a simulator playing the owner's own album: after the first
// track boundary the report read `index=1 pos=80000 dur=80000` for an 80 s track and stayed there —
// the position was the frames the whole QUEUE had played (96 s), clamped at the item's length, so
// every track after the first sat at its own end. The same arithmetic is what a pause remembers
// (`heldFrame`), so a resume continued from the wrong place. `AVAudioPlayerNode`'s clock keeps
// counting across the segments it was handed; nothing here subtracted what was played before the
// item that stands.
//
// And the state's own position was never advanced (`reporter.tick` reports a copy of it), so a pause
// reported `positionMs: 0` — the page drew 0:00 over a held track, and `previous`'s three-second
// rule, which reads the same field, always behaved as "at the very start".

import AVFoundation
import XCTest
@testable import Cratarr

final class ItemClockTests: XCTestCase {

    // MARK: - fixtures

    /// A tone as a real WAV, so the engine has something to render.
    private func writeTone(at url: URL, seconds: Double, rate: Double = 44100) -> Bool {
        let settings: [String: Any] = [
            AVFormatIDKey: kAudioFormatLinearPCM,
            AVSampleRateKey: rate,
            AVNumberOfChannelsKey: 2,
            AVLinearPCMBitDepthKey: 16,
            AVLinearPCMIsFloatKey: false,
        ]
        guard let file = try? AVAudioFile(forWriting: url, settings: settings) else { return false }
        let frames = AVAudioFrameCount(seconds * rate)
        guard let buffer = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: frames) else { return false }
        buffer.frameLength = frames
        if let channels = buffer.floatChannelData {
            for channel in 0..<Int(buffer.format.channelCount) {
                for frame in 0..<Int(frames) {
                    channels[channel][frame] = Float(sin(Double(frame) * 2 * Double.pi * 440 / rate)) * 0.1
                }
            }
        }
        do { try file.write(from: buffer) } catch { return false }
        return true
    }

    /// A value handed over from the node's render thread, read from the test's own.
    private final class Handoff<T>: @unchecked Sendable {
        private let lock = NSLock()
        private var value: T?
        func put(_ new: T) { lock.withLock { value = new } }
        func take() -> T? { lock.withLock { let held = value; value = nil; return held } }
    }

    /// The reports the app would send, kept as parsed JSON.
    private final class ReportBox: @unchecked Sendable {
        private let lock = NSLock()
        private var items: [String] = []
        func add(_ json: String) { lock.withLock { items.append(json) } }
        var last: [String: Any]? {
            lock.withLock {
                guard let json = items.last, let data = json.data(using: .utf8) else { return nil }
                return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
            }
        }
    }

    // MARK: - the player's own clock

    /// Two real items on the real engine: when the first ends, the position must belong to the second.
    /// With the queue's clock it answered the 2 s the queue had already played.
    func testThePositionAfterABoundaryIsTheNewItems() {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("itemclock-" + UUID().uuidString)
        guard (try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)) != nil else {
            XCTFail("no temp dir"); return
        }
        defer { try? FileManager.default.removeItem(at: dir) }
        let first = dir.appendingPathComponent("first.wav")
        let second = dir.appendingPathComponent("second.wav")
        guard writeTone(at: first, seconds: 2), writeTone(at: second, seconds: 5) else {
            XCTFail("could not write the fixtures"); return
        }

        let player = GaplessQueuePlayer()
        if let failure = player.play(urls: [first, second]) {
            XCTFail("play refused: \(failure)"); return
        }
        let fired = Handoff<(UInt64, Int)>()
        player.onItemFinished = { epoch, index in fired.put((epoch, index)) }

        // The first item is 2 s of real time; 20 s is generous, and a boundary that never comes is a
        // failure this test reports rather than waits out.
        let deadline = Date().addingTimeInterval(20)
        var boundary: (UInt64, Int)?
        while Date() < deadline, boundary == nil {
            boundary = fired.take()
            if boundary == nil { Thread.sleep(forTimeInterval: 0.05) }
        }
        guard let boundary else {
            player.stop()
            XCTFail("no boundary after the first item: the schedule never reported its end")
            return
        }
        guard player.acceptsBoundary(epoch: boundary.0) else {
            player.stop()
            XCTFail("the boundary arrived for a schedule that no longer stands")
            return
        }
        // What `AudioController.finish` does: the queue moves on and the node's own index follows.
        player.movedToItem(boundary.1 + 1)
        Thread.sleep(forTimeInterval: 0.3)
        let position = player.currentPositionMs ?? -1
        // A pause at that moment is what a resume continues from, so it is the same arithmetic.
        _ = player.pause()
        let held = player.heldFrame
        player.stop()

        guard position >= 0 else { XCTFail("no position after the boundary"); return }
        XCTAssertLessThan(position, 900,
                          "the position after a boundary must be the new item's. The queue had played 2 s, so "
                          + "the old arithmetic answered ~2000 ms (clamped at the item's end); it answered "
                          + "\(position) ms")
        guard let held else {
            XCTFail("a pause after a boundary held no frame"); return
        }
        XCTAssertLessThan(Double(held) / 44100 * 1000, 900,
                          "the frame a pause holds must be inside the item that plays, not the queue's clock: held "
                          + "\(held) frames = \(Double(held) / 44100) s")
    }

    /// Everything that restarts the node (`play`, `seek`, `resume`, `stop`) restarts its clock with it,
    /// so the item's own baseline must go back to 0 there. Measured before this test: a second queue
    /// started after a boundary carried the first queue's baseline (2 s of frames) into the new node,
    /// `playedSinceItemStart` clamped to 0, and the position stayed at 0:00 for the first two seconds
    /// of every item — which is worse than a wrong number: it is a clock that does not move.
    func testASecondQueueAfterABoundaryCountsFromItsOwnStart() {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("itemclock-" + UUID().uuidString)
        guard (try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)) != nil else {
            XCTFail("no temp dir"); return
        }
        defer { try? FileManager.default.removeItem(at: dir) }
        let first = dir.appendingPathComponent("first.wav")
        let second = dir.appendingPathComponent("second.wav")
        guard writeTone(at: first, seconds: 2), writeTone(at: second, seconds: 5) else {
            XCTFail("could not write the fixtures"); return
        }
        let player = GaplessQueuePlayer()
        if let failure = player.play(urls: [first, second]) {
            XCTFail("play refused: \(failure)"); return
        }
        let fired = Handoff<(UInt64, Int)>()
        player.onItemFinished = { epoch, index in fired.put((epoch, index)) }
        let deadline = Date().addingTimeInterval(20)
        var boundary: (UInt64, Int)?
        while Date() < deadline, boundary == nil {
            boundary = fired.take()
            if boundary == nil { Thread.sleep(forTimeInterval: 0.05) }
        }
        guard let boundary, player.acceptsBoundary(epoch: boundary.0) else {
            player.stop()
            XCTFail("no boundary to test the reset against")
            return
        }
        player.movedToItem(boundary.1 + 1)
        Thread.sleep(forTimeInterval: 0.2)

        // A second queue: `play` stops the node (its clock back to 0) and schedules from frame 0.
        if let failure = player.play(urls: [second]) {
            player.stop(); XCTFail("second play refused: \(failure)"); return
        }
        Thread.sleep(forTimeInterval: 0.3)
        let after = player.currentPositionMs ?? -1
        player.stop()

        XCTAssertGreaterThan(after, 100,
                             "a new queue after a boundary must count from its own start: a baseline left over "
                             + "from the queue before it clamps the position back to 0, and it answered \(after) ms")
        XCTAssertLessThan(after, 900, "and it must be inside the item: it answered \(after) ms")
    }

    // MARK: - the position the page is told

    /// An output the test drives, with no engine behind it.
    private final class SilentOutput: AudioOutput {
        func play(urls: [URL]) -> String? { nil }
        func append(urls: [URL]) -> String? { nil }
        func stop() {}
        func currentDurationMs() -> Double? { 60_000 }
        func pause() {}
        func resume() -> Bool { true }
        func seek(toMs: Double) -> Bool { true }
        func setLevel(_ factor: Double) {}
    }

    private final class NoSession: AudioSessioning {
        func activatePlayback() -> Bool { true }
    }

    /// The clock the page shows is the clock the app measured: a pause holds where the sound stopped,
    /// and that is what the page is told. Before this, the report said `positionMs: 0` — 0:00 drawn
    /// over a track held at 0:12, and `previous` treated every track as if it had just started.
    func testAPauseReportsWhereTheSoundStopped() async {
        let box = ReportBox()
        let reporter = PlayerReporter(now: { 0 }, sink: { json in box.add(json) })
        reporter.isVisible = true
        // The item is already in the store, so the play needs no fetch and no engine: this test is
        // about the number, not the sound.
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("itemclock-store-" + UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        guard let file = Store.fileURL(root: root, source: "s", id: "a") else { XCTFail("no store path"); return }
        guard (try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(),
                                                        withIntermediateDirectories: true)) != nil,
              FileManager.default.createFile(atPath: file.path, contents: Data("not audio".utf8)) else {
            XCTFail("could not place the item in the store"); return
        }
        // D5: the seed models a finished download, so it records its own byte total — without it
        // `isStored` treats the file as unknown and the play would (correctly) ask the fetcher.
        try? Store.recordComplete(root: root, source: "s", id: "a",
                                  total: Int64(Data("not audio".utf8).count))
        // D5: the seed models a FINISHED download, so it records its own byte total — a file with
        // no sidecar is an unknown file, and the store refetches those rather than trusting them.
        let seeded = (try? FileManager.default.attributesOfItem(atPath: file.path)[.size] as? Int64) ?? 0
        try? Store.recordComplete(root: root, source: "s", id: "a", total: seeded)
        let controller = AudioController(output: SilentOutput(), fetcher: FailingFetcher(),
                                         serverBase: URL(string: "http://example.home:8082")!,
                                         storeRoot: root,
                                         reporter: reporter)
        let model = PlaybackModel(controller: controller, reporter: reporter, session: NoSession(),
                                  playedMs: { 12_000 }, durationMs: { 60_000 })

        // A queue arrives and plays; the files are already there, so nothing is fetched.
        await model.handlePageJSON(#"{"type":"player","op":"queue","tracks":[{"source":"s","id":"a"}],"play":true}"#)
        // One tick of the app's 1 Hz clock: the audio clock answers 12 s.
        model.tick()
        // The page pauses.
        await model.handlePageJSON(#"{"type":"player","op":"pause"}"#)

        guard let report = box.last else { XCTFail("no report"); return }
        guard let position = (report["positionMs"] as? NSNumber)?.doubleValue else {
            XCTFail("the report carries no positionMs: \(report)"); return
        }
        XCTAssertEqual(report["paused"] as? Bool, true, "the pause did not reach the state")
        XCTAssertEqual(position, 12_000, accuracy: 1,
                       "a pause must report where the sound stopped (the audio clock said 12 000 ms); it reported "
                       + "\(position) ms")
    }

    /// Nothing is reached: the queue is stored, so no fetch is asked of it.
    private struct FailingFetcher: TrackFetching {
        func fetch(source: String, id: String, serverBase: URL, storeRoot: URL) async throws -> TrackFetchResult {
            throw TrackFetchError.cannotPlaceInStore(source: source, id: id)
        }
    }
}
