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
//
// Seek and pause-resume (P3.5): both act on the schedule, not on a report. `seek(toMs:)` stops the
// scheduled stream and re-schedules the current item from the frame the milliseconds name, playing
// on if it was playing. `pause()` remembers the played frame — `playerTime(forNodeTime:)` over the
// node's `lastRenderTime`, added to the frame the current segment was scheduled from — and
// `resume()` re-schedules from that frame, so the sound continues where it stopped instead of
// restarting the item. `scheduledOffsets` is the seam the tests read: the frame every scheduling of
// the current item started from, in order — the deterministic observable of what would sound.

import AVFoundation

public final class GaplessQueuePlayer {
    private let engine = AVAudioEngine()

    /// Review round 1 — the clip player attaches its own node here (a second node on one engine is
    /// how two sounds coexist). Read-only exposure; nothing else may touch the engine.
    var sharedEngine: AVAudioEngine { engine }
    private let player = AVAudioPlayerNode()
    /// Kept alive for as long as the queue plays: `scheduleFile` does not retain its file.
    private var openFiles: [AVAudioFile] = []
    private var connected = false
    /// Every field above and below is reached from two threads in the running app: the tick
    /// (`PlaybackModel.tick()` on RunLoop.main) reads the queue, the index and the segment's
    /// frames, while AudioController's turns on the cooperative pool (play, stop, seek, pause,
    /// movedToItem, append) write them — and a tick reading a torn array/index is the same class
    /// of crash #147 fixed one layer up. Every access to that state holds this lock; nothing
    /// that calls into `player` or the engine, and nothing that opens an `AVAudioFile`, may hold
    /// it: each such call is split into a decision taken under the lock, the node call outside
    /// it, and a re-acquire that only records the result if the schedule it was read for still
    /// stands.
    ///
    /// The mutating entry points (`play`, `stop`, `seek`, `pause`, `resume`, `append`,
    /// `movedToItem`) are serialized by AudioController's turnstile: the node calls of one turn
    /// cannot interleave with another's. This lock therefore protects the READER — the
    /// main-thread tick taking one consistent snapshot — not two writers against each other;
    /// `scheduleSegment` and `player.stop()` cannot be made atomic with a state lock that is
    /// released before the node is called, and do not need to be.
    private let lock = NSLock()
    /// The open files as a queue, with the index of the item the schedule is at — seek, pause and
    /// resume all re-schedule from here.
    private var queue: [AVAudioFile] = []
    private var currentIndex = 0
    /// The frame within the current item its segment was scheduled from.
    private var segmentStartFrame: AVAudioFramePosition = 0
    /// How many frames the current item's standing segment holds — what `heardToItsEnd` compares the
    /// node's clock against.
    private var segmentFrameCount: AVAudioFrameCount = 0
    /// What the node's own clock said when the CURRENT item began, in frames.
    ///
    /// `playerTime(forNodeTime:)` counts from when the node started playing, and a track boundary does
    /// not restart it: the node simply plays the next segment it was handed. So the item's own position
    /// is what the node has rendered since this item began, not since the node did — measured on a
    /// 96 s track followed by an 80 s one, the second item reported 96 s and stayed clamped at its end.
    /// Everything that restarts the node (`play`, `pause`, `seek`, `resume`, `stop`) sets this to 0 with
    /// it — `cancelSchedule()` is that one place.
    private var itemStartFrame: AVAudioFramePosition = 0
    /// The frame pause() remembered; resume() schedules from it. nil when not paused.
    private var pausedFrame: AVAudioFramePosition?
    /// The seam the tests read for pause: the frame a pause is holding. nil when not paused.
    private var _heldFrame: AVAudioFramePosition?
    /// The seam: the frame every scheduling of the current item started from, in order. Tests read
    /// this instead of sleeping on the node's clock.
    private var _scheduledOffsets: [AVAudioFramePosition] = []
    /// The generation the schedule that stands belongs to. Every replaced schedule (a play, a seek, a
    /// resume, a stop and the next play) bumps it: a completion callback that arrives for an older one
    /// is not news any more. `AVAudioPlayerNode` fires a handler for segments a seek or a stop
    /// CANCELLED too, so without this a cancelled segment would move the queue's index out from under
    /// the schedule that replaced it.
    private var epoch: UInt64 = 0
    /// The seam tests read (and fire): the generation the standing schedule belongs to.
    private var _scheduleEpoch: UInt64 = 0
    /// The boundary, told once per item that was heard to its END — carrying the generation it
    /// belongs to and the index of the item that FINISHED, not of the one that follows it. This file
    /// does not decide what happens next: the caller owns the queue's state, so it owns the move.
    ///
    /// It is written ONCE by the caller, before playback starts, and read on the node's render
    /// thread — so it is deliberately NOT guarded by `lock`, and taking the lock on the render
    /// thread here would be wrong. `segmentFinished` only hands the pair over; the hop into the
    /// caller's own turn is the caller's (`AudioController`
    /// runs these in the same turnstile a page message takes, which is where the state lives).
    public var onItemFinished: ((UInt64, Int) -> Void)?

