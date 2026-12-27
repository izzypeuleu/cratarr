// S1 — the wiring proven: a page message reaches the audio, a report reaches the page's sink,
// the tick advances `positionMs` from the audio clock (and a paused state does not), and the
// launch-time construction exists behind an injectable session so no test touches the real
// `AVAudioSession`.
//
// House rules (see AudioControllerTests.swift): never `throw`, never `XCTUnwrap`, never
// force-unwrap in a test body — a trapped test stalls CoreSymbolication 10+ minutes. Every
// failure path is `guard … else { XCTFail; return }`.

import AVFoundation
import Network
import WebKit
import XCTest

@testable import Cratarr

// Main-actor: the bridge's literal helpers are implicitly @MainActor (NSObject + UIKit), and the
// report assertions read them directly.
@MainActor
final class PlaybackWiringTests: XCTestCase {

    // MARK: - doubles

    /// The session spy: records activations, touches nothing real.
    private final class SpySession: AudioSessioning {
        private(set) var activations = 0
        @discardableResult func activatePlayback() -> Bool { activations += 1; return true }
    }

    /// Records what the controller asked of the audio, so routing is observable without
    /// any AVAudioEngine. It also answers a duration, because the real `GaplessAudioOutput`
    /// always does once a file is scheduled (`AVAudioFile.length` over the sample rate) — a fake
    /// that answered nil here would let the controller's report and the model's tick read two
    /// different duration sources, a divergence the real wiring cannot have.
    private final class FakeOutput: AudioOutput {
        private(set) var stops = 0
        private(set) var pauseCalls = 0
        var resumeAnswersHeld = false
        /// The current item's duration as the real output would read it off the file.
        var durationMs: Double? = 500.0
        private(set) var plays: [[URL]] = []
        /// S0: every `append(urls:)` the controller asked for, in order — the standing schedule
        /// growing one item at a time instead of being replaced.
        private(set) var appends: [[URL]] = []
        /// P3.5: every level asked for, in order — 1.0 is "nothing turned down".
        private(set) var levels: [Double] = []
        func setLevel(_ factor: Double) { levels.append(factor) }
        func play(urls: [URL]) -> String? {
            plays.append(urls)
            appends.removeAll()   // a new schedule replaces the old, as the real output's list does
            return nil
        }
        func append(urls: [URL]) -> String? { appends.append(urls); return nil }
        /// What the standing schedule holds: the last `play` slice plus everything appended.
        func scheduledURLs() -> [URL] { (plays.last ?? []) + appends.flatMap { $0 } }
        func stop() { stops += 1 }
        func pause() { pauseCalls += 1 }
        func resume() -> Bool { return resumeAnswersHeld }
        @discardableResult func seek(toMs: Double) -> Bool { return true }
        func currentDurationMs() -> Double? { return durationMs }
    }

    /// The reports, in a class box (a captured local would leave the test reading a stale value).
    private final class ReportBox {
        var items: [String] = []
        var last: String? { items.last }
    }

    /// An advancing clock the test moves by hand — the reporter's 1 Hz cadence is decided by
    /// these numbers, never by a sleep.
    private final class TimeBox {
        var t: TimeInterval = 0
    }

    // MARK: - the loopback server (same design as AudioControllerTests: ranges supported)

    private final class LoopbackHTTPServer: @unchecked Sendable {
        private let queue = DispatchQueue(label: "loopback.wiring.http")
        private let listener: NWListener
        private var connections: [NWConnection] = []
        private let ready = DispatchSemaphore(value: 0)
        private let bodies: [String: Data]
        private(set) var port: UInt16 = 0

