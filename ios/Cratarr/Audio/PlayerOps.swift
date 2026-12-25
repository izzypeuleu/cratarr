// P3.1 — the player ops as pure logic (no AVFoundation): a page's `{type: "player", op, …}` message applied to a
// queue, a current index, a position and a paused flag. The contract is Android's (PagePlayer.kt → PageCommand →
// PlayerCommands.kt) and the web page's (web/src/lib/player/commands.ts, sent from localPlayer.svelte.ts's `hand`).
// What Android hands to ExoPlayer's timeline behaviour is mirrored here as plain state moves; where ExoPlayer's
// answer comes from its own internals, the choice is written out below rather than made silently.

import Foundation

/// A queue item: its identity as the page names it (`source`, `id`), plus the names it sent with it.
///
/// The page's own queue items are `LocalTrack`s (`web/src/lib/localPlayer.svelte.ts`) and carry `name`, `artist`,
/// `album`, `album_id` and `duration_secs`; `hand('queue', …)` sends those objects whole. They are kept here because the
/// lock screen has nothing else to show a title with -- and deliberately NOT added to the report: the page sent them, so
/// echoing them back would be traffic for a fact its sender already holds (P3.3's rule: report what we can honestly
/// fill, nothing else).
///
/// Where a title is *supposed* to come from, per decision 0033 ("`POST /api/tracks/describe` … The browser's own player
/// and the app's notification and lock screen use it, since they need titles before or without the server's state"):
/// the page has already run that describe over its own queue (`web/src/lib/described.svelte.ts`) and a `LocalTrack`'s
/// name is required, so the same answer travels inside the message. Named follow-up, not a gap to paper over: a queue
/// that reaches the app unnamed (another sender, or a track the page never described) shows `source/id`, and asking
/// describe from the app is the step that would fix it -- Android does exactly that (`Describe.fill`, PlayerService.kt
/// :636-642).
public struct PlayerTrack: Equatable {
    public let source: String
    public let id: String
    public let name: String?
    public let artist: String?
    public let album: String?
    public let albumID: String?
    /// The length the page knew (its `duration_secs`), in milliseconds. nil when the list it came from said nothing.
    public let durationMs: Double?

    public init(source: String,
                id: String,
                name: String? = nil,
                artist: String? = nil,
                album: String? = nil,
                albumID: String? = nil,
                durationMs: Double? = nil) {
        self.source = source
        self.id = id
        self.name = name
        self.artist = artist
        self.album = album
        self.albumID = albumID
        self.durationMs = durationMs
    }

    /// What to call this item when only its identity is known (`source/id`): a title nothing sent, said honestly.
    public var title: String { name ?? "\(source)/\(id)" }
}

/// The player's state the ops move: the queue, what plays, how far in, and whether it is paused.
public struct PlayerState: Equatable {
    public var queue: [PlayerTrack]
    /// What plays now; -1 when nothing does (an empty queue, or after a stop).
    public var index: Int
    /// How far into the current track, in ms; 0 when nothing plays.
    public var positionMs: Double
    public var paused: Bool

    public init(queue: [PlayerTrack] = [], index: Int = -1, positionMs: Double = 0, paused: Bool = true) {
        self.queue = queue
        self.index = index
        self.positionMs = positionMs
        self.paused = paused
    }

    /// The state as a report (or a lock screen) should show it: the position replaced by what the audio clock answered,
    /// ONLY when playing. A paused state keeps its position -- a held file has not advanced -- and an empty queue has no
    /// clock to ask. One rule, two readers (the page's report and the Now Playing tile), so they cannot disagree.
    public func withPosition(playedMs: Double?) -> PlayerState {
        var reported = self
        if !reported.paused, reported.index >= 0, let playedMs {
            reported.positionMs = playedMs
        }
        return reported
    }
}