    /// The frame a pause is holding, read as one consistent snapshot.
    public var heldFrame: AVAudioFramePosition? { lock.withLock { _heldFrame } }

    /// The frame every scheduling of the current item started from, read as one consistent snapshot.
    public var scheduledOffsets: [AVAudioFramePosition] { lock.withLock { _scheduledOffsets } }

    /// The generation the standing schedule belongs to, read as one consistent snapshot.
    public var scheduleEpoch: UInt64 { lock.withLock { _scheduleEpoch } }

    /// Read-only accessor for the wiring layer (S1): the played milliseconds of the CURRENT item,
    /// read off the node's own clock. The same `playerTime(forNodeTime:)` arithmetic `pause()`
    /// uses: what the node has rendered since this segment began (a node just started answers one
    /// buffer negative — clamped at zero, never a rewind), added to the frame the segment was
    /// scheduled from, capped at the file's length, over the sample rate. nil when nothing is
    /// playing (empty queue or a held node): a tick must not invent a position.
    public var currentPositionMs: Double? {
        // One snapshot of the schedule state, then the node's clock outside the lock: the tick
        // must never hold the lock while the node answers, and must never read a torn
        // index/segment pair either.
        let snap = lock.withLock { () -> (file: AVAudioFile, segmentStart: AVAudioFramePosition,
                                           itemStart: AVAudioFramePosition)? in
            guard queue.indices.contains(currentIndex) else { return nil }
            return (queue[currentIndex], segmentStartFrame, itemStartFrame)
        }
        guard let snap = snap else { return nil }
        guard player.isPlaying else { return nil }
        guard let nodeFrames else { return nil }
        let frame = min(snap.segmentStart + playedSinceItemStart(nodeFrames: nodeFrames, itemStart: snap.itemStart),
                        snap.file.length)
        return Double(frame) / snap.file.processingFormat.sampleRate * 1000.0
    }

    /// What the node's clock says now, in frames since the node last started. nil when it is not rendering.
    private var nodeFrames: AVAudioFramePosition? {
        guard let renderTime = player.lastRenderTime,
              let nodeTime = player.playerTime(forNodeTime: renderTime) else { return nil }
        return nodeTime.sampleTime
    }

    /// The frames rendered since the item that stands began. A node just started answers a played time
    /// one buffer negative (its timebase lags the render clock); below zero is an artefact, not a rewind.
    /// `itemStart` comes from the caller's snapshot, so the subtraction pairs two frames of one moment.
    private func playedSinceItemStart(nodeFrames: AVAudioFramePosition,
                                      itemStart: AVAudioFramePosition) -> AVAudioFramePosition {
        max(0, nodeFrames - itemStart)
    }

    /// Whether the segment that stands was really heard to its end.
    ///
    /// A `.dataPlayedBack` completion is not by itself a track's end: `stop()` — which every replaced
    /// schedule comes through — flushes the node's queue, and the node reports the segment scheduled
    /// right after that flush as played back within a buffer or two (measured 2026-12-26: a seek's own
    /// segment, 4 241 401 frames long, reported 49 ms after it was scheduled). So the node's own clock
    /// is asked how much of it has actually been played, never the completion.
    public var heardToItsEnd: Bool {
        // A clock that cannot be asked is not a refusal: a node that has stopped rendering is also what the
        // very end of a schedule looks like, so the boundary is believed rather than lost.
        guard let node = nodeFrames else { return true }
        let snap = lock.withLock { (segmentFrameCount, itemStartFrame) }
        return GaplessQueuePlayer.boundaryIsHeard(played: playedSinceItemStart(nodeFrames: node, itemStart: snap.1),
                                                 of: snap.0)
    }

