// P3.3 — the player's report to the page: the `player` message the page's own UI
// reads to track what plays. Android's player broadcasts this on every change and
// once a second; the page's deck must never guess, so this is the one channel it
// trusts for index, position, duration, paused, error and queue.
//
// No timer lives here on purpose. The reporter's core takes three injected things:
//   - `now` — a clock, so a test can run thirty minutes in microseconds and the
//     cadence rule is decided by numbers, never by a sleep;
//   - `sink` — where the JSON goes (the bridge's send);
//   - `isVisible` — the app sets this when the page comes and goes.
// The app layer owns the real 1 Hz timer and calls `tick(...)`; the reporter decides
// whether that tick may speak. That split is what makes the 30-minute divergence
// gate runnable headlessly.

import Foundation

public final class PlayerReporter {

    /// The player state as it stood at the last report — the baseline the next one
    /// moves from. Kept public read-only as the hook the wiring layer (P3.4) reads
    /// to diff against the live state instead of re-reporting; nothing inside this
    /// file consumes it yet.
    public private(set) var lastReported: PlayerState?

    /// The page's visibility, as the app observes it. While false nothing is emitted:
    /// the page is not there to read the message, and reporting into the void both
    /// spends bridge traffic and would race the page's own first sync on return.
    /// When visibility returns, `didSet` reports the current state at once, so a page
    /// that comes back mid-track resumes tracking from the truth instead of waiting
    /// a second for the next tick.
    public var isVisible: Bool = false {
        didSet {
            if isVisible, !oldValue, let state = current {
                // A page that just arrived gets the truth immediately, not one second
                // late — and the sync restarts the tick clock with it, so the next
                // tick is due a full second after this report.
                emit(state, durationMs: currentDurationMs)
            }
        }
    }

    /// What went wrong with the audio itself, as text the page can show. The state
    /// machine (PlayerOps) has no error field — an op either moves the state or is
    /// `ignored` — so this is the audio layer's answer, set by whoever drives it.
    /// It travels as `"error": null` while healthy (the fixture's shape) and as the
    /// text while broken; it is cleared by `clearError()`.
    public private(set) var error: String?

    /// P3.4: the play that did not start, while it stands — one line per play, its own `seq`, held
    /// until a play starts (see NotStarted.swift). Android's `NotStarted.json()` in the report.
    public private(set) var notStarted: NotStarted?
    /// The `seq` the next line gets. Monotonic for the life of the reporter (a launch), because the
    /// page dedupes by it: a report that comes again must not say the same thing twice.
    private var notStartedSeq = 0

    /// P3.5: what levelling turns the playing track down by, in dB (0 or less; 0 with levelling off
    /// or nothing measured). The page shows it (`levelDb` in `localPlayer.svelte.ts`), so this is a
    /// report field, not a state the audio stack owns alone.
    public private(set) var levelDb: Double = 0

    private var current: PlayerState?
    /// The duration the audio layer last handed us. A `tick` called without a
    /// `durationMs` clears it — the caller passes the current duration every time
    /// (or none, when none is known), so an absent argument means "no duration now",
    /// not "leave the old one standing".
    private var currentDurationMs: Double?
    /// The clock reading of the last second this reporter spoke on — ticks AND
    /// out-of-band emissions (visibility sync, `change`). Both restart the 1 Hz
    /// tick clock, so a state change now does not double up with a tick 0.1 s
    /// later: the next tick is due a full second after whatever spoke last.
    private var lastTickSecond: TimeInterval = -.infinity

    private let now: () -> TimeInterval
    private let sink: (String) -> Void

    /// `now` is any wall clock in seconds; `sink` receives the JSON string.
    public init(now: @escaping () -> TimeInterval, sink: @escaping (String) -> Void) {
        self.now = now
        self.sink = sink
    }

    // MARK: - the two reasons to speak

    /// A state change (any op that altered queue/index/position/paused): report at
    /// once, whatever the tick cadence is doing. Hidden pages still hear nothing —
    /// see `isVisible`.
    public func change(to state: PlayerState, durationMs: Double? = nil) {
        current = state
        currentDurationMs = durationMs
        guard isVisible else { return }
        emit(state, durationMs: durationMs)
    }

    /// The real entry point. A tick reports the state
    /// as the caller holds it right now: position comes from the caller's state,
    /// which the audio clock has advanced — the reporter invents nothing.
    public func tick(state: PlayerState, durationMs: Double? = nil) {
        current = state
        currentDurationMs = durationMs
        guard isVisible else { return }
        let t = now()
        guard t - lastTickSecond >= 1.0 else { return }
        lastTickSecond = t
        emit(state, durationMs: durationMs)
    }

    /// The audio layer's error, to travel with the next report (and immediately,
    /// when the page is watching, so an error is not held a full second).
    public func setError(_ message: String, state: PlayerState, durationMs: Double? = nil) {
        error = message
        change(to: state, durationMs: durationMs)
    }

    /// P3.4 — a play that did not start: the fetch/audio failure, as the line the page reads, with
    /// this reporter's next `seq`, and a report at once (an error is not held a full second). Held
    /// until a play starts: every report in between carries it, and the page says it once by `seq`.
    public func setNotStarted(_ error: Error, track: PlayerTrack, state: PlayerState, durationMs: Double? = nil) {
        notStartedSeq += 1
        notStarted = NotStarted.of(error, track: track, seq: notStartedSeq)
        change(to: state, durationMs: durationMs)
    }

