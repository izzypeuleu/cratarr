import XCTest
import Network
import AVFoundation

@testable import Cratarr

/// P3.2 — the fetch path and the gate: bytes over HTTP with ranges and resume, and P0.6's join
/// number measured through that real fetch path.
///
/// Everything here runs against a loopback HTTP server the test itself starts (`LoopbackHTTPServer`
/// below, bound to 127.0.0.1 on an ephemeral port, stopped in `defer`) — no network, no real host.
/// The gate renders the join through `GaplessQueuePlayer.renderOffline`, the same manual-rendering
/// seam the probe used, and applies the probe's own threshold: fixtures loud to the split, so any
/// silence at the seam is silence the join gained.
///
/// House rules for this target (see BridgeTests.swift): never `throw` from a test body and never
/// `XCTUnwrap` — a thrown error here hangs CoreSymbolication for 10+ minutes — so every failure
/// path is `guard ... else { print; XCTFail; return }`, and `try` never appears outside `try?`.
final class AudioFetchTests: XCTestCase {

    // MARK: - Loopback server

    /// A minimal HTTP/1.1 file server on 127.0.0.1, an ephemeral port, serving fixed bodies.
    /// `honoursRanges == false` makes it answer every request with `200` and the whole body —
    /// the "no range support" case. `chunkDelayMs` throttles the body so a test can kill a
    /// download mid-flight deterministically.
    private final class LoopbackHTTPServer: @unchecked Sendable {
        private let queue = DispatchQueue(label: "loopback.http")
        private let listener: NWListener
        private var connections: [NWConnection] = []
        private let bodies: [String: Data]
        private let ready = DispatchSemaphore(value: 0)
        var honoursRanges = true
        var chunkDelayMs: UInt32 = 0
        private(set) var port: UInt16 = 0

        init(bodies: [String: Data]) throws {
            self.bodies = bodies
            let params = NWParameters.tcp
            params.allowLocalEndpointReuse = true
            listener = try NWListener(using: params, on: .any)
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
            let ok = ready.wait(timeout: .now() + 5) == .success && port != 0
            return ok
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
                sendSimple(connection, status: "400 Bad Request", body: Data())
                return
            }
            let rawPath = requestLine[1].split(separator: "?").first.map(String.init)
            let path = rawPath ?? String(requestLine[1])
            var rangeStart: Int64?
            for line in lines.dropFirst() {
                let parts = line.split(separator: ":", maxSplits: 1)
                guard parts.count == 2, parts[0].lowercased() == "range" else { continue }
                // "bytes=<start>-"
                let spec = parts[1].trimmingCharacters(in: .whitespaces)
                guard spec.hasPrefix("bytes=") else { continue }
                let rest = spec.dropFirst("bytes=".count)
                let digits = rest.hasSuffix("-") ? rest.dropLast() : rest
                guard let start = Int64(String(digits)) else { continue }
                rangeStart = start
            }
            guard let body = bodies[path] else {
                sendSimple(connection, status: "404 Not Found", body: Data())
                return
            }
            let total = Int64(body.count)
            if let start = rangeStart, honoursRanges {
                guard start >= 0, start < total else {
                    sendSimple(connection, status: "416 Range Not Satisfiable", body: Data())
                    return
                }
                let slice = body.subdata(in: Int(start)..<body.count)
                let contentRange = "Content-Range: bytes \(start)-\(total - 1)/\(total)\r\n"
                let head = "HTTP/1.1 206 Partial Content\r\n"
                    + "Content-Type: application/octet-stream\r\n"
                    + "Content-Length: \(slice.count)\r\n"
                    + contentRange
                    + "Connection: close\r\n\r\n"
                send(connection, head: Data(head.utf8), body: slice)
            } else {
                // Either no Range was asked, or the server ignores ranges: the whole body, `200`.
                let head = "HTTP/1.1 200 OK\r\n"
                    + "Content-Type: application/octet-stream\r\n"
                    + "Content-Length: \(body.count)\r\n"
                    + "Connection: close\r\n\r\n"
                send(connection, head: Data(head.utf8), body: body)
            }
        }

        private func sendSimple(_ connection: NWConnection, status: String, body: Data) {
            let head = "HTTP/1.1 \(status)\r\nContent-Length: \(body.count)\r\nConnection: close\r\n\r\n"
            send(connection, head: Data(head.utf8), body: body)
        }

        private func send(_ connection: NWConnection, head: Data, body: Data) {
            connection.send(content: head, completion: .contentProcessed { [weak self] error in
                guard error == nil else { connection.cancel(); return }
                self?.sendChunks(connection, body: body, offset: 0)
            })
        }

