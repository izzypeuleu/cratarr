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
