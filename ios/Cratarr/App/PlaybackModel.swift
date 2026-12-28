// S1 — the app-level playback owner: the one object that turns the tested audio pieces into an
// app that plays. `AudioController` held the design (`handle` is async, the caller decides the
// task); this file IS that caller, plus everything a controller must not know about:
//
//   - the real pieces: `GaplessAudioOutput` (over `GaplessQueuePlayer`), `TrackFetcher`, the
//     server base from `Prefs`/`CratarrConfig`, the Store root from `Store`;
//   - the audio session, activated once before the first play attempt. Without it the app is
//     silent even when everything else is right. It sits behind `AudioSessioning` so no test
//     ever touches the real `AVAudioSession`;
//   - the reporter's sink, which sends each report to the page through the same
//     `window.__cratarrDeliver` call the `hello` reply uses;
//   - the 1 Hz tick that advances `positionMs` from the audio clock — never from wall time.
//
// The instance is a `static let`: created once per launch, surviving the view being recreated
// (SwiftUI re-inits `CratarrApp` freely; a static does not care).

import AVFoundation
import Foundation
import WebKit

/// The audio session, as the model sees it. The real implementation owns the session outright —
/// `.playback` WITHOUT `.mixWithOthers`, so the app is the one thing making sound — and activates
/// it once, before the first play attempt.
protocol AudioSessioning: AnyObject {
    /// Answers whether the session is now active. The model latches "activated" only on `true`: a
    /// transient refusal (a call in progress, Siri) must not disable the session for the whole launch.
    @discardableResult func activatePlayback() -> Bool
}

/// The real session. Activation failure is logged, not thrown: a session the system refuses is a
/// QA problem on the device, and throwing here would leave playback wired but never attempted.
final class DeviceAudioSession: AudioSessioning {
    @discardableResult
    func activatePlayback() -> Bool {
        let session = AVAudioSession.sharedInstance()
        do {
            try session.setCategory(.playback, mode: .default)
            try session.setActive(true)
            return true
        } catch {
            NSLog("[Cratarr audio] audio session activation failed: %@", String(describing: error))
            return false
        }
    }
}

/// A weak box so the reporter's sink can reach the model that does not exist yet when the sink is
/// written (`wire` builds the reporter first, the model second).
private final class WeakBox<T: AnyObject> {
    weak var value: T?
}

// `@unchecked Sendable` on purpose, and honest about the cost: the model's own mutable state
// (`sessionActivated`, `clock`, `page`) is only ever touched from the main thread — the bridge's
// task hops to it — and everything shared (`AudioController`, `PlayerReporter`) is confined by
// the model's own single-entry points. Without the annotation the compiler cannot prove the
// non-Sendable `AudioController` stays put across the bridge hop, and it cannot be made Sendable
// from here.
final class PlaybackModel: ObservableObject, @unchecked Sendable {

    /// The player state owner. Every page `player` message goes through its `handle`.
    let controller: AudioController
    /// The reporter, exposed so the shell can say when the page comes and goes.
    let reporter: PlayerReporter

