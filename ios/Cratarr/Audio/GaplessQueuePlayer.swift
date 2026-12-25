// P3.2 — the audio player: an ordered list of fetched files on `AVAudioEngine` + one
// `AVAudioPlayerNode`, scheduled back to back.
//
// This is P0.6's verdict (ios/SPIKE.md) kept true over HTTP: no `AVQueuePlayer`, no own decoder —
// `AVAudioFile`s queued on a single player node, the next item already scheduled while the current
// one plays, so the join is made in the schedule, not in real time. `TrackFetcher` put the bytes on
// disk; this class opens them through the file API the spike measured sample-exact.
//
// The offline-render seam (`renderOffline`) is what makes the gate runnable headlessly:
// `enableManualRenderingMode(.offline, …)` needs no run loop and no audio hardware — the caller
// renders N frames as fast as the machine allows into buffers it can inspect. P0.6's measurement
// ("longest run of near-silence around the seam") runs on exactly this seam, now fed by files that
// arrived over the real fetch path.
//
// No rendering loop here guesses an end: like the probe, it renders a *fixed* number of frames,
// because a completion callback lands on a render-buffer boundary and a capture that stops on
// "finished" is short by up to one buffer.

import AVFoundation

public final class GaplessQueuePlayer {
    private let engine = AVAudioEngine()
    private let player = AVAudioPlayerNode()
    /// Kept alive for as long as the queue plays: `scheduleFile` does not retain its file.
    private var openFiles: [AVAudioFile] = []
    private var connected = false

    public init() {
        engine.attach(player)
    }

    /// Schedules every file back to back and starts playback in real time.
    /// Returns nil on success, else what went wrong (as text: nothing here is recoverable).
    @discardableResult
    public func play(urls: [URL]) -> String? {
        guard let first = urls.first else { return "no files to play" }
        do {
            guard let head = try? AVAudioFile(forReading: first) else {
                return "cannot open \(first.lastPathComponent)"
            }
            if !connected {
                engine.connect(player, to: engine.mainMixerNode, format: head.processingFormat)
                connected = true
            }
            try engine.start()
            openFiles.removeAll(keepingCapacity: true)
            openFiles.append(head)
            player.scheduleFile(head, at: nil)
            for url in urls.dropFirst() {
                guard let file = try? AVAudioFile(forReading: url) else {
                    return "cannot open \(url.lastPathComponent)"
                }
                openFiles.append(file)
                player.scheduleFile(file, at: nil)
            }
            player.play()
            return nil
        } catch {
            return "\(error)"
        }
    }

    public func stop() {
        player.stop()
        engine.stop()
        openFiles.removeAll(keepingCapacity: true)
    }

    /// The offline seam: render exactly `maxFrames` of the queue into memory and return the first
    /// channel's samples. No run loop, no audio hardware — this is how the gate measures the join.
    /// Renders `maxFrames` even where that runs past the programme: the tail beyond the last loud
    /// sample is itself part of the measurement.
    public func renderOffline(urls: [URL], maxFrames: Int) -> (samples: [Float], rendered: Int, error: String?) {
        guard let first = urls.first else { return ([], 0, "no files to render") }
        do {
            guard let head = try? AVAudioFile(forReading: first) else {
                return ([], 0, "cannot open \(first.lastPathComponent)")
            }
            let engine = AVAudioEngine()
            let player = AVAudioPlayerNode()
            engine.attach(player)
            let format = head.processingFormat
            engine.connect(player, to: engine.mainMixerNode, format: format)
            try engine.enableManualRenderingMode(.offline, format: format, maximumFrameCount: 4096)
            try engine.start()

            openFiles = [head]
            player.scheduleFile(head, at: nil)
            for url in urls.dropFirst() {
                guard let file = try? AVAudioFile(forReading: url) else {
                    engine.stop()
                    return ([], 0, "cannot open \(url.lastPathComponent)")
                }
                openFiles.append(file)
                player.scheduleFile(file, at: nil)
            }
            player.play()

            guard let buffer = AVAudioPCMBuffer(
                pcmFormat: engine.manualRenderingFormat,
                frameCapacity: engine.manualRenderingMaximumFrameCount) else {
                engine.stop()
                return ([], 0, "no render buffer")
            }
            var samples: [Float] = []
            samples.reserveCapacity(maxFrames)
            var idle = 0
            while samples.count < maxFrames, idle < 50_000 {
                let status = try engine.renderOffline(buffer.frameCapacity, to: buffer)
                if status == .success, buffer.frameLength > 0 {
                    if let channel = buffer.floatChannelData?[0] {
                        samples.append(contentsOf: UnsafeBufferPointer(
                            start: channel, count: Int(buffer.frameLength)))
                    }
                    idle = 0
                } else {
                    idle += 1
                }
            }
            engine.stop()
            player.stop()
            let rendered = min(samples.count, maxFrames)
            if samples.count < maxFrames {
                return (samples, rendered, "capture stopped at \(samples.count) of \(maxFrames) frames")
            }
            return (Array(samples.prefix(maxFrames)), rendered, nil)
        } catch {
            return ([], 0, "\(error)")
        }
    }
}
