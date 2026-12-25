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
    /// moves from. Kept public read-only so a caller can diff instead of re-reporting.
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
                // A page that just arrived gets the truth immediately, not one second late.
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

    private var current: PlayerState?
    private var currentDurationMs: Double?
    /// The clock reading of the last second a tick spoke on. Starts at -infinity so
    /// the very first tick of a visible session speaks rather than waiting two seconds.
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

    /// Real entry point, as with `tick`. `error` goes back to `null`, the fixture's
    /// healthy shape.
    public func clearError(state: PlayerState, durationMs: Double? = nil) {
        error = nil
        change(to: state, durationMs: durationMs)
    }

    // MARK: - the message

    /// The `player` message: `type` plus exactly the keys the app can honestly fill
    /// and app.json's types.player.fields lists — index, positionMs, durationMs,
    /// paused, error, queue. Everything else the fixture shows (`mode`, `radio`,
    /// `autoplay`, `speedX`, `sleep`, …) is a subsystem this app does not have yet;
    /// inventing a value for it would be a lie the page believes, so it stays out
    /// (P1.5's rule runs the other way too: what the spec lists but we cannot fill,
    /// we omit rather than guess).
    private func emit(_ state: PlayerState, durationMs: Double?) {
        lastReported = state
        var message: [String: Any] = [
            "type": "player",
            "index": state.index,
            "positionMs": state.positionMs,
            "paused": state.paused,
            "error": error ?? NSNull(),
            "queue": state.queue.map { item in
                // Only the two identities this state carries. The fixture's queue
                // items carry names, artists, durations — this app's player state
                // does not have them yet, and a null name would be worse than none.
                ["source": item.source, "id": item.id]
            },
        ]
        // A track with no known duration reports no durationMs rather than a guess
        // (the state machine keeps no durations; the audio layer knows, when it knows).
        if let durationMs = durationMs {
            message["durationMs"] = durationMs
        }
        guard let data = try? JSONSerialization.data(withJSONObject: message),
              let json = String(data: data, encoding: .utf8) else { return }
        sink(json)
    }
}