    private let session: AudioSessioning
    /// The played milliseconds of the current item, off the audio clock. Injected: the real
    /// wiring reads `GaplessAudioOutput.currentPositionMs`, a test answers whatever it wants.
    private let playedMs: () -> Double?
    /// The current item's duration, same split: real wiring from the output, test fixed.
    private let durationMs: () -> Double?
    /// Activated exactly once, before the first play attempt; never re-activated per message.
    private var sessionActivated = false
    /// Where the Now Playing tile's payload goes (S2). nil in a test that does not care, and in an app whose
    /// construction has not attached one yet -- a missing tile is not a crash.
    private(set) var nowPlaying: NowPlayingPublishing?
    /// The session event rules, and the bit of memory they need (`pausedForInterruption`).
    private var sessionPolicy = AudioSessionPolicy()
    /// Held, not just started: a notification observer nobody keeps is one the system forgets.
    private var sessionEvents: DeviceSessionEvents?
    /// The real 1 Hz clock. Optional so tests call `tick()` by hand, no timer at all.
    private var clock: Timer?
    /// The turnstile behind `pendingMessage`: the model is not an actor, and the bridge's tasks are
    /// not main-thread by construction, so the chain's own pointer needs a lock.
    private let turns = NSLock()
    /// The last page message being handled; the next waits for it (see `handlePageJSON`).
    private var pendingMessage: Task<Void, Never>?
    /// P0 — the prefetch's own turn in that chain, kept so a page message can cancel it. The prefetch
    /// used to be one item per turn of the SAME chain a tap queues behind; while one item is a whole
    /// FLAC read a byte at a time, that made a `pause` wait minutes for a download it has nothing to do
    /// with (the owner's 16-track freeze, 2026-12-27). Cancelling the turn stops the fetch at its next
    /// await, and the bytes already written stay on disk as the resume input.
    private var prefetchTurn: Task<Void, Never>?
    /// One prefetch step queued or running at a time: a second arm would put two downloads in the chain.
    private var prefetchQueued = false
    /// Which arm of the prefetch a turn belongs to, so a finished turn only clears its own handle.
    private var prefetchGeneration = 0

    /// The page's web view, as the shell installed it. nil (or no page yet) means a report is
    /// dropped on the floor — there is nobody to read it; the page asks for the truth again on
    /// return and the visibility sync answers then.
    private weak var page: WKWebView?
    /// The app→page queue, handed in by the shell at `pageDidAppear`: the clock's first report
    /// can exist before the page's shim does, and the queue holds it until the page can take it.
    private weak var pageDeliveries: PageDeliveries?

    init(controller: AudioController,
         reporter: PlayerReporter,
         session: AudioSessioning,
         playedMs: @escaping () -> Double?,
         durationMs: @escaping () -> Double?) {
        self.controller = controller
        self.reporter = reporter
        self.session = session
        self.playedMs = playedMs
        self.durationMs = durationMs
        // P3.7: the track boundary takes the model's own turnstile — the same one a page message and
        // the phone's session events take — because the index it moves is state that turn owns. Set
        // here rather than in `wire`, so a model built any way at all hears the schedule's edge (and
        // last, because the closure reaches `self`).
        controller.onItemFinished = { [weak self] epoch, sliceIndex in
            self?.boundary(epoch: epoch, sliceIndex: sliceIndex)
        }
    }

    // MARK: - the real wiring

    /// Builds the whole chain the way the app runs it. `session` is injected so tests never
    /// touch `AVAudioSession`; `sink`, `now`, `playedMs` and `durationMs` are injected likewise.
    /// The output is the model's own, and the clock closures read it — one owner, no second path.
    static func wire(serverBase: URL,
                     storeRoot: URL,
                     session: AudioSessioning,
                     sink: @escaping (String) -> Void,
                     now: @escaping () -> TimeInterval,
                     cookies: CookieProviding? = nil) -> PlaybackModel {
        let output = GaplessAudioOutput()
        // Review round 1 — the clip player is a second node on the SAME engine the queue plays
        // through: that is how two sounds coexist on one output.
        let clipPlayer = AVAudioClipPlayer(engine: output.sharedEngine)
        // S11 — the wind clip is a third node on that engine, over a file that grows.
        let windPlayer = AVWindClipPlayer(engine: output.sharedEngine)
        let box = WeakBox<PlaybackModel>()
        // Two sinks, one report. The model's `deliverToPage` is the real delivery — the same
        // `__cratarrDeliver` call the `hello` reply uses, through `CratarrBridge`'s literal
        // escaping. The `sink` argument is a tap: the app passes a no-op, a test records the
        // reports here to assert the shape the page would receive. Reports produced before the
        // shell has attached a page find `page == nil` and are dropped, not crashed on.
        let reporter = PlayerReporter(now: now, sink: { json in
            sink(json)
            box.value?.deliverToPage(json)
        })
        let fetcher = TrackFetcher(cookies: cookies)
        let controller = AudioController(
            output: output,
            fetcher: fetcher,
            serverBase: serverBase,
            storeRoot: storeRoot,
            reporter: reporter,
            // P3.5: the app is the one place levelling is switched on — every level comes from
            // Cratarr's own answer, and a test that passes no source keeps it off.
            gains: HTTPGainSource(cookies: cookies),
            clipPlayer: clipPlayer,
            // S11 — the wind sounds over the same fetcher (its cookie seam) on its own node.
            windPlayer: windPlayer,
            windFetcher: fetcher)
        // S4 — the controller's non-report messages (the wind's `ramp`, the clip's `at_ms`) ride
        // the same road the reports do: the tap, then the model's `deliverToPage` (same-type
        // access; unset, the emissions die in the controller's guard).
        controller.emitToPage = { json in
            sink(json)
            box.value?.deliverToPage(json)
        }
        let model = PlaybackModel(
            controller: controller,
            reporter: reporter,
            session: session,
            playedMs: { [weak output] in output?.currentPositionMs },
            durationMs: { [weak output] in output?.currentDurationMs() })
        box.value = model
        return model
    }

