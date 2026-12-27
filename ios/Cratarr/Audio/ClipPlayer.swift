// Review round 1 — the preview's clip sounds on the EXISTING engine: a dedicated
// `AVAudioPlayerNode` beside the queue's node (a second node on one engine is how two sounds
// coexist; Android's own Snippets.kt player is a separate player). The controller asks the seam;
// the real implementation below wraps the node, tests substitute a recording double that enforces
// the same window invariant (README house rule 4 — a fake with its own hidden duration table hid a
// real bug once).

import AVFoundation
import Foundation

/// What the controller needs of a clip player: one fetched file's segment, with the DCK-1
/// dressing. `toMs` nil means the file's own end; a window that is not inside the file's real
/// length is refused (the real player clamps by frames and refuses an empty one).
public protocol ClipPlaying: AnyObject {
    func play(url: URL, fromMs: Double, toMs: Double?, fadeMs: Double?, duck: Double?)
    func stop()
}

/// The real one: the clip's node on the queue player's own engine. The duck lowers the MUSIC's
/// level (the controller asks `output.setLevel` for that), not the clip's.
public final class AVAudioClipPlayer: NSObject, ClipPlaying {
    private let engine: AVAudioEngine
    private let node = AVAudioPlayerNode()

    public init(engine: AVAudioEngine) {
        self.engine = engine
        super.init()
        engine.attach(node)
    }

    /// The clip node's own volume, as the engine will mix it — the test reads the target a play
    /// set without reaching into the node.
    public var clipNodeVolume: Float { node.volume }
    /// Review round 2 — the fade step's scheduler, injectable so a test records the steps instead
    /// of waiting on the main queue. Default: the main queue's own asyncAfter.
    public var scheduleStep: (Double, @escaping () -> Void) -> Void = { delay, block in
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: block)
    }

    public func play(url: URL, fromMs: Double, toMs: Double?, fadeMs: Double?, duck: Double?) {
        guard let file = try? AVAudioFile(forReading: url) else { return }
        let rate = file.processingFormat.sampleRate
        let length = file.length
        let from = AVAudioFramePosition((max(0, fromMs.isFinite ? fromMs : 0) / 1000 * rate).rounded())
        let namedEnd = toMs.flatMap { $0.isFinite ? AVAudioFramePosition(($0 / 1000 * rate).rounded()) : nil }
        let to = min(namedEnd ?? length, length)
        // The invariant, enforced here as the fake enforces it: a real window, inside the file.
        guard from >= 0, to > from, to <= length else { return }
        node.stop()
        engine.disconnectNodeOutput(node)
        engine.connect(node, to: engine.mainMixerNode, format: file.processingFormat)
        // Review round 2 — the clip sounds at its OWN volume: the duck is the MUSIC's business
        // (the controller asks `output.setLevel` for that), so the node's target is always full.
        node.volume = 1
        // Review round 2 — a new play cancels whatever ramp a previous play left scheduled.
        cancelRampSteps()
        if let fadeMs, fadeMs.isFinite, fadeMs > 0 {
            // The clip's own fade-in: its level ramps 0 → 1 over fade_ms, in coarse steps —
            // the node offers no scheduled volume ramp, so the ramp is stepped (10 over the fade).
            node.volume = 0
            // The node crosses onto the main queue only here, for these volume steps; the player
            // itself is driven from the controller's turns, so the unsafe mark stays local.
            nonisolated(unsafe) let rampNode = node
            for step in 1...10 {
                let s = Double(step)
                let item = DispatchWorkItem { rampNode.volume = Float(s) / 10.0 }
                rampSteps.append(item)
                scheduleStep(fadeMs / 1000 * s / 10.0) {
                    guard !item.isCancelled else { return }
                    item.perform()
                }
            }
        }
        node.scheduleSegment(file, startingFrame: from, frameCount: AVAudioFrameCount(to - from),
                             at: nil, completionHandler: nil)
        if !engine.isRunning { try? engine.start() }
        node.play()
    }

    public func stop() {
        cancelRampSteps()
        node.stop()
    }

    /// The fade's scheduled steps, still pending. Each is cancellable: `stop()` and the start of
    /// `play(...)` cancel them, so no stray block keeps raising the node's volume after the clip.
    private var rampSteps: [DispatchWorkItem] = []
    private func cancelRampSteps() {
        for item in rampSteps { item.cancel() }
        rampSteps.removeAll()
    }
}

