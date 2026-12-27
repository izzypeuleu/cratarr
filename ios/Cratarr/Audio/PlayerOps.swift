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
///
/// `lane` — which lane a track lies in (`next`, `last`, `radio`, `autoplay`; nil, the queue's own), as the page's
/// QueueTrack names it. Radio's inserts, Autoplay's tail and repeat all's reads of the queue (`QueueLane`) decide by
/// it; the page sent it, so carrying it is carrying the sender's own fact.
public struct PlayerTrack: Equatable {
    public let source: String
    public let id: String
    public let name: String?
    public let artist: String?
    public let album: String?
    public let albumID: String?
    /// The length the page knew (its `duration_secs`), in milliseconds. nil when the list it came from said nothing.
    public let durationMs: Double?
    /// The track's place in its album or playlist, as the page's item `n` names it (Android's Repeat.kt reads the
    /// same field); nil when the page sent none. Repeat all's next round reads it for album order.
    public let place: UInt32?
    /// The queue lane a rule put this track in; nil when it is one of the queue's own.
    public let lane: String?

    public init(source: String,
                id: String,
                name: String? = nil,
                artist: String? = nil,
                album: String? = nil,
                albumID: String? = nil,
                durationMs: Double? = nil,
                place: UInt32? = nil,
                lane: String? = nil) {
        self.source = source
        self.id = id
        self.name = name
        self.artist = artist
        self.album = album
        self.albumID = albumID
        self.durationMs = durationMs
        self.place = place
        self.lane = lane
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

    /// Repeat's mode, as the page's `Repeat` names it. Off until a `repeat` op says otherwise.
    public var repeatMode: RepeatMode = .off
    /// The sleep timer, when one stands (Sleep.kt's shape; this app's own timing, S3).
    public var sleep: SleepTimer?
    /// Radio: on, what its inserts are like, how many.
    public var radioOn = false
    public var radioBy = "track"
    public var radioCount = 5
    /// Autoplay's setting; nil while off.
    public var autoplay: AutoplaySetting?
    /// Ignore favourites: Radio's and Autoplay's picks leave the hearted out.
    public var skipFavourites = false
    /// S4 (PB-19) — the tape's direction knob, as StartStop's `deckDirection` names it ("L"/"R").
    /// R until turned; a fresh queue starts forwards (StartStop.forwards).
    public var direction = "R"
    /// S4 (PB-21) — the player's mode, as PagePlayer's switchMode names it: `cratarr`, `device`,
    /// `server:<id>`. `device` is refused on this app (decision 0052).
    public var mode = "cratarr"
    /// S4 (PB-19) — the audio layer's answer to "can what stands be wound?" (StartStop's
    /// `windUrl != null`). False until a wind stream exists; the knob's L reads it.
    public var canWind = false
    /// S4 (PB-20) — the standing wind (the hold), its way and its ramp plan; nil while none stands.
    public var wind: WindState?
    /// S4 (PB-22) — the standing preview stretch; nil while no clip is held.
    public var preview: PreviewStretch?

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
    /// `repeat`: the mode set (repeat all turns Autoplay off, as Android's Repeat.set does).
    case repeatSet(to: RepeatMode)
    /// `radio`: on, what its inserts are like, how many; off drops its inserts still to come from the state.
    case radioSet(on: Bool, by: String, count: Int)
    /// `autoplay`: on with its setting stored, or off (its tail still to come dropped).
    case autoplaySet(on: Bool)
    /// `sleep`: the timer set, or cleared (neither a time nor the end of the track leaves one).
    case sleepSet(on: Bool)
    /// `skip_favourites`: the flag set; both lanes' tracks still to come dropped, as Android's SkipFavourites.set.
    case skipFavouritesSet(on: Bool)
    /// `upcoming`: everything from `from` on replaced by `count` tracks; what plays keeps playing.
    case upcomingReplaced(from: Int, count: Int)
    /// S4 (PB-19) `direction`: the knob set (`"L"`/`"R"`).
    case directionSet(to: String)
    /// S4 (PB-19) `direction`: L refused where nothing can be wound (StartStop.kt :415, "cannot
    /// wind here"); the knob stays as it was, and the answer reports it.
    case directionRefused
    /// S4 (PB-21) `mode`: the mode taken up (`cratarr`, `server:<id>`).
    case modeSet(to: String)
    /// S4 (PB-21) `mode`: refused (this app: `device`, decision 0052); the mode that stands keeps standing.
    case modeRefused(to: String)
    /// S4 (PB-20) `wind`: the hold begun — its way and its ramp plan (`ms`, `full`).
    case windStarted(dir: String, ms: Double?, full: Double?)
    /// S4 (PB-20) `wind`: the let-go (`phase: "stop"`, windStop's answer).
    case windStopped
    /// S4 (PB-22) `preview`: the clip held — the track and where it starts (`positionMs`).
    case previewStarted(track: PlayerTrack, atMs: Double)
    /// S4 (PB-22) the stretch's playhead moved (`previewAdvance`); the page's playhead reporting
    /// (DCK-2) reads the state, no report rides this one.
    case previewAdvanced(toMs: Double)
    /// S4 (PB-22, PB-23) the stretch over: by `preview-end` (the finger lifted) or by reaching the
    /// end its length names. The held play's let-go is the audio layer's.
    case previewEnded
}

/// Repeat's mode, as the page (`Repeat`) and Android's Repeat.kt name it.
public enum RepeatMode: String, Equatable {
    case off
    case one
    case all
}

/// The sleep timer (Sleep.kt's shape): at a time (epoch ms), or when the playing track ends — the
/// ONE app-side rule of the six ops, pure timing, no crate rule.
public struct SleepTimer: Equatable {
    public var atMs: Int64?
    public var endOfTrack: Bool

