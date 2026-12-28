import AVFoundation
import Network
import XCTest

@testable import Cratarr

/// P3.4 — the wiring proven end to end: a page message in, fetch into the Store, audio scheduled,
/// and the report the page would receive coming back with the right index, a duration taken from
/// the file, paused, and error.
///
/// Everything runs against a loopback HTTP server on 127.0.0.1 (ephemeral port, stopped after each
/// test), synthetic PCM WAVs written at test time, a temp Store root per test, and a fake
/// `AudioOutput` — no real audio, no real network, no host machine paths.
///
/// House rules (see AudioFetchTests.swift): never `throw` and never `XCTUnwrap` in a test body —
/// a thrown error here stalls CoreSymbolication 10+ minutes — so every failure path is
/// `guard … else { XCTFail; return }`, nothing is force-unwrapped (a trap stalls the gate the
/// same way), and large `Data` is never compared with `XCTAssertEqual`.
final class AudioControllerTests: XCTestCase {

    // MARK: - Loopback server (ranges supported; unknown paths answer 404)

    /// A minimal HTTP/1.1 file server on 127.0.0.1, an ephemeral port, serving fixed bodies with
    /// byte-range support (`bytes=N-` → `206` + `Content-Range` + the slice). A path with no body
    /// answers `404` — that is the fetch-failure case.
    private final class LoopbackHTTPServer: @unchecked Sendable {
        private let queue = DispatchQueue(label: "loopback.controller.http")
        private let listener: NWListener
        private var connections: [NWConnection] = []
        private let ready = DispatchSemaphore(value: 0)
        private let bodies: [String: Data]
        private(set) var port: UInt16 = 0
        /// D5 — every request path served, in order, so a test can prove the server WAS asked
        /// for a track whose stored file was refused.
        private(set) var requests: [String] = []

        init?(bodies: [String: Data]) {
            self.bodies = bodies
            let params = NWParameters.tcp
            params.allowLocalEndpointReuse = true
            guard let listener = try? NWListener(using: params, on: .any) else { return nil }
            self.listener = listener
        }

        var baseURL: URL { URL(string: "http://127.0.0.1:\(port)")! }

        func start() -> Bool {
            listener.newConnectionHandler = { [weak self] connection in self?.accept(connection) }
            listener.stateUpdateHandler = { [weak self] state in
                switch state {
                case .ready:
                    self?.port = self?.listener.port?.rawValue ?? 0
                    self?.ready.signal()
                case .failed, .cancelled:
                    self?.ready.signal()
                default:
                    break
                }
            }
            listener.start(queue: queue)
            return ready.wait(timeout: .now() + 5) == .success && port != 0
        }

        func stop() {
            listener.stateUpdateHandler = nil
            listener.newConnectionHandler = nil
            queue.async {
                self.connections.forEach { $0.cancel() }
                self.connections.removeAll()
            }
            listener.cancel()
        }

        private func accept(_ connection: NWConnection) {
            connections.append(connection)
            connection.start(queue: queue)
            receive(connection, accumulated: Data())
        }

        private func receive(_ connection: NWConnection, accumulated: Data) {
            connection.receive(minimumIncompleteLength: 1, maximumLength: 64 * 1024) { [weak self] data, _, done, error in
                guard let self else { return }
                var buffer = accumulated
                if let data { buffer.append(data) }
                if let headerEnd = buffer.range(of: Data("\r\n\r\n".utf8)) {
                    self.respond(connection, header: buffer.prefix(headerEnd.upperBound))
                    return
                }
                if done || error != nil {
                    connection.cancel()
                    return
                }
                self.receive(connection, accumulated: buffer)
            }
        }

        private func respond(_ connection: NWConnection, header: Data) {
            let text = String(decoding: header, as: UTF8.self)
            let lines = text.components(separatedBy: "\r\n")
            guard let requestLine = lines.first?.split(separator: " "), requestLine.count >= 2 else {
                send(connection, status: "400 Bad Request", extra: "", body: Data())
                return
            }
            let path = requestLine[1].split(separator: "?").first.map(String.init) ?? String(requestLine[1])
            requests.append(path)
            guard let body = bodies[path] else {
                send(connection, status: "404 Not Found", extra: "", body: Data())
                return
            }
            var rangeStart: Int64?
            for line in lines.dropFirst() {
                let parts = line.split(separator: ":", maxSplits: 1)
                guard parts.count == 2, parts[0].lowercased() == "range" else { continue }
                let spec = parts[1].trimmingCharacters(in: .whitespaces)
                guard spec.hasPrefix("bytes=") else { continue }
                rangeStart = Int64(spec.dropFirst("bytes=".count).split(separator: "-").first ?? "0") ?? 0
            }
            if let start = rangeStart, start > 0, start < Int64(body.count) {
                let slice = body.suffix(Int(Int64(body.count) - start))
                let total = Int64(body.count)
                send(connection,
                     status: "206 Partial Content",
                     extra: "Content-Range: bytes \(start)-\(total - 1)/\(total)\r\n",
                     body: slice)
            } else {
                send(connection, status: "200 OK", extra: "", body: body)
            }
        }

        private func send(_ connection: NWConnection, status: String, extra: String, body: Data) {
            let head = "HTTP/1.1 \(status)\r\n\(extra)Content-Length: \(body.count)\r\nConnection: close\r\n\r\n"
            var payload = Data(head.utf8)
            payload.append(body)
            connection.send(content: payload, completion: .contentProcessed { _ in
                connection.cancel()
            })
        }
    }

    // MARK: - Fake output

    /// Records what the controller asked of the audio, and answers durations the test fixed —
    /// proving the wiring without any AVAudioEngine. What it cannot prove: that the real
    /// `GaplessQueuePlayer` actually sounds, opens the files, or chains them gaplessly (the
    /// offline-render tests own that); and the durations it returns are the test's, not files'.
    private final class FakeOutput: AudioOutput {
        private(set) var plays: [[URL]] = []
        /// S0: every `append(urls:)` the controller asked for, in order.
        private(set) var appends: [[URL]] = []
        private(set) var stops = 0
        private(set) var pauseCalls = 0
        private(set) var resumeCalls = 0
        private(set) var seeks: [Double] = []
        /// Durations keyed by index WITHIN the last `play(urls:)` slice — the fake enforces the
        /// same invariant as the real output: the current item is slice index 0, never a queue
        /// index, and a stopped output has no current item at all. An absent key (or no live
        /// schedule) answers nil.
        var durations: [Int: Double] = [:]
        /// Whether a schedule is live (a `play` happened since the last `stop`), as the real
        /// output's url list does.
        private var scheduleLive = false
        /// What the next `resume()` answers: true = a frame was held, false = nothing held.
        var resumeAnswersHeld = false
        /// P3.5: the level in force, and every level asked for in order.
        private(set) var level: Double = 1
        private(set) var levels: [Double] = []
        func setLevel(_ factor: Double) {
            level = factor
            levels.append(factor)
        }

        func play(urls: [URL]) -> String? {
            plays.append(urls)
            appends.removeAll()   // a new schedule replaces the old, as the real output's list does
            scheduleLive = true
            cursor = 0
            return nil
        }

        func append(urls: [URL]) -> String? {
            appends.append(urls)
            return nil
        }

        /// What the standing schedule holds, the way the real output does: the last `play` slice
        /// plus everything appended since. The controller's prefetch arithmetic reads it.
        func scheduledURLs() -> [URL] { (plays.last ?? []) + appends.flatMap { $0 } }

        func stop() {
            stops += 1
            scheduleLive = false
        }

        func pause() {
            pauseCalls += 1
        }

        func resume() -> Bool {
            resumeCalls += 1
            return resumeAnswersHeld
        }

        @discardableResult func seek(toMs: Double) -> Bool {
            seeks.append(toMs)
            return true
        }

        /// P3.7: the boundary, fired by a test as the node would, and the epoch this fake accepts as
        /// the standing schedule — the same question the real player answers from its generation.
        var onItemFinished: ((UInt64, Int) -> Void)?
        var boundaryEpoch: UInt64 = 0
        func acceptsBoundary(epoch: UInt64) -> Bool { epoch == boundaryEpoch }
        /// Whether the standing segment was really heard. True unless a test says otherwise: a double that
        /// models no clock answers the protocol's default, and a flush is what a test opts into here.
        var heard = true
        func heardToItsEnd() -> Bool { heard }
        /// Every index the boundary moved the output to, in order.
        private(set) var movedTo: [Int] = []
        /// The slice index the schedule is at — 0 after `play`, moved by the boundary. Durations are
        /// keyed the way the real output keys them: by the item that plays now, not by queue index.
        private var cursor = 0

        func movedToItem(_ index: Int) {
            movedTo.append(index)
            cursor = index
        }

        func currentDurationMs() -> Double? {
            guard scheduleLive, let played = plays.last, !played.isEmpty else { return nil }
            return durations[cursor]
        }
    }

    // MARK: - Fixture helpers

