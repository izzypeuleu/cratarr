// P3.4 — a play the app cannot start says so, and the queue holds where it failed.
//
// The contract is Android's, and it is in three places: `NotStarted.kt` (the line and its `seq`),
// `PagePlayer.kt:210` (the report's `notStarted` part), `web/src/lib/didNotStart.ts` (the page's
// reader). The report carries `notStarted` as `{seq, reason, why, track}` — plus `name`/`record`
// where the app knows them — one line per play, held until a play starts; the page says it once,
// keyed by `seq` (`heardSeq`), so a report that comes again says nothing more. `notStarted` is in
// `protocol/app.json`'s `types.player.fields`, so it is a field the page already parses: adding it
// keeps the report inside the key set P3.3 narrowed to (nothing else is added).
//
// What "holding" means, and why: the failed item is not skipped and the queue does not advance. The
// page shows a play that did not start, at the item it did not start; the next track playing is the
// user's decision (or the next op), never the app's quiet one. Android proves the same with
// PF7/PF4: the player holds, and the report says why.
//
// Two pieces of Android's file have no counterpart here, and they are deliberately absent:
//
//  - `alone()` builds a whole report for an app with no player at all (its service never
//    connected). This app's controller always exists, so there is no such state to report.
//  - `pending`/`firstFailed` decide whether a failure was a play that did not start (PF7) or a
//    skip; that belongs to the retry loop of Android's service. Here the queue is fetched before
//    the schedule is built (P3.2's design), so a failed fetch IS a play that did not start, and the
//    line names the track that blocked it.

import Foundation

/// Why a play did not start, as SCENARIOS-PF names it — the codes the page's own reader accepts
/// (`APP_REASONS` in `web/src/lib/didNotStart.ts`; anything else it calls "the app").
public enum NotStartedReason: String, Equatable, Sendable {
    /// The app itself could not do it.
    case app
    /// The audio stack failed.
    case playerError = "player-error"
    /// Cratarr did not answer.
    case streamUnreached = "stream-unreached"
    /// Cratarr answered, and refused.
    case streamRefused = "stream-refused"
}

/// One play that did not start: its `seq` (what makes a repeated report say nothing), the reason as
/// a code, the words why, and the track it was (Android's `name`/`record` where they are known).
public struct NotStarted: Equatable, Sendable {
    public let seq: Int
    public let reason: NotStartedReason
    public let why: String
    public let track: String?
    public let name: String?
    public let record: String?

    public init(seq: Int,
                reason: NotStartedReason,
                why: String,
                track: String? = nil,
                name: String? = nil,
                record: String? = nil) {
        self.seq = seq
        self.reason = reason
        self.why = why
        self.track = track
        self.name = name
        self.record = record
    }

    /// The report's `notStarted` part: every key Android's `json()` puts, `NSNull` where unknown,
    /// so the page's `typeof o.track === 'string'` reads it exactly as it does there.
    public var json: [String: Any] {
        [
            "seq": seq,
            "reason": reason.rawValue,
            "why": why,
            "track": track ?? NSNull(),
            "name": name ?? NSNull(),
            "record": record ?? NSNull(),
        ]
    }

    /// The reason and the words for a fetch that failed, from the error itself. Android's
    /// `firstFailed()` where it applies — a stream it could not reach is `stream-unreached`
    /// "Cratarr did not answer", one it refused is `stream-refused` with what it said — and this
    /// app's own where Android's has no case (it fetches per media item and never sees a truncated
    /// body). A cancellation is not here at all: a play the caller abandoned was not refused.
    public static func reason(for error: Error) -> (reason: NotStartedReason, why: String) {
        if let failure = error as? TrackFetchError {
            switch failure {
            case .badStatus(let code):
                return (.streamRefused, "Cratarr answered \(code)")
            case .cannotResume(let code):
                return (.streamRefused, "Cratarr refused the rest of it (\(code))")
            case .badContentRange, .truncated, .undeclaredLength:
                // The bytes came back and cannot be played: the server's answer was not a stream.
                return (.playerError, failure.description)
            case .cannotPlaceInStore:
                return (.app, failure.description)
            }
        }
        if error is URLError {
            return (.streamUnreached, "Cratarr did not answer")
        }
        return (.app, "\(error)")
    }

    /// The line for `track` whose play could not start: its identity, and the title/record it carries
    /// when the page named them (the page's reader falls back to the play it was starting).
    public static func of(_ error: Error, track: PlayerTrack, seq: Int) -> NotStarted {
        let said = reason(for: error)
        return NotStarted(seq: seq,
                          reason: said.reason,
                          why: said.why,
                          track: "\(track.source)/\(track.id)",
                          name: track.name,
                          record: track.albumID)
    }
}