    public init(atMs: Int64?, endOfTrack: Bool) {
        self.atMs = atMs
        self.endOfTrack = endOfTrack
    }

    /// Neither a time nor the end of the track: no timer (Sleep.set's rule).
    public var isEmpty: Bool { atMs == nil && !endOfTrack }

    /// Whether the clock (epoch ms, injected) has run past the time it names. A timer that waits
    /// only for the track's end is never at-due — that answer is the track boundary's.
    public func isDue(at nowMs: Int64) -> Bool {
        guard let atMs else { return false }
        return nowMs >= atMs
    }
}

/// S4 (PB-20) — a standing wind (the hold): its way (`"back"`/`"forward"`) and the ramp plan the
/// page sent (`ms`, the ramp's length; `full`, where it aims). The sounding ramp itself is a later
/// brief; until then the state says what the page asked and the report's `rewinding` says it stands.
public struct WindState: Equatable {
    public var dir: String
    public var ms: Double?
    public var full: Double?

    public init(dir: String, ms: Double?, full: Double?) {
        self.dir = dir
        self.ms = ms
        self.full = full
    }
}

/// S4 (PB-22) — a standing preview stretch: the track held, where it starts, and where it ends (the
/// length the page knew; nil where it knew none — such a stretch ends at `preview-end`, never by the
/// clock alone). The DCK-1 `play` dressing rides along: `fade_ms` (the clip's own fade-in) and
/// `duck` (how far the music yields while the clip sounds, 0…1). `track` carries `source`/`id`,
/// `atMs` is from_ms, `endsMs` to_ms.
public struct PreviewStretch: Equatable {
    public var track: PlayerTrack
    public var atMs: Double
    public var endsMs: Double?
    public var fadeMs: Double?
    public var duck: Double?

    public init(track: PlayerTrack, atMs: Double, endsMs: Double?,
                fadeMs: Double? = nil, duck: Double? = nil) {
        self.track = track
        self.atMs = atMs
        self.endsMs = endsMs
        self.fadeMs = fadeMs
        self.duck = duck
    }
}

/// Autoplay's setting, as the page's `autoplay` op carries it; a field left out keeps the one
/// that stood (Android's Autoplay.command). `within` is whatever collection object the page sent,
/// kept as its JSON text so the state stays Equatable and is given back as it came.
public struct AutoplaySetting: Equatable {
    public var mode: String
    public var albums: Bool
    public var restart: Bool
    public var seed: [String]
    public var withinJSON: String?

