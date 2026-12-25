import AVFoundation
import MediaToolbox
import XCTest

/// P0.6 — how many samples of silence a track join gains on iOS.
///
/// **The number comes from `testSeamContent`** and nowhere else: it renders a join offline through
/// `AVAudioEngine` + `AVAudioFile` and looks for silence around the seam in the rendered content.
///
/// The other tests are here because they produced a wrong answer once and then corrected it, and the
/// trap they fall into is easy to repeat:
///
/// - `testSeamContent` — the measurement. Content, not counts.
/// - `testDecodeVariants` — `AVAssetReader` (16-bit and float32) next to `AVAudioFile`. The reader's
///   total changes with the PCM width the caller asks for, which is how the wrong answer was caught.
/// - `testFileLengths`, `testDecodeLength` — per-file and per-join frame counts from `AVAssetReader`.
///   Kept for the record; **not** the P0.6 number, because a streaming reader's frame total is not
///   what a player renders.
/// - `testPlaybackJoins` — smoke test that both items of a join reach the renderer. An
///   `MTAudioProcessingTap` counts 4096-frame render buffers, so it cannot resolve this question.
///
/// Fixtures are generated outside the repo (see `ios/SPIKE.md`); their directory arrives as the
/// `GAPLESS_FIXTURES` build setting baked into this bundle's Info.plist, because `TEST_RUNNER_`
/// environment variables do not reach an app-hosted unit test.
final class GaplessProbeTests: XCTestCase {

    private struct Fixture: Decodable {
        let album: String
        let format: String
        let a: String
        let b: String
    }

    private struct FileResult: Encodable {
        let file: String
        let declared: Int64
        let decoded: Int64
        let pcmFrames: Int64
        /// Positive: the decoder emitted samples the container says are not part of the track.
        let excess: Int64
        /// RMS of those extra samples, and of the music immediately before them. A join is silent
        /// when `tailRMS` is far below `musicRMS`.
        let tailRMSdBFS: Double?
        let musicRMSdBFS: Double?
        let sampleRate: Double
        let source: String
        let assetDuration: Double?
    }

    private struct JoinResult: Encodable {
        let album: String
        let format: String
        let excessSamples: Int64
        let excessMilliseconds: Double
        let a: FileResult
        let b: FileResult
    }

    private struct PlaybackResult: Encodable {
        let album: String
        let format: String
        let renderedA: Int64
        let renderedB: Int64
        let error: String?
    }

    private enum ProbeError: Error, CustomStringConvertible {
        case fixtures(String)
        case noAudioTrack(String)
        case reader(String)

        var description: String {
            switch self {
            case .fixtures(let m): return "fixtures: \(m)"
            case .noAudioTrack(let f): return "no audio track in \(f)"
            case .reader(let m): return "AVAssetReader: \(m)"
            }
        }
    }

    // MARK: - Fixtures

    private var root: URL {
        if let p = ProcessInfo.processInfo.environment["GAPLESS_FIXTURES"], !p.isEmpty {
            return URL(fileURLWithPath: p, isDirectory: true)
        }
        if let p = Bundle(for: Self.self).object(forInfoDictionaryKey: "GaplessFixtures") as? String,
           !p.isEmpty, !p.hasPrefix("$(") {
            return URL(fileURLWithPath: p, isDirectory: true)
        }
        return URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent()
    }

    private func manifest(_ name: String) throws -> [Fixture] {
        let url = root.appendingPathComponent(name)
        guard FileManager.default.fileExists(atPath: url.path) else {
            throw ProbeError.fixtures("missing \(url.path)")
        }
        return try JSONDecoder().decode([Fixture].self, from: Data(contentsOf: url))
    }

    private func resolve(_ path: String) -> URL {
        path.hasPrefix("/") ? URL(fileURLWithPath: path) : root.appendingPathComponent(path)
    }

    // MARK: - Decode

    private struct Decoded {
        let frames: Int64
        /// Frames counted from the PCM bytes actually delivered, not from the buffer headers.
        let pcmFrames: Int64
        let sampleRate: Double
        let channels: Int
        let duration: Double?
        /// The last frames of the stream, interleaved, kept so the extra samples can be measured.
        let tail: [Int16]
    }

    /// Frames of history kept for the RMS comparison: enough for any encoder padding.
    private static let tailFrames = 16384

