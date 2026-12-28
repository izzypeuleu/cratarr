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
    /// P3.5 — the factor the playing item's sound is multiplied by (0…1, never above 1: the rule
    /// only ever lowers). Applied as the player's own volume, so it is not a second gain stage.
    func setLevel(_ factor: Double)

    /// S0 — the files the standing schedule holds, in schedule order. The controller reads it to
    /// DERIVE what the queue's tail still owes, so the prefetch bookkeeping cannot drift when the
    /// queue shifts under it; a double that schedules nothing answers an empty list.
    func scheduledURLs() -> [URL]

    /// P3.7 — the track boundary, told once per item that was heard to its end: the generation of
    /// the schedule it belongs to, and the index of the item that FINISHED. Called from the node's
    /// render thread, so it only carries the pair to the caller's own turn — no state here.
    var onItemFinished: ((UInt64, Int) -> Void)? { get set }
    /// Whether that generation is still the schedule that stands (a seek, a pause or a stop cancels
    /// segments, and a cancelled segment still reports).
    func acceptsBoundary(epoch: UInt64) -> Bool
    /// Whether the segment that stands has actually been heard, rather than merely reported as played.
    ///
    /// `AVAudioPlayerNode` reports a segment as *played back* when the schedule is STOPPED, not only when its
    /// frames have been heard. Measured on the simulator, 2026-12-26: the segment a seek schedules (96 s,
    /// 4 241 401 frames) reported 49 ms after it was scheduled, so that boundary moved the queue to the next
    /// track while the sound was still at 4:09 of this one — the page, whose whole clock is this state, fell to
    /// 0:00, and the owner read it as "clicking the waveform does not seek". A boundary is asked for at a
    /// schedule's real end and for every replaced schedule; only the first is a track's end, and the output's
    /// own clock is what tells them apart. A double that models no clock answers true.
    func heardToItsEnd() -> Bool
    /// The boundary moved the queue on: the output's own index follows, so its clock answers the new
    /// item. The schedule is NOT rebuilt — everything after the finished item is already queued.
    func movedToItem(_ index: Int)
    /// S0 — schedules files AFTER whatever the standing schedule holds, without restarting what
    /// plays. nil on success, else what went wrong.
    @discardableResult func append(urls: [URL]) -> String?
}

/// A double that does not model a schedule has no boundary and no generation to check: the defaults
/// say so once, instead of in every fake. The real output implements all three.
public extension AudioOutput {
    var onItemFinished: ((UInt64, Int) -> Void)? {
        get { nil }
        set { }
    }
    func acceptsBoundary(epoch: UInt64) -> Bool { true }
    func heardToItsEnd() -> Bool { true }
    func movedToItem(_ index: Int) { }
    func scheduledURLs() -> [URL] { [] }
}

/// What the controller needs of a fetcher: one track's bytes into the Store. `TrackFetcher` is the
/// real one; a test substitutes a failure (a 404-shaped `TrackFetchError`, an unreachable
/// `URLError`, a `CancellationError`) so P3.4's paths are decided by numbers rather than by a
/// server's timing. The invariant a double must keep: it throws what the real fetcher throws for
/// the same condition, because that error is what the page's `notStarted` code is read from.
public protocol TrackFetching {
    func fetch(source: String, id: String, serverBase: URL, storeRoot: URL) async throws -> TrackFetchResult
}

/// S11 — what the controller needs of a wind fetch: one full URL streamed to a file over the
/// cookie seam. `TrackFetcher` is the real one (`fetchWind`); a test substitutes, as it does for
/// `TrackFetching`. Sendable because the fetch runs on the task the controller starts around it.
public protocol WindFetching: AnyObject, Sendable {
    @discardableResult func fetchWind(url: URL, destination: URL) async throws -> URL
}

/// The real fetcher. One line, and no behaviour of its own: `TrackFetcher` was written to be this.
extension TrackFetcher: TrackFetching {}

/// S11 — the wind stream is fetched by the same class: its cookie seam and its bytes-to-file
/// handling are exactly what a hold needs (the wind never declares a length, so `fetchWind` does
/// not require one).
extension TrackFetcher: WindFetching {}

/// The real output: `GaplessQueuePlayer` for the sound, `AVAudioFile` for the lengths. A file is
/// opened once per index and kept in a small cache — `AVAudioFile.length` reads the header, but
/// opening is not free and a tick asks for the duration every second.
public final class GaplessAudioOutput: AudioOutput {
    private let player = GaplessQueuePlayer()

    /// Two threads reach this class at once in the running app: the cooperative queue's
    /// `scheduleFromCurrentAndReport` reschedules and asks `currentDurationMs`, while the MAIN
    /// thread (`PlaybackModel.tick()` on RunLoop.main) asks it a second later again. Both hit
    /// `urls`, `lengths`
    /// and `currentIndex` — and two threads inserting into one Dictionary is undefined behaviour:
    /// the app crashed on 2026-12-28 (EXC_BAD_ACCESS inside `Dictionary.subscript.setter`, from
    /// `currentDurationMs`, on the cooperative queue). Every access to that state holds this lock;
    /// nothing that calls into `player` or opens a file may hold it.
    private let lock = NSLock()

    /// Review round 1 — the engine the clip player hangs its node on (see GaplessQueuePlayer).
    var sharedEngine: AVAudioEngine { player.sharedEngine }
    private var urls: [URL] = []
    private var lengths: [Int: (frames: AVAudioFramePosition, sampleRate: Double)] = [:]
    /// Which item of the schedule plays now — the index `currentDurationMs` answers for, moved by the
    /// boundary. Slice indices, like everything the output is keyed by.
    private var currentIndex = 0

    public init() {}

    public func play(urls: [URL]) -> String? {
        lock.lock()
        self.urls = urls
        lengths.removeAll()
        currentIndex = 0
        lock.unlock()
        return player.play(urls: urls)
    }

    public func stop() {
        lock.lock()
        urls.removeAll()
        lengths.removeAll()
        currentIndex = 0
        lock.unlock()
        player.stop()
    }

