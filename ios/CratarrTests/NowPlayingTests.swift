// S2 (P4.1) — the Now Playing payload and the transport buttons, proven without a lock screen.
//
// The tile itself is a device measurement (P0.8, the owner's), so what is proven here is everything that decides what
// it says: which item, which position, which fields, and what each button turns into. House rules (see
// PlaybackWiringTests): never throw, never XCTUnwrap, never force-unwrap in a test body — a trap stalls
// CoreSymbolication for ten minutes instead of printing a line.

import AVFoundation
import XCTest

@testable import Cratarr

final class NowPlayingTests: XCTestCase {

    /// The artwork crash, as a test CI can run: MediaPlayer asks for the picture on its own queue, so the handler must
    /// be callable from one. A one-pixel PNG is enough — what is under test is the handler's isolation, not the picture.
    ///
    /// Red on the code before it: a handler that inherits the main actor traps here, and the trap kills the test
    /// process (`dispatch_assert_queue` → `_swift_task_checkIsolatedSwift`), which is exactly what the app did.
    func testTheArtworkHandlerCanBeAskedForThePictureOffTheMainThread() async {
        guard let png = Data(base64Encoded: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8"
                                        + "z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="),
              let image = UIImage(data: png) else {
            XCTFail("the test's own one-pixel PNG did not decode")
            return
        }
        let artwork = NowPlayingArtwork.make(image: image)
        let drawn = await Task.detached { artwork.image(at: CGSize(width: 8, height: 8)) }.value
        // The handler answers with the image it was given (the box does the sizing), so "answered" is the claim.
        XCTAssertNotNil(drawn, "the handler answered off the main thread")
    }


    // MARK: - doubles

    /// Records what the tile was told, including the "nothing plays" moment.
    private final class RecordingPublisher: NowPlayingPublishing {
        private(set) var items: [NowPlayingItem?] = []
        var last: NowPlayingItem? { items.last ?? nil }
        var lastWasCleared: Bool { items.last.map { $0 == nil } ?? false }
        func show(_ item: NowPlayingItem?) { items.append(item) }
    }

    /// The audio output: no engine, a fixed length, and it answers `play` with success.
    private final class FakeOutput: AudioOutput {
        /// The item that plays now, by the schedule's own index — moved by the boundary, like the
        /// real output's. `durationMs` answers that item, never the first one forever.
        var durations: [Int: Double?] = [0: 500.0]
        private var cursor = 0
        var durationMs: Double? {
            get { durations[cursor] ?? nil }
            set { durations[cursor] = newValue }
        }
        /// P3.7: the boundary a test fires, and every index it moved the output to.
        var onItemFinished: ((UInt64, Int) -> Void)?
        func acceptsBoundary(epoch: UInt64) -> Bool { true }
        private(set) var movedTo: [Int] = []
        func movedToItem(_ index: Int) {
            movedTo.append(index)
            cursor = index
        }
        private(set) var level: Double = 1
        func setLevel(_ factor: Double) { level = factor }
        func play(urls: [URL]) -> String? { return nil }
        func append(urls: [URL]) -> String? { return nil }
        func stop() {}
        func pause() {}
        func resume() -> Bool { return false }
        @discardableResult func seek(toMs: Double) -> Bool { return true }
        func currentDurationMs() -> Double? { return durationMs }
    }

    /// Captures the closure the transport buttons would call. It takes the JSON a button sends, as the real one does.
    private final class FakeRemoteCommands: RemoteCommandInstalling {
        private(set) var send: ((String) async -> Void)?
        func install(send: @escaping @Sendable (String) async -> Void) {
            self.send = { json in await send(json) }
        }
    }

    private final class FakeSession: AudioSessioning {
        @discardableResult func activatePlayback() -> Bool { return true }
    }

    private func makeTempDir(_ name: String) -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("app.cratarr.ios.tests.nowplaying." + name + "." + UUID().uuidString,
                                    isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    // MARK: - the rig

    /// A model whose track is already in the Store, so no fetch happens: the file's presence is the fetcher's own
    /// "already stored" answer, and nothing here needs a server.
    /// The audio clock's answer, moved by a test: the tile must follow state, not this number.
    private final class ClockBox { var ms: Double = 4_321.0 }

    private func makeRig()
        -> (model: PlaybackModel, publisher: RecordingPublisher, output: FakeOutput, clock: ClockBox, root: URL) {
        let root = makeTempDir("store")
        if let url = Store.fileURL(root: root, source: "src", id: "a") {
            try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(),
                                                     withIntermediateDirectories: true)
            FileManager.default.createFile(atPath: url.path, contents: Data([0, 0, 0, 0]))
            // D5: the seed models a finished download, so it records its total (4 bytes).
            try? Store.recordComplete(root: root, source: "src", id: "a", total: 4)
        }
        let output = FakeOutput()
        let reporter = PlayerReporter(now: { 0 }, sink: { _ in })
        let base = URL(string: "http://127.0.0.1:9") ?? URL(fileURLWithPath: "/dev/null")
        let controller = AudioController(output: output, fetcher: TrackFetcher(), serverBase: base,
                                         storeRoot: root, reporter: reporter)
        let clock = ClockBox()
        let model = PlaybackModel(controller: controller, reporter: reporter, session: FakeSession(),
                                  playedMs: { clock.ms }, durationMs: { output.durationMs })
        let publisher = RecordingPublisher()
        model.attachNowPlaying(publisher)
        return (model, publisher, output, clock, root)
    }