    /// The app's one instance. Built once per launch from the addresses the shell already uses —
    /// the resolver decides (`Prefs` stored wins, the build setting falls back), and a launch
    /// with no address at all still gets a model: it plays nothing, but a later resolution needs
    /// no rewiring. `Bundle.main.bundleURL` is only ever the "no server configured" placeholder.
    static let shared: PlaybackModel = {
        let resolution = AppAddress.resolve(
            stored: Prefs.preferredAddress(),
            buildSetting: CratarrConfig.serverURL?.absoluteString)
        let base: URL
        switch resolution {
        case .use(let address):
            base = ServerAddress.url(address) ?? CratarrConfig.serverURL ?? Bundle.main.bundleURL
        case .askUser:
            base = CratarrConfig.serverURL ?? Bundle.main.bundleURL
        }
        let root = (try? Store.rootURL()) ?? FileManager.default.temporaryDirectory
        // P2.3: the one sign-in this app has is the page's, in the web view's own cookie store; every request the app
        // makes on its own (a track's bytes, its level, its cover) asks there first.
        let cookies = WebViewCookies()
        let model = wire(serverBase: base, storeRoot: root, session: DeviceAudioSession(),
                         sink: { _ in }, now: { Date().timeIntervalSince1970 }, cookies: cookies)
        // S2: the phone's own edges. Its artwork is fetched from the same server base the page is loaded from, and the
        // transport buttons send the page's own messages.
        model.attachNowPlaying(DeviceNowPlaying(base: base, cookies: cookies))
        model.attach(remoteCommands: DeviceRemoteCommands())
        model.listen(to: DeviceSessionEvents())
        return model
    }()

    // MARK: - the page's side

    /// One message from the bridge. Only `player` messages reach the audio; anything else keeps
    /// the behaviour it already had (the bridge drops or answers it itself). The session is
    /// activated here, before the first play attempt that needs it — not per message, not per view —
    /// and a refusal is retried at the next message instead of being latched as done.
    ///
    /// **One message at a time, in the order they arrived.** `handle` suspends while it fetches a
    /// track, and without this two page messages could interleave: a `queue` still fetching when the
    /// page's `pause` or `stop` runs, and the `queue`'s own `play` afterwards — stopped audio coming
    /// back to life. So each message waits for the one before it (`pendingMessage`); the arrival
    /// order comes from the bridge, which hands them over one at a time as WebKit delivers them.
    func handlePageMessage(_ message: [String: Any]) async {
        guard (message["type"] as? String) == "player" else { return }
        // The chain carries JSON, not the dictionary: a `[String: Any]` is not Sendable, and it must
        // not cross into the task that runs later.
        guard let data = try? JSONSerialization.data(withJSONObject: message),
              let json = String(data: data, encoding: .utf8) else { return }
        await handlePageJSON(json)
    }