/// What a message did, so a test asserts the move itself rather than "nothing crashed".
public enum PlayerEffect: Equatable {
    /// `queue`: the queue replaced; the count and the index it starts at.
    case queued(count: Int, index: Int)
    /// `add`: the tracks added at `at`; `now` says whether the first of them was jumped to.
    case added(at: Int, count: Int, now: Bool)
    /// `move`: from → to, and where the current item's index ended up.
    case moved(from: Int, to: Int, index: Int)
    /// `remove`: the place removed, the index after, `emptied` when the queue went empty.
    case removed(at: Int, index: Int, emptied: Bool)
    /// `jump`: the index jumped to.
    case jumped(to: Int)
    /// `next`: the index moved on; nil when it was already at the end (no move, Android's seekToNextMediaItem).
    case advanced(to: Int?)
    /// `previous`: `restarted` when the current track went to its start rather than back; the index it landed on.
    case previous(restarted: Bool, to: Int?)
    /// `seek`: the position set (below 0 clamped to 0, as a seek of a negative goes nowhere).
    case seeked(toMs: Double)
    /// `play` (a resume), `pause`, `toggle` — the paused flag's answer.
    case resumed
    case pausedNow
    case toggled(toPaused: Bool)
    /// `stop`: the page's stop ends the play and clears the queue at once (PlayerCommands.kt, the PAGE branch).
    case stopped
    /// The message was understood by nothing, or named something impossible; the state is untouched.
    case ignored(reason: String)
}

/// The twelve player ops, applied to a `PlayerState`. Pure: nothing here touches AVFoundation, a clock or a network.
public enum PlayerOps {
    /// ExoPlayer's seekToPrevious restarts the current track when it is further in than this (its
    /// DEFAULT_SEEK_TO_PREVIOUS... threshold, 3000 ms); below it, the track before plays.
    static let previousRestartMs: Double = 3000

    /// Applies one page message (`{type: "player", op, …}`, camelCase, as decoded JSON) to `state`, returning what
    /// it did. Mirrors PagePlayer's `when (m.optString("op"))`: the twelve playback ops; anything else (mode,
    /// preview, sleep, radio…) is not this machine's and comes back `ignored`.
    public static func apply(_ message: [String: Any], to state: inout PlayerState) -> PlayerEffect {
        guard message["type"] as? String == "player" else {
            return .ignored(reason: "not a player message")
        }
        guard let op = message["op"] as? String else {
            return .ignored(reason: "no op")
        }
        switch op {
        case "queue": return queue(message, &state)
        case "add": return add(message, &state)
        case "move": return move(message, &state)
        case "remove": return remove(message, &state)
        case "jump": return jump(message, &state)
        case "next": return next(&state)
        case "previous": return previous(&state)
        case "seek": return seek(message, &state)
        case "play": return play(&state)
        case "pause": return pause(&state)
        case "toggle": return toggle(&state)
        case "stop": return stop(&state)
        default: return .ignored(reason: "op \(op) is not one of the twelve player ops")
        }
    }

    // MARK: - the ops

    /// `queue` — the page's op is Android's `play` (PageCommand: `paused` = !play, index and positionMs along).
    /// An empty list is refused, as PlayerCommands' play refuses it (PF11): nothing changes.
    private static func queue(_ m: [String: Any], _ s: inout PlayerState) -> PlayerEffect {
        let tracks = tracks(m)
        guard !tracks.isEmpty else { return .ignored(reason: "a queue with no tracks is refused (PF11)") }
        let wanted = number(m["index"])?.intValue ?? 0
        let index = min(max(wanted, 0), tracks.count - 1)
        s.queue = tracks
        s.index = index
        s.positionMs = max(0, number(m["positionMs"])?.doubleValue ?? 0)
        // `play` defaults to true (commands.ts: `paused = !play` with play ?? true).
        s.paused = !((m["play"] as? NSNumber)?.boolValue ?? true)
        return .queued(count: tracks.count, index: index)
    }

    /// `add` — at `at` (the end where it is not given, clamped as Android's addAt clamps to [0, count]); `now`
    /// plays the first added at once (playNow: seek to it at 0 and resume). Android's `moveToQueued` dedupe
    /// (PB.11) is a queue-rules layer above this machine and lives elsewhere.
    private static func add(_ m: [String: Any], _ s: inout PlayerState) -> PlayerEffect {
        let tracks = tracks(m)
        let at = min(max(number(m["at"])?.intValue ?? s.queue.count, 0), s.queue.count)
        s.queue.insert(contentsOf: tracks, at: at)
        // What plays stays playing: an insert at or before it shifts its place (as ExoPlayer's timeline does).
        if s.index >= 0 && at <= s.index {
            s.index += tracks.count
        }
        let now = flag(m["now"]) ?? false
        if now, !tracks.isEmpty {
            s.index = at
            s.positionMs = 0
            s.paused = false
        }
        // `now` means the first of them was jumped to; with nothing added, nothing was.
        return .added(at: at, count: tracks.count, now: now && !tracks.isEmpty)
    }

