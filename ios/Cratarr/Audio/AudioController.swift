// P3.4 — the one object the app owns: a page's `{type: "player", …}` message in, audio out, the
// report back. PlayerOps decided the move; this file acts on it: the tracks a moved-to queue needs
// are fetched into the Store (TrackFetcher), the fetched files are scheduled on the audio output
// (GaplessQueuePlayer behind the `AudioOutput` seam), and PlayerReporter tells the page what
// happened — with the `durationMs` P3.3 left open, taken from the opened file's length in frames
// over its sample rate, never invented.
//
// `handle` is `async` on purpose: the fetch is network work, and a caller (the app layer, wrapping
// the bridge's message) decides on which task it runs. Everything except that fetch is synchronous,
// so a test holds the controller by the hand one message at a time and no timing is guessed.

import AVFoundation
import Foundation

/// The audio output, as the controller sees it: schedule files, stop, and say how long a queued
/// item is. The real implementation delegates to `GaplessQueuePlayer`; tests substitute a fake, so
/// no test path touches AVAudioEngine.
public protocol AudioOutput: AnyObject {
    /// Schedules the files back to back and starts. nil on success, else what went wrong.
    @discardableResult func play(urls: [URL]) -> String?
    /// Stops whatever is scheduled or playing.
    func stop()
    /// The duration of the CURRENT item — index 0 of the last `play` slice — in ms, from the
    /// file's length in frames over its sample rate. nil when nothing is scheduled or the file
    /// cannot be opened. Named for the current item on purpose: the output's indices are slice
    /// indices (what `play` was handed), never queue indices, so the contract cannot drift again.
    func currentDurationMs() -> Double?
    /// Pauses: the sound stops, but the played frame is remembered so `resume` continues there —
    /// not a stop that loses the place.
    func pause()
    /// Resumes from the frame a `pause` remembered. False when nothing is held: the caller then
    /// schedules the queue afresh, as it did before a pause existed.
    func resume() -> Bool
    /// Moves the audio to `toMs` of the current item: the scheduled stream is discarded and the
    /// item re-scheduled from that frame. False when there is nothing to seek in.
    @discardableResult func seek(toMs: Double) -> Bool
}

/// The real output: `GaplessQueuePlayer` for the sound, `AVAudioFile` for the lengths. A file is
/// opened once per index and kept in a small cache — `AVAudioFile.length` reads the header, but
/// opening is not free and a tick asks for the duration every second.
public final class GaplessAudioOutput: AudioOutput {
    private let player = GaplessQueuePlayer()
    private var urls: [URL] = []
    private var lengths: [Int: (frames: AVAudioFramePosition, sampleRate: Double)] = [:]

    public init() {}

    public func play(urls: [URL]) -> String? {
        self.urls = urls
        lengths.removeAll()
        return player.play(urls: urls)
    }

    public func stop() {
        urls.removeAll()
        lengths.removeAll()
        player.stop()
    }

    public func pause() {
        player.pause()
    }

    public func resume() -> Bool {
        player.resume()
    }

    public func seek(toMs: Double) -> Bool {
        player.seek(toMs: toMs)
    }

    public func currentDurationMs() -> Double? {
        guard let url = urls.first else { return nil }
        if let known = lengths[0] {
            return Double(known.frames) / known.sampleRate * 1000
        }
        guard let file = try? AVAudioFile(forReading: url) else { return nil }
        let frames = file.length
        let rate = file.processingFormat.sampleRate
        lengths[0] = (frames, rate)
        return Double(frames) / rate * 1000
    }

    /// Read-only accessor for the wiring layer (S1): the played milliseconds of the current item,
    /// from the player's own clock. nil when nothing is playing. The model's 1 Hz tick reads this.
    public var currentPositionMs: Double? { player.currentPositionMs }
}

/// P3.4 — the wiring. One message in: applied with `PlayerOps`, acted on with fetcher and output,
/// reported back with `PlayerReporter`. The reporter's clock is injected by the caller, so the
/// whole chain is deterministic in tests.
public final class AudioController {
    /// The player state this controller moves. The app layer reads it (and drives the real 1 Hz
    /// `tick`) for the position as the audio clock advances it.
    public private(set) var state = PlayerState()

    private let output: AudioOutput
    private let fetcher: TrackFetcher
    private let serverBase: URL
    private let storeRoot: URL
    private let reporter: PlayerReporter

    public init(output: AudioOutput,
                fetcher: TrackFetcher,
                serverBase: URL,
                storeRoot: URL,
                reporter: PlayerReporter) {
        self.output = output
        self.fetcher = fetcher
        self.serverBase = serverBase
        self.storeRoot = storeRoot
        self.reporter = reporter
    }

