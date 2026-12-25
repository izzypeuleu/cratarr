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
        guard !urls.isEmpty else { return "no files to play" }
        // Open every file BEFORE touching any state or the engine: a missing file anywhere in
        // the queue must leave no half-started engine and no half-scheduled queue behind.
        var files: [AVAudioFile] = []
        for url in urls {
            guard let file = try? AVAudioFile(forReading: url) else {
                return "cannot open \(url.lastPathComponent)"
            }
            files.append(file)
        }
        // Replace, never append onto: a previous queue may still be scheduled or playing, and
        // its files must be released before the new schedule goes on. stop() also clears
        // openFiles and resets `connected`, so the player is reconnected with THIS queue's
        // format — a queue at a different sample rate must not reuse the previous one's.
        stop()
        do {
            engine.connect(player, to: engine.mainMixerNode, format: files[0].processingFormat)
            connected = true
            try engine.start()
        } catch {
            return "\(error)"
        }
        openFiles = files
        for file in files {
            player.scheduleFile(file, at: nil)
        }
        player.play()
        return nil
    }

    public func stop() {
        player.stop()
        engine.stop()
        openFiles.removeAll(keepingCapacity: true)
        // Reset: the next play must reconnect the player with the new queue's format, not
        // silently reuse whatever format the previous queue was connected with.
        connected = false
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

            // Local, deliberately: the offline render builds its own engine and player, so its
            // files belong to this call. Assigning the instance's openFiles here would clobber
            // the files a live play() session still has scheduled and leak handles past return.
            var files: [AVAudioFile] = [head]
            player.scheduleFile(head, at: nil)
            for url in urls.dropFirst() {
                guard let file = try? AVAudioFile(forReading: url) else {
                    engine.stop()
                    return ([], 0, "cannot open \(url.lastPathComponent)")
                }
                files.append(file)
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