    /// The raw bridge body: parsed here, on the model's own turn, so no parsed dictionary crosses
    /// an isolation boundary. Unparseable or non-player bodies are dropped, as before S1.
    func handlePageJSON(_ json: String) async {
        await enqueue { [weak self] in await self?.route(json) }
    }

    /// The turnstile both doors share. The pointer is guarded, the await is not: `withLock` takes and
    /// releases around the hand-over only, so the next turn can queue up while this one still runs.
    /// Nothing inside a turn may call `enqueue` again — it would wait for itself.
    /// The same chain, entered from a synchronous caller (a notification observer): the order is the
    /// caller's order, which for the main queue is the order the phone's events arrived in.
    private func enqueueLater(_ work: @escaping @Sendable () async -> Void) {
        _ = turns.withLock {
            let before = pendingMessage
            pendingMessage = Task {
                await before?.value
                await work()
            }
        }
    }

    /// P0 — stop the prefetch's download so the turn that is about to queue is felt now. Called from the
    /// doors where a person is waiting (a page message, a track edge, an interruption) and NOT from every
    /// `enqueueLater`: the 1 Hz preview advance takes this door too, and a background tick that killed an
    /// in-flight download every second would leave the window empty (review round 1 on #115).
    private func preemptPrefetch() {
        _ = turns.withLock { prefetchTurn?.cancel() }
    }

    /// P0 — the prefetch's turn: one at a time, in the chain, but the only turn a page message is
    /// allowed to cancel. A cancelled step stops where it is; it never re-arms itself, because the
    /// message that cancelled it is the reason to stop.
    private func enqueuePrefetch() {
        _ = turns.withLock {
            guard !prefetchQueued else { return }
            prefetchQueued = true
            prefetchGeneration += 1
            let generation = prefetchGeneration
            let before = pendingMessage
            let task = Task { [weak self] in
                await before?.value
                guard let self else { return }
                // Cleared before the step runs, so a step that arms the next one finds the slot free.
                self.turns.withLock { self.prefetchQueued = false }
                await self.prefetchStep()
                // Cleared after it: a finished turn holds nothing to cancel, and the generation keeps a
                // step that armed its successor from nil-ing the successor's handle (review round 1).
                self.turns.withLock {
                    if self.prefetchGeneration == generation { self.prefetchTurn = nil }
                }
            }
            pendingMessage = task
            prefetchTurn = task
        }
    }

    /// S0 — an OBSERVER of the turnstile, for tests and the shell: returns when the chain has
    /// drained, i.e. when the head stops changing between checks. It never enqueues anything, so it
    /// can never become a second ordering.
    func waitForPendingTurns() async {
        while true {
            let pending: Task<Void, Never>? = turns.withLock { pendingMessage }
            guard let pending else { return }
            await pending.value
            if turns.withLock({ pendingMessage }) == pending { return }
        }
    }

    private func enqueue(_ work: @escaping @Sendable () async -> Void) async {
        let mine: Task<Void, Never>? = turns.withLock {
            // P0 — a tap never waits behind a download: the prefetch's turn is cancelled before the
            // message queues, so the fetch stops at its next await instead of holding the chain.
            prefetchTurn?.cancel()
            let before = pendingMessage
            let task = Task {
                await before?.value
                await work()
            }
            pendingMessage = task
            return task
        }
        await mine?.value
    }

    /// The body of one turn: the message, once the one before it has finished.
    private func route(_ json: String) async {
        guard let data = json.data(using: .utf8),
              let message = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              (message["type"] as? String) == "player" else { return }
        await apply(message)
    }