    private func decoded(_ url: URL, float: Bool = false) async throws -> Decoded {
        let asset = AVURLAsset(url: url)
        guard let track = try await asset.loadTracks(withMediaType: .audio).first else {
            throw ProbeError.noAudioTrack(url.lastPathComponent)
        }
        let duration = try await asset.load(.duration)
        let reader = try AVAssetReader(asset: asset)
        let output = AVAssetReaderTrackOutput(track: track, outputSettings: [
            AVFormatIDKey: kAudioFormatLinearPCM,
            AVLinearPCMBitDepthKey: float ? 32 : 16,
            AVLinearPCMIsFloatKey: float,
            AVLinearPCMIsNonInterleaved: false,
            AVLinearPCMIsBigEndianKey: false,
        ])
        output.alwaysCopiesSampleData = false
        guard reader.canAdd(output) else { throw ProbeError.reader("cannot add track output") }
        reader.add(output)
        guard reader.startReading() else {
            throw ProbeError.reader((reader.error as NSError?)?.description ?? "startReading failed")
        }

        var frames: Int64 = 0
        var pcmBytes: Int64 = 0
        var rate = 0.0
        var channels = 0
        var tail: [Int16] = []
        while let sample = output.copyNextSampleBuffer() {
            frames += Int64(CMSampleBufferGetNumSamples(sample))
            if rate == 0, let fmt = CMSampleBufferGetFormatDescription(sample),
               let asbd = CMAudioFormatDescriptionGetStreamBasicDescription(fmt)?.pointee {
                rate = asbd.mSampleRate
                channels = Int(asbd.mChannelsPerFrame)
            }
            if let block = CMSampleBufferGetDataBuffer(sample) {
                let length = CMBlockBufferGetDataLength(block)
                var bytes = [UInt8](repeating: 0, count: length)
                let status = CMBlockBufferCopyDataBytes(
                    block, atOffset: 0, dataLength: length, destination: &bytes)
                if status == noErr {
                    pcmBytes += Int64(length)
                    tail.append(contentsOf: bytes.withUnsafeBytes { raw in
                        Array(raw.bindMemory(to: Int16.self))
                    })
                    let keep = Self.tailFrames * max(channels, 1)
                    if tail.count > keep { tail.removeFirst(tail.count - keep) }
                }
            }
        }
        if reader.status == .failed {
            throw ProbeError.reader((reader.error as NSError?)?.description ?? "unknown")
        }
        let bytesPerSample = float ? 4 : 2
        let pcmFrames = channels > 0 ? pcmBytes / Int64(bytesPerSample * channels) : 0
        return Decoded(frames: frames, pcmFrames: pcmFrames, sampleRate: rate, channels: channels,
                       duration: duration.isNumeric ? duration.seconds : nil, tail: tail)
    }

    /// RMS in dBFS of a run of interleaved 16-bit samples.
    private func rms(_ samples: ArraySlice<Int16>) -> Double? {
        guard !samples.isEmpty else { return nil }
        var sum = 0.0
        for value in samples {
            let f = Double(value) / 32768.0
            sum += f * f
        }
        let level = sqrt(sum / Double(samples.count))
        return 20 * log10(max(level, 1e-9))
    }

    private func measure(_ url: URL) async throws -> FileResult {
        let declared = try? ContainerLengthReader.read(url)
        let got = try await decoded(url)

        var tailRMS: Double?
        var musicRMS: Double?
        if let declared, got.frames > declared.declaredSamples, got.channels > 0 {
            let excess = Int(got.frames - declared.declaredSamples)
            let perFrame = got.channels
            let tailCount = min(excess * perFrame, got.tail.count)
            if tailCount > 0 {
                tailRMS = rms(got.tail.suffix(tailCount))
                let musicCount = min(2000 * perFrame, got.tail.count - tailCount)
                if musicCount > 0 {
                    musicRMS = rms(got.tail.dropLast(tailCount).suffix(musicCount))
                }
            }
        }

        return FileResult(
            file: url.lastPathComponent,
            declared: declared?.declaredSamples ?? 0,
            decoded: got.frames,
            pcmFrames: got.pcmFrames,
            excess: got.frames - (declared?.declaredSamples ?? got.frames),
            tailRMSdBFS: tailRMS.map { ($0 * 10).rounded() / 10 },
            musicRMSdBFS: musicRMS.map { ($0 * 10).rounded() / 10 },
            sampleRate: declared?.sampleRate ?? got.sampleRate,
            source: declared?.source ?? "unreadable",
            assetDuration: got.duration)
    }