    public init(mode: String, albums: Bool, restart: Bool, seed: [String], withinJSON: String?) {
        self.mode = mode
        self.albums = albums
        self.restart = restart
        self.seed = seed
        self.withinJSON = withinJSON
    }
}

/// The twelve player ops, applied to a `PlayerState`. Pure: nothing here touches AVFoundation, a clock or a network.
public enum PlayerOps {
    /// ExoPlayer's seekToPrevious restarts the current track when it is further in than this (its
    /// DEFAULT_SEEK_TO_PREVIOUS... threshold, 3000 ms); below it, the track before plays.
    static let previousRestartMs: Double = 3000

    /// Applies one page message (`{type: "player", op, …}`, camelCase, as decoded JSON) to `state`, returning what
    /// it did. Mirrors PagePlayer's `when (m.optString("op"))`: the twelve playback ops and, above them, the six
    /// S3 ops and the five S4 deck ops; anything else comes back `ignored`.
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
        case "repeat": return repeatOp(message, &state)
        case "radio": return radioOp(message, &state)
        case "autoplay": return autoplayOp(message, &state)
        case "sleep": return sleepOp(message, &state)
        case "skip_favourites": return skipFavouritesOp(message, &state)
        case "upcoming": return upcoming(message, &state)
        // S4 — the deck ops.
        case "direction": return directionOp(message, &state)
        case "mode": return modeOp(message, &state)
        case "wind": return windOp(message, &state)
        case "preview": return previewOp(message, &state)
        case "preview-end": return previewEndOp(&state)
        default: return .ignored(reason: "op \(op) is not one of the player ops")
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
        // A fresh queue starts forwards (StartStop.forwards, PlayerCommands' queue: the knob back
        // at R, any backwards play dropped) — the one moment the setting changes but by a queue.
        s.direction = "R"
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

    // MARK: - the six ops above the twelve (S3)

    /// `repeat` — Repeat.set (Repeat.kt): not one and not all is off; repeat all turns Autoplay off
    /// (both say what comes after the queue). The mode's own applying — one at the player's repeat,
    /// all's next round at the last track — is the audio layer's.
    private static func repeatOp(_ m: [String: Any], _ s: inout PlayerState) -> PlayerEffect {
        let name = m["mode"] as? String
        let mode = RepeatMode(rawValue: name ?? "") ?? .off
        s.repeatMode = mode
        if mode == .all { s.autoplay = nil }
        return .repeatSet(to: mode)
    }

    /// `radio` — Radio.set (Radio.kt): what its inserts are like (track, artist, era — anything else
    /// keeps what stood) and how many; on or off. Off — or a by/count change while it played on —
    /// drops the inserts it chose that are still to come.
    private static func radioOp(_ m: [String: Any], _ s: inout PlayerState) -> PlayerEffect {
        let on = flag(m["on"]) ?? false
        let wasOn = s.radioOn
        let oldBy = s.radioBy
        let oldCount = s.radioCount
        if let by = m["by"] as? String, ["track", "artist", "era"].contains(by) {
            s.radioBy = by
        }
        if let count = number(m["count"])?.intValue, count >= 1 {
            s.radioCount = count
        }
        s.radioOn = on
        if !on {
            // Off drops the inserts still to come (Radio.set's dropAhead) and the facts with them:
            // the defaults stand until the next on names its own (Radio.set's reset).
            s.radioBy = "track"
            s.radioCount = 5
            dropLane("radio", from: &s)
        } else if wasOn && (s.radioBy != oldBy || s.radioCount != oldCount) {
            // A change while it played on drops the inserts of the OLD choice. A fresh on drops
            // nothing: the inserts it names arrived WITH the op (the page sends the lane along).
            dropLane("radio", from: &s)
        }
        return .radioSet(on: on, by: s.radioBy, count: s.radioCount)
    }