/// S11 — what the controller needs of a wind clip: a GROWING file (the wind stream lands while
/// it sounds) played from its beginning, its new frames scheduled as they arrive; `stop` ends
/// both the sounding and the waiting. The preview's `ClipPlaying` cannot express this: it names
/// a whole window before a byte exists.
public protocol WindPlaying: AnyObject {
    func play(file: URL)
    func stop()
}

/// The real one: the wind's node on the queue player's own engine (the same second-node shape
/// the preview's clip uses). The wind stream has no declared end, so the file is reopened on a
/// short poll and whatever has landed since is scheduled behind what already plays. The node is
/// connected lazily, at the first open that can name a format — a hold's fetch takes a moment,
/// and an empty file opens as nothing.
public final class AVWindClipPlayer: NSObject, WindPlaying {
    private let engine: AVAudioEngine
    private let node = AVAudioPlayerNode()
    /// Review round 3 — every touch of the player's state and of the engine/node runs on this
    // queue: `play(file:)`/`stop()` arrive on the model's turn threads while the poll fires on
    // the main queue, and both sides raced on `fileURL`, `connected`, `scheduledFrames`, the
    // node and the shared engine.
    private let queue = DispatchQueue(label: "cratarr.windclip")
    /// Review round 3 — the poll's generation. `play` bumps it, and a poll whose generation no
    // longer stands dies inside its own callback: `play(file1)` → `stop()` → `play(file2)`
    // within one poll window used to let the first callback pass the `fileURL != nil` guard
    // (it now named file2) and spawn a duplicate permanent polling loop.
    private var generation = 0
    private var fileURL: URL?
    private var scheduledFrames: AVAudioFramePosition = 0
    private var connected = false
    /// The poll's pace. Injectable so a test can step it by hand instead of waiting.
    public var pollSeconds: Double = 0.25
    /// The frames scheduled so far from the growing file — a read-only window for diagnostics
    /// and tests, never a second control path.
    var framesScheduled: AVAudioFramePosition { queue.sync { scheduledFrames } }
    public init(engine: AVAudioEngine) {
        self.engine = engine
        super.init()
        engine.attach(node)
    }

    public func play(file: URL) {
        let (pace, gen) = queue.sync { () -> (Double, Int) in
            node.stop()
            // Review round 3 — the disconnect only when a connection stands: a node that was
            // never connected was disconnected anyway.
            if connected {
                engine.disconnectNodeOutput(node)
                connected = false
            }
            scheduledFrames = 0
            fileURL = file
            generation += 1
            return (max(0.01, pollSeconds), generation)
        }
        armPoll(after: pace, generation: gen)
    }

    /// Schedules one look at the growing file, and the next look after it. A `Task` loop would
    /// capture this non-Sendable class as a `sending` closure (Swift 6 refuses it), and the clip's
    /// own fade ramps already step on the main queue — same shape here, so `stop()` (which clears
    /// `fileURL`) is what ends the polling, and the generation token is what stops a poll of a
    /// REPLACED play from continuing the loop it was armed for.
    private func armPoll(after seconds: Double, generation gen: Int) {
        nonisolated(unsafe) let this = self
        DispatchQueue.main.asyncAfter(deadline: .now() + seconds) {
            let (live, pace) = this.queue.sync { () -> (Bool, Double) in
                (this.fileURL != nil && this.generation == gen, max(0.01, this.pollSeconds))
            }
            guard live else { return }
            this.queue.sync { this.scheduleNewFrames() }
            this.armPoll(after: pace, generation: gen)
        }
    }

    public func stop() {
        queue.sync {
            fileURL = nil
            node.stop()
            if connected {
                engine.disconnectNodeOutput(node)
                connected = false
            }
            scheduledFrames = 0
        }
    }

    /// Whatever landed in the file since the last poll is scheduled behind what already plays.
    /// Runs on the player's own queue.
    private func scheduleNewFrames() {
        guard let fileURL, let file = try? AVAudioFile(forReading: fileURL) else { return }
        let length = file.length
        guard length > scheduledFrames else { return }
        if !connected {
            engine.connect(node, to: engine.mainMixerNode, format: file.processingFormat)
            if !engine.isRunning { try? engine.start() }
            node.play()
            connected = true
        }
        node.scheduleSegment(file, startingFrame: scheduledFrames,
                             frameCount: AVAudioFrameCount(length - scheduledFrames),
                             at: nil, completionHandler: nil)
        scheduledFrames = length
    }
}