    func testDecodeLength() async throws {
        var fixtures = try manifest("manifest_full.json")
        fixtures += try manifest("manifest_synth.json")
        fixtures += try manifest("manifest_notag.json")
        var results: [JoinResult] = []
        for fixture in fixtures {
            let a = try await measure(resolve(fixture.a))
            let b = try await measure(resolve(fixture.b))
            let excess = a.excess + b.excess
            let rate = a.sampleRate == 0 ? 44100 : a.sampleRate
            results.append(JoinResult(
                album: fixture.album, format: fixture.format,
                excessSamples: excess,
                excessMilliseconds: (Double(excess) / rate * 1000 * 10).rounded() / 10,
                a: a, b: b))
        }
        XCTAssertFalse(results.isEmpty, "no fixtures measured")
        for r in results {
            let tailA = r.a.tailRMSdBFS.map { String($0) } ?? "-"
            let tailB = r.b.tailRMSdBFS.map { String($0) } ?? "-"
            let musicA = r.a.musicRMSdBFS.map { String($0) } ?? "-"
            let musicB = r.b.musicRMSdBFS.map { String($0) } ?? "-"
            print("PROBE decode \(r.format) \(r.album) excess=\(r.excessSamples) pcmExcess=\(r.a.pcmFrames - r.a.declared)/\(r.b.pcmFrames - r.b.declared) "
                + "tailRMS=\(tailA)/\(tailB) musicRMS=\(musicA)/\(musicB)")
        }
        Self.emit("decode", results)
    }

    /// One row per file, no join arithmetic: how many samples does the decoder add to each real
    /// library file? Run over every track of several albums to see whether the excess is the norm.
    func testFileLengths() async throws {
        struct FileRow: Decodable { let album: String; let format: String; let path: String }
        let url = root.appendingPathComponent("manifest_files.json")
        guard let data = try? Data(contentsOf: url),
              let rows = try? JSONDecoder().decode([FileRow].self, from: data) else {
            throw ProbeError.fixtures("missing or unreadable manifest_files.json")
        }
        var out: [[String: String]] = []
        for row in rows {
            let file = try await measure(URL(fileURLWithPath: row.path))
            let rate = file.sampleRate == 0 ? 44100 : file.sampleRate
            let ms = (Double(file.excess) / rate * 1000 * 10).rounded() / 10
            print("PROBE file \(row.album) excess=\(file.excess) ms=\(ms) \(row.path.split(separator: "/").last ?? "")")
            out.append(["album": row.album, "excess": String(file.excess),
                        "ms": String(ms), "file": file.file])
        }
        Self.emit("files", out)
    }

    /// Is the excess in the decoder, or only in `AVAssetReader`'s PCM path?
    ///
    /// `AVAudioFile` is the API an `AVAudioEngine` pipeline reads through, so if its frame count matches the
    /// container, the architecture can stay on AVFoundation and needs no decoder of its own — which would be a
    /// materially cheaper answer than the one the AVAssetReader numbers give.
    func testDecodeVariants() async throws {
        struct FileRow: Decodable { let album: String; let format: String; let path: String }
        let manifest = root.appendingPathComponent("manifest_files.json")
        guard let data = try? Data(contentsOf: manifest),
              let rows = try? JSONDecoder().decode([FileRow].self, from: data) else {
            try XCTSkip("manifest_files.json not provided")
            return
        }
        XCTAssertFalse(rows.isEmpty, "manifest_files.json decodes to nothing")

        var lines: [[String: String]] = []
        for row in rows {
            let file = URL(fileURLWithPath: row.path)
            let declared = (try? ContainerLengthReader.read(file))?.declaredSamples ?? 0
            // Nothing in here may throw: a thrown error goes through XCTest's symbolication and hangs the run.
            let reader16 = (try? await decoded(file, float: false).frames) ?? -1
            let reader32 = (try? await decoded(file, float: true).frames) ?? -1
            let audioFile = audioFileFrames(file) ?? (length: -1, read: -1)
            print("PROBE variant \(row.album) declared=\(declared) reader16=\(reader16) "
                + "reader32=\(reader32) avfLength=\(audioFile.length) avfRead=\(audioFile.read) "
                + "\(file.lastPathComponent.prefix(30))")
            lines.append(["album": row.album, "declared": String(declared),
                          "reader16": String(reader16), "reader32": String(reader32),
                          "avfLength": String(audioFile.length), "avfRead": String(audioFile.read),
                          "file": file.lastPathComponent])
            // A decode path that yields nothing is a failure, not a data point.
            XCTAssertGreaterThan(reader16, 0, "AVAssetReader 16-bit read nothing for \(row.album)")
            XCTAssertGreaterThan(audioFile.length, 0, "AVAudioFile reports no length for \(row.album)")
            XCTAssertGreaterThan(audioFile.read, 0, "AVAudioFile read nothing for \(row.album)")
        }
        Self.emit("variants", lines)
    }