    /// `move` — from → to, both given; outside the queue or the same place, nothing moves (PlayerCommands' bounds).
    /// Moving the playing item: ExoPlayer's moveMediaItem keeps the very item playing, so the index follows it;
    /// a move across it shifts the index by the same pass, which the arithmetic below does of itself.
    private static func move(_ m: [String: Any], _ s: inout PlayerState) -> PlayerEffect {
        let from = number(m["from"])?.intValue ?? -1
        let to = number(m["to"])?.intValue ?? -1
        guard from >= 0, from < s.queue.count, to >= 0, to < s.queue.count, from != to else {
            return .ignored(reason: "move \(from) → \(to) names no real move in a queue of \(s.queue.count)")
        }
        let item = s.queue.remove(at: from)
        s.queue.insert(item, at: to)
        if s.index == from {
            s.index = to
        } else if from < s.index && to >= s.index {
            s.index -= 1
        } else if from > s.index && to <= s.index {
            s.index += 1
        }
        return .moved(from: from, to: to, index: s.index)
    }

    /// `remove` — out of range: nothing (PlayerCommands' bounds). Removing what plays: ExoPlayer starts the item
    /// now at that place, at its start, keeping the play state; that place being past the end (the last removed)
    /// lands on the new last — DECISION: ExoPlayer's own answer at the end is a timeline edge, and "the item before
    /// takes over" is the least surprising reading; an empty queue ends the play as a stop does.
    private static func remove(_ m: [String: Any], _ s: inout PlayerState) -> PlayerEffect {
        let at = number(m["index"])?.intValue ?? -1
        guard at >= 0, at < s.queue.count else {
            return .ignored(reason: "remove \(at) is not in a queue of \(s.queue.count)")
        }
        s.queue.remove(at: at)
        if s.queue.isEmpty {
            s.index = -1
            s.positionMs = 0
            s.paused = true
            return .removed(at: at, index: -1, emptied: true)
        }
        if at == s.index {
            s.index = min(at, s.queue.count - 1)
            s.positionMs = 0
        } else if at < s.index {
            s.index -= 1
        }
        return .removed(at: at, index: s.index, emptied: false)
    }

    /// `jump` — to the track, at its start, playing (Android: seekTo(index, 0) then resume).
    private static func jump(_ m: [String: Any], _ s: inout PlayerState) -> PlayerEffect {
        let wanted = number(m["index"])?.intValue ?? -1
        guard wanted >= 0, wanted < s.queue.count else {
            return .ignored(reason: "jump \(wanted) is not in a queue of \(s.queue.count)")
        }
        s.index = wanted
        s.positionMs = 0
        s.paused = false
        return .jumped(to: wanted)
    }

    /// `next` — on to the track after, at its start. At the end of the queue: no move at all (ExoPlayer's
    /// seekToNextMediaItem is a no-op on the last item); the repeat-one/all layer is Android's, above this machine.
    private static func next(_ s: inout PlayerState) -> PlayerEffect {
        guard s.index >= 0, s.index < s.queue.count - 1 else {
            return .advanced(to: nil)
        }
        s.index += 1
        s.positionMs = 0
        return .advanced(to: s.index)
    }

    /// `previous` — as ExoPlayer's seekToPrevious: further in than the restart threshold, the current track goes
    /// to its start; at or below it, the track before plays (at its start). On the first track, either way, the
    /// answer is a restart — Android's comment: "under repeat all, the first track's is the last one", which is a
    /// layer above; without it there is no track before, so the least surprising move is the restart.
    private static func previous(_ s: inout PlayerState) -> PlayerEffect {
        guard s.index >= 0, s.index < s.queue.count else {
            return .previous(restarted: false, to: nil)
        }
        if s.positionMs > previousRestartMs {
            s.positionMs = 0
            return .previous(restarted: true, to: s.index)
        }
        guard s.index > 0 else {
            s.positionMs = 0
            return .previous(restarted: true, to: 0)
        }
        s.index -= 1
        s.positionMs = 0
        return .previous(restarted: false, to: s.index)
    }

