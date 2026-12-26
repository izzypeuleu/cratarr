// S2 (P4.1) — the phone's own Now Playing: the lock screen, Control Center, the car's display.
//
// Two halves, and only one of them is ours to prove in a simulator:
//
//   - the PAYLOAD: what the tile should say, derived from the same state the page hears about and the same audio
//     clock the report's position comes from. Pure, so a test asserts the dictionary's values with no MediaPlayer
//     framework, no audio session and no device;
//   - the DEVICE: `MPNowPlayingInfoCenter` and `MPRemoteCommandCenter`, behind `NowPlayingPublishing` and
//     `RemoteCommandInstalling`. The transport buttons turn into the page's own player messages, so the lock screen
//     drives the same state machine the page drives -- there is no second path into the audio.
//
// What the tile can honestly show is decided by the reporter's own rule (P3.3): a field we cannot fill is left out,
// never guessed. So no artist means no artist line, and an unknown length means no length.
//
// The artwork is the one part that cannot be synchronous: it is fetched from the server's `/api/cover/<source>/<id>`
// (web/src/lib/api.ts `coverUrl`). The tile is set first and the picture is added when it arrives, if the track has not
// changed in the meantime -- a lock screen that waits on a network is a lock screen that shows nothing.

import Foundation
import MediaPlayer
import UIKit

/// What the Now Playing tile should say, as plain values.
public struct NowPlayingItem: Equatable, Sendable {
    public let title: String
    public let artist: String?
    public let album: String?
    /// Where the cover comes from: the playing track, so the server's own endpoint can be asked for the picture.
    public let coverSource: String
    public let coverID: String
    public let durationMs: Double?
    public let positionMs: Double
    public let isPaused: Bool
    /// Identifies the playing item, so an artwork answer that arrives late is not painted over another track.
    public let playingKey: String

    public init(title: String,
                artist: String?,
                album: String?,
                coverSource: String,
                coverID: String,
                durationMs: Double?,
                positionMs: Double,
                isPaused: Bool,
                playingKey: String) {
        self.title = title
        self.artist = artist
        self.album = album
        self.coverSource = coverSource
        self.coverID = coverID
        self.durationMs = durationMs
        self.positionMs = positionMs
        self.isPaused = isPaused
        self.playingKey = playingKey
    }
}

public enum NowPlaying {
    /// The item for a state, or nil when nothing plays (an empty queue, or after a stop -- the tile then goes away).
    ///
    /// The position is the one a report would carry, from the same rule (`PlayerState.withPosition`): the audio clock
    /// while playing, the state's own while paused. `durationMs` is what the audio layer measured; the page's own
    /// length is the fallback, because a file's real length beats a list's estimate.
    public static func item(for state: PlayerState, playedMs: Double?, durationMs: Double?) -> NowPlayingItem? {
        guard state.index >= 0, state.queue.indices.contains(state.index) else { return nil }
        let track = state.queue[state.index]
        let shown = state.withPosition(playedMs: playedMs)
        let length = durationMs ?? track.durationMs
        return NowPlayingItem(
            title: track.title,
            artist: track.artist,
            album: track.album,
            coverSource: track.source,
            coverID: track.id,
            durationMs: length.flatMap { $0.isFinite && $0 > 0 ? $0 : nil },
            positionMs: shown.positionMs,
            isPaused: state.paused,
            playingKey: "\(track.source)/\(track.id)")
    }
}

/// Where the tile's payload goes. The real one is `MPNowPlayingInfoCenter`; a test records what it was told.
public protocol NowPlayingPublishing: AnyObject {
    func show(_ item: NowPlayingItem?)
}

/// The lock screen's transport buttons, installed once.
public protocol RemoteCommandInstalling: AnyObject {
    /// `send` takes one page-shaped player message, as the JSON the bridge also uses -- a `[String: Any]` cannot cross
    /// into the task the button starts (it is not `Sendable`), and parsing it here would be the same dictionary with an
    /// extra step. The installers call it; they never touch the audio themselves.
    func install(send: @escaping @Sendable (String) async -> Void)
}

// MARK: - the device

/// The image, in a box: `UIImage` is not `Sendable`, and the artwork handler the system keeps may run anywhere. The box
/// says "this travels as one immutable thing", which is what an already-decoded picture is.
private final class ImageBox: @unchecked Sendable {
    /// `nonisolated(unsafe)` because MediaPlayer calls the artwork handler on its OWN serial queue (`accessQueue`, in
    /// the crash this was found by), and `UIImage` is main-actor isolated in the iOS 27 SDK: reading it there traps in
    /// `dispatch_assert_queue` before any picture is drawn. The claim the annotation buys is the one the box already
    /// made in prose — the image is immutable once decoded, and UIKit reads an immutable `UIImage` from any thread.
    nonisolated(unsafe) let image: UIImage
    init(_ image: UIImage) { self.image = image }
}