    /// One player message, already inside a turn: the session if it is not active yet, the state
    /// machine, and the tile — after the state, never during it.
    private func apply(_ message: [String: Any]) async {
        // Only an op that can START sound needs the session. `pause` and `stop` never do — and the
        // stop that follows a `.mediaServicesReset` must not re-activate the session the reset just
        // invalidated, which would latch `sessionActivated` again and make the next play skip it.
        let starts = (message["op"] as? String).map { $0 != "pause" && $0 != "stop" } ?? false
        if starts, !sessionActivated, session.activatePlayback() {
            sessionActivated = true
        }
        // The clock, taken BEFORE the op moves the state: these ops end the sound or read the position
        // they are given, and a pause that reports 0 ms is the page drawing 0:00 over a track held at
        // 0:12. `previous` needs it too: its three-second rule decides restart-versus-back from it.
        switch message["op"] as? String {
        case "pause", "toggle", "previous", "wind": controller.rememberPosition(playedMs())
        default: break
        }
        await controller.handle(message)
        publishNowPlaying()
        prefetchTheRest()
    }

    // MARK: - the prefetch: one item per turn, so a page message interleaves

    /// S0 — the tail of the standing queue is fetched one item per TURN, not in one go: each step
    /// is its own turn of the turnstile, so a page `pause`, `stop` or new `queue` that arrives
    /// between two steps is applied between them instead of behind the whole queue.
    ///
    /// P0 — and that turn is CANCELLABLE by a page message (`enqueue`/`enqueueLater` cancel it), because
    /// one step is a whole file: waiting for one is minutes on a FLAC read a byte at a time, which is
    /// the owner's 16-track freeze. The window that bounds the tail lives in `nextToPrefetch()`.
    private func prefetchTheRest() {
        // A cheap ask stays cheap: a held queue does not fill and a covered tail owes nothing,
        // so neither of them enqueues a turn that would only return. Review round 3 — a
        // standing wind holds the schedule: nothing is appended behind the hold.
        guard controller.state.wind == nil,
              !controller.state.paused, controller.nextToPrefetch() != nil else { return }
        enqueuePrefetch()
    }

    /// One prefetch step. Cheap when there is nothing to do: a held queue does not fill the phone,
    /// and a queue whose tail is handled stops asking.
    private func prefetchStep() async {
        // P0 — a cancelled step is a step whose reason is gone (a tap arrived). It does not re-arm:
        // another download in front of the next tap is the defect this cancels.
        guard !Task.isCancelled else { return }
        guard controller.state.wind == nil else { return }
        guard !controller.state.paused else { return }
        guard let index = controller.nextToPrefetch() else { return }
        _ = await controller.prefetch(index)
        guard !Task.isCancelled else { return }
        prefetchTheRest()
    }

    /// The shell's view appeared (the page loaded). Reporting switches on, and the page gets the
    /// current truth immediately — the reporter's visibility sync, not a tick a second later.
    func pageDidAppear(in webView: WKWebView, deliveries: PageDeliveries?) {
        page = webView
        pageDeliveries = deliveries
        reporter.isVisible = true
    }

    /// The page went away. Reporting stops; the model keeps playing.
    func pageDidDisappear() {
        page = nil
        pageDeliveries = nil
        reporter.isVisible = false
    }

    // MARK: - the phone's own edges (S2)

    /// The lock screen, Control Center and the car. Attached by the app's construction; a test attaches a recorder.
    func attachNowPlaying(_ publisher: NowPlayingPublishing) {
        nowPlaying = publisher
        publishNowPlaying()
    }

    /// The transport buttons. Each one sends the page's own player message, so the lock screen drives the same state
    /// machine the page drives — there is no second path into the audio.
    func attach(remoteCommands installer: RemoteCommandInstalling) {
        installer.install { [weak self] json in
            // The same door the bridge's bodies come through: parsed on the model's own task, never carried across it.
            await self?.handlePageJSON(json)
        }
    }

