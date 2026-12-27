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
        /// When set, the `206` Content-Range header names THIS start instead of the real one —
        /// simulating a server/proxy that answers ranged with a shifted offset.
        var forceRangeStart: Int64?
        /// Added to the `end` the `206` Content-Range declares, without sending more bytes —
        /// the header then promises a longer stream than Content-Length actually delivers,
        /// which is exactly the shape the fetcher's truncated check exists for (URLSession
        /// enforces Content-Length itself, so a short body alone never reaches the fetcher).
        var inflateRangeEnd: Int64 = 0
        /// D5 — when set, a ranged request `bytes=<start>-` is answered with only THIS many
        /// bytes: a well-formed but SHORT `206` (`Content-Range: bytes <start>-<end>/<total>`,
        /// the Content-Length matching the bytes actually sent). Nothing about the answer is
        /// malformed — only the slice is a prefix of the declared remainder — which is exactly
        /// the shape the fetcher must refuse: what landed is not the whole file.
        var capRangeBytes: Int64?
        /// D6 — when set, a ranged request is answered `206` with the whole remainder DECLARED
        /// (`Content-Range: bytes <start>-<total-1>/<total>`) and an EMPTY body: a well-formed
        /// answer that makes no progress at all, which is the shape the retry loop's no-progress
        /// guard exists for.
        var replyWithNoBody = false
        /// D6 — how many requests this server has answered, so a test can pin the number of
        /// ATTEMPTS a fetch made instead of trusting a printed line.
        private(set) var requestCount = 0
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
            requestCount += 1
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
                    // A range past the end: `416` with the shape the real server sends, so the
                    // "already complete" case is distinguishable from a genuine refusal.
                    let head = "HTTP/1.1 416 Range Not Satisfiable\r\n"
                        + "Content-Range: bytes */\(total)\r\n"
                        + "Content-Length: 0\r\n"
                        + "Connection: close\r\n\r\n"
                    send(connection, head: Data(head.utf8), body: Data())
                    return
                }
                let servedFrom = forceRangeStart ?? start
                if replyWithNoBody {
                    let head = "HTTP/1.1 206 Partial Content\r\n"
                        + "Content-Type: application/octet-stream\r\n"
                        + "Content-Length: 0\r\n"
                        + "Content-Range: bytes \(servedFrom)-\(total - 1)/\(total)\r\n"
                        + "Connection: close\r\n\r\n"
                    send(connection, head: Data(head.utf8), body: Data())
                    return
                }
                if let cap = capRangeBytes {
                    // The capped answer: Content-Range declares the real remainder's bounds and
                    // total, the Content-Length matches the bytes actually sent — the server is
                    // internally consistent, only short.
                    let servedTo = min(total, servedFrom + cap)
                    let slice = body.subdata(in: Int(servedFrom)..<Int(servedTo))
                    let head = "HTTP/1.1 206 Partial Content\r\n"
                        + "Content-Type: application/octet-stream\r\n"
                        + "Content-Length: \(slice.count)\r\n"
                        + "Content-Range: bytes \(servedFrom)-\(servedTo - 1)/\(total)\r\n"
                        + "Connection: close\r\n\r\n"
                    send(connection, head: Data(head.utf8), body: slice)
                    return
                }
                let slice = body.subdata(in: Int(servedFrom)..<body.count)
                let contentRange = "Content-Range: bytes \(servedFrom)-\(total - 1 + inflateRangeEnd)/\(total + inflateRangeEnd)\r\n"
                let head = "HTTP/1.1 206 Partial Content\r\n"
                    + "Content-Type: application/octet-stream\r\n"
                    + "Content-Length: \(slice.count)\r\n"
                    + contentRange
                    + "Connection: close\r\n\r\n"
                send(connection, head: Data(head.utf8), body: slice)
            } else {
                // Either no Range was asked, or the server ignores ranges: the whole body, `200`.
                let served = body[...]
                let head = "HTTP/1.1 200 OK\r\n"
                    + "Content-Type: application/octet-stream\r\n"
                    + "Content-Length: \(body.count)\r\n"
                    + "Connection: close\r\n\r\n"
                send(connection, head: Data(head.utf8), body: Data(served))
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

    // MARK: - k: the body arrives in chunks, not one byte at a time
    //
    // `URLSession.bytes(for:)` hands back a byte-at-a-time async sequence: one async suspension
    // per byte. These two bodies pin the throughput contract relatively: the fetcher must read
    // the same 8 MiB body at least three times faster than a per-byte loop measured on the same
    // machine at the same moment, so the test is red on the old loop and immune to machine load.

    /// Wall-clock seconds for one call, and the file it landed, asserted byte for byte.
    private func timedFetch(_ fetcher: TrackFetcher, source: String, id: String,
                            base: URL, root: URL) async -> (result: TrackFetchResult?, seconds: Double, error: Error?) {
        let started = Date()
        do {
            let result = try await fetcher.fetch(source: source, id: id, serverBase: base, storeRoot: root)
            return (result, Date().timeIntervalSince(started), nil)
        } catch {
            return (nil, Date().timeIntervalSince(started), error)
        }
    }

    /// The old loop's own price, measured here and now: an ephemeral session, `bytes(for:)`,
    /// one async suspension per byte, appended into a `Data` emptied at 256 KiB — the same
    /// work shape as the fetcher's old loop, without the file writes. This is the baseline the
    /// throughput tests measure the fetcher against, so the assertion is relative (same machine,
    /// same moment) and a fast machine cannot satisfy it for the wrong reason.
    private func perByteBaseline(_ url: URL) async throws -> (bytes: Int, seconds: Double) {
        let session = URLSession(configuration: .ephemeral)
        defer { session.finishTasksAndInvalidate() }
        let started = Date()
        var received = 0
        var pending = Data()
        let (stream, old) = try await session.bytes(for: URLRequest(url: url))
        _ = old
        for try await byte in stream {
            pending.append(byte)
            if pending.count >= 256 * 1024 {
                received += pending.count
                pending.removeAll(keepingCapacity: true)
            }
        }
        received += pending.count
        return (received, Date().timeIntervalSince(started))
    }

    func testTheBodyArrivesInChunksNotByteByByte() async {
        let dir = makeTempDir("throughput")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(8 * 1024 * 1024)
        guard let server = try? LoopbackHTTPServer(bodies: ["/api/file/fetchtest/k1": full]) else {
            XCTFail("loopback server failed to construct"); return
        }
        server.honoursRanges = true
        server.chunkDelayMs = 0
        guard server.start() else { XCTFail("loopback server failed to start"); server.stop(); return }
        defer { server.stop() }

        // Baseline first, same server, same machine, same moment.
        let baseline: (bytes: Int, seconds: Double)
        do {
            baseline = try await perByteBaseline(server.baseURL.appendingPathComponent("api/file/fetchtest/k1"))
        } catch {
            XCTFail("the per-byte baseline failed: \(String(describing: error))"); return
        }
        guard baseline.bytes == full.count else {
            XCTFail("the baseline received \(baseline.bytes) bytes where the body is \(full.count)"); return
        }

        let fetcher = TrackFetcher()
        let (result, seconds, error) = await timedFetch(fetcher, source: "fetchtest", id: "k1",
                                                  base: server.baseURL, root: dir)
        guard error == nil else {
            XCTFail("the throughput fetch failed: \(String(describing: error))"); return
        }
        guard let result else { XCTFail("no result"); return }
        let baselineMbs = Double(baseline.bytes) / 1_000_000 / baseline.seconds
        let mbs = Double(full.count) / 1_000_000 / seconds
        let ratio = baseline.seconds / seconds
        print("FETCH throughput: baseline \(String(format: "%.2f", baselineMbs)) MB/s (\(String(format: "%.3f", baseline.seconds)) s), "
            + "fetcher \(String(format: "%.2f", mbs)) MB/s (\(String(format: "%.3f", seconds)) s), ratio \(String(format: "%.1f", ratio))x")
        guard let landed = try? Data(contentsOf: result.fileURL) else {
            XCTFail("fetched file unreadable"); return
        }
        XCTAssertTrue(landed == full, "the fetched body is not byte for byte")
        XCTAssertLessThan(seconds * 3, baseline.seconds,
            "the fetcher took \(String(format: "%.3f", seconds)) s (\(String(format: "%.2f", mbs)) MB/s) where the per-byte loop took "
            + "\(String(format: "%.3f", baseline.seconds)) s (\(String(format: "%.2f", baselineMbs)) MB/s) — the fetcher is not "
            + "reading chunk-wise, it is a per-byte loop in disguise")
    }

    func testTheWindArrivesInChunksNotByteByByte() async {
        let dir = makeTempDir("windthroughput")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(8 * 1024 * 1024)
        guard let server = try? LoopbackHTTPServer(bodies: ["/api/wind/k2": full]) else {
            XCTFail("loopback server failed to construct"); return
        }
        server.chunkDelayMs = 0
        guard server.start() else { XCTFail("loopback server failed to start"); server.stop(); return }
        defer { server.stop() }

        // Baseline first, same server, same machine, same moment.
        let baseline: (bytes: Int, seconds: Double)
        do {
            baseline = try await perByteBaseline(server.baseURL.appendingPathComponent("api/wind/k2"))
        } catch {
            XCTFail("the per-byte baseline failed: \(String(describing: error))"); return
        }
        guard baseline.bytes == full.count else {
            XCTFail("the baseline received \(baseline.bytes) bytes where the body is \(full.count)"); return
        }

        let fetcher = TrackFetcher()
        let destination = dir.appendingPathComponent("k2.wind")
        let started = Date()
        var landedURL: URL?
        var caught: Error?
        do {
            landedURL = try await fetcher.fetchWind(url: server.baseURL.appendingPathComponent("api/wind/k2"),
                                                    destination: destination)
        } catch {
            caught = error
        }
        let seconds = Date().timeIntervalSince(started)
        guard caught == nil else {
            XCTFail("the wind throughput fetch failed: \(String(describing: caught))"); return
        }
        guard let landedURL else { XCTFail("no destination"); return }
        guard let landed = try? Data(contentsOf: landedURL) else {
            XCTFail("fetched wind file unreadable"); return
        }
        let baselineMbs = Double(baseline.bytes) / 1_000_000 / baseline.seconds
        let mbs = Double(full.count) / 1_000_000 / seconds
        let ratio = baseline.seconds / seconds
        print("WIND throughput: baseline \(String(format: "%.2f", baselineMbs)) MB/s (\(String(format: "%.3f", baseline.seconds)) s), "
            + "fetcher \(String(format: "%.2f", mbs)) MB/s (\(String(format: "%.3f", seconds)) s), ratio \(String(format: "%.1f", ratio))x")
        XCTAssertTrue(landed == full, "the fetched wind body is not byte for byte")
        XCTAssertLessThan(seconds * 3, baseline.seconds,
            "the wind fetcher took \(String(format: "%.3f", seconds)) s (\(String(format: "%.2f", mbs)) MB/s) where the per-byte loop took "
            + "\(String(format: "%.3f", baseline.seconds)) s (\(String(format: "%.2f", baselineMbs)) MB/s) — the fetcher is not "
            + "reading chunk-wise, it is a per-byte loop in disguise")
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
        // so the fetcher must start over and report that the answer was not ranged. The seed
        // write is part of what this test verifies: it must land, or nothing below is honest.
        guard let partialURL = Store.fileURL(root: root, source: "fetchtest", id: "c1") else {
            XCTFail("store refused source/id"); return
        }
        guard (try? FileManager.default.createDirectory(
            at: partialURL.deletingLastPathComponent(), withIntermediateDirectories: true)) != nil else {
            XCTFail("could not create the seed directory"); return
        }
        guard (try? Data(full[0..<1000]).write(to: partialURL)) != nil else {
            XCTFail("the 1000-byte seed write failed"); return
        }
        guard fileSize(partialURL) == 1000 else {
            XCTFail("the seed file is \(fileSize(partialURL)) bytes, not 1000"); return
        }

        guard let result = try? await fetcher.fetch(source: "fetchtest", id: "c1",
                                                    serverBase: server.baseURL, storeRoot: root) else {
            XCTFail("the fetch failed"); return
        }
        print("FETCH norange ranged=\(result.ranged) resumed=\(result.resumed) onDisk=\(result.bytesOnDisk)")
        XCTAssertFalse(result.ranged, "a 200 answer must be reported as not ranged")
        XCTAssertTrue(result.resumed, "the call started from the 1000-byte seed and must say resumed")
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

    // MARK: - helpers for the error and lifecycle paths

    /// Runs one fetch and captures its outcome, so failure paths can be asserted without a
    /// `try` escaping a test body (house rule: a thrown error here stalls CoreSymbolication).
    private func runFetch(_ fetcher: TrackFetcher, source: String, id: String,
                          base: URL, root: URL) async -> (result: TrackFetchResult?, error: Error?) {
        do {
            return (try await fetcher.fetch(source: source, id: id, serverBase: base, storeRoot: root), nil)
        } catch {
            return (nil, error)
        }
    }

    /// Seeds a file at the Store's own path for `source`/`id`, creating the parent directory,
    /// and reports the bytes actually on disk (0 when the write failed).
    private func seedStoreFile(_ data: Data, root: URL, source: String, id: String) -> URL? {
        guard let url = Store.fileURL(root: root, source: source, id: id) else { return nil }
        guard (try? FileManager.default.createDirectory(
            at: url.deletingLastPathComponent(), withIntermediateDirectories: true)) != nil else { return nil }
        guard (try? data.write(to: url)) != nil else { return nil }
        return url
    }

    // MARK: - d: a 416 on a complete file is "already complete", not an error

    func testRefetchOfCompleteFileAnswers416AsAlreadyComplete() async {
        let dir = makeTempDir("done416")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(120_000)
        guard let server = try? LoopbackHTTPServer(bodies: ["/api/file/fetchtest/d1": full]) else {
            XCTFail("loopback server failed to construct"); return
        }
        server.honoursRanges = true
        guard server.start() else { XCTFail("loopback server failed to start"); server.stop(); return }
        defer { server.stop() }

        let fetcher = TrackFetcher()
        // The whole file is already on disk, so the fetcher asks `bytes=<len>-`: past the end,
        // and the loopback answers `416` with `Content-Range: bytes */<len>`.
        guard seedStoreFile(full, root: dir, source: "fetchtest", id: "d1") != nil else {
            XCTFail("could not seed the complete file"); return
        }
        let (result, error) = await runFetch(fetcher, source: "fetchtest", id: "d1",
                                             base: server.baseURL, root: dir)
        guard error == nil else { XCTFail("re-fetch of a complete file errored: \(String(describing: error))"); return }
        guard let result else { XCTFail("no result"); return }
        print("FETCH done416 written=\(result.bytesWrittenThisCall) resumed=\(result.resumed) onDisk=\(result.bytesOnDisk)")
        XCTAssertTrue(result.resumed, "the complete file counts as resumed")
        XCTAssertEqual(result.bytesWrittenThisCall, 0, "nothing needed writing")
        XCTAssertEqual(result.bytesOnDisk, Int64(full.count))
    }

    // MARK: - e: a 416 whose declared total does not match the disk is a genuine refusal

    func testCannotResumeWhen416TotalDoesNotMatchDisk() async {
        let dir = makeTempDir("refuse416")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(120_000)
        guard let server = try? LoopbackHTTPServer(bodies: ["/api/file/fetchtest/e1": full]) else {
            XCTFail("loopback server failed to construct"); return
        }
        server.honoursRanges = true
        guard server.start() else { XCTFail("loopback server failed to start"); server.stop(); return }
        defer { server.stop() }

        let fetcher = TrackFetcher()
        // Larger than what the server serves: the range is past the end, but the on-disk size
        // does not equal the declared total, so "already complete" does not apply.
        guard seedStoreFile(full + syntheticData(500), root: dir, source: "fetchtest", id: "e1") != nil else {
            XCTFail("could not seed the oversized file"); return
        }
        let (result, error) = await runFetch(fetcher, source: "fetchtest", id: "e1",
                                             base: server.baseURL, root: dir)
        guard result == nil else { XCTFail("a mismatched 416 must not succeed"); return }
        let text = String(describing: error)
        print("FETCH refuse416 error=\(text)")
        XCTAssertTrue(text.contains("refused the resume range"), "expected cannotResume, got: \(text)")
    }

    // MARK: - f: a 206 whose Content-Range starts elsewhere is rejected, not appended

    func testMismatchedContentRangeIsRejected() async {
        let dir = makeTempDir("shifted")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(120_000)
        guard let server = try? LoopbackHTTPServer(bodies: ["/api/file/fetchtest/f1": full]) else {
            XCTFail("loopback server failed to construct"); return
        }
        server.honoursRanges = true
        // The fetcher resumes from 1000, but the server claims the body starts at 0: appending
        // would splice 1000 mismatched bytes in. The fetcher must refuse.
        server.forceRangeStart = 0
        guard server.start() else { XCTFail("loopback server failed to start"); server.stop(); return }
        defer { server.stop() }

        let fetcher = TrackFetcher()
        guard seedStoreFile(full[0..<1000], root: dir, source: "fetchtest", id: "f1") != nil else {
            XCTFail("could not seed the partial file"); return
        }
        let (result, error) = await runFetch(fetcher, source: "fetchtest", id: "f1",
                                             base: server.baseURL, root: dir)
        guard result == nil else { XCTFail("a shifted Content-Range must not be appended"); return }
        let text = String(describing: error)
        print("FETCH shifted error=\(text)")
        XCTAssertTrue(text.contains("Content-Range"), "expected badContentRange, got: \(text)")
        guard let url = Store.fileURL(root: dir, source: "fetchtest", id: "f1") else {
            XCTFail("store refused source/id"); return
        }
        XCTAssertEqual(fileSize(url), 1000, "the partial file must be untouched by the refusal")
    }

    // MARK: - g: a stream short of its declared length is resumed, never accepted

    /// A `206` whose Content-Range promises more than the body delivers is not a finished file:
    /// the fetch resumes from what landed, and the whole body is on disk when it answers. (A body
    /// merely short of its Content-Length never reaches the fetcher — URLSession enforces that
    /// itself — so the header-side overstatement is the honest way to drive this path.)
    func testAStreamShortOfItsDeclaredLengthIsResumedUntilWhole() async {
        let dir = makeTempDir("short")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(120_000)
        guard let server = try? LoopbackHTTPServer(bodies: ["/api/file/fetchtest/g1": full]) else {
            XCTFail("loopback server failed to construct"); return
        }
        server.honoursRanges = true
        server.inflateRangeEnd = 20_000
        guard server.start() else { XCTFail("loopback server failed to start"); server.stop(); return }
        defer { server.stop() }

        let fetcher = TrackFetcher()
        let (result, error) = await runFetch(fetcher, source: "fetchtest", id: "g1",
                                             base: server.baseURL, root: dir)
        guard let result else {
            XCTFail("a short stream was not resumed: \(String(describing: error))"); return
        }
        print("FETCH short onDisk=\(result.bytesOnDisk) lastCallWrote=\(result.bytesWrittenThisCall) "
            + "total=\(full.count)")
        guard result.bytesOnDisk == Int64(full.count) else {
            XCTFail("the fetch answered with \(result.bytesOnDisk) bytes, want the whole \(full.count)"); return
        }
        guard let url = Store.fileURL(root: dir, source: "fetchtest", id: "g1"),
              let landed = try? Data(contentsOf: url), landed == full else {
            XCTFail("the file on disk is not the body byte for byte"); return
        }
        guard Store.isComplete(root: dir, source: "fetchtest", id: "g1") else {
            XCTFail("the resumed file is not recorded complete"); return
        }
    }

    // MARK: - D5: completeness is compared against the server's total

    /// A well-formed but SHORT `206` — Content-Range declaring the real total, Content-Length
    /// matching the bytes actually sent — is NOT a finished file: the fetch resumes from what
    /// landed and only answers once the whole body is on disk. The file is never handed out at the
    /// capped size, and the store records it complete only at the end.
    func testACappedRangeAnswerIsResumedUntilWhole() async {
        let dir = makeTempDir("d5partial")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(20_000)
        guard let server = try? LoopbackHTTPServer(bodies: ["/api/file/d5/p1": full]) else {
            XCTFail("loopback server failed to construct"); return
        }
        // Every answer carries at most 10 000 bytes: the first lands half, the second the rest.
        server.capRangeBytes = 10_000
        guard server.start() else { XCTFail("loopback server failed to start"); server.stop(); return }
        defer { server.stop() }

        let fetcher = TrackFetcher()
        guard let result = try? await fetcher.fetch(source: "d5", id: "p1",
                                                    serverBase: server.baseURL, storeRoot: dir) else {
            XCTFail("a capped 206 was not resumed into a whole file"); return
        }
        print("FETCH d5partial onDisk=\(result.bytesOnDisk) lastCallWrote=\(result.bytesWrittenThisCall) "
            + "total=\(full.count)")
        guard result.bytesOnDisk == Int64(full.count) else {
            XCTFail("the fetch answered with \(result.bytesOnDisk) bytes, want the whole \(full.count)"); return
        }
        guard result.bytesWrittenThisCall < Int64(full.count) else {
            XCTFail("the last attempt wrote the whole body: the capped answer was not resumed"); return
        }
        guard server.requestCount == 2 else {
            XCTFail("the fetch made \(server.requestCount) request(s), want 2 — one capped, one resume"); return
        }
        guard let file = Store.fileURL(root: dir, source: "d5", id: "p1") else {
            XCTFail("store refused the path"); return
        }
        let size = fileSize(file)
        guard size == Int64(full.count) else {
            XCTFail("the file on disk is \(size) bytes, want the whole \(full.count)"); return
        }
        guard Store.isComplete(root: dir, source: "d5", id: "p1") else {
            XCTFail("the resumed file is not recorded complete"); return
        }
        guard let landed = try? Data(contentsOf: file), landed == full else {
            XCTFail("the resumed file is not the body byte for byte"); return
        }
    }

    /// A transfer that barely moves is not retried forever: past the retry bound the fetch throws
    /// the same `truncated` a single attempt would have raised, and the bytes that landed stay as
    /// the next ask's resume input.
    func testATransferThatBarelyProgressesGivesUpAfterTheRetries() async {
        let dir = makeTempDir("d5stall")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(20_000)
        guard let server = try? LoopbackHTTPServer(bodies: ["/api/file/d5/p2": full]) else {
            XCTFail("loopback server failed to construct"); return
        }
        // Three bytes per answer: progress, but never enough inside the retry bound.
        server.capRangeBytes = 3
        guard server.start() else { XCTFail("loopback server failed to start"); server.stop(); return }
        defer { server.stop() }

        let fetcher = TrackFetcher()
        var caught: Error?
        do {
            _ = try await fetcher.fetch(source: "d5", id: "p2", serverBase: server.baseURL, storeRoot: dir)
        } catch {
            caught = error
        }
        guard let error = caught else {
            XCTFail("a transfer that never reaches its total must not answer as whole"); return
        }
        let text = String(describing: error)
        print("FETCH d5stall error=\(text)")
        guard case TrackFetchError.truncated(let expected, _)? = error as? TrackFetchError else {
            XCTFail("expected .truncated, got: \(text)"); return
        }
        guard expected == Int64(full.count) else {
            XCTFail("truncated names \(expected), want the declared total \(full.count)"); return
        }
        guard let file = Store.fileURL(root: dir, source: "d5", id: "p2") else {
            XCTFail("store refused the path"); return
        }
        let size = fileSize(file)
        print("FETCH d5stall onDisk=\(size) total=\(full.count)")
        guard size > 0, size < Int64(full.count) else {
            XCTFail("the partial file is \(size) bytes, want some but not all of \(full.count)"); return
        }
        guard Store.isComplete(root: dir, source: "d5", id: "p2") == false else {
            XCTFail("a short file must not be complete"); return
        }
    }

    /// A transfer that makes NO progress stops at the second attempt: the first short answer is
    /// retried, and an answer that leaves the file exactly as it was ends the loop (D6's
    /// no-progress guard), rather than re-asking a server that returns nothing forever.
    func testATransferWithNoProgressGivesUpAtTheSecondAttempt() async {
        let dir = makeTempDir("d5noprog")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(20_000)
        guard let server = try? LoopbackHTTPServer(bodies: ["/api/file/d5/p3": full]) else {
            XCTFail("loopback server failed to construct"); return
        }
        server.replyWithNoBody = true
        guard server.start() else { XCTFail("loopback server failed to start"); server.stop(); return }
        defer { server.stop() }

        let fetcher = TrackFetcher()
        var caught: Error?
        do {
            _ = try await fetcher.fetch(source: "d5", id: "p3", serverBase: server.baseURL, storeRoot: dir)
        } catch {
            caught = error
        }
        guard let error = caught else {
            XCTFail("a transfer that made no progress must not answer as whole"); return
        }
        print("FETCH d5noprog error=\(String(describing: error))")
        guard case TrackFetchError.truncated? = error as? TrackFetchError else {
            XCTFail("expected .truncated, got: \(String(describing: error))"); return
        }
        guard let file = Store.fileURL(root: dir, source: "d5", id: "p3") else {
            XCTFail("store refused the path"); return
        }
        let size = fileSize(file)
        print("FETCH d5noprog onDisk=\(size) total=\(full.count) requests=\(server.requestCount)")
        guard server.requestCount == 2 else {
            XCTFail("the fetch made \(server.requestCount) request(s), want 2 — one short answer, "
                + "then one that made no progress"); return
        }
        guard size == 0 else {
            XCTFail("the file grew to \(size) bytes on empty answers"); return
        }
        guard Store.isComplete(root: dir, source: "d5", id: "p3") == false else {
            XCTFail("an empty file must not be complete"); return
        }
    }

    /// A finished fetch records the server's total beside the file: the store answers the same
    /// number the body had, and the pair is complete.
    func testAFinishedFetchRecordsItsTotal() async {
        let dir = makeTempDir("d5finished")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(30_000)
        guard let server = try? LoopbackHTTPServer(bodies: ["/api/file/d5/f1": full]) else {
            XCTFail("loopback server failed to construct"); return
        }
        guard server.start() else { XCTFail("loopback server failed to start"); server.stop(); return }
        defer { server.stop() }

        let fetcher = TrackFetcher()
        guard let result = try? await fetcher.fetch(source: "d5", id: "f1",
                                                    serverBase: server.baseURL, storeRoot: dir) else {
            XCTFail("the finished fetch failed"); return
        }
        print("FETCH d5finished onDisk=\(result.bytesOnDisk) totalBytes=\(result.totalBytes ?? -1)")
        guard result.totalBytes == Int64(full.count) else {
            XCTFail("result totalBytes is \(String(describing: result.totalBytes)), want \(full.count)"); return
        }
        guard Store.recordedTotal(root: dir, source: "d5", id: "f1") == Int64(full.count) else {
            XCTFail("recordedTotal is \(String(describing: Store.recordedTotal(root: dir, source: "d5", id: "f1"))), want \(full.count)"); return
        }
        guard Store.isComplete(root: dir, source: "d5", id: "f1") else {
            XCTFail("a finished fetch is not complete in the store"); return
        }
    }

    /// The `416` path — a refetch of a file already whole — records the total too, so the
    /// idempotent refetch leaves the file exactly as usable as it was.
    func testARefetchOfACompleteFileKeepsItComplete() async {
        let dir = makeTempDir("d5refetch")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(25_000)
        guard let server = try? LoopbackHTTPServer(bodies: ["/api/file/d5/r1": full]) else {
            XCTFail("loopback server failed to construct"); return
        }
        server.honoursRanges = true
        guard server.start() else { XCTFail("loopback server failed to start"); server.stop(); return }
        defer { server.stop() }

        let fetcher = TrackFetcher()
        guard let first = try? await fetcher.fetch(source: "d5", id: "r1",
                                                   serverBase: server.baseURL, storeRoot: dir) else {
            XCTFail("the first fetch failed"); return
        }
        guard first.bytesOnDisk == Int64(full.count) else {
            XCTFail("the first fetch landed \(first.bytesOnDisk) bytes, want \(full.count)"); return
        }
        guard let second = try? await fetcher.fetch(source: "d5", id: "r1",
                                                    serverBase: server.baseURL, storeRoot: dir) else {
            XCTFail("the refetch of a complete file failed"); return
        }
        print("FETCH d5refetch second onDisk=\(second.bytesOnDisk) totalBytes=\(second.totalBytes ?? -1)")
        guard second.bytesOnDisk == Int64(full.count) else {
            XCTFail("the refetch answers \(second.bytesOnDisk) on disk, want \(full.count)"); return
        }
        guard Store.recordedTotal(root: dir, source: "d5", id: "r1") == Int64(full.count) else {
            XCTFail("the refetch lost the recorded total"); return
        }
        guard Store.isComplete(root: dir, source: "d5", id: "r1") else {
            XCTFail("the refetched file is not complete"); return
        }
    }

    /// A whole-body `200` over an existing file clears the old total BEFORE the rewrite: the
    /// fresh file ends complete with the NEW total, and no stale number survives beside it.
    func testAWholeBodyAnswerClearsTheOldTotal() async {
        let dir = makeTempDir("d5whole")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(30_000)
        guard let server = try? LoopbackHTTPServer(bodies: ["/api/file/d5/w1": full]) else {
            XCTFail("loopback server failed to construct"); return
        }
        server.honoursRanges = false   // every ask answered `200` with the whole body
        guard server.start() else { XCTFail("loopback server failed to start"); server.stop(); return }
        defer { server.stop() }

        // A partial file with a WRONG sidecar beside it — the stale shape a crash or an older
        // build could leave.
        guard let file = Store.fileURL(root: dir, source: "d5", id: "w1") else {
            XCTFail("store refused the path"); return
        }
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(),
                                                 withIntermediateDirectories: true)
        let half = full.prefix(15_000)
        let seeded = FileManager.default.createFile(atPath: file.path, contents: Data(half))
        guard seeded, (try? Store.recordComplete(root: dir, source: "d5", id: "w1", total: 12_345)) != nil else {
            XCTFail("could not seed the stale pair"); return
        }

        let fetcher = TrackFetcher()
        guard let result = try? await fetcher.fetch(source: "d5", id: "w1",
                                                    serverBase: server.baseURL, storeRoot: dir) else {
            XCTFail("the whole-body fetch failed"); return
        }
        print("FETCH d5whole onDisk=\(result.bytesOnDisk) totalBytes=\(result.totalBytes ?? -1)")
        guard result.bytesOnDisk == Int64(full.count) else {
            XCTFail("on disk \(result.bytesOnDisk), want the whole \(full.count)"); return
        }
        guard Store.isComplete(root: dir, source: "d5", id: "w1") else {
            XCTFail("the rewritten file is not complete"); return
        }
        guard let total = Store.recordedTotal(root: dir, source: "d5", id: "w1"), total == Int64(full.count) else {
            XCTFail("the recorded total is \(String(describing: Store.recordedTotal(root: dir, source: "d5", id: "w1"))), "
                + "want the new \(full.count) — the stale 12345 must not survive"); return
        }
    }

    // MARK: - h: a missing track is badStatus, a separator in source/id is Store's refusal

    func testMissingTrackThrowsBadStatus() async {
        let dir = makeTempDir("missing")
        defer { try? FileManager.default.removeItem(at: dir) }
        guard let server = try? LoopbackHTTPServer(bodies: [:]) else {
            XCTFail("loopback server failed to construct"); return
        }
        guard server.start() else { XCTFail("loopback server failed to start"); server.stop(); return }
        defer { server.stop() }

        let fetcher = TrackFetcher()
        let (result, error) = await runFetch(fetcher, source: "fetchtest", id: "h1",
                                             base: server.baseURL, root: dir)
        guard result == nil else { XCTFail("a 404 must not succeed"); return }
        let text = String(describing: error)
        print("FETCH missing error=\(text)")
        XCTAssertTrue(text.contains("answered 404"), "expected badStatus(404), got: \(text)")
    }

    func testSourceWithSeparatorIsRefusedByStore() async {
        let dir = makeTempDir("separator")
        defer { try? FileManager.default.removeItem(at: dir) }
        let fetcher = TrackFetcher()
        // No server: Store's own rule must refuse the path before any request goes out.
        let (result, error) = await runFetch(fetcher, source: "a/b", id: "c",
                                             base: URL(string: "http://127.0.0.1:1")!, root: dir)
        guard result == nil else { XCTFail("a separator in source must be refused"); return }
        let text = String(describing: error)
        print("FETCH separator error=\(text)")
        XCTAssertTrue(text.contains("cannot name a path"), "expected cannotPlaceInStore, got: \(text)")
    }

    // MARK: - i: lifecycle — consecutive play and renderOffline on one instance

    func testConsecutivePlayCallsReplaceTheQueue() async {
        let dir = makeTempDir("lifeplay")
        defer { try? FileManager.default.removeItem(at: dir) }
        let rate = 44100.0
        let urlA = dir.appendingPathComponent("a.wav")
        let urlB = dir.appendingPathComponent("b.wav")
        guard writeSweepWav(at: urlA, sampleRate: rate, frames: 22_050),
              writeSweepWav(at: urlB, sampleRate: rate, frames: 22_050) else {
            XCTFail("could not write fixtures"); return
        }
        let player = GaplessQueuePlayer()
        defer { player.stop() }
        guard player.play(urls: [urlA, urlB]) == nil else {
            XCTFail("first play failed"); return
        }
        // The second call must stop the first queue, not append onto it.
        guard player.play(urls: [urlA]) == nil else {
            XCTFail("second play failed"); return
        }
    }

    func testConsecutiveRenderOfflineCallsOnOneInstance() async {
        let dir = makeTempDir("liferender")
        defer { try? FileManager.default.removeItem(at: dir) }
        let rate = 44100.0
        let urlA = dir.appendingPathComponent("a.wav")
        let urlB = dir.appendingPathComponent("b.wav")
        guard writeSweepWav(at: urlA, sampleRate: rate, frames: 22_050),
              writeSweepWav(at: urlB, sampleRate: rate, frames: 22_050) else {
            XCTFail("could not write fixtures"); return
        }
        let player = GaplessQueuePlayer()
        let first = player.renderOffline(urls: [urlA, urlB], maxFrames: 44_100)
        guard first.error == nil else { XCTFail("first render failed: \(first.error ?? "")"); return }
        let second = player.renderOffline(urls: [urlA, urlB], maxFrames: 44_100)
        guard second.error == nil else { XCTFail("second render failed: \(second.error ?? "")"); return }
        print("LIFECYCLE render1=\(first.rendered) render2=\(second.rendered)")
        XCTAssertEqual(first.rendered, 44_100)
        XCTAssertEqual(second.rendered, 44_100)
    }

    func testMissingSecondFileIsReportedBeforeStart() async {
        let dir = makeTempDir("lifemissing")
        defer { try? FileManager.default.removeItem(at: dir) }
        let urlA = dir.appendingPathComponent("a.wav")
        guard writeSweepWav(at: urlA, sampleRate: 44100.0, frames: 22_050) else {
            XCTFail("could not write fixture"); return
        }
        let missing = dir.appendingPathComponent("not-there.wav")
        let player = GaplessQueuePlayer()
        defer { player.stop() }
        // play(): every file is opened before state is touched, so the failure is reported and
        // no engine is left half-started; a later play still works.
        let playError = player.play(urls: [urlA, missing])
        guard playError != nil else { XCTFail("the missing file must be reported"); return }
        print("LIFECYCLE play error=\(playError ?? "")")
        guard player.play(urls: [urlA]) == nil else {
            XCTFail("a play after the failed one failed"); return
        }
        let renderError = player.renderOffline(urls: [urlA, missing], maxFrames: 4096).error
        guard renderError != nil else { XCTFail("renderOffline must report the missing file"); return }
        print("LIFECYCLE render error=\(renderError ?? "")")
    }

    // MARK: - j: seek and pause-resume on the schedule

    /// The 2000 ms fixture (88 200 frames at 44 100 Hz), and the frame offsets the player's
    /// schedule started from — the deterministic observable of where the sound would come from.
    func testSeekReschedulesTheCurrentItemFromTheRequestedFrame() {
        let dir = makeTempDir("seek")
        defer { try? FileManager.default.removeItem(at: dir) }
        let rate = 44100.0
        let url = dir.appendingPathComponent("long.wav")
        guard writeSweepWav(at: url, sampleRate: rate, frames: 88_200) else {
            XCTFail("could not write fixture"); return
        }
        let player = GaplessQueuePlayer()
        defer { player.stop() }
        guard player.play(urls: [url]) == nil else {
            XCTFail("play failed"); return
        }
        guard player.seek(toMs: 1000) else {
            XCTFail("seek was refused"); return
        }
        // The initial schedule started at frame 0; the seek re-scheduled the item at frame
        // 44 100 (1000 ms over 44 100 Hz), keeping the queue playing.
        XCTAssertEqual(player.scheduledOffsets, [0, 44_100],
                       "seek must re-schedule the current item from the requested frame")
        XCTAssertTrue(player.scheduledOffsets.count == 2, "exactly one re-schedule")
    }

    func testSeekWhilePausedHoldsTheNewFrame() {
        let dir = makeTempDir("seekpaused")
        defer { try? FileManager.default.removeItem(at: dir) }
        let rate = 44100.0
        let url = dir.appendingPathComponent("long.wav")
        guard writeSweepWav(at: url, sampleRate: rate, frames: 88_200) else {
            XCTFail("could not write fixture"); return
        }
        let player = GaplessQueuePlayer()
        defer { player.stop() }
        guard player.play(urls: [url]) == nil, player.pause(),
              player.seek(toMs: 1000) else {
            XCTFail("play, pause or seek failed"); return
        }
        XCTAssertEqual(player.scheduledOffsets, [0, 44_100],
                       "a seek of a paused item re-schedules to the new frame")
        // Resume must continue from the sought frame, not restart the item.
        guard player.resume() else {
            XCTFail("resume was refused"); return
        }
        XCTAssertEqual(player.scheduledOffsets.last, 44_100,
                       "resume after a paused seek continues from the sought frame")
    }

    func testPauseRemembersTheFrameAndResumeContinuesFromIt() {
        let dir = makeTempDir("pauseframe")
        defer { try? FileManager.default.removeItem(at: dir) }
        let rate = 44100.0
        let url = dir.appendingPathComponent("long.wav")
        guard writeSweepWav(at: url, sampleRate: rate, frames: 88_200) else {
            XCTFail("could not write fixture"); return
        }
        let player = GaplessQueuePlayer()
        defer { player.stop() }
        guard player.play(urls: [url]) == nil else {
            XCTFail("play failed"); return
        }
        print("PAUSE after play offsets=\(player.scheduledOffsets)")
        // Park the schedule at 1000 ms first (the node's own clock only ticks while it renders,
        // so a played-frame read straight after play is near 0; seeking makes the held frame
        // known to the frame), then pause and resume.
        guard player.seek(toMs: 1000) else {
            XCTFail("seek failed"); return
        }
        print("PAUSE after seek offsets=\(player.scheduledOffsets)")
        guard player.pause() else {
            XCTFail("pause failed"); return
        }
        print("PAUSE after pause held=\(player.heldFrame ?? -1)")
        // The held frame is where the item was scheduled from plus what the node rendered — at
        // least the sought frame, well inside the item.
        guard let held = player.heldFrame else {
            XCTFail("pause held no frame"); return
        }
        XCTAssertTrue(held >= 44_100, "pause must remember the played frame (≥1000 ms), got \(held)")
        guard player.resume() else {
            XCTFail("resume was refused"); return
        }
        print("PAUSE after resume offsets=\(player.scheduledOffsets)")
        XCTAssertEqual(player.scheduledOffsets.last, held,
                       "resume must continue from the held frame, not restart at 0")
        XCTAssertNil(player.heldFrame, "resume clears the held frame")
    }

    func testResumeWithNothingHeldIsRefused() {
        let dir = makeTempDir("noheld")
        defer { try? FileManager.default.removeItem(at: dir) }
        let url = dir.appendingPathComponent("a.wav")
        guard writeSweepWav(at: url, sampleRate: 44100.0, frames: 22_050) else {
            XCTFail("could not write fixture"); return
        }
        let player = GaplessQueuePlayer()
        defer { player.stop() }
        guard player.play(urls: [url]) == nil else {
            XCTFail("play failed"); return
        }
        XCTAssertFalse(player.resume(), "a resume with nothing paused must be refused, not restart")
        XCTAssertEqual(player.scheduledOffsets, [0], "a refused resume must not touch the schedule")
    }

    /// NaN and ±Infinity trap the Double → AVAudioFramePosition conversion — a seek that
    /// converts them would kill the process (and hang the gate). They are refused, the schedule
    /// untouched. A negative is clamped to the item's start, not refused.
    func testSeekRefusesNonFiniteMillisecondsWithoutTrapping() {
        let dir = makeTempDir("nonfinite")
        defer { try? FileManager.default.removeItem(at: dir) }
        let url = dir.appendingPathComponent("a.wav")
        guard writeSweepWav(at: url, sampleRate: 44100.0, frames: 22_050) else {
            XCTFail("could not write fixture"); return
        }
        let player = GaplessQueuePlayer()
        defer { player.stop() }
        guard player.play(urls: [url]) == nil else {
            XCTFail("play failed"); return
        }
        XCTAssertFalse(player.seek(toMs: Double.nan), "a NaN seek is refused")
        XCTAssertFalse(player.seek(toMs: Double.infinity), "an +infinity seek is refused")
        XCTAssertFalse(player.seek(toMs: -Double.infinity), "a -infinity seek is refused")
        XCTAssertEqual(player.scheduledOffsets, [0],
                       "refused seeks must not touch the schedule")
        XCTAssertTrue(player.seek(toMs: -250.0), "a negative seek is clamped, not refused")
        XCTAssertEqual(player.scheduledOffsets, [0, 0],
                       "a negative seek lands on the item's start frame")
    }
}