    /// `autoplay` — Autoplay.command (Autoplay.kt): `mode` "stop" is off (its tail still to come
    /// goes); otherwise the fields left out keep the ones that stood, and a new mode drops what the
    /// old one chose. (Only repeat all turns Autoplay off — decision 0036 — never the other way.)
    private static func autoplayOp(_ m: [String: Any], _ s: inout PlayerState) -> PlayerEffect {
        let mode = (m["mode"] as? String).flatMap { $0.isEmpty || $0 == "null" ? nil : $0 }
        if mode == "stop" {
            if s.autoplay != nil { dropLane("autoplay", from: &s) }
            s.autoplay = nil
            return .autoplaySet(on: false)
        }
        let was = s.autoplay
        let next = AutoplaySetting(
            mode: mode ?? was?.mode ?? "similar",
            albums: flag(m["albums"]) ?? was?.albums ?? false,
            restart: flag(m["restart"]) ?? was?.restart ?? false,
            seed: (m["seed"] as? [String]) ?? was?.seed ?? [],
            // `within: null` clears it; left out, it stands. Any other object is kept as its JSON text.
            withinJSON: withinJSON(m) ?? was?.withinJSON)
        if was != nil && (next.mode != was!.mode || next.albums != was!.albums || next.withinJSON != was!.withinJSON) {
            dropLane("autoplay", from: &s)
        }
        s.autoplay = next
        return .autoplaySet(on: true)
    }

    /// The op's `within` as JSON text, in two layers: the OUTER nil means the field was left out —
    /// nothing was said, what stood keeps standing. The inner nil is the page's explicit
    /// `within: null` — an answer, and it clears. An object is kept as it came so the report can
    /// give it back whole.
    private static func withinJSON(_ m: [String: Any]) -> String?? {
        guard m.keys.contains("within") else { return nil }
        if m["within"] is NSNull { return .some(nil) }
        guard let data = try? JSONSerialization.data(withJSONObject: m["within"] ?? NSNull()) else { return nil }
        return .some(String(data: data, encoding: .utf8))
    }

    /// `sleep` — Sleep.set (Sleep.kt), the one app-side rule of the six: at a time (epoch ms) or
    /// when the playing track ends. Neither: the timer clears. The pausing itself is the audio
    /// layer's, at the clock or at the track's end.
    private static func sleepOp(_ m: [String: Any], _ s: inout PlayerState) -> PlayerEffect {
        // The page sends camelCase (`atMs`, `endOfTrack`, commands.ts); the command shape's
        // snake_case is accepted too, as Android's Sleep.set(context, m, "at_ms", "end_of_track") is.
        let atMs = number(m["atMs"] ?? m["at_ms"])?.int64Value
        let endOfTrack = flag(m["endOfTrack"] ?? m["end_of_track"]) ?? false
        let timer = atMs == nil && !endOfTrack ? nil : SleepTimer(atMs: atMs, endOfTrack: endOfTrack)
        s.sleep = timer
        return .sleepSet(on: timer != nil)
    }

    /// `skip_favourites` — SkipFavourites.set (SkipFavourites.kt): the flag, and both lanes' tracks
    /// still to come go; both choose anew.
    private static func skipFavouritesOp(_ m: [String: Any], _ s: inout PlayerState) -> PlayerEffect {
        let on = flag(m["on"]) ?? false
        s.skipFavourites = on
        dropLane("radio", from: &s)
        dropLane("autoplay", from: &s)
        return .skipFavouritesSet(on: on)
    }