/// `MPNowPlayingInfoCenter`, with the artwork fetched after the fact.
///
/// `@unchecked Sendable` with a reason: every mutation of `last`, `artwork` and the tile happens on the main queue (the
/// fetch hops there before touching anything), and the only thing that crosses a queue is an immutable `Data`.
public final class DeviceNowPlaying: NowPlayingPublishing, @unchecked Sendable {
    private let centre = MPNowPlayingInfoCenter.default()
    private let base: URL
    private let session: URLSession
    /// P2.3: the page's sign-in. `/api/cover/<source>/<id>` answers `401` to an anonymous request, and a tile without
    /// its picture is a tile that looks like a different track.
    private let cookies: CookieProviding?
    /// The last item shown, so a late artwork answer can be applied to the same track and no other.
    private var last: NowPlayingItem?
    /// The artwork already loaded, with the key it belongs to.
    private var artwork: (key: String, image: MPMediaItemArtwork)?
    private var coverTask: URLSessionDataTask?

    public init(base: URL, session: URLSession = .shared, cookies: CookieProviding? = nil) {
        self.base = base
        self.session = session
        self.cookies = cookies
    }

    public func show(_ item: NowPlayingItem?) {
        // The invariant `@unchecked Sendable` buys is this queue, and `show` is the only door into
        // it — so it is enforced HERE rather than trusted from the caller: `publishNowPlaying()` runs
        // inside a cooperative task, `tick()` on the run loop, and the artwork completion already
        // hops. `NowPlayingItem` is `Sendable`, so carrying it across is safe.
        guard !Thread.isMainThread else {
            showing(item)
            return
        }
        DispatchQueue.main.async { [weak self] in self?.showing(item) }
    }

    private func showing(_ item: NowPlayingItem?) {
        guard let item else {
            last = nil
            coverTask?.cancel()
            centre.nowPlayingInfo = nil
            centre.playbackState = .stopped
            return
        }
        let trackChanged = last?.playingKey != item.playingKey
        last = item
        centre.nowPlayingInfo = info(for: item)
        centre.playbackState = item.isPaused ? .paused : .playing
        if trackChanged {
            loadArtwork(for: item)
        }
    }

    /// The dictionary the tile reads. Only what is known: a nil artist is no artist line rather than an empty one.
    private func info(for item: NowPlayingItem) -> [String: Any] {
        var info: [String: Any] = [
            MPMediaItemPropertyTitle: item.title,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: max(0, item.positionMs) / 1000.0,
            // 0 is "paused" to the system, which is also what holds the elapsed time still on the tile.
            MPNowPlayingInfoPropertyPlaybackRate: item.isPaused ? 0.0 : 1.0,
            MPNowPlayingInfoPropertyMediaType: MPNowPlayingInfoMediaType.audio.rawValue,
        ]
        if let artist = item.artist, !artist.isEmpty { info[MPMediaItemPropertyArtist] = artist }
        if let album = item.album, !album.isEmpty { info[MPMediaItemPropertyAlbumTitle] = album }
        if let duration = item.durationMs { info[MPMediaItemPropertyPlaybackDuration] = duration / 1000.0 }
        if let art = artwork, art.key == item.playingKey { info[MPMediaItemPropertyArtwork] = art.image }
        return info
    }

    private func loadArtwork(for item: NowPlayingItem) {
        coverTask?.cancel()
        if let art = artwork, art.key == item.playingKey { return }
        // The server's own endpoint for one track's cover (`coverUrl` in web/src/lib/api.ts).
        let url = base.appendingPathComponent("api")
            .appendingPathComponent("cover")
            .appendingPathComponent(item.coverSource)
            .appendingPathComponent(item.coverID)
        let key = item.playingKey
        // The sign-in is read off the page's own store, which is asynchronous, so the track can change before the
        // request is made. That check is `startCover`'s, on the main actor, where `last` lives — one gate, and the one
        // a test can hold to.
        Task { [weak self] in
            guard let self else { return }
            let header = await self.cookies?.cookieHeader(for: url)
            await MainActor.run { self.startCover(url: url, cookie: header, key: key) }
        }
    }

