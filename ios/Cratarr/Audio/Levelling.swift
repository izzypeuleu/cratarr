// P3.5 — levelling (decision 0035): every track about as loud as the next. Each track's gain comes
// from Cratarr (`/api/track/<source>/<id>/gain`): the album's while an album plays in its own
// order, the track's otherwise. The server has already turned both down for the track's peak and
// never above 0 dB (`turned_down` in server/rules/src/level.rs), so what arrives here is what a
// player may apply as it stands; this file only picks one and converts it to a factor.
//
// **The rule here is a copy, and that is P6.1's debt.** Android takes `level`/`levelAlbumWise` from
// the shared rules crate (`app.cratarr.rules`, `server/rules-ffi`); iOS's bindings to the same
// crate are P6.1 (slice S5). Writing the formula by hand twice is exactly what the roadmap forbids
// at the end, so it stays in ONE place, behind `LevellingRules` — one injectable seam — and the
// tests hold it against `shared/rules.json`'s own rows: the table every build (page, app, server)
// checks its implementation against. When P6.1 lands, `RulesLevel` becomes the FFI call and
// nothing else in the app moves. `albumWise` has the same shape and the same debt; its `lane`
// input is Radio's/Autoplay's (S5), so no lane exists here yet and callers pass `lane: false`.
//
// A level is decided at a track's START and held to its end (LV1): a queue change around it waits
// for the next track. `Levelling` below is that decision, and the controller is what makes the
// start happen — the only moment a level is asked for.

import Foundation

/// The server's gain answer for a track: `trackDown` and `albumDown`, in dB (0 or less, already
/// turned down for the peak). Either missing means "not measured" — the response also carries the
/// raw ReplayGain figures, which a player has no business applying, so they are ignored.
public struct Downs: Equatable, Sendable {
    public var track: Double?
    public var album: Double?

    public init(track: Double? = nil, album: Double? = nil) {
        self.track = track
        self.album = album
    }

    /// The measured figures, from the response's own keys. A non-finite or positive figure is not a
    /// "down" and reads as not measured rather than as a level that would raise the volume.
    public static func of(json: [String: Any]) -> Downs {
        func down(_ key: String) -> Double? {
            guard let n = json[key] as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID() else { return nil }
            let db = n.doubleValue
            return db.isFinite && db <= 0 ? db : nil
        }
        return Downs(track: down("trackDown"), album: down("albumDown"))
    }
}

/// A queue neighbour of the playing track, as the album-order rule takes it: its album, and whether
/// a lane (Radio's, Autoplay's) put it there.
public struct LevelNeighbour: Equatable, Sendable {
    public var album: String?
    public var lane: Bool

    public init(album: String?, lane: Bool = false) {
        self.album = album
        self.lane = lane
    }
}

/// The level a track plays at: the factor its sound is multiplied by (never above 1), the dB shown
/// for it (one decimal, the same on every device), and whether it is a measured level.
public struct Level: Equatable, Sendable {
    public var factor: Double
    public var shownDB: Double
    public var known: Bool

    public init(factor: Double, shownDB: Double, known: Bool) {
        self.factor = factor
        self.shownDB = shownDB
        self.known = known
    }
}

/// The shared rule, as a seam. P6.1 replaces the DEFAULT implementation with the crate's own
/// functions; nothing else in the app changes, and the tests that hold `RulesLevel` against
/// `shared/rules.json` become the proof that the crate behind it answers the same.
public protocol LevellingRules: Sendable {
    /// The level a track plays at, decided at its start. In its album's order the album's figure
    /// (the track's where the album has none); else the track's own; nothing known: `typical` says
    /// whether an unmeasured track plays as a typical one or as it is.
    func level(trackDown: Double?, albumDown: Double?, albumWise: Bool, typical: Bool) -> Level

    /// Whether an album plays in its own order: unshuffled, and a queue neighbour no lane put
    /// there is of the playing track's album.
    func albumWise(album: String?, prev: LevelNeighbour?, next: LevelNeighbour?, shuffled: Bool) -> Bool
}

/// `server/rules/src/level.rs` (`rules::level`, `rules::album_wise`), one for one. See this file's
/// header: this is the copy P6.1 removes.
public struct RulesLevel: LevellingRules {
    /// The level of a track nothing was measured of, as a typical track (`rules::UNKNOWN_DB`).
    public static let unknownDB: Double = -6.0