    /// `upcoming` — PlayerCommands' "upcoming": everything after the playing track replaced (a
    /// shuffle turned on or off rides in the same op); what plays keeps playing. Where the coming
    /// tracks start is the crate's (`upcomingStart`): right after the playing one, or the whole
    /// queue when nothing plays — a clear keeps the queue up to there.
    private static func upcoming(_ m: [String: Any], _ s: inout PlayerState) -> PlayerEffect {
        let tracks = tracks(m)
        let from = upcomingSplit(current: s.index, queueLength: s.queue.count)
        s.queue.replaceSubrange(from..<s.queue.count, with: tracks)
        if s.index >= s.queue.count { s.index = s.queue.count - 1 }
        return .upcomingReplaced(from: from, count: tracks.count)
    }

    // MARK: - the deck ops (S4)

    /// `direction` — the tape's direction knob (StartStop.setDirection, StartStop.kt :415): R stores
    /// R; L is refused where nothing can be wound — `canWind` is the audio layer's `windUrl != null`
    /// answer, and this app's is false until a wind stream exists — the knob staying as it was, the
    /// page told so by the report (`.directionRefused` reports, as StartStop's `changed()` does).
    private static func directionOp(_ m: [String: Any], _ s: inout PlayerState) -> PlayerEffect {
        guard let dir = m["dir"] as? String else { return .ignored(reason: "direction with no dir") }
        if dir == "L" {
            guard s.canWind else { return .directionRefused }
            s.direction = "L"
            return .directionSet(to: "L")
        }
        guard dir == "R" else { return .ignored(reason: "direction \(dir) is not a knob turn") }
        s.direction = "R"
        return .directionSet(to: "R")
    }

    /// `mode` — the player's mode (PagePlayer's switchMode): `cratarr` and `server:<id>` are taken
    /// up; `device` is refused (decision 0052: this app's local-mode surface is parked, deviceMusic
    /// is never granted here) with the mode that stands kept — the same shape Android refuses with,
    /// the report answering what stands. Anything else is not a mode.
    private static func modeOp(_ m: [String: Any], _ s: inout PlayerState) -> PlayerEffect {
        guard let mode = m["mode"] as? String else { return .ignored(reason: "mode with no mode") }
        if mode == "device" { return .modeRefused(to: "device") }
        guard mode == "cratarr" || mode.hasPrefix("server:") else {
            return .ignored(reason: "mode \(mode) is not one of the player's modes")
        }
        s.mode = mode
        return .modeSet(to: mode)
    }

    /// `wind` — the hold (StartStop.windStart's phases, StartStop.kt :1227-1376): the way and the
    /// ramp plan (`ms`, `full`) carried as the page sent them; `phase: "stop"` is the let-go
    /// (windStop) and ends whatever wind stands. The sounding ramp itself (DCK-5) the
    /// AudioController emits beside this state, mapped into the protocol's `out`/`in` words
    /// (StartStop.kt:780). Like directionOp/modeOp, an unknown direction is not coerced: it is
    /// `.ignored`, and whatever wind stood keeps standing.
    private static func windOp(_ m: [String: Any], _ s: inout PlayerState) -> PlayerEffect {
        if (m["phase"] as? String) == "stop" {
            s.wind = nil
            return .windStopped
        }
        guard let dirRaw = m["dir"] as? String else { return .ignored(reason: "wind with neither dir nor phase stop") }
        guard dirRaw == "forward" || dirRaw == "back" else {
            return .ignored(reason: "wind \(dirRaw) is not one of the deck's winds")
        }
        let dir = dirRaw
        let wind = WindState(dir: dir, ms: finite(number(m["ms"])?.doubleValue), full: finite(number(m["full"])?.doubleValue))
        s.wind = wind
        return .windStarted(dir: wind.dir, ms: wind.ms, full: wind.full)
    }