    /// Interruptions, route changes and a reset session. Started once per launch, and the observer is kept.
    func listen(to events: DeviceSessionEvents) {
        sessionEvents = events
        // The observer runs on the main queue and cannot await: it decides on the spot and applies it on a task, which
        // is the same shape the bridge uses for a page message.
        events.start { [weak self] event in
            self?.sessionEvent(event)
        }
    }

    /// The synchronous door the notification observers use. The decision is taken here (the policy's memory lives on
    /// the model), the op is applied on its own task.
    func sessionEvent(_ event: AudioSessionEvent) {
        // Both captured values are `Sendable` (the model is `@unchecked Sendable`, the event is a value); binding the
        // model to a local keeps the closure's capture list to exactly those two and off the method's own region.
        let model = self
        // P0 — an interruption is felt like a tap: the prefetch's download is cancelled, not waited for.
        preemptPrefetch()
        // Queued here, in this call's order — not a task per event, and the decision is taken inside
        // the turn, against the state that the turn before it left (`AudioSessionPolicy` reads it).
        enqueueLater { [model] in await model.apply(event) }
    }

    /// One phone event, turned into the page's own op by `AudioSessionPolicy` (which decides, and
    /// remembers why) — in the SAME turn as a page message, because the policy reads the state and
    /// remembers it between events: a `queue` still fetching, then an interruption beginning and
    /// ending back to back, is exactly the pair that overtakes itself when the two are separate tasks.
    func handleSessionEvent(_ event: AudioSessionEvent) async {
        await enqueue { [weak self] in await self?.apply(event) }
    }

    /// The body of one phone event's turn.
    private func apply(_ event: AudioSessionEvent) async {
        // A reset session is gone: the next play has to activate a fresh one, so the latch goes with
        // it (AudioSessionEvents.swift's own words: "the page's next play starts a fresh session").
        if case .mediaServicesReset = event {
            sessionActivated = false
        }
        guard let action = sessionPolicy.decide(event, state: controller.state) else { return }
        switch action {
        case .pause: await apply(["type": "player", "op": "pause"] as [String: Any])
        case .resume: await apply(["type": "player", "op": "play"] as [String: Any])
        case .stop: await apply(["type": "player", "op": "stop"] as [String: Any])
        }
    }

    /// P3.7 — the schedule announced a boundary. It arrives on the node's render thread, so it takes
    /// a turn like a page message: the index moves here, the level is decided for the new track inside
    /// the controller's turn, and the tile follows — an index the system cannot extrapolate.
    private func boundary(epoch: UInt64, sliceIndex: Int) {
        // P0 — the next track is what the prefetch is for: a track edge cancels the download in flight
        // (its partial file is the resume input) so the index moves and the window refills now.
        preemptPrefetch()
        enqueueLater { [weak self] in
            await self?.controller.finish(epoch: epoch, sliceIndex: sliceIndex)
            self?.publishNowPlaying()
            self?.prefetchTheRest()
        }
    }

    /// The tile's payload, from the state and the same clock the report reads. Nothing playing clears the tile.
    private func publishNowPlaying() {
        // Recorded even when there is no tile to show: the next tick must compare against what the
        // last turn would have published, not against a stale key from an earlier launch.
        publishedTile = TileKey(index: controller.state.index,
                                paused: controller.state.paused,
                                durationMs: durationMs())
        guard let nowPlaying else { return }
        // S11 — the tile reads the same rule the tick reports by: the held frame is not the
        // truth while a wind stands, the state's own position is.
        let windStands = controller.state.wind != nil
        nowPlaying.show(NowPlaying.item(for: controller.state,
                                        playedMs: windStands ? nil : playedMs(),
                                        durationMs: durationMs()))
    }

    /// A report goes to the page through the delivery queue — the same road every app→page
    /// report takes now, so one made before the page's shim exists is held, not thrown away.
    /// The web view and the queue are main-actor territory, so the script is built and run
    /// there, wherever the audio's task happens to be.
    private func deliverToPage(_ json: String) {
        guard let webView = page else { return }
        DispatchQueue.main.async { [weak self, weak webView] in
            MainActor.assumeIsolated {
                // The page may have gone between queueing this and running it: a report for a view
                // that is no longer the model's page is dropped, not delivered to a dismantled one.
                guard let self, let webView, self.page === webView else { return }
                self.pageDeliveries?.deliver(json)
            }
        }
    }