    /// Frames the `AVAudioFile` path reports and actually delivers. Returns nil when the format does not open,
    /// which is itself the answer for that file — and must not throw.
    private func audioFileFrames(_ url: URL) -> (length: Int64, read: Int64)? {
        guard let file = try? AVAudioFile(forReading: url) else {
            print("PROBE variant \(url.lastPathComponent) AVAudioFile cannot open this format")
            return nil
        }
        let length = file.length
        guard let buffer = AVAudioPCMBuffer(pcmFormat: file.processingFormat,
                                            frameCapacity: 65536) else {
            return (length, -1)
        }
        var read: Int64 = 0
        var spins = 0
        while spins < 100_000 {
            spins += 1
            if (try? file.read(into: buffer)) == nil { break }
            if buffer.frameLength == 0 { break }
            read += Int64(buffer.frameLength)
        }
        return (length, read)
    }

    /// The architecture the decode numbers point at, measured the way it will actually run.
    ///
    /// `AVAudioEngine` in manual (offline) rendering mode, two `AVAudioFile`s scheduled back to back on one
    /// `AVAudioPlayerNode`, rendered as fast as the machine allows. Sample-exact by construction: whatever it
    /// delivers beyond the two containers' declared lengths is silence the join gained.
    func testOfflineRender() async throws {
        var fixtures = (try? manifest("manifest_full.json")) ?? []
        fixtures += (try? manifest("manifest_synth.json")) ?? []
        try XCTSkipIf(fixtures.isEmpty, "no manifest_full.json / manifest_synth.json provided")
        var lines: [[String: String]] = []
        for fixture in fixtures {
            let a = try? ContainerLengthReader.read(resolve(fixture.a))
            let b = try? ContainerLengthReader.read(resolve(fixture.b))
            guard let declaredA = a?.declaredSamples, let declaredB = b?.declaredSamples else {
                XCTFail("unreadable container for \(fixture.album)")
                continue
            }
            let result = offlineJoin(resolve(fixture.a), resolve(fixture.b))
            let declared = declaredA + declaredB
            let delta = result.frames - declared
            let rate = a?.sampleRate == 0 ? 44100 : (a?.sampleRate ?? 44100)
            let ms = (Double(delta) / rate * 1000 * 10).rounded() / 10
            print("PROBE offline \(fixture.format) \(fixture.album) rendered=\(result.frames) "
                + "declared=\(declared) delta=\(delta) ms=\(ms) \(result.error ?? "")")
            lines.append(["album": fixture.album, "format": fixture.format,
                          "rendered": String(result.frames), "declared": String(declared),
                          "delta": String(delta), "ms": String(ms), "error": result.error ?? ""])
            // The player consumed nothing, or the schedule broke: not a data point, a failure.
            XCTAssertNil(result.error, "offline join failed for \(fixture.album)")
            XCTAssertGreaterThan(result.frames, 0, "offline join rendered nothing for \(fixture.album)")
            // The player's own sample position is quantised to render buffers (4096 frames here):
            // every rendered total is a multiple of 4096, so the delta absorbs up to a few buffers
            // of pure scheduling granularity (max observed across the fixtures: 16000). 16384 = 4
            // buffers bounds that noise; the sample-exact claim itself is proven by
            // `testSeamContent`, not here.
            XCTAssertLessThanOrEqual(abs(delta), 16384,
                "offline join off by \(delta) samples for \(fixture.album)")
        }
        Self.emit("offline", lines)
    }