    /// A play started: the line goes. Android's `begin()` at each play handed to the player, which
    /// is where a fresh attempt clears the last one's words.
    public func clearNotStarted(state: PlayerState, durationMs: Double? = nil) {
        guard notStarted != nil else { return }
        notStarted = nil
        change(to: state, durationMs: durationMs)
    }

    /// P3.5 — the level in force for the playing track (dB, 0 or less). A standing fact, not an
    /// event: it rides the next report rather than forcing one, and it is what the page's Level
    /// button and waveform read.
    public func setLevel(_ shownDb: Double) {
        levelDb = shownDb.isFinite ? min(0, shownDb) : 0
    }

    /// A play started (P3.4): the last play's line goes, and the last error with it, in ONE report
    /// — two reports for one fact would only restate it to the page.
    public func started(state: PlayerState, durationMs: Double? = nil) {
        error = nil
        notStarted = nil
        change(to: state, durationMs: durationMs)
    }

    /// Real entry point, as with `tick`. `error` goes back to `null`, the fixture's healthy shape.
    /// healthy shape.
    public func clearError(state: PlayerState, durationMs: Double? = nil) {
        error = nil
        change(to: state, durationMs: durationMs)
    }

    // MARK: - the message

    /// The `player` message: `type` plus exactly the keys the app can honestly fill
    /// and app.json's types.player.fields lists — index, positionMs, durationMs,
    /// paused, error, queue, and (S3) the six ops' facts: repeat, sleep, radio,
    /// radioBy, radioCount, autoplay, skipFavourites, carried as Android's report
    /// carries them (PagePlayer.kt :200-206). What a subsystem has no answer for
    /// is null, never guessed (P1.5's rule: what the spec lists but we cannot
    /// fill, we omit or null rather than invent).
    private func emit(_ state: PlayerState, durationMs: Double?) {
        // Whatever spoke — tick, change, visibility sync — restarts the 1 Hz tick
        // clock: the page just heard the truth, so the next tick is due a full
        // second from here, not from some earlier speaking tick.
        lastTickSecond = now()
        lastReported = state
        var message: [String: Any] = [
            "type": "player",
            "index": state.index,
            // CMTimeGetSeconds answers NaN or ±Infinity for an unready, live or
            // indefinite item; JSONSerialization raises NSInvalidArgumentException
            // (an ObjC exception, not a Swift error — `try?` cannot catch it) on
            // either. Sanitize: an unknown position reports 0, never a crash.
            "positionMs": state.positionMs.isFinite ? max(0, state.positionMs) : 0,
            "paused": state.paused,
            "error": error ?? NSNull(),
            // P3.4: Android's `notStarted` part, `NSNull` while no play is holding a line.
            "notStarted": notStarted?.json ?? NSNull(),
            // P3.5: what levelling turns it down by; the page clamps anything at 0 or above to 0.
            "levelDb": levelDb,
            // S3 — the six ops, as Android's report carries them (PagePlayer.kt :200-206), all
            // names protocol/app.json lists for the player kind. A subsystem off is null, not an
            // invented value; radio's facts are always carried, as Android's are.
            "repeat": state.repeatMode.rawValue,
            "sleep": state.sleep.map { timer -> [String: Any] in
                ["atMs": timer.atMs ?? NSNull(), "endOfTrack": timer.endOfTrack]
            } ?? NSNull(),
            "radio": state.radioOn,
            "radioBy": state.radioBy,
            "radioCount": state.radioCount,
            "skipFavourites": state.skipFavourites,
            // S4 — the deck's fields, as Android's report carries them (PagePlayer.kt :193-201):
            // the knob's way, the player's mode, and whether a wind stands. All names the spec
            // lists for the player kind (testTheDeckOpsAreReportedUnderTheSpecNames).
            "direction": state.direction,
            "mode": state.mode,
            "rewinding": state.wind != nil,
            "autoplay": state.autoplay.map { setting -> [String: Any] in
                [
                    "mode": setting.mode,
                    "albums": setting.albums,
                    "restart": setting.restart,
                    "seed": setting.seed,
                    "within": setting.withinJSON.flatMap {
                        (try? JSONSerialization.jsonObject(with: Data($0.utf8))) ?? NSNull()
                    } ?? NSNull(),
                ]
            } ?? NSNull(),
            "queue": state.queue.map { item in
                // Only the two identities this state carries. The fixture's queue
                // items carry names, artists, durations — this app's player state
                // does not have them yet, and a null name would be worse than none.
                ["source": item.source, "id": item.id]
            },
        ]
        // A track with no known duration reports no durationMs rather than a guess
        // (the state machine keeps no durations; the audio layer knows, when it
        // knows). Non-finite or non-positive durations are the same unknown — the
        // page ignores them (web/src/lib/localPlayer.svelte.ts) — so they stay out.
        if let durationMs = durationMs, durationMs.isFinite && durationMs > 0 {
            message["durationMs"] = durationMs
        }
        guard let data = try? JSONSerialization.data(withJSONObject: message),
              let json = String(data: data, encoding: .utf8) else { return }
        sink(json)
    }
}