    /// A queue message with the names the page actually sends (its LocalTracks).
    private func queueMessage() -> [String: Any] {
        ["type": "player", "op": "queue", "play": true, "tracks": [[
            "source": "src", "id": "a", "name": "Aurora", "artist": "Nils", "album": "North",
            "album_id": "42", "duration_secs": 214.0,
        ]]]
    }

    // MARK: - a0. the tile is published on a change, not on the clock

    /// Five ticks that only move the position publish nothing: the system extrapolates the position
    /// from the rate it was given, so republishing the whole payload once a second rewrote it for a
    /// number the lock screen never needed.
    func testFiveTicksThatOnlyMoveThePositionDoNotRepublishTheTile() async {
        let rig = makeRig()
        defer { try? FileManager.default.removeItem(at: rig.root) }
        await rig.model.handlePageMessage(queueMessage())
        let published = rig.publisher.items.count

        for step in 1...5 {
            rig.clock.ms = 4_321.0 + Double(step) * 1_000.0
            rig.model.tick()
        }

        XCTAssertEqual(rig.publisher.items.count, published,
                       "a moving position is not a change the tile has to be told about")
    }

    /// The changes the system cannot extrapolate still publish: a pause, a seek and a new item.
    func testAPauseASeekAndANewItemEachPublishTheTile() async {
        let rig = makeRig()
        defer { try? FileManager.default.removeItem(at: rig.root) }
        await rig.model.handlePageMessage(queueMessage())
        let afterQueue = rig.publisher.items.count

        await rig.model.handlePageMessage(["type": "player", "op": "pause"])
        XCTAssertEqual(rig.publisher.items.count, afterQueue + 1, "a pause publishes")

        await rig.model.handlePageMessage(["type": "player", "op": "seek", "positionMs": 60_000.0])
        XCTAssertEqual(rig.publisher.items.count, afterQueue + 2, "a seek publishes")

        await rig.model.handlePageMessage(queueMessage())
        XCTAssertEqual(rig.publisher.items.count, afterQueue + 3, "a new item publishes")
    }

    /// The boundary names the item that plays now: the index moved, which the system cannot
    /// extrapolate — so it publishes, and the tile follows the sound instead of staying on track 1.
    func testTheTileNamesTheSecondItemAfterTheBoundary() async {
        let rig = makeRig()
        defer { try? FileManager.default.removeItem(at: rig.root) }
        if let url = Store.fileURL(root: rig.root, source: "src", id: "b") {
            try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(),
                                                     withIntermediateDirectories: true)
            FileManager.default.createFile(atPath: url.path, contents: Data([0, 0, 0, 0]))
            // D5: the seed models a finished download, so it records its total (4 bytes).
            try? Store.recordComplete(root: rig.root, source: "src", id: "b", total: 4)
        }
        rig.output.durations = [0: 214_000.0, 1: 180_000.0]
        let two = ["type": "player", "op": "queue", "play": true, "tracks": [
            ["source": "src", "id": "a", "name": "Aurora", "artist": "Nils", "album": "North",
             "album_id": "42", "duration_secs": 214.0],
            ["source": "src", "id": "b", "name": "Bergen", "artist": "Nils", "album": "North",
             "album_id": "42", "duration_secs": 180.0],
        ]] as [String: Any]
        await rig.model.handlePageMessage(two)
        XCTAssertEqual(rig.publisher.last?.title, "Aurora", "the first item is what plays")

        rig.model.controller.onItemFinished?(0, 0)
        // Drain the boundary's turn: a seek behind it waits for it, and its own publish comes after.
        await rig.model.handlePageMessage(["type": "player", "op": "seek", "positionMs": 1_000.0])