        init?(bodies: [String: Data]) {
            self.bodies = bodies
            let params = NWParameters.tcp
            params.allowLocalEndpointReuse = true
            guard let listener = try? NWListener(using: params, on: .any) else { return nil }
            self.listener = listener
        }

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
                    respond(connection, header: buffer.prefix(headerEnd.upperBound))
                    return
                }
                if done || error != nil {
                    connection.cancel()
                    return
                }
                self.receive(connection, accumulated: buffer)
            }
        }

        /// How long the server takes to answer. A fetch that is still in flight is what the ordering
        /// test needs; a loopback answer is otherwise too fast to schedule a second message into it.
        var delayMs: Int = 0
        /// Requests whose headers arrived — the test's signal that a fetch has actually begun.
        private var counted = 0
        private let counting = NSLock()
        var requests: Int { counting.withLock { counted } }

        private func respond(_ connection: NWConnection, header: Data) {
            // The path decides the body, like AudioControllerTests' server: an unknown path answers
            // 404 — that is the fetch-failure case a queue with a missing id exercises.
            let text = String(decoding: header, as: UTF8.self)
            let lines = text.components(separatedBy: "\r\n")
            guard let requestLine = lines.first?.split(separator: " "), requestLine.count >= 2 else { return }
            let path = requestLine[1].split(separator: "?").first.map(String.init) ?? String(requestLine[1])
            guard let body = bodies[path] else {
                counting.withLock { counted += 1 }
                let head = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                connection.send(content: Data(head.utf8), completion: .contentProcessed { _ in
                    connection.cancel()
                })
                return
            }
            counting.withLock { counted += 1 }
            if delayMs > 0 {
                Thread.sleep(forTimeInterval: Double(delayMs) / 1000.0)
            }
            let head = "HTTP/1.1 200 OK\r\nContent-Length: \(body.count)\r\nConnection: close\r\n\r\n"
            var payload = Data(head.utf8)
            payload.append(body)
            connection.send(content: payload, completion: .contentProcessed { _ in
                connection.cancel()
            })
        }
    }

    /// A mono PCM WAV, written through `AVAudioFile` itself, so its length is exactly `frames`.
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
                    ch[i] = Float(0.4 * sin(2.0 * Double.pi * 440.0 * t))
                }
            }
            do { try file.write(from: buffer) } catch { return false }
            written = written + n
        }
        return true
    }

    private func makeTempDir(_ name: String) -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("app.cratarr.ios.tests.wiring." + name + "." + UUID().uuidString, isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    private func parsed(_ json: String?) -> [String: Any]? {
        guard let json, let data = json.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else { return nil }
        return object
    }

    /// A WAV on the loopback server: `/api/file/src/a`, 500 ms of audio.
    private func makeServer() -> (LoopbackHTTPServer, URL)? {
        makeServer(ids: ["a"])
    }

    /// One 500 ms WAV per id, served at `/api/file/src/<id>` (mirrors AudioControllerTests'
    /// `makeBodies`). An id absent from the list answers 404 — the fetch-failure case.
    private func makeServer(ids: [String]) -> (LoopbackHTTPServer, URL)? {
        let dir = makeTempDir("wav")
        var bodies: [String: Data] = [:]
        for id in ids {
            let url = dir.appendingPathComponent(id + ".wav")
            guard writeSweepWav(at: url, sampleRate: 44_100.0, frames: 22_050),
                  let data = try? Data(contentsOf: url) else {
                XCTFail("wav fixture failed for \(id)")
                return nil
            }
            bodies["/api/file/src/\(id)"] = data
        }
        guard let server = LoopbackHTTPServer(bodies: bodies), server.start() else {
            XCTFail("loopback server did not start")
            return nil
        }
        return (server, dir)
    }

    /// The rig: a model whose controller uses the FakeOutput, fed from the loopback server, with
    /// an injected clock/position/duration and a recording sink tap. `now` moves via the box.
    private func makeRig(_ server: LoopbackHTTPServer)
        -> (controller: AudioController, output: FakeOutput, reports: ReportBox, time: TimeBox, model: PlaybackModel) {
        let root = makeTempDir("store")
        let output = FakeOutput()
        let reports = ReportBox()
        let time = TimeBox()
        let session = SpySession()
        let reporter = PlayerReporter(now: { time.t }, sink: { reports.items.append($0) })
        // Built from components — no force-unwrap anywhere in this file. A nil URL here is
        // unreachable (scheme + host are fixed); the fallback only keeps this function total, and
        // the fetch would then fail loudly in the test's own assertions.
        var components = URLComponents()
        components.scheme = "http"
        components.host = "127.0.0.1"
        components.port = Int(server.port)
        let base = components.url ?? URL(fileURLWithPath: "/dev/null")
        let controller = AudioController(
            output: output, fetcher: TrackFetcher(), serverBase: base,
            storeRoot: root, reporter: reporter)
        let model = PlaybackModel(
            controller: controller, reporter: reporter, session: session,
            playedMs: { 4_321.0 }, durationMs: { output.durationMs })
        reporter.isVisible = true
        return (controller: controller, output: output, reports: reports, time: time, model: model)
    }

    // MARK: - a0. the page's messages take their turn

    /// A `queue` that is still fetching when the page's `stop` arrives must not start playing
    /// afterwards. Without the chain the stop runs while the fetch is in flight, and the queue's own
    /// `play` lands last — stopped audio coming back to life, which is the bug the S1 review found.
    func testAStopSentWhileAQueueIsStillFetchingLeavesNothingPlaying() async {
        guard let (server, dir) = makeServer() else { return }
        defer { server.stop(); try? FileManager.default.removeItem(at: dir) }
        server.delayMs = 400
        let rig = makeRig(server)
        let queueMessage = #"{"type":"player","op":"queue","play":true,"tracks":[{"source":"src","id":"a","name":"Aurora"}]}"#
        let stopMessage = #"{"type":"player","op":"stop"}"#

        let queued = Task { await rig.model.handlePageJSON(queueMessage) }
        // Wait until the fetch is actually in flight — the server counts the request. Bounded, so a
        // fixture that never asks fails as a fixture instead of hanging.
        var spins = 0
        while server.requests == 0 && spins < 200 {
            try? await Task.sleep(nanoseconds: 5_000_000)
            spins += 1
        }
        XCTAssertEqual(server.requests, 1, "the fetch is in flight before the stop is sent")

        await rig.model.handlePageJSON(stopMessage)
        await queued.value

        XCTAssertTrue(rig.controller.state.paused, "the stop is the last word: nothing plays")
        XCTAssertTrue(rig.controller.state.queue.isEmpty, "and the queue is the one the stop left")
        XCTAssertEqual(rig.controller.state.index, -1, "no current item")
        XCTAssertEqual(rig.output.plays.count, 1, "the queue did play — and was stopped after it")
        XCTAssertGreaterThanOrEqual(rig.output.stops, 1, "the stop reached the audio")
    }

    // MARK: - a. the launch-time construction is wired

    /// `wire` builds the whole chain from the real pieces behind an injectable session, and a
    /// player message through the model reaches the controller: the report the page would receive
    /// arrives on the sink tap with the shape the page expects.
    func testWireBuildsAControllerThatAnswersAPlayerMessage() async {
        let root = makeTempDir("wire")
        defer { try? FileManager.default.removeItem(at: root) }
        let session = SpySession()
        let reports = ReportBox()
        let time = TimeBox()
        guard let base = URL(string: "http://127.0.0.1:9") else {
            XCTFail("no base url"); return
        }
        let model = PlaybackModel.wire(serverBase: base, storeRoot: root, session: session,
                                       sink: { reports.items.append($0) }, now: { time.t })
        model.reporter.isVisible = true

        // A player message is routed (a stop on an empty state answers with the bare-state report).
        time.t = 1
        await model.handlePageMessage(["type": "player", "op": "stop"])
        guard let report = parsed(reports.last) else {
            XCTFail("no report reached the sink tap: \(reports.last ?? "nil")"); return
        }
        XCTAssertEqual(report["type"] as? String, "player", "report type")
        XCTAssertEqual(report["index"] as? Int, -1, "stop on an empty queue reports index -1")
        // A stop is not a play attempt: it needs no session, and activating one here is how the
        // reset's own stop used to re-latch the session it had just invalidated (S2's review).
        XCTAssertEqual(session.activations, 0, "a stop activates nothing")

        // A play does — that is the moment the session is for.
        time.t = 2
        await model.handlePageMessage(["type": "player", "op": "play"])
        XCTAssertEqual(session.activations, 1, "the first play activates the session once")

        // A non-player message reaches nothing.
        time.t = 3
        let before = reports.items.count
        await model.handlePageMessage(["type": "prefs", "op": "set"])
        XCTAssertEqual(reports.items.count, before, "a non-player message produces no report")
        XCTAssertEqual(session.activations, 1, "a non-player message never activates the session")
    }

    // MARK: - b. routing through a model the test built itself

    func testModelRoutesPlayerMessagesAndActivatesTheSessionOnce() async {
        guard let (server, wavDir) = makeServer() else { return }
        defer { server.stop(); try? FileManager.default.removeItem(at: wavDir) }
        let rig = makeRig(server)

        await rig.model.handlePageMessage(["type": "prefs", "op": "set"])
        XCTAssertEqual(rig.output.stops, 0, "a non-player message touched no audio")

        await rig.model.handlePageMessage(["type": "player", "op": "stop"])
        XCTAssertEqual(rig.output.stops, 1, "a player message reached the controller")

        await rig.model.handlePageMessage(["type": "player", "op": "stop"])
        XCTAssertEqual(rig.output.stops, 2, "and again")
    }

    /// A report the controller produced reaches the sink tap with exactly the keys the page's
    /// player UI reads: type, index, positionMs, durationMs, paused, error, queue.
    func testControllerReportReachesTheSinkWithThePageShape() async {
        guard let (server, wavDir) = makeServer() else { return }
        defer { server.stop(); try? FileManager.default.removeItem(at: wavDir) }
        let rig = makeRig(server)

        await rig.model.handlePageMessage(queueMessage())
        guard let report = parsed(rig.reports.last) else {
            XCTFail("no report reached the sink tap"); return
        }
        XCTAssertEqual(report["type"] as? String, "player", "report type")
        XCTAssertEqual(report["index"] as? Int, 0, "queue of one plays index 0")
        guard report["positionMs"] is NSNumber else {
            XCTFail("report carries no positionMs"); return
        }
        guard let duration = report["durationMs"] as? NSNumber else {
            XCTFail("report carries no durationMs"); return
        }
        XCTAssertEqual(duration.doubleValue, 500.0, accuracy: 0.001, "the injected duration travelled")
        XCTAssertEqual(report["paused"] as? Bool, false, "queue with play: true is playing")
        guard report["error"] is NSNull else { XCTFail("healthy report carries error null"); return }
        guard let queue = report["queue"] as? [[String: Any]] else {
            XCTFail("report carries no queue"); return
        }
        XCTAssertEqual(queue.count, 1, "the report's queue mirrors the state")
        XCTAssertEqual(queue.first?["source"] as? String, "src", "queue item source")
        XCTAssertEqual(queue.first?["id"] as? String, "a", "queue item id")
    }

    // MARK: - c. the tick: position from the audio clock

    /// While playing, a tick reports the position the injected clock answered — not the state's
    /// stale one, not wall time.
    func testTickAdvancesPositionMsFromTheInjectedClock() async {
        guard let (server, wavDir) = makeServer() else { return }
        defer { server.stop(); try? FileManager.default.removeItem(at: wavDir) }
        let rig = makeRig(server)

        await rig.model.handlePageMessage(queueMessage())
        XCTAssertEqual(rig.controller.state.paused, false, "the track is playing")

        rig.time.t += 10
        rig.model.tick()
        guard let report = parsed(rig.reports.last) else {
            XCTFail("the tick produced no report"); return
        }
        guard let position = report["positionMs"] as? NSNumber else {
            XCTFail("the tick report carries no positionMs"); return
        }
        XCTAssertEqual(position.doubleValue, 4_321.0, accuracy: 0.001,
                       "the tick advanced positionMs from the audio clock's answer")
    }

    /// A paused state keeps its position: the clock may say anything, a held file has not advanced.
    func testTickDoesNotAdvanceAPausedState() async {
        guard let (server, wavDir) = makeServer() else { return }
        defer { server.stop(); try? FileManager.default.removeItem(at: wavDir) }
        let rig = makeRig(server)

        await rig.model.handlePageMessage(queueMessage())
        await rig.model.handlePageMessage(["type": "player", "op": "pause"])
        XCTAssertEqual(rig.controller.state.paused, true, "paused")

        rig.time.t += 10
        rig.model.tick()
        guard let report = parsed(rig.reports.last) else {
            XCTFail("the tick produced no report"); return
        }
        guard let position = report["positionMs"] as? NSNumber else {
            XCTFail("the tick report carries no positionMs"); return
        }
        // The pause held the place the sound stopped at — the clock's 4 321 ms — and a later tick must
        // not move it: a held file has not advanced. (Before the state ever carried that position, a
        // pause reported 0 ms, which the page drew as 0:00 over a track held at 0:04.)
        XCTAssertEqual(position.doubleValue, 4_321.0, accuracy: 0.001,
                       "the pause holds the position the sound stopped at")
        rig.time.t += 10
        rig.model.tick()
        guard let again = parsed(rig.reports.last),
              let held = (again["positionMs"] as? NSNumber)?.doubleValue else {
            XCTFail("the second tick produced no report"); return
        }
        XCTAssertEqual(held, 4_321.0, accuracy: 0.001,
                       "a paused state keeps its position; a later clock answer must not leak in")
        XCTAssertEqual(again["paused"] as? Bool, true, "the tick report says paused")
    }

    /// The pure tick rule: playing advances, paused keeps, an empty queue has no clock to ask.
    func testTickStateRule() {
        let playing = PlayerState(queue: [PlayerTrack(source: "s", id: "i")], index: 0,
                                  positionMs: 1, paused: false)
        XCTAssertEqual(PlaybackModel.tickState(playing, playedMs: 4_321.0).positionMs, 4_321.0,
                       "playing: the clock's answer wins")
        var paused = playing
        paused.paused = true
        XCTAssertEqual(PlaybackModel.tickState(paused, playedMs: 4_321.0).positionMs, 1,
                       "paused: the position stays")
        var empty = PlayerState()
        empty.paused = false
        XCTAssertEqual(PlaybackModel.tickState(empty, playedMs: 4_321.0).positionMs, 0,
                       "no queue: no clock to ask, the position stays put")
    }

    // MARK: - d. the literal the report travels as

    /// The report crosses into the page as a JS string literal — the same escaping the `hello`
    /// reply uses, so a quote in JSON cannot terminate it.
    func testJsStringLiteralFromJSONEscapes() {
        XCTAssertEqual(CratarrBridge.jsStringLiteral(fromJSON: "a'b"), "'a\\'b'", "quote escaped")
        XCTAssertEqual(CratarrBridge.jsStringLiteral(fromJSON: ""), "''", "empty JSON, empty literal")
        let object = ["type": "player", "index": -1] as [String: Any]
        guard let data = try? JSONSerialization.data(withJSONObject: object),
              let json = String(data: data, encoding: .utf8) else {
            XCTFail("fixture serialization failed"); return
        }
        XCTAssertEqual(CratarrBridge.jsStringLiteral(from: object),
                       CratarrBridge.jsStringLiteral(fromJSON: json),
                       "the object form is the JSON form")
    }

    // MARK: - s0. the queue that no longer waits for itself

    /// A five-track queue over a server that takes 200 ms per fetch: the first note must come after
    /// ONE fetch, and the rest of the queue arrives one item per turn after it — inside the window
    /// (`prefetchWindow`, three ahead since the freeze fix) and refilled as the queue moves. On the old code this
    /// fetched all five before `play` (requests == 5, and `plays[0].count == 5`), which is the 26 s
    /// of silence and 3 GB the 200-track measurement in QA.md describes.
    func testAQueuePlaysItsFirstTrackBeforeTheWholeQueueIsFetched() async {
        guard let (server, dir) = makeServer(ids: ["a", "b", "c", "d", "e"]) else { return }
        defer { server.stop(); try? FileManager.default.removeItem(at: dir) }
        server.delayMs = 200
        let rig = makeRig(server)

        let started = Date()
        await rig.model.handlePageMessage(queueMessage(ids: ["a", "b", "c", "d", "e"]))
        let elapsed = Date().timeIntervalSince(started)

        XCTAssertEqual(server.requests, 1, "one fetch before the first note, not five")
        XCTAssertEqual(rig.output.plays.count, 1, "one play attempt")
        XCTAssertEqual(rig.output.plays.first?.count, 1, "the first note is scheduled alone")
        XCTAssertLessThan(elapsed, 0.6, "one delayed fetch, not five")
        print("S0 first note: requests=\(server.requests) elapsed=\(elapsed)")

        await rig.model.waitForPendingTurns()
        // P0 — Changed expectation: this was four appends ([b, c, d, e]) while the prefetch took the
        // whole tail. The window keeps three ahead, and the fourth waits for the queue to move.
        XCTAssertEqual(rig.output.appends.count, 3, "the window, one item per turn")
        let appended = rig.output.appends.flatMap { $0.map { $0.lastPathComponent } }
        XCTAssertEqual(appended, ["b", "c", "d"], "the appended ids, in order")

        // The window slides: moving the queue on fetches the item it had deferred, so nothing is lost.
        await rig.model.handlePageMessage(["type": "player", "op": "next"])
        await rig.model.waitForPendingTurns()
        XCTAssertEqual(server.requests, 5, "the queue moving on fetched the deferred item")
        XCTAssertEqual(rig.output.appends.flatMap { $0.map { $0.lastPathComponent } }.last, "e",
                       "and it was appended, not dropped")
    }

    /// A `pause` sent while the queue's tail is still being fetched must be felt between two items,
    /// not behind the whole fetch. On the old code the pause waited for all three fetches, because
    /// the turnstile serialised it behind the queue's whole fetch.
    func testAPauseSentWhileTheRestIsFetchedIsFelt() async {
        guard let (server, dir) = makeServer(ids: ["a", "b", "c"]) else { return }
        defer { server.stop(); try? FileManager.default.removeItem(at: dir) }
        server.delayMs = 200
        let rig = makeRig(server)

        await rig.model.handlePageMessage(queueMessage(ids: ["a", "b", "c"]))
        await rig.model.handlePageMessage(["type": "player", "op": "pause"])

        XCTAssertTrue(rig.controller.state.paused, "the pause is in the state")
        XCTAssertEqual(rig.output.pauseCalls, 1, "and reached the audio")
        // On the old code this was 3: the pause waited for all three fetches first.
        XCTAssertLessThan(server.requests, 3, "the pause was felt before the whole queue arrived")

        await rig.model.waitForPendingTurns()
        XCTAssertLessThan(server.requests, 3, "a held queue does not keep filling")
    }

    /// P0 — a tap never waits behind a download. The tail is fetched one item per turn, but a turn
    /// fetched a WHOLE file inside the same chain a page message queues behind: with a track that takes
    /// seconds (a 30–100 MB FLAC through the fetcher's byte loop), the owner's `pause` waited for it,
    /// and a 16-track tail kept the chain busy back to back — the 2026-12-27 freeze report.
    /// Here the server holds its answer for 1.5 s, and the pause must be felt inside 0.5 s.
    func testAPauseIsFeltWhileATrackIsStillDownloading() async {
        guard let (server, dir) = makeServer(ids: ["a", "b"]) else { return }
        defer { server.stop(); try? FileManager.default.removeItem(at: dir) }
        server.delayMs = 1_500
        let rig = makeRig(server)

        // The first fetch is the queue's own (it must land before the first note); the second is the
        // prefetch of `b`, and it is the one the pause has to interrupt.
        await rig.model.handlePageMessage(queueMessage(ids: ["a", "b"]))
        var spins = 0
        while server.requests < 2 && spins < 400 {
            try? await Task.sleep(nanoseconds: 5_000_000)
            spins += 1
        }
        XCTAssertEqual(server.requests, 2, "the prefetch of b is in flight before the pause is sent")

        let started = Date()
        await rig.model.handlePageMessage(["type": "player", "op": "pause"])
        let elapsed = Date().timeIntervalSince(started)
        print("P0 pause while a track downloads: \(Int(elapsed * 1000)) ms (the server holds 1 500 ms)")

        XCTAssertTrue(rig.controller.state.paused, "the pause is in the state")
        XCTAssertEqual(rig.output.pauseCalls, 1, "and reached the audio")
        XCTAssertLessThan(elapsed, 0.5, "the pause did not wait for the download to finish")

        // Review round 1 — the interrupted download is not a failure. The cancellation lands while
        // the response's HEADERS are still on their way (the server sleeps before sending them), and
        // that throw is a `URLError(.cancelled)` rather than a `CancellationError` — which the
        // prefetch's own catch used to read as "this track is dead" and keep in `givenUp` forever.
        await rig.model.waitForPendingTurns()
        XCTAssertEqual(rig.controller.nextToPrefetch(), 1, "the interrupted track is still owed")
        await rig.model.handlePageMessage(["type": "player", "op": "play"])
        await rig.model.waitForPendingTurns()
        XCTAssertEqual(rig.output.appends.flatMap { $0.map { $0.lastPathComponent } }, ["b"],
                       "resuming fetched the interrupted track, not one marked dead")
    }

    /// P0 — the prefetch keeps a WINDOW, not the whole tail. The owner's own numbers: three tracks are
    /// fine, sixteen freeze. Sixteen items used to mean fifteen whole-file fetches back to back in the
    /// chain the page's taps share; the window keeps three ahead and refills as the queue moves.
    func testASixteenTrackQueueFetchesAWindowNotTheWholeTail() async {
        let ids = (0..<16).map { "t\($0)" }
        guard let (server, dir) = makeServer(ids: ids) else { return }
        defer { server.stop(); try? FileManager.default.removeItem(at: dir) }
        let rig = makeRig(server)

        await rig.model.handlePageMessage(queueMessage(ids: ids))
        await rig.model.waitForPendingTurns()
        print("P0 sixteen-track tail: requests=\(server.requests) appends=\(rig.output.appends.count)")

        XCTAssertEqual(server.requests, 4, "one track fetched to play, three kept ahead — not sixteen")
        XCTAssertEqual(rig.output.appends.count, 3, "the window, appended in order")
        let appended = rig.output.appends.flatMap { $0.map { $0.lastPathComponent } }
        XCTAssertEqual(appended, ["t1", "t2", "t3"], "the three the window holds")
    }

    /// A MEASUREMENT PIN, not a red: five seconds of playing must send five reports — one per
    /// second. The reporter's own test pins the 1 Hz rule already; this pins the model-level claim
    /// with a number, against QA.md's rate-limit line (which measures `com.apple.audioanalytics`,
    /// not this bridge).
    func testFiveSecondsOfPlayingSendAtMostSixReports() async {
        guard let (server, dir) = makeServer() else { return }
        defer { server.stop(); try? FileManager.default.removeItem(at: dir) }
        let rig = makeRig(server)

        await rig.model.handlePageMessage(queueMessage())
        rig.reports.items.removeAll()
        for _ in 0..<5 {
            rig.time.t += 1.0
            rig.model.tick()
        }
        XCTAssertEqual(rig.reports.items.count, 5, "one report per second, five seconds")
        print("S0 five seconds of playing: \(rig.reports.items.count) reports")
    }

    // MARK: - review round 3: a wind start takes its position from the audio clock

    /// Important — a wind start must remember where the audio clock says the play is BEFORE it
    /// takes off. The model calls `rememberPosition(playedMs())` for pause/toggle/previous but
    /// did not for `wind`, so the hold took off from the state's stale position and the let-go
    /// landed the track in the past. The wall clock is injected, the wind is silent (no fetcher,
    /// no clip player) — only the state is read.
    func testAWindStartRemembersTheAudioClocksPositionBeforeItTakesOff() async {
        guard let (server, dir) = makeServer() else { return }
        defer { server.stop(); try? FileManager.default.removeItem(at: dir) }
        let root = makeTempDir("windstart")
        defer { try? FileManager.default.removeItem(at: root) }
        let output = FakeOutput()
        let reports = ReportBox()
        let clock = TimeBox()          // the controller's wall clock (the wind's own)
        let reporter = PlayerReporter(now: { clock.t }, sink: { reports.items.append($0) })
        reporter.isVisible = true
        var components = URLComponents()
        components.scheme = "http"
        components.host = "127.0.0.1"
        components.port = Int(server.port)
        let base = components.url ?? URL(fileURLWithPath: "/dev/null")
        let controller = AudioController(
            output: output, fetcher: TrackFetcher(), serverBase: base,
            storeRoot: root, reporter: reporter,
            nowMs: { Int64(clock.t * 1000) })
        let model = PlaybackModel(
            controller: controller, reporter: reporter, session: SpySession(),
            playedMs: { 7_000.0 }, durationMs: { output.durationMs })

        await model.handlePageMessage(["type": "player", "op": "queue",
                                       "tracks": [["source": "src", "id": "a", "duration_secs": 60.0]],
                                       "play": true])
        guard controller.state.canWind else {
            XCTFail("the queued item cannot be wound"); return
        }
        await model.handlePageMessage(["type": "player", "op": "wind",
                                       "dir": "forward", "ms": 500.0, "full": 0.9])
        // One second of wall time held, then the pause that interrupts the wind.
        clock.t = 1.0
        await model.handlePageMessage(["type": "player", "op": "pause"])

        XCTAssertEqual(controller.state.positionMs, 11_000,
                       "the wind travelled from the audio clock's 7 000 (7 000 + 4× 1 000), not from the stale 0")
    }
}

/// A `queue` message as the page sends it. Free-standing rather than a method on the test class:
/// the async call crosses an isolation boundary, and capturing a non-Sendable `self` for it is a
/// data-race error, not a warning.
private func queueMessage() -> [String: Any] {
    queueMessage(ids: ["a"])
}

/// The same message for an arbitrary list of ids, all from source `src` (the loopback server's paths).
private func queueMessage(ids: [String]) -> [String: Any] {
    ["type": "player", "op": "queue",
     "tracks": ids.map { ["source": "src", "id": $0] }, "play": true]
}