    /// One cover request, with the page's sign-in attached when there is one (P2.3).
    ///
    /// The track may have changed while the sign-in was being read: then this picture is for a track the app is not
    /// playing, and asking the server for it would be a wasted request — and worse, a stale one holding `coverTask`, so
    /// the newer track's own request would be the one a later cancel hit.
    private func startCover(url: URL, cookie: String?, key: String) {
        guard last?.playingKey == key else { return }
        var request = URLRequest(url: url)
        if let cookie, !cookie.isEmpty { request.setValue(cookie, forHTTPHeaderField: "Cookie") }
        coverTask = session.dataTask(with: request) { [weak self] data, response, _ in
            guard let data, !data.isEmpty,
                  let http = response as? HTTPURLResponse, http.statusCode == 200 else { return }
            // The picture is decoded and painted on the main queue, where the tile's own state lives; what travels
            // between the queues is the response's bytes, which are immutable.
            DispatchQueue.main.async { [weak self] in
                guard let self, let current = self.last, current.playingKey == key,
                      let image = UIImage(data: data) else { return }
                let sized = NowPlayingArtwork.make(image: image)
                self.artwork = (key: key, image: sized)
                self.centre.nowPlayingInfo = self.info(for: current)
            }
        }
        coverTask?.resume()
    }
}

/// The artwork object the tile hands MediaPlayer, and the one place its handler is built.
///
/// **The handler must be nonisolated, and that is a bug fix, not a style.** MediaPlayer asks for the picture on its
/// OWN serial queue (`accessQueue`), so a handler that inherits an actor — which any closure written inside a
/// main-actor function does — traps in `dispatch_assert_queue` → `_swift_task_checkIsolatedSwift` before a pixel is
/// drawn. The crash report says it exactly:
///
///     thread 5, queue */accessQueue
///       _dispatch_assert_queue_fail → _swift_task_checkIsolatedSwift
///       Cratarr  closure #1 in closure #1 in closure #1 in DeviceNowPlaying.startCover(...)
///       -[MPMediaItemArtwork jpegDataWithSize:] → -[MPNowPlayingInfoCenter _onQueue_pushNowPlayingInfoAndRetry:]
///
/// The FIX is the context: a handler built inside a main-actor function inherits that isolation, and a handler built
/// here does not. `@Sendable` states it, so a future move of this code back into an isolated function cannot
/// reintroduce the trap silently — measured, though, sabotaging only the `@Sendable` does NOT make the test below fail
/// (the enum is already nonisolated), which is why the red proof for this fix is the UI test and the crash report, not
/// the unit test. The unit test guards the context, and it is the version CI can run at all.
enum NowPlayingArtwork {
    static func make(image: UIImage) -> MPMediaItemArtwork {
        let box = ImageBox(image)
        return MPMediaItemArtwork(boundsSize: image.size) { @Sendable _ in box.image }
    }
}

/// `MPRemoteCommandCenter`: each button becomes the player message the page itself would send.
public final class DeviceRemoteCommands: RemoteCommandInstalling {
    public init() {}

    public func install(send: @escaping @Sendable (String) async -> Void) {
        let centre = MPRemoteCommandCenter.shared()

        /// One message as the page writes it. The fields are ours, so the JSON is built rather than serialised.
        func message(_ op: String, _ extra: String = "") -> String {
            let tail = extra.isEmpty ? "" : ",\(extra)"
            return "{\"type\":\"player\",\"op\":\"\(op)\"\(tail)}"
        }

        /// The button's answer is immediate; the work happens on its own task, as the page's messages do.
        func forward(_ op: String, _ extra: String = "") -> MPRemoteCommandHandlerStatus {
            let json = message(op, extra)
            Task { await send(json) }
            return .success
        }

        _ = centre.playCommand.addTarget { _ in forward("play") }
        _ = centre.pauseCommand.addTarget { _ in forward("pause") }
        // The headphones' own button and the car's are a toggle, not two commands: one op, one decision, in the same
        // state machine the page uses (P3.1's `toggled`).
        _ = centre.togglePlayPauseCommand.addTarget { _ in forward("toggle") }
        _ = centre.nextTrackCommand.addTarget { _ in forward("next") }
        _ = centre.previousTrackCommand.addTarget { _ in forward("previous") }
        _ = centre.changePlaybackPositionCommand.addTarget { event in
            guard let positioned = event as? MPChangePlaybackPositionCommandEvent else { return .commandFailed }
            // The scrubbed position, in ms -- the same field, and the same name, the page's own seek carries.
            return forward("seek", "\"positionMs\":\(positioned.positionTime * 1000.0)")
        }
    }
}