        XCTAssertEqual(rig.publisher.last?.title, "Bergen", "the tile named the item that plays now")
        XCTAssertEqual(rig.output.movedTo, [1], "and the output's own index moved with the state")
    }

    // MARK: - a. the payload

    /// The tile names the playing track from what the page sent, and takes its position from the audio clock.
    func testTileNamesTheTrackAndReadsTheClock() async {
        let rig = makeRig()
        defer { try? FileManager.default.removeItem(at: rig.root) }
        await rig.model.handlePageMessage(queueMessage())

        guard let item = rig.publisher.last else { XCTFail("the tile was never told anything"); return }
        XCTAssertEqual(item.title, "Aurora", "the title is the page's name for the track")
        XCTAssertEqual(item.artist, "Nils", "artist")
        XCTAssertEqual(item.album, "North", "album")
        XCTAssertEqual(item.coverSource, "src", "the cover is asked for by the track's identity")
        XCTAssertEqual(item.coverID, "a", "… and its id")
        XCTAssertEqual(item.positionMs, 4_321.0, accuracy: 0.001, "playing: the audio clock's answer")
        XCTAssertEqual(item.durationMs, 500.0, "the file the output opened beats the list's estimate")
        XCTAssertFalse(item.isPaused, "queue with play: true is playing")
    }

    /// A paused player keeps its position on the tile: the clock may say anything, a held file has not advanced.
    func testPausedTileKeepsTheStatesPosition() async {
        let rig = makeRig()
        defer { try? FileManager.default.removeItem(at: rig.root) }
        await rig.model.handlePageMessage(queueMessage())
        await rig.model.handlePageMessage(["type": "player", "op": "pause"])

        guard let item = rig.publisher.last else { XCTFail("the tile was never told anything"); return }
        XCTAssertTrue(item.isPaused, "paused")
        // The tile shows the place the pause holds (the clock's 4 321 ms), not 0 — the same number the
        // page is told, so the lock screen and the page cannot disagree about where a held track stands.
        XCTAssertEqual(item.positionMs, 4_321.0, accuracy: 0.001, "a paused tile keeps the held position")
    }

    /// Nothing playing takes the tile away rather than leaving the last track on it.
    func testStopClearsTheTile() async {
        let rig = makeRig()
        defer { try? FileManager.default.removeItem(at: rig.root) }
        await rig.model.handlePageMessage(queueMessage())
        await rig.model.handlePageMessage(["type": "player", "op": "stop"])

        XCTAssertTrue(rig.publisher.lastWasCleared, "a stop publishes nil, and the tile goes")
        XCTAssertNil(NowPlaying.item(for: rig.model.controller.state, playedMs: 1, durationMs: 1),
                     "no index, no item")
    }

    /// A track with no length anywhere shows no length, and one with no name is called by its identity — never
    /// marked as 0:00 or left blank.
    func testUnknownLengthAndUnknownNameStayHonest() async {
        let rig = makeRig()
        defer { try? FileManager.default.removeItem(at: rig.root) }
        rig.output.durationMs = nil
        await rig.model.handlePageMessage(["type": "player", "op": "queue", "play": true,
                                           "tracks": [["source": "src", "id": "a"]]])

        guard let item = rig.publisher.last else { XCTFail("the tile was never told anything"); return }
        XCTAssertNil(item.durationMs, "no length known, no length shown")
        XCTAssertEqual(item.title, "src/a", "an unnamed track is called by the identity it has")
        XCTAssertNil(item.artist, "no artist, no artist line")
    }

    /// The parser keeps the names the page sent, and refuses a non-finite or non-positive length rather than
    /// carrying a NaN into a dictionary (JSONSerialization aborts the process on one).
    func testQueueParsingKeepsNamesAndSanitisesTheLength() {
        var state = PlayerState()
        _ = PlayerOps.apply(["type": "player", "op": "queue", "play": true, "tracks": [[
            "source": "src", "id": "a", "name": "Aurora", "duration_secs": 0,
        ]]], to: &state)
        guard let track = state.queue.first else { XCTFail("the queue is empty"); return }
        XCTAssertEqual(track.name, "Aurora", "the name travelled")
        XCTAssertNil(track.durationMs, "a zero length is 'not known', not 0 ms")
    }

    // MARK: - b. the transport buttons

    /// Each button is the page's own message: a toggle flips the state machine, a seek moves the position, a next
    /// advances the index. Nothing here is a second path into the audio.
    func testTransportButtonsSendThePagesOwnMessages() async {
        let rig = makeRig()
        defer { try? FileManager.default.removeItem(at: rig.root) }
        let remote = FakeRemoteCommands()
        rig.model.attach(remoteCommands: remote)
        guard let send = remote.send else { XCTFail("the transport commands were never installed"); return }

        await rig.model.handlePageMessage(queueMessage())
        XCTAssertFalse(rig.model.controller.state.paused, "playing before the button")

        // Exactly the strings DeviceRemoteCommands builds: the page's own fields, and nothing else.
        await send("{\"type\":\"player\",\"op\":\"toggle\"}")
        XCTAssertTrue(rig.model.controller.state.paused, "the headphones' button paused the player")

        await send("{\"type\":\"player\",\"op\":\"toggle\"}")
        XCTAssertFalse(rig.model.controller.state.paused, "and again resumed it")

        await send("{\"type\":\"player\",\"op\":\"seek\",\"positionMs\":1500.0}")
        XCTAssertEqual(rig.model.controller.state.positionMs, 1_500.0, accuracy: 0.001,
                       "the tile's scrubber moved the position")
    }
}