        private func sendChunks(_ connection: NWConnection, body: Data, offset: Int) {
            guard offset < body.count else {
                connection.send(content: nil, completion: .contentProcessed { _ in connection.cancel() })
                return
            }
            let end = min(offset + 16 * 1024, body.count)
            connection.send(content: body.subdata(in: offset..<end), completion: .contentProcessed { [weak self] error in
                guard error == nil else { connection.cancel(); return }
                if let delay = self?.chunkDelayMs, delay > 0 {
                    self?.queue.asyncAfter(deadline: .now() + Double(delay) / 1000) { [weak self] in
                        self?.sendChunks(connection, body: body, offset: end)
                    }
                } else {
                    self?.sendChunks(connection, body: body, offset: end)
                }
            })
        }
    }

    // MARK: - Fixtures

    /// Deterministic pseudo-random bytes (xorshift-free: an LCG), so a test can compare byte for byte.
    private func syntheticData(_ count: Int) -> Data {
        var bytes = [UInt8](repeating: 0, count: count)
        var state: UInt64 = 0x9E37_79B9_7F4A_7C15
        for i in 0..<count {
            state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
            bytes[i] = UInt8(truncatingIfNeeded: state >> 33)
        }
        return Data(bytes)
    }

    /// A mono PCM WAV of a loud sine sweep (220 → 880 Hz), written through `AVAudioFile` itself.
    /// No audio is committed; the file lives in a temp dir and dies with the test.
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
        let format = file.processingFormat
        guard let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 4096) else { return false }
        var written: Int64 = 0
        let seconds = Double(frames) / sampleRate
        while written < frames {
            let n = min(4096, frames - written)
            buffer.frameLength = AVAudioFrameCount(n)
            if let ch = buffer.floatChannelData?[0] {
                for i in 0..<Int(n) {
                    let t = Double(written + Int64(i)) / sampleRate
                    let freq = 220.0 + 660.0 * (t / seconds)
                    ch[i] = Float(0.4 * sin(2 * Double.pi * freq * t))
                }
            }
            do { try file.write(from: buffer) } catch { return false }
            written += n
        }
        return true
    }

    private func fileSize(_ url: URL) -> Int64 {
        (try? FileManager.default.attributesOfItem(atPath: url.path)[.size] as? Int64) ?? 0
    }

    private func makeTempDir(_ name: String) -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("app.cratarr.ios.tests.fetch." + name + "." + UUID().uuidString, isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    /// The probe's own instrument: longest run of near-silence inside a window, in samples.
    private func longestSilence(_ samples: [Float], around: Int, window: Int) -> Int {
        let low = max(0, around - window)
        let high = min(samples.count, around + window)
        guard low < high else { return -1 }
        var best = 0
        var run = 0
        for index in low..<high {
            if abs(samples[index]) <= 1e-3 {
                run += 1
                if run > best { best = run }
            } else {
                run = 0
            }
        }
        return best
    }

    /// Starts a fetch as a task, waits until the file on disk reaches `cancelAt` bytes, cancels,
    /// and returns the size that was on disk when the kill landed.
    private func killMidway(_ fetcher: TrackFetcher, source: String, id: String,
                            base: URL, root: URL, cancelAt: Int64) async -> Int64? {
        guard let fileURL = Store.fileURL(root: root, source: source, id: id) else { return nil }
        let task = Task {
            try await fetcher.fetch(source: source, id: id, serverBase: base, storeRoot: root)
        }
        var waited = 0
        while waited < 2000 {
            if fileSize(fileURL) >= cancelAt { break }
            do { try await Task.sleep(nanoseconds: 10_000_000) } catch { break }
            waited += 1
        }
        task.cancel()
        _ = await task.result
        let size = fileSize(fileURL)
        guard size >= cancelAt else { return nil }
        return size
    }

    // MARK: - a: a two-request ranged fetch is byte for byte

    func testRangedFetchReconstructsFileExactly() async {
        let dir = makeTempDir("range")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(3 * 1024 * 1024)
        guard let server = try? LoopbackHTTPServer(bodies: ["/api/file/fetchtest/a1": full]) else {
            XCTFail("loopback server failed to construct"); return
        }
        server.honoursRanges = true
        server.chunkDelayMs = 5
        guard server.start() else { XCTFail("loopback server failed to start"); server.stop(); return }
        defer { server.stop() }

        let fetcher = TrackFetcher()
        let root = dir
        guard let killedAt = await killMidway(fetcher, source: "fetchtest", id: "a1",
                                              base: server.baseURL, root: root, cancelAt: 300_000) else {
            XCTFail("the first (killed) request never reached \(300_000) bytes on disk")
            return
        }
        print("FETCH range killed at \(killedAt) of \(full.count) bytes")

        guard let result = try? await fetcher.fetch(source: "fetchtest", id: "a1",
                                                    serverBase: server.baseURL, storeRoot: root) else {
            XCTFail("the resumed ranged fetch failed"); return
        }
        print("FETCH range resumedFrom=\(killedAt) written=\(result.bytesWrittenThisCall) "
            + "onDisk=\(result.bytesOnDisk) ranged=\(result.ranged)")
        XCTAssertTrue(result.ranged, "server answered 206 but the result does not say ranged")
        XCTAssertTrue(result.resumed, "the resumed fetch does not say resumed")
        XCTAssertEqual(result.bytesOnDisk, Int64(full.count), "bytes on disk ≠ declared length")
        guard let landed = try? Data(contentsOf: result.fileURL) else {
            XCTFail("fetched file unreadable"); return
        }
        // A plain `==`, not XCTAssertEqual: handing XCTest two multi-megabyte Datas sends it into
        // its diff machinery, which on this simulator stalls the run instead of reporting.
        print("FETCH range landed=\(landed.count) equal=\(landed == full)")
        XCTAssertTrue(landed == full, "the two-request fetch is not byte for byte")
    }

    // MARK: - b: a killed download resumes instead of restarting

    func testResumeContinuesInsteadOfRestarting() async {
        let dir = makeTempDir("resume")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(2 * 1024 * 1024)
        guard let server = try? LoopbackHTTPServer(bodies: ["/api/file/fetchtest/b1": full]) else {
            XCTFail("loopback server failed to construct"); return
        }
        server.honoursRanges = true
        server.chunkDelayMs = 5
        guard server.start() else { XCTFail("loopback server failed to start"); server.stop(); return }
        defer { server.stop() }

        let fetcher = TrackFetcher()
        let root = dir
        guard let killedAt = await killMidway(fetcher, source: "fetchtest", id: "b1",
                                              base: server.baseURL, root: root, cancelAt: 200_000) else {
            XCTFail("the killed request never reached \(200_000) bytes on disk"); return
        }
        guard let result = try? await fetcher.fetch(source: "fetchtest", id: "b1",
                                                    serverBase: server.baseURL, storeRoot: root) else {
            XCTFail("the resume fetch failed"); return
        }
        // The proof of resume is arithmetic: the second call sent exactly the remainder, so the
        // first request's bytes were kept, not thrown away.
        let remainder = Int64(full.count) - killedAt
        print("FETCH resume killedAt=\(killedAt) remainder=\(remainder) written=\(result.bytesWrittenThisCall)")
        XCTAssertEqual(result.bytesWrittenThisCall, remainder,
                       "the resume sent \(result.bytesWrittenThisCall) bytes where the remainder is \(remainder)")
        XCTAssertEqual(result.ranged, true, "resume was not served as a range")
        XCTAssertEqual(result.bytesOnDisk, Int64(full.count))
        guard let landed = try? Data(contentsOf: result.fileURL) else {
            XCTFail("resumed file unreadable"); return
        }
        print("FETCH resume landed=\(landed.count) equal=\(landed == full)")
        XCTAssertTrue(landed == full, "the resumed file differs from the original")
    }

    // MARK: - c: a server without range support still yields a correct file, and says so

    func testServerWithoutRangeSupportServesWholeAndReports() async {
        let dir = makeTempDir("norange")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(150_000)
        guard let server = try? LoopbackHTTPServer(bodies: ["/api/file/fetchtest/c1": full]) else {
            XCTFail("loopback server failed to construct"); return
        }
        server.honoursRanges = false
        guard server.start() else { XCTFail("loopback server failed to start"); server.stop(); return }
        defer { server.stop() }

        let fetcher = TrackFetcher()
        let root = dir
        // A partial file sits there from a "previous" run: the server ignores the Range header,
        // so the fetcher must start over and report that the answer was not ranged.
        guard let partialURL = Store.fileURL(root: root, source: "fetchtest", id: "c1") else {
            XCTFail("store refused source/id"); return
        }
        try? Data(full[0..<1000]).write(to: partialURL)

        guard let result = try? await fetcher.fetch(source: "fetchtest", id: "c1",
                                                    serverBase: server.baseURL, storeRoot: root) else {
            XCTFail("the fetch failed"); return
        }
        print("FETCH norange ranged=\(result.ranged) onDisk=\(result.bytesOnDisk)")
        XCTAssertFalse(result.ranged, "a 200 answer must be reported as not ranged")
        XCTAssertEqual(result.bytesOnDisk, Int64(full.count))
        guard let landed = try? Data(contentsOf: result.fileURL) else {
            XCTFail("fetched file unreadable"); return
        }
        print("FETCH norange landed=\(landed.count) equal=\(landed == full)")
        XCTAssertTrue(landed == full, "the whole-body answer is not byte for byte")
    }

    // MARK: - THE GATE: P0.6's number, through the real fetch path

    func testGateJoinSilenceThroughFetchPath() async {
        let dir = makeTempDir("gate")
        defer { try? FileManager.default.removeItem(at: dir) }
        let rate = 44100.0
        let framesA: Int64 = 88_200   // 2.0 s
        let framesB: Int64 = 66_150   // 1.5 s
        let urlA = dir.appendingPathComponent("a.wav")
        let urlB = dir.appendingPathComponent("b.wav")
        guard writeSweepWav(at: urlA, sampleRate: rate, frames: framesA) else {
            XCTFail("could not write fixture A"); return
        }
        guard writeSweepWav(at: urlB, sampleRate: rate, frames: framesB) else {
            XCTFail("could not write fixture B"); return
        }
        guard let bytesA = try? Data(contentsOf: urlA), let bytesB = try? Data(contentsOf: urlB) else {
            XCTFail("fixtures unreadable after writing"); return
        }

        guard let server = try? LoopbackHTTPServer(bodies: [
            "/api/file/gate/trackA": bytesA,
            "/api/file/gate/trackB": bytesB,
        ]) else {
            XCTFail("loopback server failed to construct"); return
        }
        server.honoursRanges = true
        guard server.start() else { XCTFail("loopback server failed to start"); server.stop(); return }
        defer { server.stop() }

        let fetcher = TrackFetcher()
        let root = dir
        guard let fetchedA = try? await fetcher.fetch(source: "gate", id: "trackA",
                                                      serverBase: server.baseURL, storeRoot: root),
              let fetchedB = try? await fetcher.fetch(source: "gate", id: "trackB",
                                                      serverBase: server.baseURL, storeRoot: root) else {
            XCTFail("the gate fetches failed"); return
        }
        print("GATE fetch A onDisk=\(fetchedA.bytesOnDisk) ranged=\(fetchedA.ranged), "
            + "B onDisk=\(fetchedB.bytesOnDisk) ranged=\(fetchedB.ranged)")

        let player = GaplessQueuePlayer()
        let overRender = 8192
        let target = Int(framesA + framesB) + overRender
        let (samples, rendered, error) = player.renderOffline(urls: [fetchedA.fileURL, fetchedB.fileURL],
                                                             maxFrames: target)
        guard error == nil else { XCTFail("offline render failed: \(error ?? "")"); return }
        let seam = Int(framesA)
        let silence = longestSilence(samples, around: seam, window: 22_050)
        let lastLoud = samples.lastIndex { abs($0) > 1e-3 } ?? -1
        print("GATE seam=\(seam) silenceAtSeam=\(silence) rendered=\(rendered) "
            + "lastLoud=\(lastLoud) declaredEnd=\(Int(framesA + framesB))")
        XCTAssertEqual(rendered, target, "the render stopped short of its target")
        XCTAssertGreaterThanOrEqual(lastLoud, Int(framesA + framesB) - 512,
                                    "audio ends before the declared end")
        XCTAssertLessThanOrEqual(lastLoud, Int(framesA + framesB) + 512,
                                 "audio runs past the declared end")
        // What "silence" means here: the longest RUN of samples below the probe's threshold, so a
        // value of 1 is one isolated zero-crossing of the sine, which cannot be a gap — a gap is
        // thousands of consecutive samples. Measured against the same instrument INSIDE a track:
        // if the join introduced anything, the seam would run longer than the music does.
        let interior = longestSilence(samples, around: seam / 2, window: 22_050)
        print("GATE interiorSilence=\(interior)")
        // The probe's own bound, unchanged (GaplessProbeTests asserts <= 2 as well), and never more
        // than the content carries inside a track.
        XCTAssertLessThanOrEqual(silence, max(2, interior),
            "\(silence) silent samples at the join of the fetched queue, versus \(interior) inside a track")
    }
}