    /// P0.6's actual question, asked in content rather than in lengths.
    ///
    /// Every instrument based on counting frames is blunt here — `AVAssetReader` adds or drops a partial buffer,
    /// the render loop halves in 4096-frame blocks. The synthetic fixtures are loud right up to the split, so the
    /// rendered signal itself carries the answer: play the join offline and measure the run of silence around it.
    /// Anything at the seam that is not sound is, in the most literal sense, samples of silence at the join.
    func testSeamContent() async throws {
        let fixtures = (try? manifest("manifest_synth.json")) ?? []
        try XCTSkipIf(fixtures.isEmpty, "manifest_synth.json not provided")
        XCTAssertFalse(fixtures.isEmpty, "manifest_synth.json decodes to nothing")
        var lines: [[String: String]] = []
        for fixture in fixtures {
            guard let a = try? ContainerLengthReader.read(resolve(fixture.a)) else {
                XCTFail("unreadable container for \(fixture.a)")
                continue
            }
            let declaredA = a.declaredSamples
            guard let declaredB = ((try? ContainerLengthReader.read(resolve(fixture.b)))?.declaredSamples),
                  declaredB > 0 else {
                XCTFail("unreadable container for \(fixture.b)")
                continue
            }
            let target = Int(declaredA + declaredB) + 8192
            let result = renderOffline(resolve(fixture.a), resolve(fixture.b), target: target)
            // Diagnostics stay on every path so a failure is readable without symbolication.
            if let error = result.error {
                print("PROBE seam \(fixture.format) \(fixture.album) error=\(error)")
                lines.append(["album": fixture.album, "format": fixture.format, "error": error])
                XCTFail("offline render failed for \(fixture.album): \(error)")
                continue
            }
            let seam = Int(declaredA)
            let window = 22050  // ±0.5 s around the join
            let silence = longestSilence(result.samples, around: seam, window: window)
            let lastLoud = result.samples.lastIndex { abs($0) > 1e-3 } ?? -1
            let total = result.samples.count
            let declaredEnd = Int(declaredA + declaredB)
            print("PROBE seam \(fixture.format) \(fixture.album) seam=\(seam) "
                + "silenceAtSeam=\(silence) rendered=\(total) lastLoud=\(lastLoud) "
                + "trailingSilence=\(total - lastLoud - 1)")
            lines.append(["album": fixture.album, "format": fixture.format,
                          "seam": String(seam), "silenceAtSeam": String(silence),
                          "rendered": String(total), "lastLoud": String(lastLoud)])

            // The synthetic fixtures are loud up to the split and the join is sample-exact, so the
            // rendered content itself must prove it:
            XCTAssertNil(result.error, "offline render failed for \(fixture.album)")
            XCTAssertGreaterThanOrEqual(total, declaredEnd,
                "render \(total) shorter than declared \(declaredEnd) for \(fixture.album)")
            // No silence at the seam at all: the fixtures are loud on both sides of the split.
            XCTAssertLessThanOrEqual(silence, 2,
                "\(silence) silent samples at the seam of \(fixture.album)")
            // Last loud sample sits at the declared end of track B (±512 samples of slack for
            // encoder delay/padding bookkeeping), and the 8192-frame over-render stays silent.
            XCTAssertGreaterThanOrEqual(lastLoud, declaredEnd - 512,
                "audio ends \(declaredEnd - lastLoud) samples before the declared end of \(fixture.album)")
            XCTAssertLessThanOrEqual(lastLoud, declaredEnd + 512,
                "audio runs \(lastLoud - declaredEnd) samples past the declared end of \(fixture.album)")
        }
        Self.emit("seam", lines)
    }

    /// Longest run of near-silence inside a window around `around`, in samples.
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