    /// `seek` — the position in ms of what plays (commands.ts: positionMs ?? 0); below 0 clamps to 0. The page's
    /// `wind` flag names a sounding ramp, the deck's business, not this state's.
    private static func seek(_ m: [String: Any], _ s: inout PlayerState) -> PlayerEffect {
        // `positionMs` is 0 whenever nothing plays; a seek with no queue must not invent a position.
        guard s.index >= 0, s.index < s.queue.count else {
            return .ignored(reason: "nothing plays to seek in")
        }
        let to = max(0, number(m["positionMs"])?.doubleValue ?? 0)
        s.positionMs = to
        return .seeked(toMs: to)
    }

    /// `play` — Android's resume: play (a track that ended restarts in Android's player; durations are not this
    /// machine's, so there is no ended state to restart from here).
    private static func play(_ s: inout PlayerState) -> PlayerEffect {
        guard s.index >= 0, s.index < s.queue.count else {
            return .ignored(reason: "nothing is queued to play")
        }
        s.paused = false
        return .resumed
    }

    /// `pause` — hold where it is.
    private static func pause(_ s: inout PlayerState) -> PlayerEffect {
        guard s.index >= 0, s.index < s.queue.count else {
            return .ignored(reason: "nothing plays to pause")
        }
        s.paused = true
        return .pausedNow
    }

    /// `toggle` — paused what played, else play (PlayerCommands' toggled: playing → PAUSE, else PLAY).
    private static func toggle(_ s: inout PlayerState) -> PlayerEffect {
        guard s.index >= 0, s.index < s.queue.count else {
            return .ignored(reason: "nothing plays to toggle")
        }
        s.paused.toggle()
        return .toggled(toPaused: s.paused)
    }

    /// `stop` — the page's stop (PlayerCommands' PAGE branch): wound down as its pause and the queue cleared at
    /// once; so: nothing plays, nothing queued, the position gone.
    private static func stop(_ s: inout PlayerState) -> PlayerEffect {
        s = PlayerState(queue: [], index: -1, positionMs: 0, paused: true)
        return .stopped
    }

    // MARK: - decoding

    /// The message's tracks, as identities (`{source, id}`); one without both is left out, as the page never
    /// sends one.
    /// A JSON number. `as? NSNumber` alone would also accept `true`, reading it as 1.
    private static func number(_ value: Any?) -> NSNumber? {
        guard let n = value as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID() else { return nil }
        return n
    }

    /// A JSON boolean. Refused when the value is a number, so `{"play": 0}` cannot pass for `false`.
    private static func flag(_ value: Any?) -> Bool? {
        guard let n = value as? NSNumber, CFGetTypeID(n) == CFBooleanGetTypeID() else { return nil }
        return n.boolValue
    }

    private static func tracks(_ m: [String: Any]) -> [PlayerTrack] {
        guard let list = m["tracks"] as? [[String: Any]] else { return [] }
        return list.compactMap { item in
            guard let source = item["source"] as? String, let id = item["id"] as? String else { return nil }
            // The page's own queue items are LocalTracks and carry these; a sender that names none still gets a track
            // (`source/id` is its title then), so an older page cannot break the queue.
            let seconds = number(item["duration_secs"])?.doubleValue
            return PlayerTrack(
                source: source,
                id: id,
                name: item["name"] as? String,
                artist: item["artist"] as? String,
                album: item["album"] as? String,
                albumID: item["album_id"] as? String,
                // Non-finite and non-positive lengths are "not known" -- the same rule the reporter applies, so a
                // duration that cannot be honoured is never shown on the lock screen as 0:00.
                durationMs: seconds.flatMap { $0.isFinite && $0 > 0 ? $0 * 1000.0 : nil })
        }
    }
}