    /// One page message, end to end. Returns only after the audio acted, so a caller (or a test)
    /// can read `state` and the report right after.
    public func handle(_ message: [String: Any]) async {
        // The index BEFORE the op moved the state: `.removed` needs it to tell the removal of the
        // playing item (the audio must move with it) from the removal of a non-playing item (the
        // very file keeps playing — only the report follows).
        let oldIndex = state.index
        let effect = PlayerOps.apply(message, to: &state)
        switch effect {
        // The queue item that plays changed (or the queue was replaced): whatever is scheduled is
        // stale — fetch what the moved-to queue needs and schedule from the current index.
        case .queued, .jumped, .added(_, _, true), .advanced(to: .some),
             .previous(_, to: .some):
            await scheduleFromCurrentAndReport()

        // A removal touches the audio only when the playing item went (or the queue went empty —
        // the guard in `scheduleFromCurrentAndReport` then stops the output). Removing a
        // non-playing item leaves the very file playing: like `.added`/`.moved`, only the report
        // follows. Rescheduling here would restart the playing track from frame 0.
        case .removed(let at, _, let emptied) where emptied || at == oldIndex:
            await scheduleFromCurrentAndReport()
        case .removed:
            report()

        // Insertions and reorders below the playing item leave the very file playing; the state
        // moved, so the page hears about it, but the audio is not touched.
        case .added, .moved:
            report()

        // Resume: continue from the frame a pause held. Only when nothing is held — a play of a
        // queue that was never paused, or after a stop — is the queue scheduled afresh from the
        // current item.
        case .resumed:
            if output.resume() {
                report()
            } else {
                await scheduleFromCurrentAndReport()
            }

        // Pause: the output holds the played frame — the sound stops, the place is kept — and
        // resuming continues there instead of restarting the item.
        case .pausedNow:
            output.pause()
            report()

        case .toggled(toPaused: true):
            output.pause()
            report()
        case .toggled(toPaused: false):
            if output.resume() {
                report()
            } else {
                await scheduleFromCurrentAndReport()
            }

        // Seek: the state moved and the audio moves with it — the scheduled stream is discarded
        // and the current item re-scheduled from the frame the milliseconds name, playing on.
        case .seeked(toMs: let ms):
            output.seek(toMs: ms)
            report()

        // Stop: the queue is gone from the state, the sound goes with it, and the duration with
        // the files.
        case .stopped:
            output.stop()
            report()

        // Nothing moved: an end-of-queue `next`, a `previous` with nothing playing, an op this
        // machine does not own. The state did not change, so re-reporting would only restate the
        // last truth the page already has.
        case .advanced(to: nil), .previous(_, to: nil), .ignored:
            break
        }
    }

    // MARK: - the machinery

    /// Fetches every queue item not yet in the Store (in queue order, so the current one is
    /// fetched first), schedules from the current index to the end — the gapless join is made in
    /// the schedule — and reports. A failed fetch is an error on the report and NO claim that the
    /// item plays: the state's paused flag is set true before the error is reported.
    private func scheduleFromCurrentAndReport() async {
        guard state.index >= 0, state.index < state.queue.count else {
            output.stop()
            report()
            return
        }
        for track in state.queue {
            guard !isStored(track) else { continue }
            do {
                _ = try await fetcher.fetch(source: track.source, id: track.id,
                                            serverBase: serverBase, storeRoot: storeRoot)
            } catch {
                // Old audio, if any, goes first: an error report that says `paused: true` over a
                // track that is still sounding would be a lie to the page.
                output.stop()
                state.paused = true
                reporter.setError("fetch failed for \(track.source)/\(track.id): \(error)",
                                  state: state)
                return
            }
        }
        let urls = state.queue[state.index...].compactMap {
            Store.fileURL(root: storeRoot, source: $0.source, id: $0.id)
        }
        if let failure = output.play(urls: urls) {
            output.stop()
            state.paused = true
            reporter.setError("audio output: \(failure)", state: state)
            return
        }
        // The schedule replaced the audio; now bring it in line with the state the ops decided:
        // a queue that arrived paused (or `next` while paused) must not sound, and a position the
        // state carried is where the item starts, not frame 0.
        if state.positionMs > 0 {
            _ = output.seek(toMs: state.positionMs)
        }
        if state.paused {
            output.pause()
        }
        reporter.clearError(state: state, durationMs: output.currentDurationMs())
    }

    private func isStored(_ track: PlayerTrack) -> Bool {
        guard let url = Store.fileURL(root: storeRoot, source: track.source, id: track.id) else {
            return false
        }
        return FileManager.default.fileExists(atPath: url.path)
    }

    /// The report: the state as it stands, with the duration of the current item from the output.
    private func report() {
        reporter.change(to: state, durationMs: output.currentDurationMs())
    }
}