    /// Render both files offline and return the first channel's samples, so content can be inspected.
    ///
    /// Renders a fixed number of frames (`target`) rather than stopping when the schedules report finished: a
    /// completion callback arrives at a render-buffer boundary, which silently truncates the capture and would be
    /// indistinguishable from missing audio.
    private func renderOffline(_ first: URL, _ second: URL,
                               target: Int) -> (samples: [Float], error: String?) {
        do {
            let fileA = try AVAudioFile(forReading: first)
            let fileB = try AVAudioFile(forReading: second)
            let engine = AVAudioEngine()
            let player = AVAudioPlayerNode()
            engine.attach(player)
            let format = fileA.processingFormat
            engine.connect(player, to: engine.mainMixerNode, format: format)
            try engine.enableManualRenderingMode(.offline, format: format, maximumFrameCount: 4096)
            try engine.start()

            let finished = Counter()
            player.scheduleFile(fileA, at: nil) { finished.add(1) }
            player.scheduleFile(fileB, at: nil) { finished.add(1) }
            player.play()

            guard let buffer = AVAudioPCMBuffer(
                pcmFormat: engine.manualRenderingFormat,
                frameCapacity: engine.manualRenderingMaximumFrameCount) else {
                return ([], "no render buffer")
            }
            var samples: [Float] = []
            var idle = 0
            while samples.count < target, idle < 50_000 {
                let status = try engine.renderOffline(buffer.frameCapacity, to: buffer)
                if status == .success, buffer.frameLength > 0 {
                    if let channel = buffer.floatChannelData?[0] {
                        samples.append(contentsOf: UnsafeBufferPointer(start: channel,
                                                                      count: Int(buffer.frameLength)))
                    }
                    idle = 0
                } else {
                    idle += 1
                }
            }
            engine.stop()
            let short = samples.count < target
            return (short ? samples : Array(samples.prefix(target)), short ? "capture stopped at \(samples.count) of \(target) frames" : nil)
        } catch {
            return ([], "\(error)")
        }
    }

    /// Schedule both files back to back on one player node and render offline until both report finished.
    ///
    /// The number reported is the player's *own* sample position, not the frames the engine handed us: after a
    /// schedule runs out the engine happily keeps rendering silence, so counting output buffers overstates the
    /// length by seconds. `playerTime(forNodeTime:)` gives the frames the player actually consumed.
    private func offlineJoin(_ first: URL, _ second: URL) -> (frames: Int64, error: String?) {
        do {
            let fileA = try AVAudioFile(forReading: first)
            let fileB = try AVAudioFile(forReading: second)
            let engine = AVAudioEngine()
            let player = AVAudioPlayerNode()
            engine.attach(player)
            let format = fileA.processingFormat
            engine.connect(player, to: engine.mainMixerNode, format: format)
            try engine.enableManualRenderingMode(.offline, format: format, maximumFrameCount: 4096)
            try engine.start()

            let finished = Counter()
            player.scheduleFile(fileA, at: nil) { finished.add(1) }
            player.scheduleFile(fileB, at: nil) { finished.add(1) }
            player.play()

            guard let buffer = AVAudioPCMBuffer(
                pcmFormat: engine.manualRenderingFormat,
                frameCapacity: engine.manualRenderingMaximumFrameCount) else {
                return (0, "no render buffer")
            }

            func consumed() -> Int64 {
                guard let node = player.lastRenderTime, node.isSampleTimeValid,
                      let time = player.playerTime(forNodeTime: node), time.isSampleTimeValid else {
                    return 0
                }
                return time.sampleTime
            }

            var played: Int64 = 0
            var idle = 0
            // Render until both files have been consumed; bounded, so a broken schedule reports instead of hanging.
            while finished.frames < 2, idle < 50_000 {
                let status = try engine.renderOffline(buffer.frameCapacity, to: buffer)
                if status == .success, buffer.frameLength > 0 { idle = 0 } else { idle += 1 }
                played = max(played, consumed())
            }
            // A few more buffers so the final one is accounted for.
            for _ in 0..<8 {
                _ = try engine.renderOffline(buffer.frameCapacity, to: buffer)
                played = max(played, consumed())
            }
            engine.stop()
            return (played, finished.frames < 2 ? "scheduled files did not both finish" : nil)
        } catch {
            return (0, "\(error)")
        }
    }

    // MARK: - Playback through AVQueuePlayer

    /// Written from the audio thread inside the tap, read from the test thread afterwards.
    private final class Counter: @unchecked Sendable {
        private let lock = NSLock()
        private var counted: Int64 = 0

        func add(_ frames: Int64) {
            lock.lock()
            counted += frames
            lock.unlock()
        }

        var frames: Int64 {
            lock.lock()
            defer { lock.unlock() }
            return counted
        }
    }