    /// Whether a completion belongs to a segment that was really heard: the frames played since it was
    /// scheduled must be at least half its length. A flush reports a buffer or two out of millions; a
    /// segment that reached its end reports all of them. Half is the comparison, not a tolerance:
    /// nothing lies between the two by more than the one buffer a stopped node answers.
    static func boundaryIsHeard(played: AVAudioFramePosition, of count: AVAudioFrameCount) -> Bool {
        guard count > 0 else { return false }
        return played >= AVAudioFramePosition(count) / 2
    }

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
            try engine.start()
        } catch {
            return "\(error)"
        }
        lock.withLock {
            connected = true
            openFiles = files
            queue = files
            currentIndex = 0
            pausedFrame = nil
            _heldFrame = nil
            _scheduledOffsets.removeAll(keepingCapacity: true)
        }
        scheduleFrom(0, startingAt: 0)
        player.play()
        return nil
    }

    /// S0 — appends files to the STANDING schedule without restarting what plays. The schedule
    /// grows at its end: the boundary of an appended segment is scheduled with the CURRENT
    /// generation, deliberately NOT a new one, so the caller's epoch checks keep accepting it.
    /// Returns nil on success, else what went wrong — and then NOTHING changed: every file is
    /// opened before any state moves, the same rule `play` keeps.
    @discardableResult
    public func append(urls: [URL]) -> String? {
        guard !urls.isEmpty else { return nil }
        // Open every file BEFORE any state moves: a missing file anywhere must leave nothing behind,
        // the same rule `play` keeps.
        var files: [AVAudioFile] = []
        for url in urls {
            guard let file = try? AVAudioFile(forReading: url) else {
                return "cannot open \(url.lastPathComponent)"
            }
            files.append(file)
        }
        // The decision (is there a schedule, where does it end, which generation stands) under the
        // lock; the scheduling of the node and the recording of the files outside it.
        let decision = lock.withLock { () -> (base: Int, mine: UInt64)? in
            guard !queue.isEmpty else { return nil }
            return (queue.count, epoch)
        }
        guard let decision = decision else { return "no schedule to append to" }
        // Re-check the generation still stands before scheduling anything onto the node: if it
        // moved between the decision and here, these files belong to a replaced schedule and
        // must not be handed to the node at all.
        guard acceptsBoundary(epoch: decision.mine) else { return "schedule changed during append" }
        for (offset, file) in files.enumerated() {
            schedule(file, from: 0, count: AVAudioFrameCount(file.length),
                     epoch: decision.mine, index: decision.base + offset)
        }
        // Only record the append if the schedule it was decided for still stands: a `play` in
        // between replaced the whole queue, and these files belong to the replaced generation —
        // reporting failure keeps the caller's own list from diverging from ours.
        return lock.withLock {
            guard epoch == decision.mine else { return "schedule changed during append" }
            openFiles.append(contentsOf: files)
            queue.append(contentsOf: files)
            return nil as String?
        }
    }

    /// P3.5 — the level the node's sound is multiplied by, as `AVAudioPlayerNode.volume` (0…1): the
    /// music can only be lowered, which is the rule's own ceiling (`level` never answers above 1).
    /// Applied while the schedule stands, so it is not a second gain stage anywhere.
    public func setLevel(_ factor: Double) {
        player.volume = Float(min(1.0, max(0.0, factor.isFinite ? factor : 1.0)))
    }

    /// Schedules the item at `index` from `startingAt` and the rest of the queue behind it — the
    /// gapless join is remade in the schedule on every seek and resume.
    ///
    /// The start is clamped INSIDE the item (P3.6): at the item's length nothing of it would be
    /// scheduled while the rest of the queue still was — the track passed over, silently.
    ///
    /// Returns the generation it scheduled (nil when it scheduled nothing), so a caller that
    /// records state after the node call can check that generation still stands.
    @discardableResult
    private func scheduleFrom(_ index: Int, startingAt frame: AVAudioFramePosition) -> UInt64? {
        // Phase 1 — decide everything under the lock: which file, from which frame, which
        // generation. Nothing here calls into the node.
        let plan = lock.withLock { () -> (file: AVAudioFile, start: AVAudioFramePosition,
                                          count: AVAudioFrameCount, mine: UInt64,
                                          index: Int, rest: [AVAudioFile])? in
            guard queue.indices.contains(index) else { return nil }
            let file = queue[index]
            let start = max(0, min(frame, max(0, file.length - 1)))
            segmentStartFrame = start
            segmentFrameCount = AVAudioFrameCount(max(0, file.length - start))
            _scheduledOffsets.append(start)
            // A new schedule from here on: everything scheduled below is its own generation, and a
            // completion still owed to the schedule this one replaced is stale from this line on.
            epoch &+= 1
            _scheduleEpoch = epoch
            return (file, start, AVAudioFrameCount(max(0, file.length - start)), epoch,
                    index, Array(queue[(index + 1)...]))
        }
        guard let plan = plan else { return nil }
        // Phase 2 — call the node outside the lock. The state was already recorded as one
        // consistent snapshot with the epoch that names it, so a completion for an older
        // generation stays stale exactly as before.
        if plan.start < plan.file.length {
            schedule(plan.file, from: plan.start, count: plan.count,
                     epoch: plan.mine, index: plan.index)
        }
        for (offset, next) in plan.rest.enumerated() {
            schedule(next, from: 0, count: AVAudioFrameCount(next.length),
                     epoch: plan.mine, index: plan.index + 1 + offset)
        }
        return plan.mine
    }

    /// One segment with Apple's own boundary signal: `.dataPlayedBack` fires when the frames have
    /// actually been HEARD, which is the first moment the queue may move on — and the one thing this
    /// file was missing (the schedule knew the order, nothing knew the edge).
    private func schedule(_ file: AVAudioFile, from frame: AVAudioFramePosition,
                          count: AVAudioFrameCount, epoch: UInt64, index: Int) {
        player.scheduleSegment(file, startingFrame: frame, frameCount: count, at: nil,
                               completionCallbackType: .dataPlayedBack) { [weak self] _ in
            self?.segmentFinished(epoch: epoch, index: index)
        }
    }

    /// The seam the tests fire by hand, and what the node's handler calls: the item at `index` has
    /// been played to its end, in schedule generation `epoch`. Nothing is checked or moved here — the
    /// caller decides, in its own turn, whether this generation still stands (`acceptsBoundary`) and
    /// what follows (repeat is S5's, not this file's).
    public func segmentFinished(epoch: UInt64, index: Int) {
        onItemFinished?(epoch, index)
    }

    /// Whether a boundary still belongs to the schedule that stands — asked by the caller inside its
    /// turn, where reading the epoch cannot race a seek.
    public func acceptsBoundary(epoch: UInt64) -> Bool { lock.withLock { epoch == self.epoch } }

    /// The boundary moved the queue on: the player's own index follows, so its clock answers the new
    /// item's position and duration. The schedule itself is untouched — everything after the finished
    /// item was already queued, and re-scheduling it here is what would cost the gap.
    /// A schedule that is about to be cancelled loses its right to report — bumped BEFORE the node is
    /// stopped, because a handler delivered in between would otherwise still look like news.
    private func cancelSchedule() {
        // The generation closes under the lock; the node is stopped outside it.
        lock.withLock {
            epoch &+= 1
            _scheduleEpoch = epoch
            // `player.stop()` takes the node's clock back to 0 with the schedule it just cleared, so the
            // item's own baseline goes with it. One choke point (`play`, `pause`, `seek`, `resume` and
            // `stop` all come through here) rather than five places that each have to remember: a
            // baseline left over from the queue before clamped the position back to 0 for the first
            // seconds of the next item (`testASecondQueueAfterABoundaryCountsFromItsOwnStart`).
            itemStartFrame = 0
        }
        player.stop()
    }

    public func movedToItem(_ index: Int) {
        // Decide under the lock, ask the node outside it, record only if the item the decision was
        // read for still stands at that index.
        let file = lock.withLock { queue.indices.contains(index) ? queue[index] : nil }
        guard let file = file else { return }
        let nodeNow = nodeFrames ?? 0
        lock.withLock {
            guard queue.indices.contains(index), queue[index] === file else { return }
            currentIndex = index
            segmentStartFrame = 0
            segmentFrameCount = AVAudioFrameCount(file.length)
            // The node did not restart: its clock has been counting since the queue began, so this item's
            // own position starts where that clock stands at the boundary.
            itemStartFrame = nodeNow
        }
    }

    /// Seeks the current item to `toMs`: the scheduled stream is discarded and the item is
    /// re-scheduled from the matching frame. Playing on if it was playing, holding the new frame
    /// if it was paused. False when there is nothing to seek in.
    @discardableResult
    public func seek(toMs: Double) -> Bool {
        // NaN and ±Infinity trap the Double → AVAudioFramePosition conversion; a negative goes
        // nowhere, so it clamps to the item's start. Refused, not converted.
        guard toMs.isFinite else { return false }
        // Decide under the lock (which item, was anything held), ask the node outside it.
        let snap = lock.withLock { () -> (file: AVAudioFile, index: Int, paused: AVAudioFramePosition?)? in
            guard queue.indices.contains(currentIndex) else { return nil }
            return (queue[currentIndex], currentIndex, pausedFrame)
        }
        guard let snap = snap else { return false }
        // P3.6: never below the place asked (a floor puts the sound before it, with the clock ahead
        // of the sound — the iPhone's negative-offset refusal, ffe3f9d7), and never at the end (a
        // segment of no length, which passes the track over to the next one).
        let rate = snap.file.processingFormat.sampleRate
        let frame = SeekPlacement.frame(forMs: toMs, length: snap.file.length, rate: rate)
        let wasPlaying = snap.paused == nil && player.isPlaying
        cancelSchedule()
        let scheduled = scheduleFrom(snap.index, startingAt: frame)
        if wasPlaying {
            player.play()
        } else {
            lock.withLock {
                // Only hold the frame the schedule that stands was started from: if a play or a
                // movedToItem replaced the schedule in between, this pause's frame belongs to a
                // generation that no longer exists.
                guard scheduled != nil, epoch == scheduled else { return }
                pausedFrame = segmentStartFrame
                _heldFrame = pausedFrame
            }
        }
        return true
    }

    /// Pauses: remembers the played frame — the frame this segment started from plus what the
    /// node has rendered over its own clock — and stops the node. False when nothing plays.
    @discardableResult
    public func pause() -> Bool {
        // Snapshot the schedule state under the lock, ask the node outside it.
        let snap = lock.withLock { () -> (segmentStart: AVAudioFramePosition, itemStart: AVAudioFramePosition,
                                          length: AVAudioFramePosition)? in
            guard queue.indices.contains(currentIndex) else { return nil }
            return (segmentStartFrame, itemStartFrame, queue[currentIndex].length)
        }
        guard let snap = snap, player.isPlaying else { return false }
        let played = nodeFrames.map { playedSinceItemStart(nodeFrames: $0, itemStart: snap.itemStart) } ?? 0
        // A node just started answers a played time one buffer negative (its timebase lags the
        // render clock); a played time below 0 is an artefact, not a rewind — clamp at the frame
        // the segment started from.
        let held = max(0, played)
        let frame = min(snap.segmentStart + AVAudioFramePosition(held), snap.length)
        cancelSchedule()
        lock.withLock {
            pausedFrame = frame
            _heldFrame = frame
        }
        return true
    }

    /// Resumes from the frame pause() remembered. False when nothing is held, so the caller can
    /// fall back to scheduling the queue afresh.
    @discardableResult
    public func resume() -> Bool {
        // Decide under the lock, then record the release before the node is called: a resume whose
        // schedule was replaced in between must not clear a pause that is not its own.
        let snap = lock.withLock { () -> (frame: AVAudioFramePosition, index: Int)? in
            guard let frame = pausedFrame, queue.indices.contains(currentIndex) else { return nil }
            pausedFrame = nil
            _heldFrame = nil
            return (frame, currentIndex)
        }
        guard let snap = snap else { return false }
        scheduleFrom(snap.index, startingAt: snap.frame)
        player.play()
        return true
    }

    public func stop() {
        cancelSchedule()
        engine.stop()
        lock.withLock {
            openFiles.removeAll(keepingCapacity: true)
            queue.removeAll(keepingCapacity: true)
            currentIndex = 0
            segmentStartFrame = 0
            segmentFrameCount = 0
            pausedFrame = nil
            _heldFrame = nil
            _scheduledOffsets.removeAll(keepingCapacity: true)
            // Reset: the next play must reconnect the player with the new queue's format, not
            // silently reuse whatever format the previous queue was connected with.
            connected = false
        }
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