    /// `preview` — a held track from `positionMs` (PagePlayer's preview(track, positionMs)): the
    /// stretch stored with the end the track's length names (nil where it knew none — such a
    /// stretch ends at `preview-end`, never by the clock), the standing play held meanwhile (the
    /// report says paused, as Android's `controller.pause()` makes its report say). No track named:
    /// nothing (PagePlayer's preview returns on a null track).
    private static func previewOp(_ m: [String: Any], _ s: inout PlayerState) -> PlayerEffect {
        guard let item = m["track"] as? [String: Any],
              let track = tracks(["tracks": [item]]).first else {
            return .ignored(reason: "preview with no track")
        }
        let atMs = max(0, number(m["positionMs"])?.doubleValue ?? 0)
        let fadeMs = finite(number(m["fade_ms"])?.doubleValue)
        let duck = finite(number(m["duck"])?.doubleValue).map { min(1, max(0, $0)) }
        s.preview = PreviewStretch(track: track, atMs: atMs, endsMs: finite(track.durationMs),
                                   fadeMs: fadeMs, duck: duck)
        s.paused = true
        return .previewStarted(track: track, atMs: atMs)
    }

    /// `preview-end` — the finger lifted (PagePlayer's previewEnd): the stretch goes; the held
    /// play's let-go is the audio layer's, on the same effect.
    private static func previewEndOp(_ s: inout PlayerState) -> PlayerEffect {
        s.preview = nil
        return .previewEnded
    }

    // MARK: - S11, the wind

    /// Whether a track can be wound, as the page's `windable(t)` names it
    /// (web/src/lib/localPlayer.svelte.ts:3423): the source is neither bandcamp's nor the
    /// device's — those two play by paths the wind stream has no address for. A POSITION exists
    /// whenever something plays, so the queue item alone answers.
    public static func isWindable(_ track: PlayerTrack?) -> Bool {
        guard let track else { return false }
        return track.source != "bandcamp" && track.source != "device"
    }

    /// The audio layer's `windUrl != null` answer for the item that plays, as StartStop.kt names
    /// it: the playing item is windable. The controller asks it at every start, and the knob's L
    /// (`directionOp`) reads what it answered.
    public static func canWind(queue: [PlayerTrack], index: Int) -> Bool {
        guard queue.indices.contains(index) else { return false }
        return isWindable(queue[index])
    }

    /// Where a wind from `fromMs` stands after `elapsedMs` of wall time: the tape travels at the
    /// wind's speed, backwards for `back`, clamped to the track the wind runs in — never past its
    /// start, never past its length. This is the position the report must carry while a wind
    /// stands; a report that kept 1× travel is the defect S11 fixes.
    public static func windPosition(fromMs: Double, dir: String, speed: Double,
                                    elapsedMs: Double, durationMs: Double?) -> Double {
        // Review round 3 — every input is sanitised first: NaN bypasses BOTH the `< 0` and the
        // `> ceiling` clamp below (NaN compares false), and a NaN position in the state is a
        // number JSONSerialization aborts the process on.
        let safeFrom = fromMs.isFinite && fromMs >= 0 ? fromMs : 0
        let safeSpeed = speed.isFinite && speed >= 0 ? speed : 0
        let signed = dir == "back" ? -safeSpeed : safeSpeed
        let travelled = safeFrom + signed * max(0, elapsedMs.isFinite ? elapsedMs : 0)
        let ceiling = durationMs.flatMap { $0.isFinite && $0 > 0 ? $0 : nil }
        if travelled < 0 { return 0 }
        if let ceiling, travelled > ceiling { return ceiling }
        return travelled.isFinite ? travelled : 0
    }

    /// A finite double or nothing: a non-finite ramp length or stretch end is a number the state
    /// cannot carry (and JSONSerialization would abort on), so it is "not known" — the same rule
    /// the reporter applies to positions and durations.
    private static func finite(_ value: Double?) -> Double? {
        value.flatMap { $0.isFinite ? $0 : nil }
    }

    /// The stretch's playhead walked on by `byMs` of the clock (the app layer's tick calls it):
    /// past the end the stretch's length named, the stretch stops — the sprint gate's "a clip
    /// plays and stops at its end". A stretch with no known length walks without end until
    /// `preview-end`; with no stretch standing, nothing.
    public static func previewAdvance(_ s: inout PlayerState, byMs: Double) -> PlayerEffect {
        guard var stretch = s.preview else { return .ignored(reason: "no preview stretch stands") }
        stretch.atMs += byMs
        if let end = stretch.endsMs, stretch.atMs >= end {
            s.preview = nil
            return .previewEnded
        }
        s.preview = stretch
        return .previewAdvanced(toMs: stretch.atMs)
    }