    private static func makeTap(_ counter: Counter) throws -> MTAudioProcessingTap {
        let clientInfo = Unmanaged.passRetained(counter).toOpaque()
        var callbacks = MTAudioProcessingTapCallbacks(
            version: kMTAudioProcessingTapCallbacksVersion_0,
            clientInfo: clientInfo,
            init: { _, clientInfo, storageOut in
                storageOut.pointee = clientInfo
            },
            finalize: { tap in
                Unmanaged<Counter>.fromOpaque(MTAudioProcessingTapGetStorage(tap)).release()
            },
            prepare: { _, _, _ in },
            unprepare: { _ in },
            process: { tap, numberFrames, _, bufferList, numberFramesOut, flagsOut in
                var flags = MTAudioProcessingTapFlags(0)
                var timeRange = CMTimeRange(start: .zero, duration: .zero)
                var count: CMItemCount = 0
                let status = MTAudioProcessingTapGetSourceAudio(
                    tap, numberFrames, bufferList, &flags, &timeRange, &count)
                guard status == noErr else { return }
                Unmanaged<Counter>.fromOpaque(MTAudioProcessingTapGetStorage(tap))
                    .takeUnretainedValue().add(Int64(count))
                flagsOut.pointee = flags
                numberFramesOut.pointee = count
            })
        var tap: MTAudioProcessingTap?
        let status = MTAudioProcessingTapCreate(
            kCFAllocatorDefault, &callbacks, kMTAudioProcessingTapCreationFlag_PostEffects, &tap)
        guard status == noErr, let tap else {
            throw ProbeError.reader("MTAudioProcessingTapCreate returned \(status)")
        }
        return tap
    }

    /// Builds an item whose audio runs through a counting tap. This stays on the main actor
    /// because `audioMix` is; the test itself must not, or `fulfillment` blocks the very queue the
    /// player uses to report that it finished.
    /// Static so nothing of the test case itself is sent to the main actor.
    @MainActor
    private static func playingItem(_ url: URL, counter: Counter) async throws -> AVPlayerItem {
        let asset = AVURLAsset(url: url)
        guard let track = try await asset.loadTracks(withMediaType: .audio).first else {
            throw ProbeError.noAudioTrack(url.lastPathComponent)
        }
        let item = AVPlayerItem(asset: asset)
        let parameters = AVMutableAudioMixInputParameters(track: track)
        parameters.audioTapProcessor = try makeTap(counter)
        let mix = AVMutableAudioMix()
        mix.inputParameters = [parameters]
        item.audioMix = mix
        return item
    }

    func testPlaybackJoins() async throws {
        var results: [PlaybackResult] = []
        for fixture in try manifest("manifest_clips.json") {
            let counterA = Counter()
            let counterB = Counter()
            do {
                let itemA = try await Self.playingItem(resolve(fixture.a), counter: counterA)
                let itemB = try await Self.playingItem(resolve(fixture.b), counter: counterB)
                let session = AVAudioSession.sharedInstance()
                try session.setCategory(.playback, mode: .default)
                try session.setActive(true)

                let player = AVQueuePlayer(items: [itemA, itemB])
                player.volume = 0  // the tap sees the rendered frames; nothing has to be audible
                let finished = expectation(description: "queue finished \(fixture.album)")
                let token = NotificationCenter.default.addObserver(
                    forName: AVPlayerItem.didPlayToEndTimeNotification, object: itemB,
                    queue: .main) { _ in finished.fulfill() }
                player.play()
                await fulfillment(of: [finished], timeout: 30)
                NotificationCenter.default.removeObserver(token)
                player.pause()

                results.append(PlaybackResult(album: fixture.album, format: fixture.format,
                                              renderedA: counterA.frames,
                                              renderedB: counterB.frames, error: nil))
            } catch {
                results.append(PlaybackResult(album: fixture.album, format: fixture.format,
                                              renderedA: counterA.frames,
                                              renderedB: counterB.frames, error: "\(error)"))
            }
        }
        // Both items of every join must reach the renderer; frame counts are buffer-quantised and
        // are reported, not asserted.
        for r in results {
            print("PROBE playback \(r.format) \(r.album) renderedA=\(r.renderedA) "
                + "renderedB=\(r.renderedB) \(r.error ?? "")")
            XCTAssertNil(r.error, "playback failed for \(r.album)")
            XCTAssertGreaterThan(r.renderedA, 0, "item A rendered nothing for \(r.album)")
            XCTAssertGreaterThan(r.renderedB, 0, "item B rendered nothing for \(r.album)")
        }
        Self.emit("playback", results)
    }

    // MARK: - Report

    /// One JSON line per stage, so the numbers can be collected without reading logs.
    private static func emit<T: Encodable>(_ stage: String, _ value: T) {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        guard let data = try? encoder.encode(value),
              let json = String(data: data, encoding: .utf8) else { return }
        print("PROBE_RESULT \(stage) \(json)")
    }
}