    /// S0 — grows the standing schedule at its end, one fetched item at a time. `currentIndex` and
    /// the `lengths` cache stay untouched: both are keyed by index and the append only adds
    /// indices at the end, so what the current item answers does not move.
    @discardableResult public func append(urls: [URL]) -> String? {
        guard !urls.isEmpty else { return nil }
        lock.lock()
        let hasSchedule = !self.urls.isEmpty
        lock.unlock()
        guard hasSchedule else { return "no schedule to append to" }
        // Never under the lock: `player.append` calls into the player and schedules its files
        // synchronously on the calling thread, and no call into the node may hold the lock.
        if let failure = player.append(urls: urls) { return failure }
        lock.lock()
        self.urls.append(contentsOf: urls)
        lock.unlock()
        return nil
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

    public func setLevel(_ factor: Double) {
        player.setLevel(factor)
    }

    public var onItemFinished: ((UInt64, Int) -> Void)? {
        get { player.onItemFinished }
        set { player.onItemFinished = newValue }
    }

    public func acceptsBoundary(epoch: UInt64) -> Bool { player.acceptsBoundary(epoch: epoch) }

    /// Whether the segment that stands was really heard, from the node's own clock — never from the
    /// completion, whose `.dataPlayedBack` a stopped schedule also reports (see `heardToItsEnd`).
    public func heardToItsEnd() -> Bool { player.heardToItsEnd }

    public func movedToItem(_ index: Int) {
        // The schedule's own index moves with the state, so the length this class answers is the
        // playing item's — not the first item's for the rest of the queue (the durations the report
        // and the tile carry, and the end-of-queue hold, all read this).
        lock.lock()
        guard urls.indices.contains(index) else {
            lock.unlock()
            return
        }
        currentIndex = index
        lock.unlock()
        player.movedToItem(index)
    }

    public func currentDurationMs() -> Double? {
        lock.lock()
        guard urls.indices.contains(currentIndex) else {
            lock.unlock()
            return nil
        }
        let index = currentIndex
        let url = urls[index]
        if let known = lengths[index] {
            lock.unlock()
            return Double(known.frames) / known.sampleRate * 1000
        }
        lock.unlock()
        // File I/O stays outside the lock: opening is not free and the audio thread asks here
        // every tick.
        guard let file = try? AVAudioFile(forReading: url) else { return nil }
        let frames = file.length
        let rate = file.processingFormat.sampleRate
        lock.lock()
        // Only cache what is still current: a `play` in between replaced the schedule, and
        // caching then would answer one file's length for another's.
        if urls.indices.contains(index) && urls[index] == url {
            lengths[index] = (frames, rate)
        }
        lock.unlock()
        return Double(frames) / rate * 1000
    }

    /// S0 — the schedule's own list: what `play` was handed plus everything `append` has since
    /// added. This is what the controller's prefetch arithmetic is derived from, so it can never
    /// disagree with the schedule it describes.
    public func scheduledURLs() -> [URL] {
        lock.lock()
        let schedule = urls
        lock.unlock()
        return schedule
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
    private let fetcher: TrackFetching
    private let serverBase: URL
    private let storeRoot: URL
    private let reporter: PlayerReporter
    /// P3.5 — where a track's gain comes from. nil means levelling is off for this controller: no
    /// ask is made, nothing is applied (factor 1) and the report's `levelDb` stays 0. The app passes
    /// `HTTPGainSource()`; a test passes a fake so no test touches the network.
    private let gains: GainSource?
    /// P3.5 — the shared rule, behind its seam (see Levelling.swift: `RulesLevel` is P6.1's debt).
    private let rules: LevellingRules
    private let levelling = Levelling()
    /// The queue index the standing schedule starts at. The output indexes what `play(urls:)` was
    /// handed from 0 (its own contract: slice indices, never queue indices), while the state indexes
    /// the whole queue — so a boundary's index has to be mapped, or a queue started at a later item
    /// names the wrong track for the rest of the queue.
    private var scheduleBase = 0

    /// P3.5 — what a track nothing was measured of plays as: a typical one (decision 0035's
    /// "Typical"), or as it is ("Untouched"). Android reads this from `Prefs.levelUnknown`; the
    /// preference's own wiring is S5's, and until then this controller holds the default choice.
    public var unknownIsTypical = true
    /// P3.5 — whether the queue was shuffled. The rule needs it for album order and for repeat
    /// all's next round. Nothing assigns it today: the page sends shuffle as its own op, which
    /// this controller does not implement yet (S5), so it stays false until that lands.
    public var shuffled = false

    /// S3 — what the device keeps, for Radio's and Autoplay's picks. This app has no rules
    /// library: the pick is `picksFromKept` over this document (Android's offline path,
    /// Radio.kt's Scorer.offline). nil, or nothing kept: no pick comes — never a library invented.
    private let kept: KeptStore?
    /// S3 — the clock sleep's at_ms half is judged by (Sleep.kt: pure timing, injected so a test
    /// runs it in microseconds, the way the reporter's `now` is).
    private let nowMs: () -> Int64

    public init(output: AudioOutput,
                fetcher: TrackFetching,
                serverBase: URL,
                storeRoot: URL,
                reporter: PlayerReporter,
                gains: GainSource? = nil,
                rules: LevellingRules = RulesLevel(),
                kept: KeptStore? = nil,
                nowMs: @escaping () -> Int64 = { Int64(Date().timeIntervalSince1970 * 1000) },
                clipPlayer: ClipPlaying? = nil,
                windPlayer: WindPlaying? = nil,
                windFetcher: WindFetching? = nil) {
        self.output = output
        self.fetcher = fetcher
        self.serverBase = serverBase
        self.storeRoot = storeRoot
        self.reporter = reporter
        self.gains = gains
        self.rules = rules
        self.kept = kept
        self.nowMs = nowMs
        self.clipPlayer = clipPlayer
        self.windPlayer = windPlayer
        self.windFetcher = windFetcher
        // P3.7: the output's boundary is handed on, untouched. The caller (the app's model) puts it
        // in the same turnstile a page message takes, because that is where the state it may change
        // lives; a controller with nobody listening simply drops it.
        output.onItemFinished = { [weak self] epoch, index in
            self?.onItemFinished?(epoch, index)
        }
    }

    /// The boundary door, filled by whoever owns the turns (the app's `PlaybackModel`): called from
    /// the node's render thread with the schedule generation and the index that finished.
    public var onItemFinished: ((UInt64, Int) -> Void)?

    /// S4 — where anything that is NOT the `player` report goes to the page (the wind's `ramp`
    /// emissions, the clip's `at_ms` playhead). The app layer points it at the same
    /// `__cratarrDeliver` delivery the reporter's sink uses; unset, nothing is emitted.
    public var emitToPage: ((String) -> Void)?

    /// Review round 1 — the preview stretch's clip, sounded on the standing engine through a
    /// dedicated node (`AVAudioClipPlayer`; the app hands `output.clipPlayer`, a test a recording
    /// double). nil: the stretch walks its playhead silent, as before the clip sounded.
    public var clipPlayer: ClipPlaying?

    /// The music level the levelling last decided — what the duck returns to when the stretch ends.
    private var standingLevel = 1.0
    /// Whether a stretch's duck is in force on the music level right now.
    private var duckedForPreview = false

    /// S4 — the clip's clock turn: the stretch's playhead walked on by `byMs` of the caller's tick
    /// (the 1 Hz `tick`), the page hearing each step as `at_ms` (DCK-2, Android's Snippets.listener)
    /// and the end as `at_ms` null — with the let-go resuming only what the hold paused (PB-23's
    /// `resumeAfter`, the same rule `preview-end` keeps). Nothing standing: nothing.
    public func advancePreview(byMs: Double) {
        // Review round 1 — the re-check stands INSIDE the turn (PlaybackModel enqueues this
        // through the turnstile), so a stretch an interrupting op killed between the tick's
        // read and this turn cannot end here and resume anything.
        guard state.preview != nil else { return }
        let effect = PlayerOps.previewAdvance(&state, byMs: byMs)
        switch effect {
        case .previewAdvanced(let atMs):
            emit(Snippet.progressMessage(atMs: atMs))
        case .previewEnded:
            endPreviewStretch()
            if heldForPreview {
                heldForPreview = false
                if output.resume() { state.paused = false }
            }
            report()
            emit(Snippet.progressMessage(atMs: nil))
        default:
            break
        }
    }

    /// S4 — one non-report message to the page (`ramp`, `snippet`), as JSON over the seam the app
    /// layer points at the page's delivery. Nothing set, nothing sent.
    private func emit(_ object: [String: Any]) {
        guard let emitToPage, let json = BridgeJSON.string(from: object) else { return }
        emitToPage(json)
    }

    /// One track boundary, inside a turn of its own: the item at `index` was heard to its end, so the
    /// queue moves to what already plays behind it — the state, the level (a level is decided at a
    /// track's START, and this is one), and the report the page drives its whole UI from.
    ///
    /// Stale boundaries are dropped here, where reading the generation cannot race a seek: the node
    /// fires a handler for segments a seek, a pause or a stop CANCELLED, and one of those landing after
    /// the new schedule would move the index out from under it.
    /// - Parameter sliceIndex: the index WITHIN the standing schedule — what the output was handed,
    ///   not a queue index. The two differ whenever playback started at a later item.
    public func finish(epoch: UInt64, sliceIndex: Int) async {
        guard output.acceptsBoundary(epoch: epoch) else { return }
        // The schedule's slice, mapped back to the queue: slice 0 is `scheduleBase`, whatever the
        // queue did around it since (an insertion or a removal before the playing item).
        let queueIndex = scheduleBase + sliceIndex
        guard state.queue.indices.contains(queueIndex) else { return }
        // A completion is a claim, not the truth — see `heardToItsEnd`. Nothing below may move the
        // queue on for a boundary the segment itself does not stand at the end of.
        if queueIndex == state.index, !output.heardToItsEnd() {
            return
        }
        // S3 — sleep's at_ms half (Sleep.kt): the injected clock says whether the time has passed.
        // The clock is only asked at a boundary — no wall-clock ticker of its own.
        if let timer = state.sleep, timer.isDue(at: nowMs()) {
            sleepPause()
            return
        }
        // S3 — sleep's end-of-track half: this boundary IS its answer (Sleep.kt), never the clock's.
        if state.sleep?.endOfTrack == true {
            sleepPause()
            return
        }
        // S3 — repeat one: the track replays at its start and nothing else moves (Repeat.kt's ONE
        // at the player). A seek to the top is the whole restart: the very schedule still stands.
        if state.repeatMode == .one {
            state.positionMs = 0
            _ = output.seek(toMs: 0)
            report()
            return
        }
        // S3 — the lanes are asked at the boundary, ahead of need (Radio.kt, Autoplay.kt): the
        // queue grows before the state moves on. A Radio insert lands mid-schedule, which the
        // output's append cannot express, so the caller re-schedules from the item that now plays.
        let lanesDisturbed = fillLanes() || scheduledTailIsStale()
        // The last item ends where it ends — unless repeat all turns the queue around (Repeat.kt's
        // next round, appended ahead by the crate's answer) or the lanes filled a tail behind it.
        guard queueIndex + 1 < state.queue.count else {
            if state.repeatMode == .all {
                await repeatAllNextRound(from: queueIndex)
                return
            }
            if !state.paused {
                state.paused = true
                state.positionMs = output.currentDurationMs() ?? state.positionMs
                output.pause()
                report()
            }
            return
        }
        if lanesDisturbed {
            state.index = queueIndex + 1
            state.positionMs = 0
            await scheduleFromCurrentAndReport()
            return
        }
        output.movedToItem(sliceIndex + 1)
        state.index = queueIndex + 1
        state.positionMs = 0
        // Review round 3 — the knob's answer follows the item that plays: the boundary moved
        // the queue gaplessly, and a stale `canWind` (into or out of a bandcamp item) would
        // offer a wind the stream has no address for, or refuse one it could serve.
        state.canWind = PlayerOps.canWind(queue: state.queue, index: state.index)
        await decideLevel()
        report()
    }

    /// S3 — the sleep timer fired (Sleep.kt's pause): the timer is spent either way — firing it
    /// pauses AND clears; running out while the play already stands paused ONLY clears — and one
    /// report carries both facts, so the page sees `sleep: null` beside the pause.
    private func sleepPause() {
        state.sleep = nil
        guard !state.paused else {
            report()
            return
        }
        state.paused = true
        state.positionMs = output.currentDurationMs() ?? state.positionMs
        output.pause()
        report()
    }

    /// S3 — repeat all at the last item (Repeat.kt): the crate's `nextRound` answers the places of
    /// the round to come; they are appended onto the queue and the first of the round plays, from
    /// a fresh schedule (the playing item changed, so a re-schedule is the honest audio answer).
    private func repeatAllNextRound(from queueIndex: Int) async {
        let round = PlayerOps.repeatAllRound(for: state, playing: queueIndex,
                                             shuffled: shuffled, draw: draw())
        guard !round.isEmpty, round.allSatisfy({ state.queue.indices.contains($0) }) else { return }
        state.queue.append(contentsOf: round.map { state.queue[$0] })
        state.index = queueIndex + 1
        state.positionMs = 0
        await scheduleFromCurrentAndReport()
    }

    /// S3 — the lanes' fill at a track boundary (Radio.kt, Autoplay.kt). Radio's inserts go where
    /// the crate's `radioPlace` puts them; Autoplay is asked only when it is due (fewer than its
    /// three tracks ahead) and appends its batch, its stored files onto the standing schedule's
    /// tail so the slice mapping keeps true. The pick is `picksFromKept` over the device's kept
    /// document — no store, or nothing kept, and no pick comes: never a library invented. Returns
    /// whether the queue's change left the standing schedule's order behind (a Radio insert lands
    /// mid-schedule), so the caller re-schedules from the item that now plays.
    private func fillLanes() -> Bool {
        var disturbed = false
        if state.radioOn, state.queue.indices.contains(state.index) {
            let lanes = state.queue.map(PlayerOps.laneOf)
            if let place = PlayerOps.radioInsertPlace(lanes: lanes, playing: state.index),
               place > state.index, place <= state.queue.count {
                let picks = keptPicks(count: state.radioCount, lane: "radio")
                if !picks.isEmpty {
                    state.queue.insert(contentsOf: picks, at: place)
                    disturbed = true
                }
            }
        }
        if state.autoplay != nil,
           PlayerOps.autoplayDueNow(queueCount: state.queue.count, playing: state.index) {
            for track in keptPicks(count: PlayerOps.autoplayBatchSize(), lane: "autoplay") {
                // The tail keeps its step: a track is queued only when its file was taken onto the
                // standing schedule too — a pick with no file on the device, or with a half one,
                // joins neither (D5: completeness, not existence).
                guard let url = Store.usableFile(root: storeRoot, source: track.source, id: track.id),
                      output.append(urls: [url]) == nil else { continue }
                state.queue.append(track)
            }
        }
        return disturbed
    }

    /// Whether the standing schedule's tail still matches what the queue's tail now demands —
    /// IN ORDER. The scheduled slices after the playing one must be an ordered prefix of the
    /// queue's own tail files: a set-membership check cannot see a reorder (an `upcoming` that
    /// flips the tail, a radio insert landing ahead of the tail, a duplicate that collapsed),
    /// and the boundary would `movedToItem` onto a slice that plays the wrong track. A SHORTER
    /// schedule is not stale: what is merely not yet prefetched is `owedTail`'s, and a tail
    /// longer than the queue demands is always stale — a slice the queue cannot account for.
    private func scheduledTailIsStale() -> Bool {
        guard state.queue.indices.contains(state.index) else { return false }
        let tail = output.scheduledURLs().dropFirst(max(0, state.index - scheduleBase + 1))
        let expected = state.queue[(state.index + 1)...].compactMap {
            Store.fileURL(root: storeRoot, source: $0.source, id: $0.id)?.path
        }
        guard tail.count <= expected.count else { return true }
        return zip(tail, expected).contains { $0.path != $1 }
    }

    /// S3 — the kept document as the crate's pick ask (`picksFromKept`) wants it: `source/id` keys
    /// (the entry's own job key), no artist facts kept. Nothing kept, or no store, answers nothing.
    /// `lane` is stamped on every pick — Radio's and Autoplay's own choices carry their lane, so a
    /// later drop (`dropLane`) and the crate's reads (`QueueLane`) tell them from the queue's own.
    private func keptPicks(count: Int, lane: String) -> [PlayerTrack] {
        guard let kept else { return [] }
        let entries = kept.entries()
        guard !entries.isEmpty else { return [] }
        let picks = PlayerOps.picksFromKeptTracks(
            entries.map { KeptPick(key: $0.jobKey, artist: nil) },
            queued: state.queue.map { "\($0.source)/\($0.id)" },
            artists: [], any: true, count: count, draw: draw())
        return picks.compactMap { at in
            guard entries.indices.contains(at) else { return nil }
            let entry = entries[at]
            let parts = entry.jobKey.split(separator: "/", maxSplits: 1)
            guard parts.count == 2 else { return nil }
            return PlayerTrack(source: String(parts[0]), id: String(parts[1]), name: entry.name, lane: lane)
        }
    }

    /// S3 — the draw seed for the crate's own generator: the injected clock, so a test holds the
    /// picks still by holding the clock still.
    private func draw() -> UInt64 {
        UInt64(max(0, nowMs()))
    }

    /// Keeps the state's own position where the audio clock says the playing item is.
    ///
    /// The report is a VIEW of the state (`PlayerState.withPosition`), so a position that lives only in
    /// that copy is gone for the next reader: a pause reported `positionMs: 0` while the sound was held
    /// at 0:12 — the page drew 0:00 — and `previous`'s three-second rule reads the same field, so every
    /// track behaved as if it had just started. Not while paused (a held item has not advanced) and not
    /// without an item (there is no clock to ask).
    public func rememberPosition(_ playedMs: Double?) {
        // S11, review round 3 — the wind's reached-position is asked BEFORE the paused guard: a
        // wind can stand over a paused play (holding Next/Previous while paused), and its
        // position advances even so — the queue player's held frame is not the truth then.
        if let reached = windReachedMs() {
            state.positionMs = reached
            return
        }
        guard state.index >= 0, state.index < state.queue.count, !state.paused else { return }
        guard let playedMs, playedMs.isFinite, playedMs >= 0 else { return }
        state.positionMs = playedMs
    }

    /// One page message, end to end. Returns only after the audio acted, so a caller (or a test)
    /// can read `state` and the report right after.
    public func handle(_ message: [String: Any]) async {
        // The index BEFORE the op moved the state: `.removed` needs it to tell the removal of the
        // playing item (the audio must move with it) from the removal of a non-playing item (the
        // very file keeps playing — only the report follows).
        let oldIndex = state.index
        // Whether the play stood paused BEFORE the op: a preview's hold must pause only what was
        // playing (Android's `resumeAfter`), so the let-go knows what to resume.
        let wasPausedBefore = state.paused
        // S11, review round 3 — an interrupting op tears an active wind down BEFORE the op is
        // applied. The old check ran AFTER `PlayerOps.apply`, and ops that replace the state
        // (`stop`, and the removal of the playing item) had already cleared `state.wind`, so
        // their teardown never ran — the clip kept sounding, the fetch stayed live, the temp
        // file stayed. The ops the old check listed also missed `toggle` (what Play/Pause
        // sends), `seek`, `next`, `previous`, `jump`, a consecutive wind start and the playing-
        // item `remove`/`add(now: true)`. The teardown lands the position where the wind
        // reached (so a pause keeps the place and a later play resumes from it), but resumes
        // nothing — the op that follows owns the queue player. The let-go itself
        // (`wind` with `phase: "stop"`) is `.windStopped`'s own case below.
        if state.wind != nil || windRuntime != nil, let op = message["op"] as? String {
            var interrupts = op == "play" || op == "pause" || op == "toggle" || op == "stop"
                || op == "queue" || op == "seek" || op == "next" || op == "previous" || op == "jump"
                || (op == "wind" && (message["phase"] as? String) != "stop")
            if op == "remove", state.wind != nil || windRuntime != nil {
                let at = (message["index"] as? Int) ?? ((message["index"] as? Double).map { Int($0) } ?? -1)
                interrupts = at == state.index
            }
            if op == "add", (message["now"] as? Bool) == true { interrupts = true }
            if interrupts {
                tearWindDown(land: false)
            }
        }
        let effect = PlayerOps.apply(message, to: &state)
        // Review round 1 — an op that interrupts the standing stretch (a play, a pause, a stop, a
        // new queue) KILLS it: its clip stops, its duck lifts, the hold goes, so a lingering
        // stretch can never end later and resume what a later op stopped. Decided by the op's own
        // name (a pause of an already-paused play answers .ignored, and would slip a shape test),
        // and only when a stretch stands (a preview or preview-end below manages the hold itself).
        if state.preview != nil, let op = message["op"] as? String,
           op == "play" || op == "pause" || op == "stop" || op == "queue" {
            state.preview = nil
            heldForPreview = false
            endPreviewStretch()
        }
        // S11 — the same kill for a standing wind moved ABOVE the apply (review round 3): the
        // pre-apply teardown there owns every interrupting op, this post-apply shadow is gone.

        // Whether this op replaced the audio. If it did not, the schedule still starts where it did,
        // while the state's index may have moved (an insertion or a removal BEFORE the playing item):
        // the schedule's base follows that distance, below, so a boundary's slice index still maps.
        var rescheduled = false
        switch effect {
        // The queue item that plays changed (or the queue was replaced): whatever is scheduled is
        // stale — fetch what the moved-to queue needs and schedule from the current index.
        case .queued, .jumped, .added(_, _, true), .advanced(to: .some),
             .previous(_, to: .some):
            rescheduled = true
            await scheduleFromCurrentAndReport()

        // A removal touches the audio only when the playing item went (or the queue went empty —
        // the guard in `scheduleFromCurrentAndReport` then stops the output). Removing a
        // non-playing item leaves the very file playing: like `.added`/`.moved`, only the report
        // follows. Rescheduling here would restart the playing track from frame 0.
        case .removed(let at, _, let emptied) where emptied || at == oldIndex:
            rescheduled = true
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
                rescheduled = true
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
                rescheduled = true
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
            // P3.5: the level ends with the track — nothing plays, nothing is turned down, and the
            // next play decides from its own track.
            levelling.forget()
            apply(level: TrackLevel.unity)
            report()

        // Nothing moved: an end-of-queue `next`, a `previous` with nothing playing, an op this
        // machine does not own. The state did not change, so re-reporting would only restate the
        // last truth the page already has.
        case .advanced(to: nil), .previous(_, to: nil), .ignored:
            break

        // S3 — the six ops above the twelve: none of them changes the item that plays, so each
        // is carried to the page by the report alone (the house invariant: a reschedule only
        // when the playing item changed). What they choose for AFTER the queue — repeat all's
        // next round, the lanes' fill, sleep's pause — is the track boundary's, in `finish`.
        // Sleep's set answers while the play stands paused too (Sleep.kt: setting a timer is an
        // answer; only a timer RUNNING OUT while paused merely clears, and that clear still
        // reports `sleep: null` at the boundary's spent timer).
        case .repeatSet, .radioSet, .autoplaySet, .skipFavouritesSet, .upcomingReplaced, .sleepSet:
            report()

        // S4 — the deck ops. None of direction, mode or wind changes the item that plays, so each
        // is carried to the page by the report alone; a refusal answers too (StartStop.kt :415
        // answers a refused knob turn with `changed()`): the page asked, so the report naming the
        // knob/mode that stands is the answer, not a restatement.
        case .directionSet: report()
        case .directionRefused: report()
        case .modeSet, .modeRefused: report()
        // The wind's sounding ramp (DCK-5, StartStop's phases → the page, Android's PagePlayer
        // rampListener, PagePlayer.kt:84): the start emits the ramp plan the page sent, the let-go
        // emits the end marker with `dir` null — no `effect` without a direction.
        case .windStarted(let dir, let ms, let full):
            // Review round 3 — a wind over something that cannot be wound is NO wind:
            // `windOp` stored the hold on the state alone, and without this guard the report
            // said `rewinding`, the ramp was emitted, and `startWind` then exited early — the
            // page saw a rewinding playhead while the audio kept 1×. Not windable: the hold
            // never stands, one report answers, no ramp, no sounding.
            if PlayerOps.canWind(queue: state.queue, index: state.index) {
                report()
                // The page ramps only `out`/`in` (app.svelte.ts:270) and Android's ramping names only
                // those two plus a null end (StartStop.kt:780): the deck's own `back`/`forward` map
                // onto the protocol's words here, or the ramp ends before it began.
                var ramp: [String: Any] = ["type": "ramp",
                                           "dir": dir == "forward" ? "in" : "out",
                                           "effect": false, "from": 0.0]
                if let ms { ramp["ms"] = ms }
                if let full { ramp["full"] = full }
                emit(ramp)
                // S11 — the wind is SOUNDED here: the stream asked from the item's position, held
                // over the queue player, the position travelling at the wind's speed until the
                // let-go lands the queue where the wind reached.
                startWind(dir: dir)
            } else {
                state.wind = nil
                report()
            }
        case .windStopped:
            // S11 — the let-go lands first: the wind clip stops, the queue player seeks to where
            // the wind reached, and what the hold held resumes — so the report carries the
            // landing, not the held clock's stale place.
            tearWindDown(land: true)
            report()
            emit(["type": "ramp", "dir": NSNull()])

        // The preview: the standing play is held while the clip plays (the op paused the state;
        // the audio holds its frame, never a stop), and the let-go resumes only what was playing
        // before the hold — Android's previewEnd with its `resumeAfter`. The clip itself sounds on
        // the standing engine through the clip player (review round 1), from here.
        case .previewStarted(let track, _):
            if !wasPausedBefore {
                output.pause()
                heldForPreview = true
            }
            report()
            // Review round 1 — the clip sounds on the standing engine while the music holds.
            await startClip(for: track)
        case .previewEnded:
            // The stretch's own let-go (preview-end or the clock's end): the clip stops with it,
            // the duck lifts, and only a hold THIS stretch made resumes what it paused.
            endPreviewStretch()
            if heldForPreview {
                heldForPreview = false
                if output.resume() { state.paused = false }
            }
            report()
        // The stretch's playhead: the page's playhead reporting (DCK-2) reads the state; no
        // report rides each advance.
        case .previewAdvanced:
            break
        }
        // The audio kept playing while the state's index moved: the schedule's base travels with it,
        // so slice 0 is still the item the output was handed first, and a boundary maps back.
        if !rescheduled {
            scheduleBase += state.index - oldIndex
        }
    }

    // MARK: - the machinery

    /// Review round 1 — the stretch's clip: fetched by its source/id over the SAME seam queue
    /// playback uses, then sounded through the clip player with the stretch's window (from_ms to
    /// to_ms) and the DCK-1 dressing. A failed fetch is not a failed hold: the playhead keeps
    /// walking, silent (whether the clip actually SOUNDS stays the owner's ear row in ios/QA.md).
    /// A hold that died while the bytes flew is not sounded either.
    private func startClip(for track: PlayerTrack) async {
        guard let clipPlayer, let stretch = state.preview else { return }
        let url: URL
        // D5 — "is it complete?", never "does it exist?": a partial file answers nil, so the fetch
        // runs and resumes from the bytes already on disk (the store's leftover is never scheduled
        // as if whole).
        if let stored = Store.usableFile(root: storeRoot, source: track.source, id: track.id) {
            url = stored
        } else {
            do {
                url = try await fetcher.fetch(source: track.source, id: track.id,
                                              serverBase: serverBase, storeRoot: storeRoot).fileURL
            } catch {
                return
            }
        }
        guard state.preview == stretch else { return }
        clipPlayer.play(url: url,
                        fromMs: max(0, stretch.atMs.isFinite ? stretch.atMs : 0),
                        toMs: stretch.endsMs,
                        fadeMs: stretch.fadeMs.flatMap { $0.isFinite ? $0 : nil },
                        duck: stretch.duck)
        if let duck = stretch.duck, duck >= 0, duck < 1 {
            output.setLevel(duck)
            duckedForPreview = true
        } else if duckedForPreview {
            // Review round 2 — each preview start sets the duck anew: a second preview with no
            // duck lifts the first preview's duck at once, back to the standing level.
            duckedForPreview = false
            output.setLevel(standingLevel)
        }
    }

    /// Review round 1 — takes a stretch apart: the clip stops, the duck lifts back to the level
    /// the levelling decided. Whether the hold flag goes is the CALLER's: only a hold this stretch
    /// made may resume what it paused (preview-end, the clock's end), while an interrupting op
    /// drops the hold with the stretch.
    private func endPreviewStretch() {
        clipPlayer?.stop()
        if duckedForPreview {
            duckedForPreview = false
            output.setLevel(standingLevel)
        }
    }

    /// S4 — whether the standing play was held BY a preview's hold (so `preview-end` resumes only
    /// what the hold paused — Android's `resumeAfter`), not what stood paused before it.
    private var heldForPreview = false

    // MARK: - S11, the wind

    /// S11 — the wind clip, sounded on the standing engine while the queue holds (the preview
    /// clip's shape, over a file that grows). nil: the wind walks its position silent.
    public var windPlayer: WindPlaying?
    /// S11 — the wind stream's fetcher, over the same cookie seam the tracks use. nil: no fetch
    /// is asked (a test's choice) and the wind is silent.
    public var windFetcher: WindFetching?
    /// S11 — the hold speed the wind travels at, and the `speed=` the wind stream is asked with:
    /// the page's HOLD_START (a hold begins at 4×; the page's own climb beyond that is its
    /// acceleration, not the app's). Any speed above 1 makes travel outrun wall time — which is
    /// the difference between a wind and ordinary playback.
    public var windSpeed = 4.0

    /// The standing wind's clock: where it took off from, on which tick of the injected clock.
    private struct WindRuntime { let fromMs: Double; let startNowMs: Int64; let dir: String }
    private var windRuntime: WindRuntime?
    /// The fetch running around the wind stream; cancelled at the let-go.
    private var windFetch: Task<Void, Never>?
    /// The temp file the stream lands in; deleted at the let-go.
    private var windFile: URL?
    /// S11 — whether the standing play was held BY a wind's hold (so the let-go resumes only
    /// what the hold paused), not what stood paused before it.
    private var heldForWind = false

    /// Where the standing wind has reached, in ms of the item it runs in. nil when no wind stands.
    private func windReachedMs() -> Double? {
        guard let rt = windRuntime else { return nil }
        let elapsed = Double(max(0, nowMs() - rt.startNowMs))
        // Review round 3 — where the track names no length, the output's own duration (the
        // file's frames) is the ceiling, so a wind in a length-less track still clamps at the
        // track's end instead of travelling past it.
        let duration = state.queue.indices.contains(state.index)
            ? (state.queue[state.index].durationMs ?? output.currentDurationMs())
            : output.currentDurationMs()
        return PlayerOps.windPosition(fromMs: rt.fromMs, dir: rt.dir, speed: windSpeed,
                                      elapsedMs: elapsed, durationMs: duration)
    }

    /// S11 — sounds the standing wind: the wind stream asked from the item's position (the same
    /// endpoint the page and Android build), fetched to a temp file that grows while it sounds,
    /// its frames scheduled as they land on the wind node. The queue player is HELD meanwhile —
    /// a hold, not a stop, so the let-go can resume exactly where the wind left it. A wind where
    /// nothing can be wound is not begun; a fetch that fails leaves the wind silent — the
    /// position still tells the truth (wall time × speed), and the ramp the page draws was
    /// emitted before any of this, unchanged.
    private func startWind(dir: String) {
        guard state.wind != nil, state.queue.indices.contains(state.index),
              PlayerOps.canWind(queue: state.queue, index: state.index) else { return }
        let track = state.queue[state.index]
        let from = max(0, state.positionMs.isFinite ? state.positionMs : 0)
        windRuntime = WindRuntime(fromMs: from, startNowMs: nowMs(), dir: dir)
        if !state.paused {
            output.pause()
            heldForWind = true
        }
        guard let windFetcher else { return }
        let base = serverBase
            .appendingPathComponent("api")
            .appendingPathComponent("stream")
            .appendingPathComponent(track.source)
            .appendingPathComponent(track.id)
            .appendingPathComponent("wind")
        var components = URLComponents(url: base, resolvingAgainstBaseURL: false)
        components?.queryItems = [
            URLQueryItem(name: "from_ms", value: String(Int64(from))),
            URLQueryItem(name: "dir", value: dir == "back" ? "back" : "forward"),
            URLQueryItem(name: "speed", value: String(format: "%.2f", windSpeed)),
            URLQueryItem(name: "gain_db", value: "-6"),
        ]
        guard let url = components?.url else { return }
        let destination = FileManager.default.temporaryDirectory
            .appendingPathComponent("cratarr-wind-" + UUID().uuidString + ".wav")
        windFile = destination
        windFetch = Task { [weak self] in
            do {
                _ = try await windFetcher.fetchWind(url: url, destination: destination)
            } catch {
                // A wind that could not be fetched is silent, not a failed hold.
            }
        }
        // The clip sounds from 0 as the bytes land; the poll inside finds the frames.
        windPlayer?.play(file: destination)
    }

    /// S11 — takes the wind apart. With `land` (the let-go, `phase: "stop"`) the audio moves to
    /// where the wind reached and what the hold held resumes. Without it (an interrupting op)
    /// the audio STILL moves to where the wind reached — review round 3: a pause over a wind
    /// that did not seek the output to `reached` made a later play resume from `fromMs`, the
    /// hold's take-off, losing every metre the tape had wound — only the hold's resume is left
    /// to the op that follows, which owns the queue player.
    private func tearWindDown(land: Bool) {
        let reached = windReachedMs()
        windPlayer?.stop()
        windFetch?.cancel()
        windFetch = nil
        if let windFile { try? FileManager.default.removeItem(at: windFile) }
        windFile = nil
        windRuntime = nil
        state.wind = nil
        if let reached {
            state.positionMs = reached
            _ = output.seek(toMs: reached)
        }
        if land {
            if heldForWind {
                heldForWind = false
                if output.resume() { state.paused = false }
            }
        } else {
            heldForWind = false
        }
    }

    /// S0 — the tail items this launch could not fetch, by identity (`source/id`) and the reason:
    /// what ends the prefetch loop when a track is dead. Keyed by identity and not by index, so a
    /// queue that shifts (`add`, `remove`, `move` above the playing item) cannot make the loop
    /// lose or double a track. The playing item's own fetch ignores this map, so playing the
    /// track asks the server again.
    private var givenUp: [String: String] = [:]

    /// S0 — the queue indices after the playing one whose file the standing schedule does not
    /// hold, DERIVED at every call instead of kept. Deriving it is what keeps it true when the
    /// queue shifts under the loop — an `add` or a `remove` of a non-playing item moves every
    /// index but moves no file — and matching by OCCURRENCE is what keeps a track held twice in
    /// the queue honest: it needs one scheduled copy per place, and both answers (what is owed,
    /// whether this index is owed) come from this one function, so they cannot disagree.
    ///
    /// The schedule's playing slice is slice `state.index - scheduleBase`; every slice before
    /// and including it is consumed, so what plays now covers no later place and the accounting
    /// starts after the playing one.
    private func owedTail() -> [Int] {
        guard state.queue.indices.contains(state.index) else { return [] }
        var held = output.scheduledURLs().dropFirst(max(0, state.index - scheduleBase + 1)).map { $0.path }
        var owed: [Int] = []
        for index in (state.index + 1)..<state.queue.count {
            let track = state.queue[index]
            if let url = Store.fileURL(root: storeRoot, source: track.source, id: track.id),
               let at = held.firstIndex(of: url.path) {
                held.remove(at: at)
                continue
            }
            if givenUp["\(track.source)/\(track.id)"] != nil { continue }
            owed.append(index)
        }
        return owed
    }

    /// S0 — the next queue index the prefetch loop should handle: the head of the owed tail,
    /// while it is inside the window. nil when nothing plays, the tail is covered, or the next
    /// item owed is further ahead than the window keeps.
    ///
    /// P0 — a WINDOW, not the whole tail. Fetching every index after the playing one is what the
    /// owner's 16-track queue froze on (2026-12-27): fifteen whole-file fetches back to back, each
    /// one holding the turn a tap waits in. Three ahead is his own "3 in queue works fine", and the
    /// boundary refills it as the queue moves, so nothing is ever lost — only deferred.
    public func nextToPrefetch() -> Int? {
        guard let first = owedTail().first else { return nil }
        guard first <= state.index + prefetchWindow else { return nil }
        return first
    }

    /// P0 — how many items past the playing one the standing schedule keeps fetched. Read by
    /// `nextToPrefetch()`; `prefetch(_:)` still fetches any owed index it is asked for, so a test or a
    /// caller is never limited to the window — only the loop is.
    public var prefetchWindow = 3

    /// S0 — fetches ONE queue item ahead of the playing one and appends its file to the standing
    /// schedule. A prefetch failure is NOT a play that did not start (the play already started),
    /// so it is returned to the caller and not reported to the page.
    @discardableResult public func prefetch(_ index: Int) async -> String? {
        guard state.queue.indices.contains(index), index != state.index else { return "no such item" }
        // Review round 3 — a standing wind holds the schedule (the queue player is paused
        // under it, the scheduled segments cleared): nothing is appended behind a hold.
        guard state.wind == nil else { return "a wind stands over the schedule" }
        let track = state.queue[index]
        let identity = "\(track.source)/\(track.id)"
        if let reason = givenUp[identity] { return reason }
        // Not owed (its file is already in the standing schedule): nothing to do. The same
        // derivation `nextToPrefetch` answers from, so a track held twice in the queue is
        // appended once per place and never twice for one.
        guard owedTail().contains(index) else { return nil }
        let url: URL
        // D5 — "is it complete?": a partial or sidecar-less file is not handed to the schedule;
        // the fetch below resumes from the bytes on disk and finishes it.
        if let stored = Store.usableFile(root: storeRoot, source: track.source, id: track.id) {
            url = stored
        } else {
            do {
                let result = try await fetcher.fetch(source: track.source, id: track.id,
                                                     serverBase: serverBase, storeRoot: storeRoot)
                url = result.fileURL
            } catch is CancellationError {
                // Not remembered: the track stays offered, and the next ask tries it again.
                return "cancelled"
            } catch {
                let reason = "fetch failed for \(track.source)/\(track.id): \(error)"
                givenUp[identity] = reason
                return reason
            }
        }
        // The queue moved between the ask and the append: refused without a mark, and the next
        // step derives the index afresh.
        guard state.queue.indices.contains(index), state.queue[index] == track else {
            return "the queue moved on"
        }
        if let failure = output.append(urls: [url]) {
            let reason = "audio output: \(failure)"
            givenUp[identity] = reason
            return reason
        }
        return nil
    }

    /// Fetches ONLY the item that plays, schedules it — the first note is heard after one fetch —
    /// and reports. The rest of the queue is fetched one item per `prefetch(_:)` call by the
    /// caller, appended onto the standing schedule as each lands, so a page message that arrives
    /// meanwhile (a pause, a stop, a new queue) is felt BETWEEN two items instead of behind the
    /// whole queue.
    ///
    /// A failed fetch of the item that plays is a play that did not start, and it HOLDS (P3.4):
    /// the queue stays where it was, the item is not skipped, the state's paused flag is set true,
    /// and the report carries the line the page reads (`notStarted`) with the code and the track —
    /// beside the `error` text S1 already reported, because that text is what the page's own red
    /// line shows and dropping it would lose it. A failed fetch of a LATER item is not that: the
    /// play has started, so `prefetch` only returns the failure to its caller.
    ///
    /// P3.5 rides here because this is the one moment a track starts: the level is decided now and
    /// held for the track (LV1). It is asked for BEFORE the schedule goes on, so the first frame is
    /// already at its level instead of jumping when the answer lands — the ask is one small JSON
    /// next to the audio fetch this same path already waits on.
    private func scheduleFromCurrentAndReport() async {
        guard state.index >= 0, state.index < state.queue.count else {
            output.stop()
            // Review round 3 — an empty queue cannot be wound, like every other schedule
            // change the answer is derived afresh here.
            state.canWind = false
            report()
            return
        }
        // The schedule this builds replaces whatever stood (the output's own list restarts with
        // the one file), so what the tail still owes is derived afresh from it — no bookkeeping
        // of ours to reset.
        let track = state.queue[state.index]
        if !isStored(track) {
            do {
                _ = try await fetcher.fetch(source: track.source, id: track.id,
                                            serverBase: serverBase, storeRoot: storeRoot)
            } catch is CancellationError {
                // A play the caller abandoned was not refused: nothing is said, but the sound stops
                // and the state holds where it is (no claim that the item plays).
                output.stop()
                state.paused = true
                report()
                return
            } catch {
                // Old audio, if any, goes first: a report that says `paused: true` over a track
                // that is still sounding would be a lie to the page.
                output.stop()
                state.paused = true
                reporter.setError("fetch failed for \(track.source)/\(track.id): \(error)",
                                  state: state)
                reporter.setNotStarted(error, track: track, state: state,
                                       durationMs: output.currentDurationMs())
                return
            }
        }
        await decideLevel()
        let urls = state.queue[state.index...state.index].compactMap {
            Store.fileURL(root: storeRoot, source: $0.source, id: $0.id)
        }
        if let failure = output.play(urls: urls) {
            output.stop()
            state.paused = true
            reporter.setError("audio output: \(failure)", state: state)
            return
        }
        // This is the item the schedule now starts at: slice 0 of what the output holds.
        scheduleBase = state.index
        // S11 — the knob's L reads this (`canWind` is the audio layer's `windUrl != null`
        // answer): whether the item that plays can be wound, derived afresh at every start.
        state.canWind = PlayerOps.canWind(queue: state.queue, index: state.index)
        // The schedule replaced the audio; now bring it in line with the state the ops decided:
        // a queue that arrived paused (or `next` while paused) must not sound, and a position the
        // state carried is where the item starts, not frame 0.
        if state.positionMs > 0 {
            _ = output.seek(toMs: state.positionMs)
        }
        if state.paused {
            output.pause()
        }
        // A play started: the last play's line goes with the last play's error, in one report.
        reporter.started(state: state, durationMs: output.currentDurationMs())
    }

    // MARK: - P3.5, the level

    /// Decides the playing track's level and applies it: the shared rule, over the gain the server
    /// answers (`/api/track/<source>/<id>/gain`), asked once per track and kept; a failed ask plays
    /// the track as an unmeasured one and is not kept, so the next start asks again (LV5).
    ///
    /// Held to the track's end (LV1): `Levelling.decides` answers false for a schedule rebuilt
    /// around the very track that plays (a `seek`, a `move`, a report tick that re-schedules), so a
    /// queue change never moves the level under a sounding track.
    private func decideLevel() async {
        guard let gains else {
            // Levelling off: unity, said once per start so a level from a previous track (or a
            // previous launch) cannot linger on the node.
            apply(level: TrackLevel.unity)
            return
        }
        guard state.index >= 0, state.index < state.queue.count else { return }
        let track = state.queue[state.index]
        let key = "\(track.source)/\(track.id)"
        guard levelling.decides(key: key, typical: unknownIsTypical) else { return }
        var answer = levelling.known(key)
        if answer == nil {
            answer = await gains.downs(source: track.source, id: track.id, serverBase: serverBase)
            if let answer { levelling.keep(key, answer) }
        }
        // Still that track? An answer for a track that no longer plays is not applied to this one.
        guard levelling.still(key, typical: unknownIsTypical) else { return }
        apply(level: rules.level(trackDown: answer?.track,
                                 albumDown: answer?.album,
                                 albumWise: albumWise(at: state.index),
                                 typical: unknownIsTypical))
    }

    private func apply(level: TrackLevel) {
        standingLevel = level.factor
        output.setLevel(level.factor)
        reporter.setLevel(level.shownDB)
    }

    /// Whether the playing track's album plays in its own order, by the shared rule: its queue
    /// neighbours, unshuffled. A lane (Radio's, Autoplay's) does not exist in this app yet — S5
    /// brings it — so every neighbour is "not a lane's".
    private func albumWise(at index: Int) -> Bool {
        guard state.queue.indices.contains(index) else { return false }
        func neighbour(_ at: Int) -> TrackNeighbour? {
            guard state.queue.indices.contains(at) else { return nil }
            return TrackNeighbour(album: state.queue[at].albumID, lane: false)
        }
        return rules.albumWise(album: state.queue[index].albumID,
                               prev: neighbour(index - 1),
                               next: neighbour(index + 1),
                               shuffled: shuffled)
    }

    private func isStored(_ track: PlayerTrack) -> Bool {
        // D5 — completeness, not existence: a partial file is not "stored", so the fetch below
        // runs and resumes from whatever bytes are already there.
        return Store.usableFile(root: storeRoot, source: track.source, id: track.id) != nil
    }

    /// The report: the state as it stands, with the duration of the current item from the output.
    private func report() {
        reporter.change(to: state, durationMs: output.currentDurationMs())
    }
}