    // MARK: - what the rules crate decides (S3)

    /// A queue track's lane, as the crate's `QueueLane` names it; unknown or absent, the queue's own.
    public static func laneOf(_ track: PlayerTrack) -> QueueLane {
        switch track.lane {
        case "next": return .next
        case "last": return .last
        case "radio": return .radio
        case "autoplay": return .autoplay
        default: return .own
        }
    }

    /// The state's queue as the crate reads it (`QueueTrack`): `source/id`, its place in its album
    /// or playlist when the page sent one (`n`, as Android's Repeat.kt reads it), and its lane.
    public static func queueTracks(of s: PlayerState) -> [QueueTrack] {
        s.queue.map { QueueTrack(key: "\($0.source)/\($0.id)", place: $0.place, lane: laneOf($0)) }
    }

    /// Where the tracks after the playing one start (`upcomingStart`): right after it, or the whole
    /// queue when nothing plays.
    public static func upcomingSplit(current: Int, queueLength: Int) -> Int {
        Int(upcomingStart(current: Int32(current), len: UInt32(max(0, queueLength))))
    }

    /// Repeat all's next round (`nextRound`), as places in the queue — empty while the track at
    /// `playing` is not the last. `draw` seeds the crate's own generator (shuffled rounds).
    public static func repeatAllRound(for s: PlayerState, playing: Int, shuffled: Bool, draw: UInt64) -> [Int] {
        nextRound(queue: queueTracks(of: s), playing: UInt32(playing), shuffled: shuffled, draw: draw).map(Int.init)
    }

    /// Where Radio's inserts go for the track at `playing` (`radioPlace`); nil where they would not.
    public static func radioInsertPlace(lanes: [QueueLane], playing: Int) -> Int? {
        radioPlace(lanes: lanes, playing: UInt32(max(0, playing))).map(Int.init)
    }

    /// Whether Autoplay asks now (`autoplayDue`): fewer than its three tracks left ahead.
    public static func autoplayDueNow(queueCount: Int, playing: Int) -> Bool {
        autoplayDue(count: UInt32(max(0, queueCount)), playing: UInt32(max(0, playing)))
    }

    /// How many tracks Autoplay appends (`autoplayBatch`).
    public static func autoplayBatchSize() -> Int { Int(autoplayBatch()) }

    /// What comes next with no rules library on the device (`picksFromKept`): of the kept tracks not
    /// in the queue, at most `count`, at random, `artists` first unless `any`. Places in `kept`.
    public static func picksFromKeptTracks(_ kept: [KeptPick], queued: [String], artists: [String], any: Bool, count: Int, draw: UInt64) -> [Int] {
        picksFromKept(kept: kept, queued: queued, artists: artists, any: any,
                      count: UInt32(max(0, count)), draw: draw).map(Int.init)
    }

    /// Drops the tracks of `lane` still to come (after what plays) from the queue, as Android's
    /// Scorer.dropAhead does from its player's timeline: a lane switched off or re-pointed leaves
    /// nothing of its choosing waiting.
    public static func dropLane(_ lane: String, from s: inout PlayerState) {
        guard s.index >= 0, s.index < s.queue.count else { return }
        s.queue = s.queue.enumerated().filter { $0.offset <= s.index || $0.element.lane != lane }.map { $0.element }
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
            // (`source/id` is its title then), so an older page cannot break the queue. `n` is the item's place in its
            // album or playlist (Android's Repeat.kt reads the same field for repeat all's album order).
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
                durationMs: seconds.flatMap { $0.isFinite && $0 > 0 ? $0 * 1000.0 : nil },
                place: number(item["n"])?.uint32Value,
                lane: item["lane"] as? String)
        }
    }
}