    // MARK: - the tick: position from the audio clock, never from wall time

    /// The state a tick reports: the position replaced by what the audio clock says the current item has
    /// played — ONLY when playing. A paused state keeps its position (a held file has
    /// not advanced), and an empty queue has no clock to ask. Pure, so tests assert it directly.
    ///
    /// The rule itself lives on `PlayerState` (`withPosition`), because the lock screen reads it too: two copies of
    /// "where are we" would be two answers, and the tile and the page would drift apart by a second.
    static func tickState(_ state: PlayerState, playedMs: Double?) -> PlayerState {
        state.withPosition(playedMs: playedMs)
    }

    /// One tick of the 1 Hz clock. The timer calls this; a test calls it by hand.
    ///
    /// The page gets its report every second — that is the protocol and the page needs it. The TILE
    /// does not: the system extrapolates the position itself from the rate it was given ("it isn't
    /// necessary to update this property frequently", Apple), so republishing the whole payload once
    /// a second rewrote it for a number the lock screen never needed. It is published when something
    /// the system CANNOT extrapolate changed — the item, the pause state, the duration — and after
    /// every turn of its own (a seek, a pause from the page, a boundary).
    func tick() {
        let played = playedMs()
        // The clock is the state's, not the report's alone: the next reader of `state` (a pause, a
        // `previous`, the tile) must see where the item actually is.
        controller.rememberPosition(played)
        // S4 — a standing preview stretch walks its playhead one tick's worth; the `at_ms` (and
        // the end's null) go to the page through `emitToPage` (DCK-2).
        if controller.state.preview != nil {
            // Review round 1 — through the turnstile, not a free Task: `advancePreview` mutates the
            // controller's state and its hold, so it must serialize with `handle(_:)` like every
            // other turn, and the stretch is re-checked INSIDE the turn (a no-red shape: a
            // concurrency fix has no runtime red).
            enqueueLater { [weak self] in
                guard let self, self.controller.state.preview != nil else { return }
                self.controller.advancePreview(byMs: 1000)
            }
        }
        // S11 — while a wind stands the audio clock is the HOLD's clock (the queue player is
        // paused under it), so the tick must not hand the reporter the held frame: the state's
        // own position, which `rememberPosition` set at the wind's speed, is the truth to report.
        let windStands = controller.state.wind != nil
        reporter.tick(state: Self.tickState(controller.state, playedMs: windStands ? nil : played),
                      durationMs: durationMs())
        publishNowPlayingIfChanged()
    }

    /// What the tile says that the system cannot work out for itself. The position is deliberately
    /// absent: it moves every second by design, and a seek arrives as a turn (which publishes).
    private struct TileKey: Equatable {
        let index: Int
        let paused: Bool
        let durationMs: Double?
    }

    /// The key last published, so a tick can tell a real change from the clock moving.
    private var publishedTile: TileKey?

    private func publishNowPlayingIfChanged() {
        let key = TileKey(index: controller.state.index,
                          paused: controller.state.paused,
                          durationMs: durationMs())
        guard key != publishedTile else { return }
        publishNowPlaying()
    }

    /// Starts the real 1 Hz timer on the main run loop. Idempotent: the shell may call it on
    /// every view creation and the clock exists once per launch. The timer fires on the run loop
    /// it is added to — the main one — so `tick` runs on the main thread, like every touch of the
    /// model's own state.
    func startClock() {
        guard clock == nil else { return }
        let timer = Timer(timeInterval: 1.0, repeats: true) { [weak self] _ in
            self?.tick()
        }
        RunLoop.main.add(timer, forMode: .common)
        clock = timer
    }
}