    public init() {}

    public func level(trackDown: Double?, albumDown: Double?, albumWise: Bool, typical: Bool) -> Level {
        let down = albumWise ? (albumDown ?? trackDown) : trackDown
        let db = down ?? (typical ? Self.unknownDB : 0.0)
        // Never up: the player only lowers. `+ 0.0` keeps a -0.0 from showing as "-0".
        let clamped = min(db, 0.0)
        return Level(
            factor: pow(10.0, clamped / 20.0),
            shownDB: (clamped * 10.0).rounded() / 10.0 + 0.0,
            known: down != nil)
    }

    public func albumWise(album: String?, prev: LevelNeighbour?, next: LevelNeighbour?, shuffled: Bool) -> Bool {
        guard let album = album, !album.isEmpty else { return false }
        func ofIt(_ n: LevelNeighbour?) -> Bool {
            guard let n else { return false }
            return !n.lane && n.album == album
        }
        return !shuffled && (ofIt(prev) || ofIt(next))
    }
}

/// Where a gain comes from: Cratarr's `/api/track/<source>/<id>/gain`. nil means "not known" — the
/// ask failed, or the server has no figure — and the caller plays the track as an unmeasured one.
public protocol GainSource: Sendable {
    func downs(source: String, id: String, serverBase: URL) async -> Downs?
}

/// The real one: one GET, the response's `trackDown`/`albumDown`, 4 s of patience like Android's
/// ask (`Levelling.ask`). Never throws and never blocks a play: a track whose gain cannot be
/// fetched plays at the typical level (LV5: the ask is simply made again at its next start).
public final class HTTPGainSource: GainSource, @unchecked Sendable {
    private let session: URLSession

    public init(session: URLSession? = nil) {
        if let session {
            self.session = session
        } else {
            let config = URLSessionConfiguration.ephemeral
            config.requestCachePolicy = .reloadIgnoringLocalCacheData
            config.timeoutIntervalForRequest = 4
            config.timeoutIntervalForResource = 4
            self.session = URLSession(configuration: config)
        }
    }

    public func downs(source: String, id: String, serverBase: URL) async -> Downs? {
        let url = serverBase
            .appendingPathComponent("api")
            .appendingPathComponent("track")
            .appendingPathComponent(source)
            .appendingPathComponent(id)
            .appendingPathComponent("gain")
        guard let (data, response) = try? await session.data(from: url),
              let http = response as? HTTPURLResponse,
              (200...299).contains(http.statusCode),
              let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return nil
        }
        return Downs.of(json: object)
    }
}

/// A level decided at a track's start and held to its end (LV1), with the answers already received
/// kept so a queue rebuilt around the same track does not ask again. A failed ask is never kept:
/// the track is asked again at its next start (LV5).
///
/// Not an actor: the controller is the only thing that touches it, one `handle` at a time, so a
/// lock would only hide the ordering the tests want to read.
public final class Levelling {
    private struct Held: Equatable {
        let key: String
        let typical: Bool
    }

    private var held: Held?
    private var answers: [String: Downs] = [:]

    public init() {}

    /// The answer kept for `key`, if the ask succeeded once.
    public func known(_ key: String) -> Downs? { answers[key] }

    public func keep(_ key: String, _ downs: Downs) { answers[key] = downs }

    /// Whether this start decides the level again: at a track's start, for a track not decided yet,
    /// or when the device's choice for unmeasured tracks changed — never within a track for a
    /// change to the queue around it (LV1).
    ///
    /// A start whose ask never answered decides again, even for the same track and the same choice:
    /// `held` remembers what was DECIDED, and without the second half of this test a failed ask
    /// would be "held" for the rest of the session — a track that was never measured would stay at
    /// the typical gain and never be asked again (LV5, `Levelling.kt`'s `started`).
    @discardableResult
    public func decides(key: String, typical: Bool) -> Bool {
        let now = Held(key: key, typical: typical)
        let again = held != now || answers[key] == nil
        held = now
        return again
    }

    /// Whether the track decided for is still `key` under `typical`, so an answer that arrives late
    /// applies only then.
    public func still(_ key: String, typical: Bool) -> Bool {
        held == Held(key: key, typical: typical)
    }

    /// Levelling off, or a track it does not touch: the next one is decided anew.
    public func forget() { held = nil }
}