    /// A mono PCM WAV sine sweep, written through `AVAudioFile` itself, so its length in frames is
    /// exactly `frames` and the duration from the file is known to the millisecond.
    private func writeSweepWav(at url: URL, sampleRate: Double, frames: Int64) -> Bool {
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
        guard let buffer = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: 4096) else { return false }
        var written: Int64 = 0
        while written < frames {
            let n = min(4096, frames - written)
            buffer.frameLength = AVAudioFrameCount(n)
            if let ch = buffer.floatChannelData?[0] {
                for i in 0..<Int(n) {
                    let t = Double(written + Int64(i)) / sampleRate
                    ch[i] = Float(0.4 * sin(2 * Double.pi * 440.0 * t))
                }
            }
            do { try file.write(from: buffer) } catch { return false }
            written += n
        }
        return true
    }

    private func makeTempDir(_ name: String) -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("app.cratarr.ios.tests.controller." + name + "." + UUID().uuidString, isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    /// The reporter's reports, in a class box: the sink closure must append to storage the test
    /// also reads (a captured local `var` handed out through a returned tuple would leave the
    /// test reading the value from before any append).
    private final class ReportBox {
        var items: [String] = []
        var last: String? { items.last }
    }

    /// The whole rig: server, temp store root, reporter with a fixed clock and a recording sink,
    /// controller with the fake output. The server is stopped by the returned block — `defer` in
    /// every test.
    private func makeRig(bodies: [String: Data], durations: [Int: Double],
                         kept: KeptStore? = nil, nowMs: @escaping () -> Int64 = { 0 },
                         windPlayer: WindPlaying? = nil,
                         windFetcher: WindFetching? = nil,
                         fetcher: TrackFetching? = nil)
        -> (server: LoopbackHTTPServer, root: URL, output: FakeOutput, reports: ReportBox,
            controller: AudioController, cleanup: () -> Void)? {
        guard let server = LoopbackHTTPServer(bodies: bodies), server.start() else {
            XCTFail("loopback server did not start")
            return nil
        }
        let root = makeTempDir("store")
        let output = FakeOutput()
        output.durations = durations
        let reports = ReportBox()
        let reporter = PlayerReporter(now: { 0 }, sink: { reports.items.append($0) })
        reporter.isVisible = true
        let controller = AudioController(
            output: output,
            fetcher: fetcher ?? TrackFetcher(),
            serverBase: server.baseURL,
            storeRoot: root,
            reporter: reporter,
            kept: kept,
            nowMs: nowMs,
            windPlayer: windPlayer,
            windFetcher: windFetcher)
        return (server, root, output, reports, controller, { [weak server] in server?.stop() })
    }

    /// WAVs served as `/api/file/<source>/<id>`, 22 050 frames at 44 100 Hz = 500 ms each.
    private func makeBodies(source: String, ids: [String]) -> ([String: Data], Double) {
        let dir = makeTempDir("wav")
        var bodies: [String: Data] = [:]
        for id in ids {
            let url = dir.appendingPathComponent(id + ".wav")
            guard writeSweepWav(at: url, sampleRate: 44100.0, frames: 22_050) else {
                XCTFail("wav write failed for \(id)")
                return ([:], 0)
            }
            guard let data = try? Data(contentsOf: url) else {
                XCTFail("wav read failed for \(id)")
                return ([:], 0)
            }
            bodies["/api/file/\(source)/\(id)"] = data
        }
        return (bodies, 500.0)
    }

    /// A fetcher that answers what the test hands it, so cancellation and failure are decided by
    /// the test and not by a server's timing. An unanswered id answers 404.
    private final class ScriptedFetcher: TrackFetching {
        var answers: [String: Result<TrackFetchResult, Error>] = [:]
        private(set) var asked: [String] = []
        func fetch(source: String, id: String, serverBase: URL, storeRoot: URL) async throws -> TrackFetchResult {
            let key = "\(source)/\(id)"
            asked.append(key)
            switch answers[key] {
            case .success(let result): return result
            case .failure(let error): throw error
            case nil: throw TrackFetchError.badStatus(404)
            }
        }
    }

    /// The parsed report, so assertions read fields, not strings.
    private func parsed(_ json: String) -> [String: Any]? {
        guard let data = json.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else { return nil }
        return object
    }

    /// A queue message as the page sends it: `{type: "player", op: "queue", tracks: [{source, id}], play: true}`.
    private func queueMessage(source: String, ids: [String]) -> [String: Any] {
        [
            "type": "player",
            "op": "queue",
            "tracks": ids.map { ["source": source, "id": $0] },
            "play": true,
        ]
    }

    /// The lanes' fill rig: one own track queued, one kept entry named `pickId`, and — when
    /// `withFile` — the pick's own file written into the controller's store root, so a fill can
    /// append it without a fetch. `withFile: false` is the no-file case the schedule-sync rule
    /// answers.
    private func makeKeptFillRig(pickId: String, withFile: Bool, queuedIds: [String] = ["track-one"])
        -> (server: LoopbackHTTPServer, root: URL, output: FakeOutput, reports: ReportBox,
            controller: AudioController, cleanup: () -> Void)? {
        let source = "testsrc"
        let (bodies, durationMs) = makeBodies(source: source, ids: queuedIds)
        let keptStore = KeptStore(storeRoot: makeTempDir("kept"))
        guard keptStore.set(kind: "track", source: source, id: pickId, name: pickId, on: true, account: nil),
              let rig = makeRig(bodies: bodies, durations: [0: durationMs], kept: keptStore, nowMs: { 0 }) else {
            XCTFail("the kept-fill rig did not start")
            return nil
        }
        if withFile {
            guard let pickURL = Store.fileURL(root: rig.root, source: source, id: pickId) else {
                XCTFail("store refused the pick's path"); return nil
            }
            try? FileManager.default.createDirectory(at: pickURL.deletingLastPathComponent(),
                                                     withIntermediateDirectories: true)
            guard writeSweepWav(at: pickURL, sampleRate: 44100.0, frames: 22_050) else {
                XCTFail("the pick's wav write failed"); return nil
            }
            // D5: the seed models a finished download, so it records its own byte total.
            let pickSize = (try? FileManager.default.attributesOfItem(atPath: pickURL.path)[.size] as? Int64) ?? 0
            try? Store.recordComplete(root: rig.root, source: source, id: pickId, total: pickSize)
        }
        return rig
    }

    // MARK: - a0. the track boundary (P3.7)

    /// The schedule announced the end of item 0: the report moves to item 1 — the page drives its
    /// whole UI from `index` and `positionMs`, and until this existed a three-track queue played
    /// track 2 while every report still said track 1 at its last frame.
    func testATrackBoundaryMovesTheReportToTheNextItem() async {
        let source = "testsrc"
        let ids = ["track-one", "track-two"]
        let (bodies, first) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: first, 1: 90_000]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        XCTAssertEqual(rig.controller.state.index, 0, "the queue starts at the first item")

        await rig.controller.finish(epoch: 0, sliceIndex: 0)

        XCTAssertEqual(rig.controller.state.index, 1, "the boundary moved the state to item 1")
        XCTAssertEqual(rig.controller.state.positionMs, 0, "item 1 starts at its own top")
        XCTAssertFalse(rig.controller.state.paused, "and it plays: the sound never stopped")
        XCTAssertEqual(rig.output.movedTo, [1], "the output's own index followed, once")
        XCTAssertEqual(rig.output.plays.count, 1, "nothing was re-scheduled: the join is in the schedule")
        guard let raw = rig.reports.last, let report = parsed(raw) else {
            XCTFail("no report after the boundary"); return
        }
        XCTAssertEqual(report["index"] as? Int, 1, "the page hears item 1")
        XCTAssertEqual(report["positionMs"] as? Double, 0, "at its own top")
        XCTAssertEqual(report["durationMs"] as? Double, 90_000, "with item 1's duration")
    }

    /// A completion is not always a track's end: `AVAudioPlayerNode` reports a segment as played back when
    /// the schedule is stopped, and every seek stops it. Measured 2026-12-26 — a seek's own segment (96 s,
    /// 4 241 401 frames) reported 49 ms after it was scheduled, and the queue moved on while the sound was
    /// still at 4:09 of the track. So a boundary the output says was not heard leaves the queue exactly where
    /// it is, and the segment's real end still moves it.
    func testABoundaryTheOutputDidNotHearLeavesTheQueueWhereItIs() async {
        let source = "testsrc"
        let ids = ["track-one", "track-two"]
        let (bodies, first) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: first, 1: 90_000]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        XCTAssertEqual(rig.controller.state.index, 0, "the queue starts at the first item")

        rig.output.heard = false
        await rig.controller.finish(epoch: 0, sliceIndex: 0)

        XCTAssertEqual(rig.controller.state.index, 0,
                       "a boundary the segment did not stand at the end of left the queue alone")
        XCTAssertEqual(rig.output.movedTo, [], "the output's own index did not follow a boundary that is not one")
        XCTAssertEqual(rig.output.plays.count, 1, "nothing was re-scheduled for a boundary that is not one")

        // The flush dropped, not the track's own end: the real one still moves the queue on.
        rig.output.heard = true
        await rig.controller.finish(epoch: 0, sliceIndex: 0)
        XCTAssertEqual(rig.controller.state.index, 1, "the segment's real end still moves to item 1")
    }

    /// The last item's boundary ends where it ends: the sound played its final frame, so the state
    /// says stopped-at-the-end rather than inventing a repeat (that is S5's) or a next item (there is none).
    func testTheLastItemsBoundaryHoldsThePlayerAtItsEnd() async {
        let source = "testsrc"
        let ids = ["track-one", "track-two"]
        let (bodies, first) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: first, 1: 90_000]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        await rig.controller.finish(epoch: 0, sliceIndex: 0)

        await rig.controller.finish(epoch: 0, sliceIndex: 1)

        XCTAssertEqual(rig.controller.state.index, 1, "still the last item")
        XCTAssertTrue(rig.controller.state.paused, "held, not looping and not inventing a third")
        XCTAssertEqual(rig.controller.state.positionMs, 90_000, "at its last frame")
        XCTAssertEqual(rig.output.pauseCalls, 1, "the sound was held there")
    }

    /// A boundary from a schedule that no longer stands moves nothing: a seek, a pause or a stop
    /// cancels segments, and a cancelled segment still reports — without the generation the index
    /// would move out from under the schedule that replaced it.
    func testABoundaryFromAScheduleThatNoLongerStandsMovesNothing() async {
        let source = "testsrc"
        let ids = ["track-one", "track-two"]
        let (bodies, first) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: first, 1: 90_000]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))

        // The schedule was replaced: the fake now stands at generation 7, and the stale completion
        // carries the one before it.
        rig.output.boundaryEpoch = 7
        let before = rig.reports.items.count
        await rig.controller.finish(epoch: 0, sliceIndex: 0)

        XCTAssertEqual(rig.controller.state.index, 0, "the stale boundary did not move the queue")
        XCTAssertEqual(rig.reports.items.count, before, "and it reported nothing")
        XCTAssertEqual(rig.output.movedTo, [], "the output was not moved either")
    }

    /// A queue that started at a LATER item: the output was handed `[b, c]`, so its index 0 is queue 1.
    /// The boundary has to map back, or the report and the level stay on `b` while `c` plays.
    func testABoundaryFromALaterStartMovesToTheQueuesNextItem() async {
        let source = "testsrc"
        let ids = ["track-one", "track-two", "track-three"]
        let (bodies, first) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: first, 1: 90_000, 2: 45_000]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        await rig.controller.handle(["type": "player", "op": "jump", "index": 1])
        // The jump re-scheduled from queue index 1: the output's slice 0 is the queue's item 1.
        rig.output.durations = [0: 90_000, 1: 45_000]
        XCTAssertEqual(rig.controller.state.index, 1, "playing the queue's item 1")

        await rig.controller.finish(epoch: 0, sliceIndex: 0)

        XCTAssertEqual(rig.controller.state.index, 2, "the boundary moved to the queue's item 2")
        XCTAssertEqual(rig.output.movedTo, [1], "the output moved to its own slice 1 — the same item")
        guard let raw = rig.reports.last, let report = parsed(raw) else {
            XCTFail("no report after the boundary"); return
        }
        XCTAssertEqual(report["durationMs"] as? Double, 45_000, "item 2's duration, not the first item's")
    }

    /// A queue that started on its LAST item: its boundary has nothing behind it, so the player holds
    /// at the end. The slice-index reading would have moved the state BACKWARDS (2 → 1).
    func testABoundaryOnTheLastItemStartedOnItsOwnHoldsAtTheEnd() async {
        let source = "testsrc"
        let ids = ["track-one", "track-two", "track-three"]
        let (bodies, first) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: first, 1: 90_000, 2: 45_000]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        await rig.controller.handle(["type": "player", "op": "jump", "index": 2])
        rig.output.durations = [0: 45_000]
        XCTAssertEqual(rig.controller.state.index, 2, "playing the last item")

        await rig.controller.finish(epoch: 0, sliceIndex: 0)

        XCTAssertEqual(rig.controller.state.index, 2, "the state did not move backwards")
        XCTAssertTrue(rig.controller.state.paused, "the last item ends held")
        XCTAssertEqual(rig.controller.state.positionMs, 45_000, "at its last frame")
        XCTAssertEqual(rig.output.movedTo, [], "and the output was not moved past the queue")
    }

    /// The real adapter answers the duration of the item that PLAYS — the report, the tile and the
    /// end-of-queue hold all read it, and it used to be the first item's for the whole queue.
    func testTheRealAdapterAnswersThePlayingItemsDuration() {
        let dir = makeTempDir("adapter")
        defer { try? FileManager.default.removeItem(at: dir) }
        let a = dir.appendingPathComponent("a.wav")
        let b = dir.appendingPathComponent("b.wav")
        guard writeSweepWav(at: a, sampleRate: 8_000, frames: 8_000),
              writeSweepWav(at: b, sampleRate: 8_000, frames: 16_000) else {
            XCTFail("could not write the sweep files"); return
        }
        let output = GaplessAudioOutput()
        defer { output.stop() }
        guard output.play(urls: [a, b]) == nil else { XCTFail("the real output refused two files"); return }
        XCTAssertEqual(output.currentDurationMs() ?? 0, 1_000, accuracy: 1.0, "the first item is one second")
        output.movedToItem(1)
        XCTAssertEqual(output.currentDurationMs() ?? 0, 2_000, accuracy: 1.0, "the second is two")
    }

    /// The app asks the real adapter for its length from TWO threads at once: the cooperative queue's
    /// reschedule (`scheduleFromCurrentAndReport`) and the audio thread's boundary clock both call
    /// `currentDurationMs`, which writes into `lengths` while it fills the cache. Two threads
    /// inserting into one Dictionary is undefined behaviour — it crashed the app on 2026-12-28
    /// (EXC_BAD_ACCESS inside `Dictionary.subscript.setter` from that very line).
    func testTheRealAdapterAnswersItsLengthUnderTwoThreadsAtOnce() {
        let dir = makeTempDir("adapter-race")
        defer { try? FileManager.default.removeItem(at: dir) }
        var files: [URL] = []
        var framesPerFile: [Int] = []
        for i in 0..<6 {
            let frames = 8_000 * (i + 1)
            let url = dir.appendingPathComponent("t\(i).wav")
            guard writeSweepWav(at: url, sampleRate: 8_000, frames: Int64(frames)) else {
                XCTFail("could not write sweep file \(i)"); return
            }
            files.append(url)
            framesPerFile.append(frames)
        }
        let output = GaplessAudioOutput()
        defer { output.stop() }
        guard output.play(urls: files) == nil else { XCTFail("the real output refused six files"); return }

        // Both sides at once, which is the app's own shape: one thread reschedules the way the
        // cooperative queue does (move the index, and now and then replace the whole schedule),
        // the other asks for the length the way the audio thread's clock does. Every `play` empties
        // the cache, so the reader's fill lands on a dictionary the other thread is clearing.
        DispatchQueue.concurrentPerform(iterations: 2) { side in
            if side == 0 {
                for round in 0..<60 {
                    output.movedToItem(round % files.count)
                    if round % 5 == 0 { _ = output.play(urls: files) }
                }
            } else {
                for _ in 0..<3_000 { _ = output.currentDurationMs() }
            }
        }

        XCTAssertEqual(output.scheduledURLs(), files, "the schedule survived the race")
        for (i, frames) in framesPerFile.enumerated() {
            output.movedToItem(i)
            let expected = Double(frames) / 8_000.0 * 1000
            guard let answered = output.currentDurationMs() else {
                XCTFail("no duration for item \(i)"); return
            }
            XCTAssertEqual(answered, expected, accuracy: 1.0, "item \(i) answers its own length")
        }
    }

    /// The app's own tick reads the real player's position on the main thread
    /// (`PlaybackModel.tick()` on RunLoop.main) while AudioController's turns on the cooperative
    /// pool mutate the very fields it reads — `queue`, `currentIndex`, `segmentStartFrame` —
    /// through `play`, `stop`, `seek`, `pause` and `movedToItem`. This body reproduces that
    /// shape against `GaplessQueuePlayer` directly: one thread turns the schedule the way the
    /// cooperative pool does, the other ticks the way the main run loop does.
    func testTheRealPlayerAnswersItsPositionWhileTheScheduleMovesUnderIt() {
        let dir = makeTempDir("player-race")
        defer { try? FileManager.default.removeItem(at: dir) }
        var files: [URL] = []
        for i in 0..<6 {
            let url = dir.appendingPathComponent("t\(i).wav")
            guard writeSweepWav(at: url, sampleRate: 8_000, frames: Int64(8_000 * (i + 1))) else {
                XCTFail("could not write sweep file \(i)"); return
            }
            files.append(url)
        }
        let player = GaplessQueuePlayer()
        defer { player.stop() }
        guard player.play(urls: files) == nil else { XCTFail("the real player refused six files"); return }

        // Both sides at once, which is the app's own shape: one thread mutates the schedule the
        // way AudioController's cooperative turns do (move the item, seek, append, replace the
        // whole queue), the other ticks the way RunLoop.main does, asking the position and the
        // end-of-segment verdict thousands of times.
        DispatchQueue.concurrentPerform(iterations: 2) { side in
            if side == 0 {
                for round in 0..<80 {
                    switch round % 4 {
                    case 0: player.movedToItem(round % files.count)
                    case 1: _ = player.seek(toMs: Double(round % 3) * 250.0)
                    case 2: _ = player.append(urls: [files[round % files.count]])
                    default: _ = player.play(urls: files)
                    }
                }
            } else {
                for _ in 0..<3_000 {
                    _ = player.currentPositionMs
                    _ = player.heardToItsEnd
                }
            }
        }

        // The player still answers for the schedule that stands after the race.
        XCTAssertTrue(player.seek(toMs: 0), "the player still schedules after the race")
        XCTAssertFalse(player.scheduledOffsets.isEmpty, "the seek left a standing schedule")
    }

    /// The real player's own generation, which is what the guard above is fed: a seek, a pause and a
    /// stop all cancel the segments that were scheduled, so all three have to invalidate the
    /// completions still owed to them.
    func testTheRealPlayerInvalidatesTheScheduleItCancels() {
        let dir = makeTempDir("epoch")
        defer { try? FileManager.default.removeItem(at: dir) }
        let a = dir.appendingPathComponent("a.wav")
        let b = dir.appendingPathComponent("b.wav")
        guard writeSweepWav(at: a, sampleRate: 8_000, frames: 4_000),
              writeSweepWav(at: b, sampleRate: 8_000, frames: 4_000) else {
            XCTFail("could not write the sweep files"); return
        }
        let player = GaplessQueuePlayer()
        guard player.play(urls: [a, b]) == nil else { XCTFail("play refused two real files"); return }
        defer { player.stop() }

        let played = player.scheduleEpoch
        XCTAssertTrue(player.acceptsBoundary(epoch: played), "the standing schedule's own generation")

        XCTAssertTrue(player.seek(toMs: 100))
        XCTAssertFalse(player.acceptsBoundary(epoch: played), "a seek closed the schedule it replaced")

        let afterSeek = player.scheduleEpoch
        XCTAssertTrue(player.pause())
        XCTAssertFalse(player.acceptsBoundary(epoch: afterSeek), "a pause cancels the segments it holds")

        let afterPause = player.scheduleEpoch
        player.stop()
        XCTAssertFalse(player.acceptsBoundary(epoch: afterPause), "and a stop ends the schedule altogether")
    }

    // MARK: - a. the queue op, end to end

    func testQueueFetchesBothTracksSchedulesInOrderAndReportsIndexDurationPlaying() async {
        let source = "testsrc"
        let ids = ["track-one", "track-two"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        guard bodies.count == 2, let rig = makeRig(bodies: bodies, durations: [0: durationMs, 1: durationMs]) else { return }
        defer { rig.cleanup() }

        await rig.controller.handle(queueMessage(source: source, ids: ids))

        // S0: ONLY the item that plays is fetched before the first note. The tail is fetched one
        // item per `prefetch` call, by whoever owns the queue's turns (`PlaybackModel`), and each
        // file is APPENDED onto the standing schedule instead of a second `play`.
        guard rig.output.plays.count == 1 else {
            XCTFail("output played \(rig.output.plays.count) times, expected 1"); return
        }
        guard rig.output.plays[0].count == 1 else {
            XCTFail("the first note was not scheduled alone: \(rig.output.plays[0].count) urls"); return
        }

        // The file that plays landed in the Store root, at Store's own layout, with the served size.
        for id in [ids[0]] {
            guard let url = Store.fileURL(root: rig.root, source: source, id: id) else {
                XCTFail("Store refused \(source)/\(id)"); return
            }
            guard FileManager.default.fileExists(atPath: url.path) else {
                XCTFail("fetch never landed \(url.lastPathComponent) in the store"); return
            }
            let size = (try? FileManager.default.attributesOfItem(atPath: url.path)[.size] as? Int64) ?? 0
            let expected = Int64(bodies["/api/file/\(source)/\(id)"]?.count ?? -1)
            guard size == expected else {
                XCTFail("file \(id) on disk is \(size) bytes, body is \(expected)"); return
            }
        }

        // The output was told to play the first, from index 0.
        let played = rig.output.plays[0]
        guard let url0 = Store.fileURL(root: rig.root, source: source, id: ids[0]) else {
            XCTFail("store refused the fixture path"); return
        }
        guard played[0] == url0 else {
            XCTFail("scheduled the wrong file: \(played[0].lastPathComponent)"); return
        }

        // The report the page receives: index 0, the file's duration, playing, no error.
        guard let json = rig.reports.last else { XCTFail("no report was sent"); return }
        guard let report = parsed(json) else { XCTFail("report is not JSON: \(json)"); return }
        XCTAssertEqual(report["type"] as? String, "player", "report type")
        XCTAssertEqual(report["index"] as? Int, 0, "report index")
        guard let d = report["durationMs"] as? NSNumber else { XCTFail("report carries no durationMs"); return }
        XCTAssertEqual(d.doubleValue, durationMs, accuracy: 0.5,
                       "durationMs must be the file's length over its rate")
        XCTAssertEqual(report["paused"] as? Bool, false, "queue with play: true reports paused false")
        guard report["error"] is NSNull else { XCTFail("healthy report carries error null"); return }

        // S0: the tail is fetched one item per call and APPENDED onto the standing schedule — the
        // gapless join for track two is made there, not by a second `play` that would restart the first.
        XCTAssertEqual(rig.controller.nextToPrefetch(), 1, "the tail is offered one item at a time")
        let failure = await rig.controller.prefetch(1)
        XCTAssertNil(failure, "the second track fetched and appended: \(failure ?? "")")
        XCTAssertEqual(rig.output.plays.count, 1, "appending never replays the queue")
        XCTAssertEqual(rig.output.appends.count, 1, "the second track was appended once")
        guard let url1 = Store.fileURL(root: rig.root, source: source, id: ids[1]) else {
            XCTFail("store refused the fixture path"); return
        }
        XCTAssertEqual(rig.output.appends.first?.first, url1, "the appended file is the second track")
        XCTAssertTrue(FileManager.default.fileExists(atPath: url1.path), "and its bytes are in the store")
        XCTAssertNil(rig.controller.nextToPrefetch(), "the tail is done")
    }

    /// D5 — a HALF track file in the store (with no sidecar, the shape a cancelled download
    /// leaves) must not be scheduled as if whole: the server is asked for the track again, and
    /// the output is given the finished file, never the half one.
    func testAPartialStoredFileIsNotScheduledAsWhole() async {
        let source = "testsrc"
        let ids = ["track-one"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        guard bodies.count == 1, let rig = makeRig(bodies: bodies, durations: [0: durationMs]) else { return }
        defer { rig.cleanup() }
        let body = bodies["/api/file/\(source)/\(ids[0])"] ?? Data()
        guard !body.isEmpty, let url = Store.fileURL(root: rig.root, source: source, id: ids[0]) else {
            XCTFail("store refused the fixture path"); return
        }
        // Seed HALF the body, no sidecar — exactly the partial file D3 keeps as its resume input.
        try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(),
                                                 withIntermediateDirectories: true)
        let half = body.prefix(body.count / 2)
        guard FileManager.default.createFile(atPath: url.path, contents: Data(half)) else {
            XCTFail("the half-file seed failed"); return
        }
        let halfCount = Int64(half.count)
        print("CONTROLLER d5 seeded half=\(halfCount) of \(body.count)")

        await rig.controller.handle(queueMessage(source: source, ids: ids))

        guard rig.output.plays.count == 1 else {
            XCTFail("the output played \(rig.output.plays.count) times, expected 1"); return
        }
        guard rig.output.plays[0].first == url else {
            XCTFail("the output was given \(rig.output.plays[0].first?.lastPathComponent ?? "nothing"), not the store's own path"); return
        }
        guard rig.server.requests.contains("/api/file/\(source)/\(ids[0])") else {
            XCTFail("the server was never asked for the track — the half file was scheduled as if whole "
                + "(served: \(rig.server.requests))"); return
        }
        let size = (try? FileManager.default.attributesOfItem(atPath: url.path)[.size] as? Int64) ?? 0
        print("CONTROLLER d5 onDiskAfterPlay=\(size) full=\(body.count)")
        guard size == Int64(body.count) else {
            XCTFail("the file on disk is still \(size) bytes, want the whole \(body.count)"); return
        }
        guard Store.isComplete(root: rig.root, source: source, id: ids[0]) else {
            XCTFail("the refetched file is not recorded complete"); return
        }
    }

    /// D5 — the prefetch is where a partial file is born: a tap cancels a download (D3 keeps the
    /// bytes as the resume input), so the OWED item can be half on disk. It must be resumed, not
    /// appended as if whole: the server is asked for it again and the appended file is the whole
    /// body, recorded complete.
    func testAPartialPrefetchedFileIsResumedNotAppended() async {
        let source = "src"
        let (bodies, durationMs) = makeBodies(source: source, ids: ["a", "b"])
        guard bodies.count == 2, let rig = makeRig(bodies: bodies, durations: [0: durationMs]) else { return }
        defer { rig.cleanup() }
        let body = bodies["/api/file/\(source)/b"] ?? Data()
        guard !body.isEmpty, let url = Store.fileURL(root: rig.root, source: source, id: "b") else {
            XCTFail("store refused the fixture path"); return
        }
        // Half of b's bytes, no sidecar — exactly what a cancelled prefetch leaves behind.
        try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(),
                                                 withIntermediateDirectories: true)
        let half = Data(body.prefix(body.count / 2))
        guard FileManager.default.createFile(atPath: url.path, contents: half) else {
            XCTFail("the half-file seed failed"); return
        }
        print("CONTROLLER d5 prefetch seeded half=\(half.count) of \(body.count)")

        await rig.controller.handle(queueMessage(source: source, ids: ["a", "b"]))
        let failure = await rig.controller.prefetch(1)
        XCTAssertNil(failure, "the owed item appended")

        guard rig.server.requests.contains("/api/file/\(source)/b") else {
            XCTFail("the server was never asked for b — the half file was appended as if whole "
                + "(served: \(rig.server.requests))"); return
        }
        let size = (try? FileManager.default.attributesOfItem(atPath: url.path)[.size] as? Int64) ?? 0
        print("CONTROLLER d5 prefetch onDiskAfter=\(size) full=\(body.count)")
        guard size == Int64(body.count) else {
            XCTFail("the file on disk is \(size) bytes, want the whole \(body.count)"); return
        }
        guard Store.isComplete(root: rig.root, source: source, id: "b") else {
            XCTFail("the resumed file is not recorded complete"); return
        }
        XCTAssertEqual(rig.output.appends.flatMap { $0 }.last, url,
                       "the appended file is not the store's own path")
    }

    func testDurationComesFromTheFileNotTheTest() async {
        // The fake's duration table is deliberately WRONG here; the controller must still report
        // the real duration, because the REAL output (GaplessAudioOutput) reads the fetched file.
        // This test drives the real output's duration path end to end.
        let source = "src"
        let ids = ["t0"]
        let (bodies, _) = makeBodies(source: source, ids: ids)
        guard bodies.count == 1, let rig = makeRig(bodies: bodies, durations: [0: 9_999.0]) else { return }
        defer { rig.cleanup() }
        let reports = ReportBox()
        let reporter = PlayerReporter(now: { 0 }, sink: { reports.items.append($0) })
        reporter.isVisible = true
        let controller = AudioController(
            output: GaplessAudioOutput(), fetcher: TrackFetcher(), serverBase: rig.server.baseURL,
            storeRoot: rig.root, reporter: reporter)

        await controller.handle(queueMessage(source: source, ids: ids))

        guard let json = reports.last else { XCTFail("no report"); return }
        guard let report = parsed(json) else { XCTFail("report not JSON"); return }
        guard let d = report["durationMs"] as? NSNumber else { XCTFail("no durationMs in report"); return }
        XCTAssertEqual(d.doubleValue, 500.0, accuracy: 0.5,
                       "duration must come from the file (22 050 frames / 44 100 Hz), not from any table")
    }

    // MARK: - b. next, seek, pause, stop

    func testNextAdvancesIndexAndReportFollows() async {
        let source = "src"
        let ids = ["a", "b"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs, 1: durationMs]) else { return }
        defer { rig.cleanup() }

        await rig.controller.handle(queueMessage(source: source, ids: ids))
        let before = rig.reports.items.count
        await rig.controller.handle(["type": "player", "op": "next"])

        XCTAssertEqual(rig.controller.state.index, 1, "next moved to index 1")
        XCTAssertEqual(rig.reports.items.count, before + 1, "one report for the next")
        guard let report = rig.reports.last.flatMap(parsed(_:)) else { XCTFail("report not JSON"); return }
        XCTAssertEqual(report["index"] as? Int, 1, "report index after next")
        XCTAssertEqual(rig.output.plays.count, 2, "next reschedules from the new index")
        guard let b = Store.fileURL(root: rig.root, source: source, id: "b"),
              rig.output.plays.count > 1, rig.output.plays[1].first == b else {
            XCTFail("next did not schedule track b first"); return
        }
    }

    func testNextAtTheEndOfTheQueueMovesNothingAndReportsNothing() async {
        let source = "src"
        let ids = ["a", "b"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs, 1: durationMs]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        await rig.controller.handle(["type": "player", "op": "next"])
        let before = rig.reports.items.count
        await rig.controller.handle(["type": "player", "op": "next"])
        XCTAssertEqual(rig.reports.items.count, before, "a no-op next must not restate the report")
        XCTAssertEqual(rig.controller.state.index, 1, "index stays at the last item")
    }

    func testSeekChangesPositionMsInTheReport() async {
        let source = "src"
        let ids = ["a"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        let before = rig.reports.items.count
        await rig.controller.handle(["type": "player", "op": "seek", "positionMs": 1_250.0])

        XCTAssertEqual(rig.controller.state.positionMs, 1_250.0, "state position after seek")
        XCTAssertEqual(rig.reports.items.count, before + 1, "one report for the seek")
        guard let report = rig.reports.last.flatMap(parsed(_:)) else { XCTFail("report not JSON"); return }
        guard let pos = report["positionMs"] as? NSNumber else { XCTFail("report carries no positionMs"); return }
        XCTAssertEqual(pos.doubleValue, 1_250.0, accuracy: 0.001, "report positionMs after seek")
    }

    func testPauseHoldsTheOutputInsteadOfStoppingIt() async {
        let source = "src"
        let ids = ["a"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        let before = rig.reports.items.count
        await rig.controller.handle(["type": "player", "op": "pause"])

        XCTAssertEqual(rig.controller.state.paused, true, "pause flips the state's paused flag")
        XCTAssertEqual(rig.output.pauseCalls, 1, "pause holds the audio output, played frame remembered")
        XCTAssertEqual(rig.output.stops, 0, "pause is not a stop: the place is kept, not lost")
        XCTAssertEqual(rig.reports.items.count, before + 1, "one report for the pause")
        guard let report = rig.reports.last.flatMap(parsed(_:)) else { XCTFail("report not JSON"); return }
        XCTAssertEqual(report["paused"] as? Bool, true, "report paused after pause")
    }

    /// S4 / PB-22, PB-23 — the preview holds the standing play while the clip plays (Android's
    /// `preview`: `controller.pause()`), and `preview-end` lets it go where it stood (Android's
    /// `previewEnd`: resume only where it was playing before). The clip's own sounding is the audio
    /// seam's later work; what is proven here is the hold and the let-go, and the report each answers.
    func testPreviewHoldsTheOutputAndPreviewEndLetsItGo() async {
        let source = "src"
        let ids = ["a"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        rig.output.resumeAnswersHeld = true
        let before = rig.reports.items.count

        await rig.controller.handle([
            "type": "player", "op": "preview",
            "track": ["source": source, "id": "clip", "duration_secs": 3],
            "positionMs": 1_000,
        ])
        XCTAssertEqual(rig.controller.state.preview?.track.id, "clip", "the stretch is held on the state")
        XCTAssertEqual(rig.output.pauseCalls, 1, "the standing play is held while the clip plays")
        XCTAssertEqual(rig.output.stops, 0, "a hold is not a stop: the place is kept")
        XCTAssertEqual(rig.reports.items.count, before + 1, "the preview answers with one report")
        guard let held = rig.reports.last.flatMap(parsed(_:)) else { XCTFail("report not JSON"); return }
        XCTAssertEqual(held["paused"] as? Bool, true, "the report says held while the clip plays")

        await rig.controller.handle(["type": "player", "op": "preview-end"])
        XCTAssertEqual(rig.controller.state.preview, nil, "preview-end takes the stretch away")
        XCTAssertEqual(rig.output.resumeCalls, 1, "the let-go resumes the held play")
        XCTAssertEqual(rig.reports.items.count, before + 2, "preview-end answers with one report")

        // The play that stood paused before the hold is not resumed by the let-go.
        await rig.controller.handle(["type": "player", "op": "pause"])
        let pausesBefore = rig.output.pauseCalls
        let resumesBefore = rig.output.resumeCalls
        await rig.controller.handle([
            "type": "player", "op": "preview",
            "track": ["source": source, "id": "clip", "duration_secs": 3],
            "positionMs": 0,
        ])
        await rig.controller.handle(["type": "player", "op": "preview-end"])
        XCTAssertEqual(rig.output.resumeCalls, resumesBefore, "nothing that stood playing is resumed")
        XCTAssertEqual(rig.output.pauseCalls, pausesBefore, "a hold of a held play does not pause again")
    }

    func testResumeAfterPauseContinuesFromTheHeldFrameWithoutRescheduling() async {
        let source = "src"
        let ids = ["a"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        rig.output.resumeAnswersHeld = true
        await rig.controller.handle(["type": "player", "op": "pause"])
        await rig.controller.handle(["type": "player", "op": "play"])

        XCTAssertEqual(rig.output.resumeCalls, 1, "play after pause resumes the held frame")
        XCTAssertEqual(rig.output.plays.count, 1, "a resume must not reschedule the queue: it continues")
        XCTAssertEqual(rig.controller.state.paused, false, "play clears the paused flag")
        guard let report = rig.reports.last.flatMap(parsed(_:)) else { XCTFail("report not JSON"); return }
        XCTAssertEqual(report["paused"] as? Bool, false, "the report agrees: playing again")
    }

    func testResumeWithNothingHeldStillSchedulesAfresh() async {
        let source = "src"
        let ids = ["a"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        // Nothing was paused, so the output holds no frame: resume() answers false and the
        // controller falls back to scheduling the queue from the current item.
        await rig.controller.handle(["type": "player", "op": "play"])

        XCTAssertEqual(rig.output.resumeCalls, 1, "the output was asked to resume")
        XCTAssertEqual(rig.output.plays.count, 2, "with nothing held, the queue is scheduled afresh")
    }

    func testSeekActsOnTheAudioNotOnlyTheReport() async {
        let source = "src"
        let ids = ["a"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        let before = rig.reports.items.count
        await rig.controller.handle(["type": "player", "op": "seek", "positionMs": 1_250.0])

        XCTAssertEqual(rig.controller.state.positionMs, 1_250.0, "state position after seek")
        XCTAssertEqual(rig.output.seeks, [1_250.0], "the output was told to move the audio to 1250 ms")
        XCTAssertEqual(rig.reports.items.count, before + 1, "one report for the seek")
        XCTAssertEqual(rig.output.plays.count, 1, "a seek re-schedules inside the output, not a new play")
        guard let report = rig.reports.last.flatMap(parsed(_:)) else { XCTFail("report not JSON"); return }
        guard let pos = report["positionMs"] as? NSNumber else { XCTFail("report carries no positionMs"); return }
        XCTAssertEqual(pos.doubleValue, 1_250.0, accuracy: 0.001, "report positionMs after seek")
    }

    func testStopClearsTheQueueAndStopsTheOutput() async {
        let source = "src"
        let ids = ["a", "b"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs, 1: durationMs]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        await rig.controller.handle(["type": "player", "op": "stop"])

        XCTAssertEqual(rig.controller.state, PlayerState(), "stop leaves the bare state")
        XCTAssertTrue(rig.output.stops >= 1, "stop stops the output")
        guard let report = rig.reports.last.flatMap(parsed(_:)) else { XCTFail("report not JSON"); return }
        XCTAssertEqual(report["index"] as? Int, -1, "report index after stop")
        guard let queue = report["queue"] as? [[String: Any]] else { XCTFail("report carries no queue"); return }
        XCTAssertEqual(queue.count, 0, "report queue is empty after stop")
        guard report["durationMs"] == nil else { XCTFail("a stopped player reports no duration"); return }
    }

    // MARK: - c. the fetch failure

    func testFetchFailureReportsErrorAndDoesNotClaimPlaying() async {
        let source = "src"
        // "a" exists on the server; "missing" answers 404.
        let (bodies, durationMs) = makeBodies(source: source, ids: ["a"])
        guard bodies.count == 1, let rig = makeRig(bodies: bodies, durations: [0: durationMs]) else { return }
        defer { rig.cleanup() }

        // S0: the item that PLAYS is the one whose fetch decides whether the play starts. A 404 on a
        // later item is not a play that did not start — the sound is already going by then — so this
        // fixture asks for the missing track first.
        await rig.controller.handle(queueMessage(source: source, ids: ["missing"]))

        guard let json = rig.reports.last else { XCTFail("no report after failed fetch"); return }
        guard let report = parsed(json) else { XCTFail("report not JSON"); return }
        guard let error = report["error"] as? String else {
            XCTFail("a failed fetch must carry the error text, got \(type(of: report["error"]))"); return
        }
        XCTAssertTrue(error.contains("missing"), "the error names the track that failed: \(error)")
        XCTAssertEqual(report["paused"] as? Bool, true, "a failed fetch does not claim the item plays")
        XCTAssertEqual(rig.output.plays.count, 0, "nothing is scheduled when a fetch fails")
        guard let missing = Store.fileURL(root: rig.root, source: source, id: "missing") else {
            XCTFail("store refused the path"); return
        }
        XCTAssertEqual(FileManager.default.fileExists(atPath: missing.path), false,
                       "the 404 track must not leave a file posing as fetched")
    }

    // MARK: - d. removing the playing item

    func testRemovePlayingItemStartsWhateverIsNowAtThatIndexAndReportsIt() async {
        let source = "src"
        let ids = ["a", "b", "c"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs, 1: durationMs, 2: durationMs]) else { return }
        defer { rig.cleanup() }

        await rig.controller.handle(queueMessage(source: source, ids: ids))
        XCTAssertEqual(rig.controller.state.index, 0, "queue starts at index 0")
        await rig.controller.handle(["type": "player", "op": "remove", "index": 0])

        // PlayerOps' decided behaviour: the item now at that place starts, at its start.
        XCTAssertEqual(rig.controller.state.index, 0, "the item now at the removed place is playing")
        XCTAssertEqual(rig.controller.state.queue.map { $0.id }, ["b", "c"], "the queue lost a")
        XCTAssertEqual(rig.controller.state.positionMs, 0, "the new current starts at 0")
        XCTAssertEqual(rig.output.plays.count, 2, "remove reschedules")
        guard let b = Store.fileURL(root: rig.root, source: source, id: "b"),
              rig.output.plays.count > 1, rig.output.plays[1].first == b else {
            XCTFail("remove did not schedule b at the removed place"); return
        }
        guard let report = rig.reports.last.flatMap(parsed(_:)) else { XCTFail("report not JSON"); return }
        XCTAssertEqual(report["index"] as? Int, 0, "the report agrees: index 0")
        guard let queue = report["queue"] as? [[String: Any]] else { XCTFail("report carries no queue"); return }
        XCTAssertEqual(queue.map { $0["id"] as? String }, ["b", "c"], "the report's queue lost a")
    }

    func testRemoveLastPlayingItemLandsOnNewLast() async {
        let source = "src"
        let ids = ["a", "b"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs, 1: durationMs]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        await rig.controller.handle(["type": "player", "op": "next"])
        await rig.controller.handle(["type": "player", "op": "remove", "index": 1])

        XCTAssertEqual(rig.controller.state.index, 0, "removing the last playing lands on the new last")
        guard let report = rig.reports.last.flatMap(parsed(_:)) else { XCTFail("report not JSON"); return }
        XCTAssertEqual(report["index"] as? Int, 0, "the report agrees")
        XCTAssertEqual(rig.output.plays.last?.map { $0.lastPathComponent }, ["a"],
                       "only the remaining item is scheduled (Store's layout carries no extension)")
    }

    // MARK: - e. an op this machine does not own

    func testNonPlayerMessageIsIgnoredWithoutReportOrAudio() async {
        let (bodies, durationMs) = makeBodies(source: "src", ids: ["a"])
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(["type": "prefs", "op": "set"])
        // (`sleep` was an unknown op when this test was written; in S3 it is one of the six, so
        // an op the machine still does not own stands in for it.)
        await rig.controller.handle(["type": "player", "op": "volume"])
        XCTAssertEqual(rig.reports.items.count, 0, "ignored messages say nothing")
        XCTAssertEqual(rig.output.plays.count, 0, "ignored messages touch no audio")
        XCTAssertEqual(rig.controller.state, PlayerState(), "ignored messages move nothing")
    }

    // MARK: - f. regressions: the output's indices are SLICE indices

    /// The output is handed `queue[index...]`, so inside the output the current item is slice
    /// index 0 — on a 2-track queue after `next` the real output holds ONE url, and the old
    /// queue-index query answered nil (or, worse, the wrong track's duration). The real output
    /// must answer the new current item's duration from the file after a `next`.
    func testRealOutputReportsTheNewCurrentTrackDurationAfterNext() async {
        let source = "src"
        // 22 050 frames @ 44 100 Hz = 500 ms; 11 025 frames = 250 ms — deliberately different,
        // so a stale or wrong-index duration cannot pass by coincidence.
        let dir = makeTempDir("realdur")
        var bodies: [String: Data] = [:]
        let specs: [(id: String, frames: Int64, ms: Double)] =
            [("long", 22_050, 500.0), ("short", 11_025, 250.0)]
        for spec in specs {
            let url = dir.appendingPathComponent(spec.id + ".wav")
            guard writeSweepWav(at: url, sampleRate: 44_100.0, frames: spec.frames) else {
                XCTFail("wav write failed for \(spec.id)"); return
            }
            guard let data = try? Data(contentsOf: url) else {
                XCTFail("wav read failed for \(spec.id)"); return
            }
            bodies["/api/file/\(source)/\(spec.id)"] = data
        }
        guard let server = LoopbackHTTPServer(bodies: bodies), server.start() else {
            XCTFail("loopback server did not start"); return
        }
        defer { server.stop() }
        let root = makeTempDir("store")
        let reports = ReportBox()
        let reporter = PlayerReporter(now: { 0 }, sink: { reports.items.append($0) })
        reporter.isVisible = true
        let controller = AudioController(
            output: GaplessAudioOutput(), fetcher: TrackFetcher(), serverBase: server.baseURL,
            storeRoot: root, reporter: reporter)

        await controller.handle(queueMessage(source: source, ids: ["long", "short"]))
        guard let first = reports.last.flatMap(parsed(_:)),
              let d0 = first["durationMs"] as? NSNumber else {
            XCTFail("first report carries no durationMs"); return
        }
        XCTAssertEqual(d0.doubleValue, 500.0, accuracy: 0.5, "track one's duration")

        await controller.handle(["type": "player", "op": "next"])
        XCTAssertEqual(controller.state.index, 1, "next moved to the second track")
        guard let second = reports.last.flatMap(parsed(_:)),
              let d1 = second["durationMs"] as? NSNumber else {
            XCTFail("report after next carries no durationMs"); return
        }
        XCTAssertEqual(d1.doubleValue, 250.0, accuracy: 0.5,
                       "after next the report must carry the SECOND track's duration from the file")
    }

    /// A queue that arrives paused (or `next` while paused) schedules the audio but must not
    /// sound: the report says `paused: true` and the output was asked to hold, not play.
    func testQueueWithPlayFalseSchedulesButDoesNotSound() async {
        let source = "src"
        let (bodies, durationMs) = makeBodies(source: source, ids: ["a"])
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs]) else { return }
        defer { rig.cleanup() }
        var message = queueMessage(source: source, ids: ["a"])
        message["play"] = false
        await rig.controller.handle(message)

        XCTAssertEqual(rig.output.plays.count, 1, "the queue is scheduled")
        XCTAssertEqual(rig.output.pauseCalls, 1, "the output was asked to hold the schedule")
        XCTAssertEqual(rig.controller.state.paused, true, "the state says paused")
        guard let report = rig.reports.last.flatMap(parsed(_:)) else { XCTFail("no report"); return }
        XCTAssertEqual(report["paused"] as? Bool, true, "the report agrees: not sounding")
    }

    /// `next` while paused keeps the pause: the new item is scheduled but held, and the report
    /// still says paused — it must not start sounding.
    func testNextWhilePausedSchedulesTheNewItemButKeepsItHeld() async {
        let source = "src"
        let (bodies, durationMs) = makeBodies(source: source, ids: ["a", "b"])
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ["a", "b"]))
        await rig.controller.handle(["type": "player", "op": "pause"])
        XCTAssertEqual(rig.output.pauseCalls, 1, "pause held the first item")
        await rig.controller.handle(["type": "player", "op": "next"])

        XCTAssertEqual(rig.controller.state.index, 1, "next moved on")
        XCTAssertEqual(rig.output.plays.count, 2, "the new item was scheduled")
        XCTAssertEqual(rig.output.pauseCalls, 2, "and held, not played")
        XCTAssertEqual(rig.controller.state.paused, true, "still paused")
        guard let report = rig.reports.last.flatMap(parsed(_:)) else { XCTFail("no report"); return }
        XCTAssertEqual(report["paused"] as? Bool, true, "the report agrees: still paused")
    }

    /// Removing a NON-playing track must not restart the playing one: only the report follows.
    func testRemoveOfANonPlayingTrackDoesNotRestartTheAudio() async {
        let source = "src"
        let (bodies, durationMs) = makeBodies(source: source, ids: ["a", "b", "c"])
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ["a", "b", "c"]))
        let playsBefore = rig.output.plays.count
        await rig.controller.handle(["type": "player", "op": "remove", "index": 2])

        XCTAssertEqual(rig.controller.state.index, 0, "the playing item stays current")
        XCTAssertEqual(rig.controller.state.queue.map { $0.id }, ["a", "b"], "c left the queue")
        XCTAssertEqual(rig.output.plays.count, playsBefore,
                       "no reschedule: the very file keeps playing")
        XCTAssertEqual(rig.reports.items.count, 2, "only the report followed")
    }

    /// A failing fetch while a track was already playing must stop the old audio BEFORE the
    /// error is reported: a report claiming `paused: true` over sound still playing is a lie.
    func testFetchFailureWhilePlayingStopsTheAudioBeforeReportingTheError() async {
        let source = "src"
        let (bodies, durationMs) = makeBodies(source: source, ids: ["a"])
        guard bodies.count == 1, let rig = makeRig(bodies: bodies, durations: [0: durationMs]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ["a"]))
        XCTAssertEqual(rig.output.plays.count, 1, "the first track plays")
        XCTAssertEqual(rig.output.stops, 0, "nothing stopped yet")

        // "a" is stored, so it plays again; and a SECOND queue whose playing item is "missing"
        // (404) must stop the sound already going BEFORE it reports the error — the same invariant,
        // reached through the item that plays rather than through a tail item (S0).
        await rig.controller.handle(queueMessage(source: source, ids: ["missing"]))

        XCTAssertEqual(rig.output.stops, 1, "the failing queue stopped the playing track")
        XCTAssertEqual(rig.output.plays.count, 1, "nothing new was scheduled")
        XCTAssertEqual(rig.controller.state.paused, true, "the state says paused")
        guard let report = rig.reports.last.flatMap(parsed(_:)) else { XCTFail("no report"); return }
        guard let error = report["error"] as? String else { XCTFail("report carries no error"); return }
        XCTAssertTrue(error.contains("missing"), "the error names the failed track: \(error)")
        XCTAssertEqual(report["paused"] as? Bool, true, "the report agrees: not sounding")
    }

    // MARK: - g. s0: the prefetch loop survives a failure

    /// b is not on the server (404): its prefetch fails and returns a message, the loop moves past
    /// it, and c still reaches the output. A prefetch failure is not a play that did not start —
    /// the play already started — so it is not reported to the page and must not wedge the loop.
    func testAPrefetchFailureDoesNotWedgeTheQueue() async {
        let source = "src"
        let (bodies, durationMs) = makeBodies(source: source, ids: ["a", "c"])
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ["a", "b", "c"]))

        let first = await rig.controller.prefetch(1)
        guard first != nil else {
            XCTFail("the failed fetch must return a message, got nil")
            return
        }
        XCTAssertEqual(rig.controller.nextToPrefetch(), 2, "the loop moved past the failure")
        let second = await rig.controller.prefetch(2)
        XCTAssertNil(second, "the good item fetches and appends")
        XCTAssertEqual(rig.output.appends.count, 1, "only the good item reached the output")
    }

    /// The review's blocker: the prefetch must follow the queue when it shifts. The owed-tail is
    /// derived from the output's own schedule at every ask, so an `add` or a `remove` of a
    /// NON-playing item — which moves every index but moves no file — cannot make the loop offer
    /// a track twice (the old index set re-appended `c`) or skip one (it silently dropped `c`
    /// after a removal).
    func testThePrefetchFollowsTheQueueWhenItShifts() async {
        let source = "src"
        let (bodies, durationMs) = makeBodies(source: source, ids: ["a", "b", "c"])
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs, 1: durationMs, 2: durationMs]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ["a", "b", "c"]))
        XCTAssertEqual(rig.controller.nextToPrefetch(), 1, "the tail starts at b")
        let bAppend = await rig.controller.prefetch(1)
        XCTAssertNil(bAppend, "b appended")

        // The page inserts x at the top: every index shifts, no file does.
        await rig.controller.handle(["type": "player", "op": "add", "at": 0,
                                     "tracks": [["source": source, "id": "x"]]])
        XCTAssertEqual(rig.controller.state.index, 1, "the playing item moved with the insert")
        XCTAssertEqual(rig.controller.nextToPrefetch(), 3,
                       "the next owed item is c, at its new place — b stays covered by its file")
        let cAppend = await rig.controller.prefetch(3)
        XCTAssertNil(cAppend, "c appended once")
        XCTAssertEqual(rig.output.appends.count, 2, "two appends for two tracks, no duplicates")
        let names = rig.output.appends.flatMap { $0.map { $0.lastPathComponent } }
        XCTAssertEqual(names, ["b", "c"], "and in queue order")

        // Removing a queued item that was already fetched leaves no hole: the tail stays covered.
        await rig.controller.handle(["type": "player", "op": "remove", "index": 2])
        XCTAssertNil(rig.controller.nextToPrefetch(), "nothing is owed after the removal")
    }

    /// A track held twice in the queue needs one scheduled copy per place: the derivation counts
    /// OCCURRENCES, so the second place is appended too — and the item that plays now never
    /// covers a later place (a queue that returns to its first track at the end).
    func testThePrefetchCoversATrackHeldTwiceAndAQueueThatReturns() async {
        let source = "src"
        let (bodies, durationMs) = makeBodies(source: source, ids: ["a", "b"])
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs, 1: durationMs]) else { return }
        defer { rig.cleanup() }

        // [a, b, b]: the second b is a second place, not a covered one — the old `contains` guard
        // absorbed it, which left the loop asking for the same place forever.
        await rig.controller.handle(queueMessage(source: source, ids: ["a", "b", "b"]))
        XCTAssertEqual(rig.controller.nextToPrefetch(), 1, "the tail starts at the first b")
        let first = await rig.controller.prefetch(1)
        XCTAssertNil(first, "the first b appended")
        XCTAssertEqual(rig.controller.nextToPrefetch(), 2, "the second place is still owed")
        let second = await rig.controller.prefetch(2)
        XCTAssertNil(second, "and it is appended too, not absorbed by the first")
        XCTAssertNil(rig.controller.nextToPrefetch(), "the loop ends")
        XCTAssertEqual(rig.output.appends.count, 2, "two places, two copies")

        // [a, b, a]: the item that plays is never a spare copy for the queue's return to it.
        await rig.controller.handle(queueMessage(source: source, ids: ["a", "b", "a"]))
        let one = await rig.controller.prefetch(1)
        XCTAssertNil(one, "b appended")
        XCTAssertEqual(rig.controller.nextToPrefetch(), 2,
                       "the return to a is owed: what plays now covers no later place")
        let two = await rig.controller.prefetch(2)
        XCTAssertNil(two, "a's file is already in the store, so it is appended without a fetch")
        XCTAssertNil(rig.controller.nextToPrefetch(), "the loop ends")
        XCTAssertEqual(rig.output.appends.count, 2, "one copy per place here too")
    }

    /// After a track boundary the playing slice is no longer the schedule's first: its own copy
    /// stays scheduled, so the derivation must consume every slice up to and including it —
    /// otherwise the queue's next place is absorbed by the playing slice and never appended.
    func testAfterABoundaryTheQueuesNextPlaceIsStillOwed() async {
        let source = "src"
        let (bodies, durationMs) = makeBodies(source: source, ids: ["a", "b"])
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs, 1: durationMs]) else { return }
        defer { rig.cleanup() }

        // [a, b, b]: the first b is appended for place 1; place 2 is NOT prefetched yet.
        await rig.controller.handle(queueMessage(source: source, ids: ["a", "b", "b"]))
        XCTAssertEqual(rig.controller.nextToPrefetch(), 1, "the tail starts at the first b")
        let first = await rig.controller.prefetch(1)
        XCTAssertNil(first, "the first b appended")

        // The boundary moves the playing slice past the schedule's first without touching `urls`.
        await rig.controller.finish(epoch: 0, sliceIndex: 0)
        XCTAssertEqual(rig.controller.state.index, 1, "the boundary moved to item 1")

        XCTAssertEqual(rig.controller.nextToPrefetch(), 2,
                       "the second b is still owed after the boundary")
        let second = await rig.controller.prefetch(2)
        XCTAssertNil(second, "and it is appended, not absorbed by the playing slice")
        XCTAssertNil(rig.controller.nextToPrefetch(), "the loop ends")
        XCTAssertEqual(rig.output.appends.count, 2, "one copy per place")
    }

    /// A cancellation is a pause in the world, not a verdict on the track: it comes back as a
    /// reason but leaves nothing remembered, so the next ask tries the track again. A real
    /// failure (a 404) is remembered by identity, and that is what ends the loop.
    func testACancellationLeavesTheTrackOffered() async {
        let root = makeTempDir("cancel")
        defer { try? FileManager.default.removeItem(at: root) }
        // "a" is already in the store, so the queue op needs no network for the item that plays.
        if let url = Store.fileURL(root: root, source: "src", id: "a") {
            try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(),
                                                     withIntermediateDirectories: true)
            FileManager.default.createFile(atPath: url.path, contents: Data([0, 0, 0, 0]))
            // D5: the seed models a FINISHED download, so it records its total (4 bytes).
            try? Store.recordComplete(root: root, source: "src", id: "a", total: 4)
        }
        let fetcher = ScriptedFetcher()
        fetcher.answers["src/b"] = .failure(CancellationError())
        let reports = ReportBox()
        let reporter = PlayerReporter(now: { 0 }, sink: { reports.items.append($0) })
        reporter.isVisible = true
        let output = FakeOutput()
        let base = URL(string: "http://127.0.0.1:9") ?? URL(fileURLWithPath: "/dev/null")
        let controller = AudioController(output: output, fetcher: fetcher, serverBase: base,
                                         storeRoot: root, reporter: reporter)
        await controller.handle(["type": "player", "op": "queue", "play": true,
                                 "tracks": [["source": "src", "id": "a"],
                                            ["source": "src", "id": "b"]]])

        XCTAssertEqual(controller.nextToPrefetch(), 1, "the tail is offered")
        let cancelled = await controller.prefetch(1)
        XCTAssertEqual(cancelled, "cancelled", "the cancellation is the caller's reason, not a mark")
        XCTAssertEqual(fetcher.asked, ["src/b"], "asked once")

        // Offered again after the cancellation — this time the answer is a real failure, and
        // THAT is what stops the loop.
        fetcher.answers["src/b"] = .failure(TrackFetchError.badStatus(404))
        XCTAssertEqual(controller.nextToPrefetch(), 1, "still offered after a cancellation")
        let failed = await controller.prefetch(1)
        XCTAssertNotNil(failed, "the real failure is a reason too")
        XCTAssertNil(controller.nextToPrefetch(), "and now the track is given up: the loop ends")
    }

    /// The review's other ask: the real append, not only the fake. It grows the standing schedule
    /// without replacing it — the generation stands, so a boundary from an appended segment is
    /// still accepted — and a bad file or an empty schedule changes nothing.
    func testTheRealAppendGrowsTheScheduleWithoutReplacingIt() {
        let dir = makeTempDir("realappend")
        defer { try? FileManager.default.removeItem(at: dir) }
        let a = dir.appendingPathComponent("a.wav")
        let b = dir.appendingPathComponent("b.wav")
        guard writeSweepWav(at: a, sampleRate: 44_100.0, frames: 22_050),
              writeSweepWav(at: b, sampleRate: 44_100.0, frames: 44_100) else {
            XCTFail("wav fixtures failed"); return
        }
        let player = GaplessQueuePlayer()
        guard player.play(urls: [a]) == nil else { XCTFail("play refused a real file"); return }
        defer { player.stop() }
        let epochBefore = player.scheduleEpoch

        XCTAssertNil(player.append(urls: [b]), "the append succeeded")
        XCTAssertEqual(player.scheduleEpoch, epochBefore,
                       "appending does not replace the schedule, so the generation stands")
        XCTAssertTrue(player.acceptsBoundary(epoch: epochBefore),
                      "a boundary from an appended segment is still the standing one")

        // The queue grew: the second item's length is what the output now answers for it.
        let output = GaplessAudioOutput()
        defer { output.stop() }
        guard output.play(urls: [a]) == nil else { XCTFail("the adapter refused a real file"); return }
        XCTAssertEqual(output.scheduledURLs(), [a], "the schedule is what was played")
        XCTAssertNil(output.append(urls: [b]))
        XCTAssertEqual(output.scheduledURLs(), [a, b], "and what was appended")
        output.movedToItem(1)
        XCTAssertEqual(output.currentDurationMs() ?? 0, 1_000, accuracy: 1.0,
                       "the appended item's duration comes from its own file")

        // A file that cannot open changes nothing, and nothing to append to is refused.
        let missing = dir.appendingPathComponent("nope.wav")
        XCTAssertNotNil(player.append(urls: [missing]), "an unreadable file is a failure")
        XCTAssertNil(player.append(urls: [b]),
                     "and the failed append left the schedule alone, so the good file still joins")
        XCTAssertEqual(output.scheduledURLs(), [a, b],
                       "the adapter's own list grew by exactly what it took")
        let stopped = GaplessQueuePlayer()
        XCTAssertNotNil(stopped.append(urls: [a]), "nothing scheduled: nothing to append to")
    }

    // MARK: - S3: the six ops at the track boundary

    /// Repeat all at the last item's boundary (Repeat.kt): the crate's next round is appended
    /// onto the queue and the first of the round plays — the play does not stop at the end.
    func testRepeatAllWrapsTheQueueIntoItsNextRoundAtTheLastItemsBoundary() async {
        let source = "testsrc"
        let ids = ["track-one", "track-two"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs, 1: durationMs]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        await rig.controller.finish(epoch: 0, sliceIndex: 0)
        XCTAssertEqual(rig.controller.state.index, 1, "the play reached the last item")
        await rig.controller.handle(["type": "player", "op": "repeat", "mode": "all"])

        await rig.controller.finish(epoch: 0, sliceIndex: 1)

        XCTAssertEqual(rig.controller.state.queue.map(\.id), ["track-one", "track-two", "track-one", "track-two"],
                       "the next round was appended onto the queue")
        XCTAssertEqual(rig.controller.state.index, 2, "the first of the round plays")
        XCTAssertFalse(rig.controller.state.paused, "repeat all does not stop the play")
        XCTAssertEqual(rig.output.plays.count, 2,
                       "the playing item changed, so the schedule was rebuilt from it")
        guard let raw = rig.reports.last, let report = parsed(raw) else {
            XCTFail("no report after the wrap"); return
        }
        XCTAssertEqual(report["index"] as? Int, 2, "the page hears the round's first item")
        XCTAssertEqual(report["repeat"] as? String, "all", "and repeat's own fact rides the report")
    }

    /// Sleep (Sleep.kt): the end-of-track half pauses at the boundary itself; the at_ms half is
    /// the injected clock's — not yet due, the play goes on; due, the sound holds where it is.
    func testSleepFiresByTheInjectedClockAndAtTheTracksEnd() async {
        let source = "testsrc"
        let ids = ["track-one", "track-two"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)

        // endOfTrack: the boundary is the answer, whatever the clock says.
        guard let endRig = makeRig(bodies: bodies, durations: [0: durationMs, 1: durationMs],
                                   nowMs: { 0 }) else { return }
        defer { endRig.cleanup() }
        await endRig.controller.handle(queueMessage(source: source, ids: ids))
        await endRig.controller.handle(["type": "player", "op": "sleep", "endOfTrack": true])
        await endRig.controller.finish(epoch: 0, sliceIndex: 0)
        XCTAssertEqual(endRig.controller.state.index, 0, "the play did not move on")
        XCTAssertTrue(endRig.controller.state.paused, "the sound held where it was")
        XCTAssertEqual(endRig.output.pauseCalls, 1, "the output was paused, not stopped")
        XCTAssertEqual(endRig.output.plays.count, 1, "nothing was re-scheduled")
        XCTAssertNil(endRig.controller.state.sleep, "the end-of-track fire spent the timer (Sleep.kt: firing clears)")
        guard let endReport = endRig.reports.last.flatMap(parsed(_:)) else {
            XCTFail("no report after the end-of-track fire"); return
        }
        guard endReport["sleep"] is NSNull else { XCTFail("the report must carry the spent timer as sleep: null"); return }

        // at_ms not yet due (injected clock says 0, timer says 1 000): the boundary advances as ever.
        guard let earlyRig = makeRig(bodies: bodies, durations: [0: durationMs, 1: durationMs],
                                     nowMs: { 0 }) else { return }
        defer { earlyRig.cleanup() }
        await earlyRig.controller.handle(queueMessage(source: source, ids: ids))
        await earlyRig.controller.handle(["type": "player", "op": "sleep", "atMs": 1_000])
        await earlyRig.controller.finish(epoch: 0, sliceIndex: 0)
        XCTAssertEqual(earlyRig.controller.state.index, 1, "not due: the play went on")
        XCTAssertFalse(earlyRig.controller.state.paused, "and it still sounds")
        XCTAssertNotNil(earlyRig.controller.state.sleep, "not due: the timer stands")

        // at_ms due (clock 2 000 past 1 000): the boundary pauses instead of advancing.
        guard let dueRig = makeRig(bodies: bodies, durations: [0: durationMs, 1: durationMs],
                                   nowMs: { 2_000 }) else { return }
        defer { dueRig.cleanup() }
        await dueRig.controller.handle(queueMessage(source: source, ids: ids))
        await dueRig.controller.handle(["type": "player", "op": "sleep", "atMs": 1_000])
        await dueRig.controller.finish(epoch: 0, sliceIndex: 0)
        XCTAssertEqual(dueRig.controller.state.index, 0, "the play did not move on")
        XCTAssertTrue(dueRig.controller.state.paused, "the timer paused the play")
        XCTAssertNil(dueRig.controller.state.sleep, "the at_ms fire spent the timer (Sleep.kt: firing clears)")
        guard let raw = dueRig.reports.last, let report = parsed(raw) else {
            XCTFail("no report after the sleep fired"); return
        }
        XCTAssertEqual(report["paused"] as? Bool, true, "the page hears the pause")
        guard report["sleep"] is NSNull else { XCTFail("the report must carry the spent timer as sleep: null"); return }
    }

    /// Sleep running out while the play already stands paused: the timer is spent either way —
    /// ONLY the clear and one report (so the page sees sleep: null), never an un-pause.
    func testSleepWhileAlreadyPausedClearsTheTimerAndReportsWithoutUnpausing() async {
        let source = "testsrc"
        let ids = ["track-one", "track-two"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs, 1: durationMs],
                                nowMs: { 2_000 }) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        // The baseline BEFORE the pause: the pause itself reports, and so does the sleep op's
        // answer (Sleep.kt: setting a timer answers even while paused) — counting from after
        // the pause would hide the answer from the exact count.
        let reportsBefore = rig.reports.items.count
        await rig.controller.handle(["type": "player", "op": "pause"])
        let pauseCallsBefore = rig.output.pauseCalls
        await rig.controller.handle(["type": "player", "op": "sleep", "atMs": 1_000])
        await rig.controller.finish(epoch: 0, sliceIndex: 0)

        XCTAssertNil(rig.controller.state.sleep,
                     "the spent timer was cleared even though the play already stood paused")
        XCTAssertTrue(rig.controller.state.paused, "still paused — clearing is not an un-pause")
        XCTAssertEqual(rig.controller.state.index, 0, "the boundary did not advance")
        XCTAssertEqual(rig.output.pauseCalls, pauseCallsBefore, "no second pause was asked")
        XCTAssertEqual(rig.reports.items.count, reportsBefore + 3,
                       "pause + sleep set + boundary clear: three exact reports")
        guard let report = rig.reports.last.flatMap(parsed(_:)) else {
            XCTFail("no report after the spent timer"); return
        }
        guard report["sleep"] is NSNull else { XCTFail("the report must carry sleep as null"); return }
    }

    /// Autoplay (Autoplay.kt) at a boundary: when it is due (fewer than its three tracks ahead),
    /// its batch is picked from the device's kept document (`picksFromKept`) and appended — the
    /// stored file onto the standing schedule's tail, the track onto the queue — and the play
    /// continues into it instead of stopping at what was the last item.
    func testAutoplayFillsItsTailFromTheKeptStoreWhenItIsDue() async {
        let source = "testsrc"
        let ids = ["track-one"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        // The kept store over its own throwaway root; the track's FILE must be in the controller's
        // store root, which the rig makes — so the store is kept, then the rig, then the wav.
        let keptStore = KeptStore(storeRoot: makeTempDir("kept"))
        XCTAssertTrue(keptStore.set(kind: "track", source: source, id: "kept-one", name: "kept one",
                                    on: true, account: nil), "the kept track was kept")
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs],
                                kept: keptStore, nowMs: { 0 }) else { return }
        defer { rig.cleanup() }
        // The kept track's file is on the device, at Store's own layout.
        guard let keptURL = Store.fileURL(root: rig.root, source: source, id: "kept-one") else {
            XCTFail("store refused the kept track's path"); return
        }
        try? FileManager.default.createDirectory(at: keptURL.deletingLastPathComponent(),
                                                 withIntermediateDirectories: true)
        guard writeSweepWav(at: keptURL, sampleRate: 44100.0, frames: 22_050) else {
            XCTFail("the kept track's wav write failed"); return
        }
        // D5: the seed models a finished download, so it records its own byte total.
        let keptSize = (try? FileManager.default.attributesOfItem(atPath: keptURL.path)[.size] as? Int64) ?? 0
        try? Store.recordComplete(root: rig.root, source: source, id: "kept-one", total: keptSize)

        await rig.controller.handle(queueMessage(source: source, ids: ids))
        await rig.controller.handle(["type": "player", "op": "autoplay", "mode": "similar"])
        await rig.controller.finish(epoch: 0, sliceIndex: 0)

        XCTAssertEqual(rig.controller.state.queue.map(\.id), ["track-one", "kept-one"],
                       "the kept track was appended onto the queue")
        XCTAssertEqual(rig.controller.state.queue.map(\.lane), [nil, "autoplay"],
                       "the pick carries the autoplay lane, so a later drop and the crate's reads find it")
        XCTAssertEqual(rig.controller.state.index, 1, "the play continued into it")
        XCTAssertFalse(rig.controller.state.paused, "the fill does not pause the play")
        guard let appended = rig.output.appends.last?.first else {
            XCTFail("nothing was appended onto the schedule"); return
        }
        XCTAssertEqual(appended, keptURL, "the appended file is the kept track's own")
        guard let raw = rig.reports.last, let report = parsed(raw) else {
            XCTFail("no report after the fill"); return
        }
        XCTAssertEqual(report["index"] as? Int, 1, "the page hears the filled track")
    }

    /// Radio (Radio.kt) at a boundary: its insert is picked from the kept document and lands after
    /// the playing track — carrying the radio lane, so a later radio-off drop and the crate's own
    /// reads (`radioPlace`'s lanes) tell it from the queue's own tracks.
    func testRadioInsertsCarryTheRadioLane() async {
        guard let rig = makeKeptFillRig(pickId: "radio-one", withFile: true) else { return }
        defer { rig.cleanup() }
        let source = "testsrc"
        await rig.controller.handle(queueMessage(source: source, ids: ["track-one"]))
        await rig.controller.handle(["type": "player", "op": "radio", "on": true])
        await rig.controller.finish(epoch: 0, sliceIndex: 0)

        XCTAssertEqual(rig.controller.state.queue.map(\.id), ["track-one", "radio-one"],
                       "the kept track was inserted as radio's pick")
        XCTAssertEqual(rig.controller.state.queue.map(\.lane), [nil, "radio"],
                       "the insert carries the radio lane")
        XCTAssertTrue(rig.controller.state.radioOn, "radio stayed on")
    }

    /// Autoplay stop after a fill: the pick the app itself inserted must leave the queue — the
    /// lane the fill stamped it with is what the drop reads (Radio.kt's dropAhead, Autoplay.set).
    func testAutoplayStopDropsThePicksTheAppInsertedIntoTheQueue() async {
        // Two own tracks, so the boundary leaves the play on track-two and the pick (at the tail)
        // is still to come — exactly what the drop takes.
        guard let rig = makeKeptFillRig(pickId: "kept-one", withFile: true,
                                        queuedIds: ["track-one", "track-two"]) else { return }
        defer { rig.cleanup() }
        let source = "testsrc"
        await rig.controller.handle(queueMessage(source: source, ids: ["track-one", "track-two"]))
        await rig.controller.handle(["type": "player", "op": "autoplay", "mode": "similar"])
        await rig.controller.finish(epoch: 0, sliceIndex: 0)
        XCTAssertEqual(rig.controller.state.queue.map(\.id), ["track-one", "track-two", "kept-one"],
                       "the fill landed first")
        XCTAssertEqual(rig.controller.state.index, 1, "the play is on track-two, the pick still to come")

        await rig.controller.handle(["type": "player", "op": "autoplay", "mode": "stop"])

        XCTAssertNil(rig.controller.state.autoplay, "autoplay is off")
        XCTAssertEqual(rig.controller.state.queue.map(\.id), ["track-one", "track-two"],
                       "the app-inserted pick left the queue with the lane it carries")
    }

    /// A lane's tracks that were already prefetched onto the standing schedule, then dropped by
    /// their op (skip_favourites), must stop being scheduled: `movedToItem` would otherwise land
    /// the boundary on the dropped track instead of the queue's real next one.
    func testADroppedLaneInThePrefetchedTailPlaysTheRightNextTrack() async {
        let source = "src"
        let ids = ["a", "b", "r1", "c"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies,
                                durations: [0: durationMs, 1: durationMs, 2: durationMs, 3: durationMs]) else { return }
        defer { rig.cleanup() }
        var message = queueMessage(source: source, ids: ids)
        if var tracks = message["tracks"] as? [[String: Any]], tracks.indices.contains(2) {
            tracks[2]["lane"] = "radio"
            message["tracks"] = tracks
        }
        await rig.controller.handle(message)
        for index in 1...3 {
            let failure = await rig.controller.prefetch(index)
            XCTAssertNil(failure, "track \(index) prefetched: \(failure ?? "")")
        }
        XCTAssertEqual(rig.output.scheduledURLs().count, 4, "the whole queue was scheduled")

        // skip_favourites on: the radio insert still to come goes from the state…
        await rig.controller.handle(["type": "player", "op": "skip_favourites", "on": true])
        XCTAssertEqual(rig.controller.state.queue.map(\.id), ["a", "b", "c"], "the insert left the queue")

        // …and the audio follows: the boundary walks b, then c — never the dropped r1.
        await rig.controller.finish(epoch: 0, sliceIndex: 0)
        await rig.controller.finish(epoch: 0, sliceIndex: 0)
        XCTAssertEqual(rig.controller.state.index, 2, "the play walked on to c, the right next track")
        XCTAssertEqual(rig.controller.state.queue.map(\.id), ["a", "b", "c"])
        let scheduled = rig.output.scheduledURLs().map { $0.lastPathComponent }
        XCTAssertFalse(scheduled.contains("r1"), "the dropped insert is no longer scheduled: \(scheduled)")
        XCTAssertFalse(scheduled.contains("a"), "the finished slice went with the re-schedule: \(scheduled)")
        guard let report = rig.reports.last.flatMap(parsed(_:)) else {
            XCTFail("no report after the boundary"); return
        }
        XCTAssertEqual(report["index"] as? Int, 2, "the page hears c")
    }

    /// A pick whose file is not on the device joins NEITHER the queue NOR the schedule: the old
    /// append put it in the state unconditionally and onto the output only when the file existed,
    /// which left `state.queue` and the standing schedule out of step at the tail.
    func testAPickWithNoFileInTheStoreJoinsNeitherTheQueueNorTheSchedule() async {
        guard let rig = makeKeptFillRig(pickId: "kept-one", withFile: false) else { return }
        defer { rig.cleanup() }
        let source = "testsrc"
        await rig.controller.handle(queueMessage(source: source, ids: ["track-one"]))
        await rig.controller.handle(["type": "player", "op": "autoplay", "mode": "similar"])
        await rig.controller.finish(epoch: 0, sliceIndex: 0)

        XCTAssertEqual(rig.controller.state.queue.map(\.id), ["track-one"],
                       "a pick with no file joins neither the queue nor the schedule")
        XCTAssertEqual(rig.output.appends.count, 0, "nothing was appended either")
        XCTAssertEqual(rig.output.scheduledURLs().count, rig.controller.state.queue.count,
                       "the schedule holds exactly what the queue holds")
    }

    /// A sleep op answered while the play stands paused (Sleep.kt: SETTING a timer answers,
    /// whatever the sound is doing — only a timer RUNNING OUT while paused merely clears): the
    /// page gets the report with the sleep field set, and the later spent-timer boundary still
    /// clears and reports `sleep: null`. The report counts are exact, with the baseline taken
    /// BEFORE the pause — the pause itself speaks too, so counting from after it would misread.
    func testASleepOpWhilePausedAnswersAndTheSpentTimerStillClearsAtTheBoundary() async {
        let source = "testsrc"
        let ids = ["track-one", "track-two"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs, 1: durationMs],
                                nowMs: { 2_000 }) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        let reportsBefore = rig.reports.items.count
        await rig.controller.handle(["type": "player", "op": "pause"])
        await rig.controller.handle(["type": "player", "op": "sleep", "atMs": 1_000])
        XCTAssertEqual(rig.reports.items.count, reportsBefore + 2,
                       "the pause and the sleep each report exactly once")
        guard let setReport = rig.reports.last.flatMap(parsed(_:)) else {
            XCTFail("no report after the sleep op"); return
        }
        guard let sleep = setReport["sleep"] as? [String: Any] else {
            XCTFail("the paused sleep op answered without the sleep field: \(setReport)"); return
        }
        XCTAssertEqual(sleep["atMs"] as? Int, 1_000, "the report carries the timer the op set")
        XCTAssertEqual(sleep["endOfTrack"] as? Bool, false)
        XCTAssertTrue(rig.controller.state.paused, "setting the timer is not an un-pause")

        // The boundary while still paused: the due timer only clears — and it reports sleep: null.
        await rig.controller.finish(epoch: 0, sliceIndex: 0)
        XCTAssertNil(rig.controller.state.sleep, "the spent timer was cleared")
        XCTAssertTrue(rig.controller.state.paused, "still paused")
        XCTAssertEqual(rig.controller.state.index, 0, "the boundary did not advance")
        XCTAssertEqual(rig.reports.items.count, reportsBefore + 3,
                       "pause + sleep set + boundary clear: three exact reports")
        guard let report = rig.reports.last.flatMap(parsed(_:)) else {
            XCTFail("no report after the spent timer"); return
        }
        guard report["sleep"] is NSNull else { XCTFail("the boundary must carry sleep as null"); return }
    }

    /// A reordered tail marks the standing schedule stale: an `upcoming` that flips the order of
    /// what comes after the playing track leaves slices the queue still names — only in the
    /// WRONG ORDER, which a set-membership check cannot see, so the boundary would
    /// `movedToItem` onto a slice that plays the wrong track. The schedule is re-cut in the
    /// queue's order, so the next slice the audio plays is the one the queue now demands.
    func testAReorderedTailIsStaleAndTheBoundaryPlaysTheRightTrack() async {
        let source = "src"
        let ids = ["a", "b", "c"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies,
                                durations: [0: durationMs, 1: durationMs, 2: durationMs]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        for index in 1...2 {
            let failure = await rig.controller.prefetch(index)
            XCTAssertNil(failure, "track \(index) prefetched: \(failure ?? "")")
        }
        XCTAssertEqual(rig.output.scheduledURLs().map { $0.lastPathComponent }, ["a", "b", "c"],
                       "the whole queue was scheduled")

        // The crate replaces the tail with the same tracks, flipped: b and c both still belong
        // to the queue — only their order changed.
        await rig.controller.handle(["type": "player", "op": "upcoming",
                                     "tracks": [["source": source, "id": "c"], ["source": source, "id": "b"]]])
        XCTAssertEqual(rig.controller.state.queue.map(\.id), ["a", "c", "b"],
                       "upcoming replaced the tail flipped")

        await rig.controller.finish(epoch: 0, sliceIndex: 0)
        XCTAssertEqual(rig.controller.state.index, 1, "the play moved to the queue's next item")
        XCTAssertEqual(rig.output.scheduledURLs().map { $0.lastPathComponent }, ["c"],
                       "the stale tail went: the boundary re-cut the schedule from c, never the stale b")
        // The re-cut tail is owed again: prefetching the queue's next slice appends it in order.
        let owed = await rig.controller.prefetch(2)
        XCTAssertNil(owed, "the queue's next slice prefetched: \(owed ?? "")")
        XCTAssertEqual(rig.output.scheduledURLs().map { $0.lastPathComponent }, ["c", "b"],
                       "the schedule grows in the queue's flipped order")
        guard let report = rig.reports.last.flatMap(parsed(_:)) else {
            XCTFail("no report after the boundary"); return
        }
        XCTAssertEqual(report["index"] as? Int, 1, "the page hears c")
    }

    // MARK: - S4 DCK-5: the ramp the wind phases emit (app → page, no handler asks for it)

    /// StartStop's phases to the page, as Android's PagePlayer rampListener sends them
    /// (PagePlayer.kt:84): a wind start emits the ramp plan (`dir`, `effect`, `from`, `full`, `ms`),
    /// and the let-go emits the end marker with `dir` null — no `effect` without a direction,
    /// exactly the listener's shape.
    func testAWindStartEmitsTheRampAndItsLetGoEmitsTheNullDirEnd() async {
        let source = "testsrc"
        let ids = ["t1"]
        let (bodies, _) = makeBodies(source: source, ids: ids)
        guard !bodies.isEmpty, let rig = makeRig(bodies: bodies, durations: [0: 500]) else { return }
        defer { rig.cleanup() }
        let emitted = ReportBox()
        rig.controller.emitToPage = { emitted.items.append($0) }
        // The ramp only rides a wind that can begin: a windable item must be playing (review
        // round 3 — a wind over something that cannot be wound emits no ramp at all).
        await rig.controller.handle(queueMessageWithLengths(source: source, ids: ids, seconds: [60]))
        await rig.controller.handle(["type": "player", "op": "wind",
                                     "dir": "back", "ms": 2500.0, "full": 30.0])
        guard emitted.items.count == 1, let start = emitted.items.first.flatMap(parsed(_:)) else {
            XCTFail("the wind start emitted \(emitted.items.count) messages, expected the ramp"); return
        }
        guard (start["type"] as? String) == "ramp", (start["dir"] as? String) == "out" else {
            XCTFail("the ramp lost its type or direction (protocol dir, review round 1): \(start)"); return
        }
        guard (start["effect"] as? Bool) == false, (start["from"] as? Double) == 0.0 else {
            XCTFail("the ramp's effect/from are \(String(describing: start["effect"]))/\(String(describing: start["from"]))"); return
        }
        guard (start["ms"] as? Double) == 2500.0, (start["full"] as? Double) == 30.0 else {
            XCTFail("the ramp lost the plan the page sent: \(start)"); return
        }
        await rig.controller.handle(["type": "player", "op": "wind", "phase": "stop"])
        guard emitted.items.count == 2, let end = emitted.items.last.flatMap(parsed(_:)) else {
            XCTFail("the let-go emitted nothing: \(emitted.items.count)"); return
        }
        guard (end["type"] as? String) == "ramp", end["dir"] is NSNull else {
            XCTFail("the let-go's ramp must carry dir null: \(end)"); return
        }
    }

    // MARK: - S4 DCK-2: the clip's playhead the page hears as `at_ms`

    /// While a preview stretch stands, the clock's advance reports the playhead as
    /// `{type:"snippet", at_ms}` — Android's Snippets.listener (PagePlayer.kt:92) — and its end
    /// reports `at_ms` null. The stretch stopping at its end is the op suite's proof; this is the
    /// page's view of it.
    func testTheClipPlayheadIsReportedAsAtMsAndNullAtItsEnd() async {
        guard let rig = makeRig(bodies: [:], durations: [:]) else { return }
        defer { rig.cleanup() }
        let emitted = ReportBox()
        rig.controller.emitToPage = { emitted.items.append($0) }
        let track: [String: Any] = ["source": "cratarr", "id": "t1", "duration_secs": 24.0]
        await rig.controller.handle(["type": "player", "op": "preview",
                                     "track": track, "positionMs": 4000.0])
        guard rig.controller.state.preview != nil else {
            XCTFail("the preview op left no stretch standing"); return
        }
        await rig.controller.advancePreview(byMs: 1000)
        guard emitted.items.count == 1, let beat = emitted.items.first.flatMap(parsed(_:)) else {
            XCTFail("the advance emitted \(emitted.items.count) messages, expected the playhead"); return
        }
        guard (beat["type"] as? String) == "snippet", (beat["at_ms"] as? Double) == 5000.0 else {
            XCTFail("the playhead is not the snippet's at_ms at 5000: \(beat)"); return
        }
        await rig.controller.advancePreview(byMs: 25000)
        guard rig.controller.state.preview == nil else {
            XCTFail("the stretch outlived the end its length named"); return
        }
        guard emitted.items.count == 2, let last = emitted.items.last.flatMap(parsed(_:)) else {
            XCTFail("the end emitted nothing: \(emitted.items.count)"); return
        }
        guard (last["type"] as? String) == "snippet", last["at_ms"] is NSNull else {
            XCTFail("the end must carry at_ms null: \(last)"); return
        }
    }

    // MARK: - review round 1: the hold dies with the op that interrupts it

    /// A `pause` (or any interrupting op) during a standing preview KILLS the stretch: a lingering
    /// stretch that outlived the pause must never end later and resume what the pause stopped
    /// (Android's previewEnd resumes only its own hold).
    func testAPauseDuringAPreviewKillsTheStretchSoItNeverResumes() async {
        guard let rig = makeRig(bodies: [:], durations: [:]) else { return }
        defer { rig.cleanup() }
        let track: [String: Any] = ["source": "cratarr", "id": "clip", "duration_secs": 24.0]
        await rig.controller.handle(["type": "player", "op": "preview",
                                     "track": track, "positionMs": 1000.0])
        guard rig.controller.state.preview != nil else {
            XCTFail("the preview op left no stretch standing"); return
        }
        await rig.controller.handle(["type": "player", "op": "pause"])
        guard rig.controller.state.paused, rig.controller.state.preview == nil else {
            XCTFail("the pause did not take the stretch away: paused \(rig.controller.state.paused)"); return
        }
        let resumesBefore = rig.output.resumeCalls
        rig.output.resumeAnswersHeld = true
        await rig.controller.advancePreview(byMs: 30_000)
        guard rig.output.resumeCalls == resumesBefore else {
            XCTFail("the dead stretch's end resumed the pause: \(rig.output.resumeCalls) resumes"); return
        }
        guard rig.controller.state.paused, rig.controller.state.preview == nil else {
            XCTFail("the dead stretch un-paused the player: \(rig.controller.state.paused)"); return
        }
        // A play interrupts the same way: nothing lingering, nothing resuming after it.
        await rig.controller.handle(["type": "player", "op": "preview",
                                     "track": track, "positionMs": 0])
        await rig.controller.handle(["type": "player", "op": "play",
                                     "tracks": [["source": "cratarr", "id": "t1", "duration_secs": 24.0]]])
        guard rig.controller.state.preview == nil else {
            XCTFail("a play left a stretch standing"); return
        }
        let resumesAfter = rig.output.resumeCalls
        rig.output.resumeAnswersHeld = true
        await rig.controller.advancePreview(byMs: 30_000)
        guard rig.output.resumeCalls == resumesAfter else {
            XCTFail("the play's dead stretch resumed behind the play: \(rig.output.resumeCalls)"); return
        }
    }

    // MARK: - review round 1: the clip sounds on the standing engine

    /// The stretch plays its own clip through the clip player: fetched by the stretch's source/id
    /// over the same fetch seam queue playback uses, started with the stretch's window (from_ms to
    /// to_ms, clamped to what the file really holds — the fake enforces the same invariant the real
    /// player does, from a duration table given to it, not a hidden one), with the fade and duck
    /// dressing carried through. The stretch's end stops the clip, clears the hold and resumes the
    /// music.
    func testAPreviewPlaysItsClipOnTheEngineAndItsEndStopsIt() async {
        let (bodies, _) = makeBodies(source: "cratarr", ids: ["music", "clip"])
        guard !bodies.isEmpty, let rig = makeRig(bodies: bodies, durations: [:]) else { return }
        defer { rig.cleanup() }
        let clip = FakeClipPlayer()
        clip.durations["cratarr/clip"] = 500   // the real file's length, as AVAudioFile would give it
        rig.controller.clipPlayer = clip
        // The music must be playing before the preview: a hold of nothing has nothing to let go,
        // and the stretch's end would legitimately resume nothing (the paused-before branch).
        await rig.controller.handle(queueMessage(source: "cratarr", ids: ["music"]))
        rig.output.resumeAnswersHeld = true
        let track: [String: Any] = ["source": "cratarr", "id": "clip", "duration_secs": 24.0]
        await rig.controller.handle(["type": "player", "op": "preview",
                                     "track": track, "positionMs": 0,
                                     "fade_ms": 300.0, "duck": 0.4])
        guard clip.broken == nil else {
            XCTFail("the clip window broke the file's real length: \(String(describing: clip.broken))"); return
        }
        guard clip.calls.count == 1, let call = clip.calls.first else {
            XCTFail("the clip played \(clip.calls.count) times, expected once"); return
        }
        guard call.identity == "cratarr/clip", call.fromMs == 0, call.toMs == 500 else {
            XCTFail("the clip window is not the stretch clamped to the file: \(call)"); return
        }
        guard call.fadeMs == 300.0, call.duck == 0.4 else {
            XCTFail("the fade/duck dressing did not reach the player: \(call)"); return
        }
        guard rig.output.levels.contains(0.4) else {
            XCTFail("the duck never reached the music level: \(rig.output.levels)"); return
        }
        rig.output.resumeAnswersHeld = true
        await rig.controller.advancePreview(byMs: 24_000)
        guard clip.stops >= 1, rig.controller.state.preview == nil else {
            XCTFail("the stretch's end did not stop the clip and clear the hold: \(clip.stops)"); return
        }
        guard rig.output.resumeCalls == 1, !rig.controller.state.paused else {
            XCTFail("the end did not resume the music: \(rig.output.resumeCalls) resumes, paused \(rig.controller.state.paused)"); return
        }
        guard rig.output.level == 1 else {
            XCTFail("the duck lingered past the stretch: \(rig.output.level)"); return
        }
    }

    // MARK: - review round 2: duck is the music's business, the ramp is cancellable

    /// Blocker, review round 2 — the real player's clip node sounds at its OWN volume: the duck
    /// lowers the MUSIC (the controller asks `output.setLevel`), never the clip. With `duck: 0`
    /// the snippet must still sound at full clip volume. Runtime red: today the node's target is
    /// the duck itself, so `duck: 0` plays the snippet in silence.
    func testTheRealClipPlayerSoundsTheClipAtItsOwnVolumeWhateverTheDuck() {
        let dir = makeTempDir("clip")
        let url = dir.appendingPathComponent("clip.wav")
        guard writeSweepWav(at: url, sampleRate: 44100.0, frames: 22_050) else {
            XCTFail("the clip's wav write failed"); return
        }
        defer { try? FileManager.default.removeItem(at: dir) }
        let engine = AVAudioEngine()
        let player = AVAudioClipPlayer(engine: engine)
        player.play(url: url, fromMs: 0, toMs: nil, fadeMs: nil, duck: 0)
        guard player.clipNodeVolume == 1 else {
            XCTFail("the clip node's own volume followed the duck (\(player.clipNodeVolume)): with duck 0 the snippet plays in silence"); return
        }
    }

    /// Important, review round 2 — a stop cancels the fade ramp's scheduled steps: no block keeps
    /// raising the node's volume after the clip was stopped. The scheduler seam is the test's, so
    /// the steps are recorded and never fire on their own; running them by hand after the stop
    /// must change nothing. Runtime red: today the steps run regardless and lift the volume.
    func testStoppingAFadedClipCancelsItsScheduledRampSteps() {
        let dir = makeTempDir("clip")
        let url = dir.appendingPathComponent("clip.wav")
        guard writeSweepWav(at: url, sampleRate: 44100.0, frames: 22_050) else {
            XCTFail("the clip's wav write failed"); return
        }
        defer { try? FileManager.default.removeItem(at: dir) }
        final class StepBox { var steps: [(Double, () -> Void)] = [] }
        let box = StepBox()
        let engine = AVAudioEngine()
        let player = AVAudioClipPlayer(engine: engine)
        player.scheduleStep = { delay, block in box.steps.append((delay, block)) }
        player.play(url: url, fromMs: 0, toMs: nil, fadeMs: 300, duck: nil)
        guard box.steps.count == 10 else {
            XCTFail("the fade scheduled \(box.steps.count) steps, expected 10"); return
        }
        player.stop()
        for (_, block) in box.steps { block() }
        guard player.clipNodeVolume == 0 else {
            XCTFail("steps a stop cancelled still lifted the node to \(player.clipNodeVolume)"); return
        }
    }

    /// Important, review round 2 — a new play cancels the previous play's ramp steps at its start:
    /// the second play sets its own volume and the first play's steps never touch the node.
    /// Runtime red: today the first play's steps run and drag the volume back down.
    func testANewPlayCancelsThePreviousPlayScheduledRampSteps() {
        let dir = makeTempDir("clip")
        let url = dir.appendingPathComponent("clip.wav")
        guard writeSweepWav(at: url, sampleRate: 44100.0, frames: 22_050) else {
            XCTFail("the clip's wav write failed"); return
        }
        defer { try? FileManager.default.removeItem(at: dir) }
        final class StepBox { var steps: [(Double, () -> Void)] = [] }
        let box = StepBox()
        let engine = AVAudioEngine()
        let player = AVAudioClipPlayer(engine: engine)
        player.scheduleStep = { delay, block in box.steps.append((delay, block)) }
        player.play(url: url, fromMs: 0, toMs: nil, fadeMs: 300, duck: nil)
        guard box.steps.count == 10 else {
            XCTFail("the fade scheduled \(box.steps.count) steps, expected 10"); return
        }
        player.play(url: url, fromMs: 0, toMs: nil, fadeMs: nil, duck: nil)
        // Only the first three recorded steps fire — as a stray scheduled block would:
        for (_, block) in box.steps.prefix(3) { block() }
        guard player.clipNodeVolume == 1 else {
            XCTFail("the second play's steps were not cancelled at its start; the node sits at \(player.clipNodeVolume)"); return
        }
    }

    /// D5 — the autoplay fill appends only a file the store calls complete. A pick whose file is
    /// half on the device (a cancelled download) joins neither the schedule nor the queue, and the
    /// bytes are left in place as the resume input.
    func testAutoplayDoesNotFillFromAHalfDownloadedFile() async {
        let source = "testsrc"
        let ids = ["track-one"]
        let (bodies, durationMs) = makeBodies(source: source, ids: ids)
        let keptStore = KeptStore(storeRoot: makeTempDir("kept"))
        XCTAssertTrue(keptStore.set(kind: "track", source: source, id: "kept-one", name: "kept one",
                                    on: true, account: nil), "the kept track was kept")
        guard let rig = makeRig(bodies: bodies, durations: [0: durationMs],
                                kept: keptStore, nowMs: { 0 }) else { return }
        defer { rig.cleanup() }
        guard let keptURL = Store.fileURL(root: rig.root, source: source, id: "kept-one") else {
            XCTFail("store refused the kept track's path"); return
        }
        try? FileManager.default.createDirectory(at: keptURL.deletingLastPathComponent(),
                                                 withIntermediateDirectories: true)
        guard writeSweepWav(at: keptURL, sampleRate: 44100.0, frames: 22_050) else {
            XCTFail("the kept track's wav write failed"); return
        }
        let whole = (try? FileManager.default.attributesOfItem(atPath: keptURL.path)[.size] as? Int64) ?? 0
        // Half the bytes, and no sidecar: the shape a cancelled download leaves.
        guard let handle = try? FileHandle(forWritingTo: keptURL) else {
            XCTFail("could not open the seeded file"); return
        }
        try? handle.truncate(atOffset: UInt64(whole / 2))
        try? handle.close()
        let half = (try? FileManager.default.attributesOfItem(atPath: keptURL.path)[.size] as? Int64) ?? 0
        print("CONTROLLER d5 autoplay seeded half=\(half) of \(whole)")

        await rig.controller.handle(queueMessage(source: source, ids: ids))
        await rig.controller.handle(["type": "player", "op": "autoplay", "mode": "similar"])
        await rig.controller.finish(epoch: 0, sliceIndex: 0)

        XCTAssertEqual(rig.controller.state.queue.map(\.id), ["track-one"],
                       "a half-downloaded pick must not join the queue")
        guard FileManager.default.fileExists(atPath: keptURL.path) else {
            XCTFail("the half file was deleted: its bytes are the resume input"); return
        }
        guard Store.isComplete(root: rig.root, source: source, id: "kept-one") == false else {
            XCTFail("a half file counts as complete"); return
        }
    }

    // MARK: - review round 2: the duck the page asks for, including zero, and each preview's own

    /// Important, review round 2 — `duck: 0` is a real ask: the page wants the music MUTE under
    /// the clip. Today the `> 0` guard skips it and the music stays at full volume.
    func testAPreviewAskingDuckZeroMutesTheMusicUnderTheClip() async {
        let (bodies, _) = makeBodies(source: "cratarr", ids: ["clip"])
        guard !bodies.isEmpty, let rig = makeRig(bodies: bodies, durations: [:]) else { return }
        defer { rig.cleanup() }
        let clip = FakeClipPlayer()
        clip.durations["cratarr/clip"] = 500
        rig.controller.clipPlayer = clip
        await rig.controller.handle(queueMessage(source: "cratarr", ids: ["music"]))
        rig.output.resumeAnswersHeld = true
        let track: [String: Any] = ["source": "cratarr", "id": "clip", "duration_secs": 24.0]
        await rig.controller.handle(["type": "player", "op": "preview",
                                     "track": track, "positionMs": 0, "duck": 0.0])
        guard rig.output.level == 0, rig.output.levels.contains(0) else {
            XCTFail("a preview with duck 0 never muted the music: level \(rig.output.level), asked \(rig.output.levels)"); return
        }
    }

    /// Minor, review round 2 — each preview start sets the duck anew: a second preview with NO
    /// duck lifts the first preview's duck at once, not when the second ends.
    func testASecondPreviewWithoutDuckReturnsTheMusicToFull() async {
        let (bodies, _) = makeBodies(source: "cratarr", ids: ["clip"])
        guard !bodies.isEmpty, let rig = makeRig(bodies: bodies, durations: [:]) else { return }
        defer { rig.cleanup() }
        let clip = FakeClipPlayer()
        clip.durations["cratarr/clip"] = 500
        rig.controller.clipPlayer = clip
        await rig.controller.handle(queueMessage(source: "cratarr", ids: ["music"]))
        rig.output.resumeAnswersHeld = true
        let track: [String: Any] = ["source": "cratarr", "id": "clip", "duration_secs": 24.0]
        await rig.controller.handle(["type": "player", "op": "preview",
                                     "track": track, "positionMs": 0, "duck": 0.4])
        guard rig.output.level == 0.4 else {
            XCTFail("the first preview's duck never landed: \(rig.output.level)"); return
        }
        await rig.controller.handle(["type": "player", "op": "preview",
                                     "track": track, "positionMs": 0, "duck": nil])
        guard rig.output.level == 1 else {
            XCTFail("the second preview's no-duck left the music at the first preview's level \(rig.output.level)"); return
        }
    }

    // MARK: - S11, the wind (PB-20)

    /// A mutable clock box, so a test walks the injected clock without a sleep.
    private final class ClockBox { var nowMs: Int64 = 0 }

    /// The wind double, recording what the controller asked of it. Its invariant is the real
    /// player's (README house rule 4): what it is handed must open as audio — checked at the
    /// stop, when the stream's bytes have landed, because a hold's file starts empty.
    private final class FakeWindPlayer: WindPlaying {
        private(set) var files: [URL] = []
        private(set) var stops = 0
        /// The first file that would not open as audio, if any.
        private(set) var brokenFile: String?
        func play(file: URL) { files.append(file) }
        func stop() {
            stops += 1
            for file in files where brokenFile == nil {
                if (try? AVAudioFile(forReading: file)) == nil {
                    brokenFile = file.lastPathComponent
                }
            }
        }
    }

    /// A queue message that names each track's length, so the wind's clamp is a real ceiling.
    private func queueMessageWithLengths(source: String, ids: [String], seconds: [Int]) -> [String: Any] {
        [
            "type": "player",
            "op": "queue",
            "tracks": ids.enumerated().map { (i, id) in
                ["source": source, "id": id, "duration_secs": seconds[i]]
            },
            "play": true,
        ]
    }

    /// S11 (PB-20) — a hold holds the play (the output paused, never stopped), the position
    /// travels at the wind's speed — 8 000 ms after 2 000 ms of wall, MORE than the wall — and
    /// the let-go lands the queue exactly where the wind reached and resumes what the hold held.
    /// An interrupting op (a pause) ends the wind without landing or resuming.
    func testAWindHoldsThePlayTravelsAtTheWindsSpeedAndLandsWhereItReached() async {
        let source = "testsrc"
        let ids = ["track-one", "track-two"]
        let (bodies, first) = makeBodies(source: source, ids: ids)
        let clock = ClockBox()
        let windPlayer = FakeWindPlayer()
        guard let rig = makeRig(bodies: bodies, durations: [0: first, 1: 90_000],
                                nowMs: { clock.nowMs }, windPlayer: windPlayer,
                                windFetcher: TrackFetcher()) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessageWithLengths(source: source, ids: ids,
                                                           seconds: [60, 90]))
        XCTAssertEqual(rig.controller.state.index, 0, "the queue plays its first item")
        XCTAssertEqual(rig.controller.state.canWind, true,
                       "a windable playing item says the play can be wound")

        // The hold begins: the output is held, the wind clip is asked for.
        await rig.controller.handle(["type": "player", "op": "wind",
                                     "dir": "forward", "ms": 500.0, "full": 0.9])
        XCTAssertTrue(rig.controller.state.wind != nil, "the wind stands")
        XCTAssertGreaterThanOrEqual(rig.output.pauseCalls, 1, "the queue player was held, not stopped")
        XCTAssertEqual(rig.output.stops, 0, "the hold must not stop the schedule")
        XCTAssertEqual(windPlayer.files.count, 1, "the wind clip was asked for")

        // The position tells the truth: at the wind's speed, not the held clock's.
        clock.nowMs = 2_000
        rig.controller.rememberPosition(0)
        XCTAssertEqual(rig.controller.state.positionMs, 8_000,
                       "2 000 ms of wall at 4× moved the playhead 8 000 ms; a 1× report is the defect")

        // The let-go: the queue lands where the wind reached, and the held play resumes.
        clock.nowMs = 3_000
        let resumeCallsBefore = rig.output.resumeCalls
        await rig.controller.handle(["type": "player", "op": "wind", "phase": "stop"])
        XCTAssertNil(rig.controller.state.wind, "the let-go ended the wind")
        XCTAssertEqual(rig.controller.state.positionMs, 12_000, "the landing is where the wind reached")
        XCTAssertEqual(rig.output.seeks.last, 12_000, "the audio landed there too")
        XCTAssertEqual(rig.output.resumeCalls, resumeCallsBefore + 1, "what the hold held resumed")
        XCTAssertFalse(rig.controller.state.paused, "the play goes on")
        XCTAssertEqual(windPlayer.stops, 1, "the wind clip stopped")
        XCTAssertFalse(FileManager.default.fileExists(atPath: windPlayer.files[0].path),
                       "the wind's temp file went with the let-go")
        guard let landed = rig.reports.last.flatMap(parsed),
              let ms = landed["positionMs"] as? Double, ms == 12_000 else {
            XCTFail("the landing report does not say where the wind reached: \(String(describing: rig.reports.last))")
            return
        }

        // An interrupting op ends a second wind without landing or resuming: the pause owns the play.
        await rig.controller.handle(["type": "player", "op": "wind",
                                     "dir": "back", "ms": 500.0, "full": 0.9])
        clock.nowMs = 4_000
        let resumes = rig.output.resumeCalls
        await rig.controller.handle(["type": "player", "op": "pause"])
        XCTAssertNil(rig.controller.state.wind, "the interrupting op ended the wind")
        XCTAssertEqual(rig.output.resumeCalls, resumes, "the teardown resumed nothing: the pause owns the play")
        XCTAssertEqual(windPlayer.stops, 2, "the second wind's clip stopped with it")
    }

    // MARK: - review round 3: the stream is a WAV, interrupts end the wind, the edges hold

    /// The wind fetcher double that records the URL each ask built — the query is the assertion.
    /// `@unchecked Sendable`: its one mutable field is lock-guarded.
    private final class RecordingWindFetcher: WindFetching, @unchecked Sendable {
        private let lock = NSLock()
        private var recorded: [URL] = []
        var urls: [URL] { lock.withLock { recorded } }
        func fetchWind(url: URL, destination: URL) async throws -> URL {
            lock.withLock { recorded.append(url) }
            return destination
        }
    }

    /// A wind fetcher that holds until the caller cancels it — the in-flight stream an
    /// interrupting op must kill. The hold is bounded by the cancellation, never by a sleep.
    /// `@unchecked Sendable`: its one mutable field is lock-guarded.
    private final class BlockingWindFetcher: WindFetching, @unchecked Sendable {
        private let started = DispatchSemaphore(value: 0)
        private let lock = NSLock()
        private var wasCancelled = false
        var cancelled: Bool { lock.withLock { wasCancelled } }
        func fetchWind(url: URL, destination: URL) async throws -> URL {
            started.signal()
            do { try await Task.sleep(nanoseconds: 30_000_000_000) } catch {
                lock.withLock { wasCancelled = true }
                throw CancellationError()
            }
            return destination
        }
        func waitUntilStarted() -> Bool { started.wait(timeout: .now() + 5) == .success }
    }

    /// The on-disk size of a file, 0 when it is not there.
    private func sizeOf(_ url: URL) -> Int64 {
        (try? FileManager.default.attributesOfItem(atPath: url.path)[.size] as? Int64) ?? 0
    }

    /// Blocker 1 — the wind stream is served as 16-bit PCM WAV, so the temp file must carry a
    /// `.wav` extension: `AVAudioFile` refuses a RIFF/WAVE body named `.mp3`
    /// (kAudioFileInvalidFileError), and the real `AVWindClipPlayer` would schedule silence
    /// forever. The double enforces the same invariant the real player does: what it is handed
    /// must open as audio (README house rule 4).
    func testAWindStreamLandsAsAWavTheClipPlayerCanOpen() async {
        let source = "testsrc"
        let ids = ["t1"]
        let (fileBodies, _) = makeBodies(source: source, ids: ids)
        var bodies = fileBodies
        // The loopback server keys bodies by path with the query stripped, so the wind
        // endpoint is registered here beside the file endpoint, with a real WAV body.
        bodies["/api/stream/\(source)/\(ids[0])/wind"] = fileBodies["/api/file/\(source)/\(ids[0])"] ?? Data()
        let clock = ClockBox()
        let windPlayer = FakeWindPlayer()
        guard bodies["/api/file/\(source)/\(ids[0])"] != nil,
              let rig = makeRig(bodies: bodies, durations: [0: 500], nowMs: { clock.nowMs },
                                windPlayer: windPlayer, windFetcher: TrackFetcher()) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessageWithLengths(source: source, ids: ids, seconds: [60]))
        await rig.controller.handle(["type": "player", "op": "wind",
                                     "dir": "forward", "ms": 500.0, "full": 0.9])
        guard let file = windPlayer.files.first else {
            XCTFail("the wind clip was never asked for"); return
        }
        XCTAssertEqual(file.pathExtension, "wav",
                       "the wind temp file must carry the extension it is served as (audio/wav)")
        // Bounded wait until the stream's bytes have landed, then the let-go: the double's
        // readability check runs at the stop, once the file is more than a bare header.
        var spins = 0
        while sizeOf(file) < 44, spins < 500 {
            try? await Task.sleep(nanoseconds: 10_000_000)
            spins += 1
        }
        await rig.controller.handle(["type": "player", "op": "wind", "phase": "stop"])
        guard windPlayer.brokenFile == nil else {
            XCTFail("the wind clip did not open as audio: \(String(describing: windPlayer.brokenFile))")
            return
        }
    }

    /// Important — a wind over something that cannot be wound (bandcamp, the device, an empty
    /// queue) is no wind: `state.wind` must not stand, no ramp is emitted, and the sounding
    /// never begins. Otherwise the page sees `rewinding` while the playhead freezes at 1×.
    func testAWindOverATrackThatCannotBeWoundStandsNowhereAndEmitsNoRamp() async {
        guard let rig = makeRig(bodies: [:], durations: [:]) else { return }
        defer { rig.cleanup() }
        let emitted = ReportBox()
        rig.controller.emitToPage = { emitted.items.append($0) }
        await rig.controller.handle(["type": "player", "op": "queue", "play": true,
                                     "tracks": [["source": "bandcamp", "id": "bc1"]]])
        // The bandcamp fetch failed here (no server), but the item stands as the one that plays —
        // exactly the shape the page can send a wind into.
        await rig.controller.handle(["type": "player", "op": "wind",
                                     "dir": "forward", "ms": 500.0, "full": 0.9])
        XCTAssertNil(rig.controller.state.wind, "a wind over bandcamp must not stand")
        XCTAssertEqual(emitted.items.count, 0, "no ramp is emitted for a wind that never began")
    }

    /// Blocker 3 — `stop` must tear the wind down: PlayerOps replaces the state (wind nil) BEFORE
    /// the old post-apply check ran, so the clip kept playing, the fetch stayed live and the temp
    /// file stayed on disk.
    func testAStopDuringAWindStopsTheClipCancelsTheFetchAndRemovesTheFile() async {
        let source = "testsrc"
        let ids = ["t1"]
        let (bodies, _) = makeBodies(source: source, ids: ids)
        let clock = ClockBox()
        let windPlayer = FakeWindPlayer()
        let fetcher = BlockingWindFetcher()
        guard let rig = makeRig(bodies: bodies, durations: [0: 500], nowMs: { clock.nowMs },
                                windPlayer: windPlayer, windFetcher: fetcher) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessageWithLengths(source: source, ids: ids, seconds: [60]))
        await rig.controller.handle(["type": "player", "op": "wind",
                                     "dir": "forward", "ms": 500.0, "full": 0.9])
        guard let file = windPlayer.files.first else {
            XCTFail("the wind clip was never asked for"); return
        }
        guard fetcher.waitUntilStarted() else {
            XCTFail("the wind fetch never began"); return
        }
        await rig.controller.handle(["type": "player", "op": "stop"])
        XCTAssertNil(rig.controller.state.wind, "stop ends the wind")
        XCTAssertGreaterThanOrEqual(windPlayer.stops, 1, "stop stopped the wind clip")
        XCTAssertTrue(fetcher.cancelled, "stop cancelled the in-flight wind fetch")
        XCTAssertFalse(FileManager.default.fileExists(atPath: file.path),
                       "the wind's temp file went with the stop")
    }

    /// Blocker 3 — `toggle` is what Play/Pause sends, and it was not in the teardown set at all:
    /// the wind outlived it and the clip kept sounding.
    func testAToggleDuringAWindEndsTheWind() async {
        let source = "testsrc"
        let ids = ["t1"]
        let (bodies, _) = makeBodies(source: source, ids: ids)
        let clock = ClockBox()
        let windPlayer = FakeWindPlayer()
        guard let rig = makeRig(bodies: bodies, durations: [0: 500], nowMs: { clock.nowMs },
                                windPlayer: windPlayer, windFetcher: BlockingWindFetcher()) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessageWithLengths(source: source, ids: ids, seconds: [60]))
        await rig.controller.handle(["type": "player", "op": "wind",
                                     "dir": "forward", "ms": 500.0, "full": 0.9])
        await rig.controller.handle(["type": "player", "op": "toggle"])
        XCTAssertNil(rig.controller.state.wind, "a toggle ends the wind")
        XCTAssertGreaterThanOrEqual(windPlayer.stops, 1, "the clip stopped with the toggle")
    }

    /// Blocker 3 — a seek ends the wind: the hold's clock is bound to the position the seek
    /// replaces.
    func testASeekDuringAWindEndsTheWind() async {
        let source = "testsrc"
        let ids = ["t1"]
        let (bodies, _) = makeBodies(source: source, ids: ids)
        let clock = ClockBox()
        let windPlayer = FakeWindPlayer()
        guard let rig = makeRig(bodies: bodies, durations: [0: 500], nowMs: { clock.nowMs },
                                windPlayer: windPlayer, windFetcher: BlockingWindFetcher()) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessageWithLengths(source: source, ids: ids, seconds: [60]))
        await rig.controller.handle(["type": "player", "op": "wind",
                                     "dir": "forward", "ms": 500.0, "full": 0.9])
        await rig.controller.handle(["type": "player", "op": "seek", "positionMs": 1_000.0])
        XCTAssertNil(rig.controller.state.wind, "a seek ends the wind")
        XCTAssertGreaterThanOrEqual(windPlayer.stops, 1, "the clip stopped with the seek")
    }

    /// Blocker 3 — a `next` ends the wind: the wind runs inside one track, and the track changed.
    func testANextDuringAWindEndsTheWind() async {
        let source = "testsrc"
        let ids = ["t1", "t2"]
        let (bodies, dur) = makeBodies(source: source, ids: ids)
        let clock = ClockBox()
        let windPlayer = FakeWindPlayer()
        guard let rig = makeRig(bodies: bodies, durations: [0: dur, 1: dur], nowMs: { clock.nowMs },
                                windPlayer: windPlayer, windFetcher: BlockingWindFetcher()) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessageWithLengths(source: source, ids: ids, seconds: [60, 60]))
        await rig.controller.handle(["type": "player", "op": "wind",
                                     "dir": "forward", "ms": 500.0, "full": 0.9])
        await rig.controller.handle(["type": "player", "op": "next"])
        XCTAssertEqual(rig.controller.state.index, 1, "next moved on")
        XCTAssertNil(rig.controller.state.wind, "and the wind of the track left behind ended")
        XCTAssertGreaterThanOrEqual(windPlayer.stops, 1, "the clip stopped with the next")
    }

    /// Blocker 3 — pausing out of a wind lands the position where the wind reached and seeks the
    /// output there, so a later play resumes from the landing instead of restarting from where
    /// the hold took off.
    func testAPauseDuringAWindLandsThePositionWhereTheWindReached() async {
        let source = "testsrc"
        let ids = ["t1"]
        let (bodies, _) = makeBodies(source: source, ids: ids)
        let clock = ClockBox()
        let windPlayer = FakeWindPlayer()
        guard let rig = makeRig(bodies: bodies, durations: [0: 500], nowMs: { clock.nowMs },
                                windPlayer: windPlayer, windFetcher: BlockingWindFetcher()) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessageWithLengths(source: source, ids: ids, seconds: [60]))
        await rig.controller.handle(["type": "player", "op": "wind",
                                     "dir": "forward", "ms": 500.0, "full": 0.9])
        clock.nowMs = 1_000
        await rig.controller.handle(["type": "player", "op": "pause"])
        XCTAssertNil(rig.controller.state.wind, "the pause ended the wind")
        XCTAssertEqual(rig.controller.state.positionMs, 4_000,
                       "the state landed where the wind reached (0 + 4× 1 000 ms)")
        XCTAssertEqual(rig.output.seeks.last, 4_000, "the audio was moved there too")
        rig.output.resumeAnswersHeld = true
        let playsBefore = rig.output.plays.count
        await rig.controller.handle(["type": "player", "op": "play"])
        XCTAssertEqual(rig.output.plays.count, playsBefore, "the play resumed, it did not restart")
        XCTAssertFalse(rig.controller.state.paused, "and it plays")
    }

    /// Important — a standing wind's position advances even over a paused play: the hold's clock
    /// is the truth, and a report that keeps the frozen paused frame lies about the tape.
    func testAWindOverAPausedPlayStillAdvancesThePosition() async {
        let source = "testsrc"
        let ids = ["t1"]
        let (bodies, _) = makeBodies(source: source, ids: ids)
        let clock = ClockBox()
        guard let rig = makeRig(bodies: bodies, durations: [0: 500], nowMs: { clock.nowMs },
                                windPlayer: FakeWindPlayer(), windFetcher: BlockingWindFetcher()) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessageWithLengths(source: source, ids: ids, seconds: [60]))
        await rig.controller.handle(["type": "player", "op": "pause"])
        await rig.controller.handle(["type": "player", "op": "wind",
                                     "dir": "forward", "ms": 500.0, "full": 0.9])
        clock.nowMs = 2_000
        rig.controller.rememberPosition(0)
        XCTAssertEqual(rig.controller.state.positionMs, 8_000,
                       "the wind's position advances even while the play stands paused")
    }

    /// Important — where the track names no length, the wind's ceiling is the output's own
    /// duration (what the file's frames say), so the position still clamps at the track's end.
    func testAWindCeilsAtTheOutputsDurationWhenTheTrackKnowsNone() async {
        let source = "testsrc"
        let ids = ["t1"]
        let (bodies, _) = makeBodies(source: source, ids: ids)
        let clock = ClockBox()
        guard let rig = makeRig(bodies: bodies, durations: [0: 60_000], nowMs: { clock.nowMs },
                                windPlayer: FakeWindPlayer(), windFetcher: BlockingWindFetcher()) else { return }
        defer { rig.cleanup() }
        // queueMessage sends no duration_secs: the track knows no length of its own.
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        await rig.controller.handle(["type": "player", "op": "wind",
                                     "dir": "forward", "ms": 500.0, "full": 0.9])
        clock.nowMs = 70_000
        rig.controller.rememberPosition(0)
        XCTAssertEqual(rig.controller.state.positionMs, 60_000,
                       "the wind clamped at the output's duration, not past the track's end")
    }

    /// Minor — the wind stream is asked at the deck's −6 dB start gain (decision 0074, the
    /// page's TAPE.gainDb), not at 0 (full track volume).
    func testAWindStartAsksForTheMinusSixGainTheDeckStartsAt() async {
        let source = "testsrc"
        let ids = ["t1"]
        let (bodies, _) = makeBodies(source: source, ids: ids)
        let clock = ClockBox()
        let fetcher = RecordingWindFetcher()
        guard let rig = makeRig(bodies: bodies, durations: [0: 500], nowMs: { clock.nowMs },
                                windPlayer: FakeWindPlayer(), windFetcher: fetcher) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessageWithLengths(source: source, ids: ids, seconds: [60]))
        await rig.controller.handle(["type": "player", "op": "wind",
                                     "dir": "forward", "ms": 500.0, "full": 0.9])
        // The ask rides its own task: a bounded wait, not a race.
        var spins = 0
        while fetcher.urls.isEmpty, spins < 500 {
            try? await Task.sleep(nanoseconds: 10_000_000)
            spins += 1
        }
        guard let url = fetcher.urls.first else {
            XCTFail("the wind stream was never asked for"); return
        }
        guard let query = url.query else {
            XCTFail("the wind ask carried no query: \(url)"); return
        }
        XCTAssertTrue(query.contains("gain_db=-6"),
                      "the wind stream asked `\(query)` — the deck starts at −6 dB (decision 0074)")
    }

    /// Important — nothing is appended onto the standing schedule while a wind holds it: the
    /// hold paused/cleared the scheduled segments, and a prefetch append behind that is a
    /// schedule the hold's let-go cannot trust.
    func testAPrefetchDoesNotAppendWhileAWindStands() async {
        let source = "testsrc"
        let ids = ["t1", "t2", "t3"]
        let (bodies, dur) = makeBodies(source: source, ids: ids)
        let clock = ClockBox()
        guard let rig = makeRig(bodies: bodies, durations: [0: dur, 1: dur, 2: dur],
                                nowMs: { clock.nowMs },
                                windPlayer: FakeWindPlayer(), windFetcher: BlockingWindFetcher()) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessage(source: source, ids: ids))
        let first = await rig.controller.prefetch(1)
        XCTAssertNil(first, "the tail prefetched while nothing held the schedule")
        XCTAssertEqual(rig.output.appends.count, 1, "one append so far")
        await rig.controller.handle(["type": "player", "op": "wind",
                                     "dir": "forward", "ms": 500.0, "full": 0.9])
        let second = await rig.controller.prefetch(2)
        XCTAssertEqual(rig.output.appends.count, 1, "nothing was appended under a standing wind")
        XCTAssertNotNil(second, "the ask was refused with a reason, not silently dropped")
    }

    /// Important — the boundary moves the queue gaplessly WITHOUT re-deriving `canWind`, so a
    /// boundary into or out of a bandcamp item left the knob's answer stale.
    func testABoundaryIntoAndOutOfBandcampUpdatesCanWind() async {
        let windable: [String: Any] = ["source": "testsrc", "id": "a"]
        let notWindable: [String: Any] = ["source": "bandcamp", "id": "bc1"]
        let dir = makeTempDir("bandcamp-file")
        defer { try? FileManager.default.removeItem(at: dir) }
        guard let bcURL = Store.fileURL(root: dir, source: "bandcamp", id: "bc1") else {
            XCTFail("store refused the bandcamp path"); return
        }
        try? FileManager.default.createDirectory(at: bcURL.deletingLastPathComponent(),
                                                 withIntermediateDirectories: true)
        guard writeSweepWav(at: bcURL, sampleRate: 44_100.0, frames: 22_050) else {
            XCTFail("the bandcamp fixture write failed"); return
        }
        let scripted = ScriptedFetcher()
        scripted.answers["bandcamp/bc1"] = .success(TrackFetchResult(
            fileURL: bcURL, bytesOnDisk: 44_000, bytesWrittenThisCall: 44_000,
            ranged: false, resumed: false))
        // The windable item's fetch is scripted too (the rig's fetcher IS this double): its file
        // is a real WAV on disk, so the schedule's own bookkeeping sees a stored track.
        guard let aURL = Store.fileURL(root: dir, source: "testsrc", id: "a") else {
            XCTFail("store refused the windable path"); return
        }
        try? FileManager.default.createDirectory(at: aURL.deletingLastPathComponent(),
                                                 withIntermediateDirectories: true)
        guard writeSweepWav(at: aURL, sampleRate: 44_100.0, frames: 22_050) else {
            XCTFail("the windable fixture write failed"); return
        }
        scripted.answers["testsrc/a"] = .success(TrackFetchResult(
            fileURL: aURL, bytesOnDisk: 44_000, bytesWrittenThisCall: 44_000,
            ranged: false, resumed: false))

        // Into a bandcamp item: the knob's answer must follow, down.
        let (bodies, dur) = makeBodies(source: "testsrc", ids: ["a"])
        guard let outRig = makeRig(bodies: bodies, durations: [0: dur, 1: dur],
                                   fetcher: scripted) else { return }
        defer { outRig.cleanup() }
        await outRig.controller.handle(["type": "player", "op": "queue", "play": true,
                                        "tracks": [windable, notWindable]])
        XCTAssertTrue(outRig.controller.state.canWind, "the windable item says yes at its start")
        await outRig.controller.finish(epoch: 0, sliceIndex: 0)
        XCTAssertEqual(outRig.controller.state.index, 1, "the boundary moved to the bandcamp item")
        XCTAssertFalse(outRig.controller.state.canWind,
                       "the boundary into bandcamp cleared canWind")

        // Out of a bandcamp item into a windable one: the answer must follow, up.
        guard let inRig = makeRig(bodies: bodies, durations: [0: dur, 1: dur],
                                  fetcher: scripted) else { return }
        defer { inRig.cleanup() }
        await inRig.controller.handle(["type": "player", "op": "queue", "play": true,
                                       "tracks": [notWindable, windable]])
        XCTAssertFalse(inRig.controller.state.canWind, "bandcamp says no at its start")
        await inRig.controller.finish(epoch: 0, sliceIndex: 0)
        XCTAssertEqual(inRig.controller.state.index, 1, "the boundary moved to the windable item")
        XCTAssertTrue(inRig.controller.state.canWind,
                      "the boundary into the windable item set canWind")
    }

    /// Important — the queue going empty must clear `canWind` like every other schedule change:
    /// the guard path stops the output and reports, and a stale yes would offer a wind over
    /// nothing.
    func testEmptyingTheQueueClearsCanWind() async {
        let source = "testsrc"
        let ids = ["t1"]
        let (bodies, _) = makeBodies(source: source, ids: ids)
        guard let rig = makeRig(bodies: bodies, durations: [0: 500]) else { return }
        defer { rig.cleanup() }
        await rig.controller.handle(queueMessageWithLengths(source: source, ids: ids, seconds: [60]))
        XCTAssertTrue(rig.controller.state.canWind, "the windable item says yes")
        await rig.controller.handle(["type": "player", "op": "remove", "index": 0])
        XCTAssertTrue(rig.controller.state.queue.isEmpty, "the queue went empty")
        XCTAssertFalse(rig.controller.state.canWind, "an empty queue cannot be wound")
    }

    // MARK: - review round 3: the real wind clip player over a growing fetched file

    /// A canonical 44-byte-header mono 16-bit PCM WAV built by hand, so a test can GROW it:
    /// the header's sizes are patched, never rewritten, and `AVAudioFile.length` follows.
    private enum GrowableWav {
        static func frames(_ count: Int, sampleRate: UInt32 = 8_000) -> Data {
            var d = Data()
            func u32(_ v: UInt32) { withUnsafeBytes(of: v.littleEndian) { d.append(contentsOf: $0) } }
            func u16(_ v: UInt16) { withUnsafeBytes(of: v.littleEndian) { d.append(contentsOf: $0) } }
            let dataSize = UInt32(count * 2)
            d.append(contentsOf: Array("RIFF".utf8)); u32(36 + dataSize)
            d.append(contentsOf: Array("WAVE".utf8))
            d.append(contentsOf: Array("fmt ".utf8)); u32(16); u16(1); u16(1)
            u32(sampleRate); u32(sampleRate * 2); u16(2); u16(16)
            d.append(contentsOf: Array("data".utf8)); u32(dataSize)
            d.append(contentsOf: [UInt8](repeating: 0, count: count * 2))
            return d
        }
        static func extending(_ data: Data, toFrames count: Int) -> Data {
            var d = data
            guard d.count >= 44 else { return d }
            let targetBytes = count * 2
            while d.count < 44 + targetBytes { d.append(0) }
            d.replaceSubrange(4..<8, with: withUnsafeBytes(of: UInt32(36 + targetBytes).littleEndian) { Data($0) })
            d.replaceSubrange(40..<44, with: withUnsafeBytes(of: UInt32(targetBytes).littleEndian) { Data($0) })
            return d
        }
    }

    /// Bounded wait (≤ 5 s) until the player has scheduled at least `target` frames.
    private func waitUntilFrames(_ player: AVWindClipPlayer, reach target: AVAudioFramePosition,
                                 timeoutSeconds: Double = 5) async -> Bool {
        let deadline = Date().addingTimeInterval(timeoutSeconds)
        while Date() < deadline {
            if player.framesScheduled >= target { return true }
            try? await Task.sleep(nanoseconds: 20_000_000)
        }
        return player.framesScheduled >= target
    }

    /// Blocker 3, the real pieces: `TrackFetcher.fetchWind` lands the clip, the real
    /// `AVWindClipPlayer` schedules its frames, the frames that land while it sounds are
    /// scheduled behind them, and `stop()` ends the polling for good — nothing schedules the
    /// file that grows after the stop.
    func testTheRealWindClipPlayerSchedulesAGrowingFetchedFileAndStopsPollingAtStop() async {
        let dir = makeTempDir("windgrow")
        defer { try? FileManager.default.removeItem(at: dir) }
        let dest = dir.appendingPathComponent("wind.wav")
        let first = GrowableWav.frames(4_000)   // 0.5 s at 8 kHz
        guard let server = LoopbackHTTPServer(bodies: ["/wind": first]), server.start() else {
            XCTFail("loopback server did not start"); return
        }
        defer { server.stop() }
        let fetcher = TrackFetcher()
        let fetch = Task { try await fetcher.fetchWind(url: server.baseURL.appendingPathComponent("wind"),
                                                       destination: dest) }
        var landed = false
        for _ in 0..<500 {
            if sizeOf(dest) == Int64(first.count) { landed = true; break }
            try? await Task.sleep(nanoseconds: 10_000_000)
        }
        guard landed else { XCTFail("fetchWind never landed the clip"); return }
        let engine = AVAudioEngine()
        let player = AVWindClipPlayer(engine: engine)
        player.pollSeconds = 0.05
        player.play(file: dest)
        guard await waitUntilFrames(player, reach: 4_000) else {
            XCTFail("the landed frames were never scheduled (got \(player.framesScheduled))"); return
        }
        // The file grows while the wind sounds: more PCM frames, the header patched to name them.
        let grown = GrowableWav.extending(first, toFrames: 8_000)
        try? grown.write(to: dest)
        guard await waitUntilFrames(player, reach: 8_000) else {
            XCTFail("the appended frames were never scheduled (got \(player.framesScheduled))"); return
        }
        player.stop()
        XCTAssertEqual(player.framesScheduled, 0, "stop cleared the schedule")
        // A surviving polling loop would schedule the file that grew after the stop.
        let later = GrowableWav.extending(grown, toFrames: 12_000)
        try? later.write(to: dest)
        try? await Task.sleep(nanoseconds: 600_000_000)   // ~12 polls
        XCTAssertEqual(player.framesScheduled, 0,
                       "polling ended with the stop — nothing scheduled the grown file")
        _ = try? await fetch.value
    }

    /// Important — a wind fetch the server refuses (non-2xx) must not leave the destination
    /// file it used to create BEFORE the status was known: no empty orphan on disk.
    func testAWindFetchThatAnswersNon2xxLeavesNoDestinationBehind() async {
        let dir = makeTempDir("windfetch404")
        defer { try? FileManager.default.removeItem(at: dir) }
        let dest = dir.appendingPathComponent("wind.wav")
        guard let server = LoopbackHTTPServer(bodies: [:]), server.start() else {
            XCTFail("loopback server did not start"); return
        }
        defer { server.stop() }
        let fetcher = TrackFetcher()
        do {
            _ = try await fetcher.fetchWind(url: server.baseURL.appendingPathComponent("wind"),
                                            destination: dest)
            XCTFail("the 404 wind fetch should have thrown")
        } catch {
            // the expected path
        }
        XCTAssertFalse(FileManager.default.fileExists(atPath: dest.path),
                       "a refused wind fetch must not leave an orphan file")
    }

    /// Important — a cancelled wind fetch leaves no orphan either: the destination is removed
    /// with the cancelled task, the way the wind's own teardown expects.
    func testACancelledWindFetchLeavesNoDestinationBehind() async {
        let dir = makeTempDir("windfetchcancel")
        defer { try? FileManager.default.removeItem(at: dir) }
        let dest = dir.appendingPathComponent("wind.wav")
        let body = Data(repeating: 0, count: 300_000)
        guard let server = LoopbackHTTPServer(bodies: ["/wind": body]), server.start() else {
            XCTFail("loopback server did not start"); return
        }
        defer { server.stop() }
        let fetcher = TrackFetcher()
        let task = Task { try await fetcher.fetchWind(url: server.baseURL.appendingPathComponent("wind"),
                                                      destination: dest) }
        // Cancel at once — whether the cancel lands before the request or mid-stream, no
        // destination may survive it.
        task.cancel()
        _ = try? await task.value
        XCTAssertFalse(FileManager.default.fileExists(atPath: dest.path),
                       "a cancelled wind fetch must not leave the destination behind")
    }

    /// The clip double, recording what the real `AVAudioClipPlayer` is asked. Its invariant is the
    /// real one (README house rule 4): it computes the stretch's effective end from a duration
    /// table HANDED to it — the file's real lengths, what AVAudioFile's frames name — and refuses
    /// a window that is not inside it, instead of quietly recording one.
    private final class FakeClipPlayer: ClipPlaying {
        struct Call: CustomStringConvertible {
            let identity: String
            let fromMs: Double
            let toMs: Double
            let fadeMs: Double?
            let duck: Double?
            var description: String {
                "clip \(identity) from \(fromMs) to \(toMs) fade \(String(describing: fadeMs)) duck \(String(describing: duck))"
            }
        }
        private(set) var calls: [Call] = []
        private(set) var stops = 0
        /// File lengths by `source/id`, given by the test — the table the invariant is computed
        /// from. Never invented here.
        var durations: [String: Double] = [:]
        /// The first window that broke the invariant, if any.
        private(set) var broken: String?

        func play(url: URL, fromMs: Double, toMs: Double?, fadeMs: Double?, duck: Double?) {
            let parts = url.path.split(separator: "/").suffix(2)
            let identity = parts.joined(separator: "/")
            let fileEnd = durations[identity] ?? 0
            let end = min(toMs ?? .infinity, fileEnd)
            guard fromMs.isFinite, fromMs >= 0, end.isFinite, fromMs < end, end > 0 else {
                if broken == nil { broken = "\(identity): from \(fromMs) to \(String(describing: toMs)) over a \(fileEnd) ms file" }
                return
            }
            calls.append(Call(identity: identity, fromMs: fromMs, toMs: end, fadeMs: fadeMs, duck: duck))
        }

        func stop() { stops += 1 }
    }
}
