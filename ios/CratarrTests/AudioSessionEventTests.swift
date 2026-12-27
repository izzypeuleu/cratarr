// S2 (P4.2) — the phone's own interruptions, as the documented state changes rather than as a hope about iOS.
//
// A simulated phone call is still the owner's QA row (ios/QA.md), so what is proven here is the decision layer and the
// model's use of it: what each event does to a playing player, a paused one, and one the user paused themselves.
// House rules: never throw, never XCTUnwrap, never force-unwrap — a trap stalls the suite instead of failing it.

import AVFoundation
import XCTest

@testable import Cratarr

final class AudioSessionEventTests: XCTestCase {

    private final class FakeOutput: AudioOutput {
        private(set) var level: Double = 1
        func setLevel(_ factor: Double) { level = factor }
        func play(urls: [URL]) -> String? { return nil }
        func append(urls: [URL]) -> String? { return nil }
        func stop() {}
        func pause() {}
        func resume() -> Bool { return false }
        @discardableResult func seek(toMs: Double) -> Bool { return true }
        func currentDurationMs() -> Double? { return 500.0 }
    }

    private final class FakeSession: AudioSessioning {
        private(set) var activations = 0
        @discardableResult func activatePlayback() -> Bool { activations += 1; return true }
    }

    private func makeTempDir() -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("app.cratarr.ios.tests.session." + UUID().uuidString, isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    /// A model with its track already stored: the queue op schedules it without a network.
    private func makeModel(session: FakeSession = FakeSession()) -> (model: PlaybackModel, session: FakeSession, root: URL) {
        let root = makeTempDir()
        if let url = Store.fileURL(root: root, source: "src", id: "a") {
            try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(),
                                                     withIntermediateDirectories: true)
            FileManager.default.createFile(atPath: url.path, contents: Data([0, 0, 0, 0]))
            // D5: the seed models a finished download, so it records its total (4 bytes).
            try? Store.recordComplete(root: root, source: "src", id: "a", total: 4)
        }
        let reporter = PlayerReporter(now: { 0 }, sink: { _ in })
        let base = URL(string: "http://127.0.0.1:9") ?? URL(fileURLWithPath: "/dev/null")
        let controller = AudioController(output: FakeOutput(), fetcher: TrackFetcher(), serverBase: base,
                                         storeRoot: root, reporter: reporter)
        let model = PlaybackModel(controller: controller, reporter: reporter, session: session,
                                  playedMs: { 1_000.0 }, durationMs: { 500.0 })
        return (model, session, root)
    }

    private func queueMessage() -> [String: Any] {
        ["type": "player", "op": "queue", "play": true,
         "tracks": [["source": "src", "id": "a", "name": "Aurora"]]]
    }

    // MARK: - the policy, on its own

    func testInterruptionPausesAPlayingPlayerAndResumesOnlyWhenTheSystemSaysSo() {
        var policy = AudioSessionPolicy()
        let playing = PlayerState(queue: [PlayerTrack(source: "s", id: "i")], index: 0, paused: false)
        XCTAssertEqual(policy.decide(.interruptionBegan, state: playing), .pause, "a call pauses the music")
        XCTAssertTrue(policy.pausedForInterruption, "and the pause is ours to undo")

        XCTAssertNil(policy.decide(.interruptionEnded(shouldResume: false), state: playing.pausedState()),
                     "a call that ends without shouldResume stays paused")
        XCTAssertFalse(policy.pausedForInterruption, "… and the memory is spent, not kept")
    }

    func testInterruptionEndResumesWhenThePauseWasOurs() {
        var policy = AudioSessionPolicy()
        let playing = PlayerState(queue: [PlayerTrack(source: "s", id: "i")], index: 0, paused: false)
        _ = policy.decide(.interruptionBegan, state: playing)
        XCTAssertEqual(policy.decide(.interruptionEnded(shouldResume: true), state: playing.pausedState()),
                       .resume, "shouldResume over a pause we made resumes")
    }

    func testInterruptionNeverResumesWhatTheUserPaused() {
        var policy = AudioSessionPolicy()
        let paused = PlayerState(queue: [PlayerTrack(source: "s", id: "i")], index: 0, paused: true)
        XCTAssertNil(policy.decide(.interruptionBegan, state: paused), "a pause that is already there is not ours")
        XCTAssertNil(policy.decide(.interruptionEnded(shouldResume: true), state: paused),
                     "and its end must not start music the user stopped")
    }

    func testOutputDisappearingPausesAndNeverResumes() {
        var policy = AudioSessionPolicy()
        let playing = PlayerState(queue: [PlayerTrack(source: "s", id: "i")], index: 0, paused: false)
        XCTAssertEqual(policy.decide(.outputBecameUnavailable, state: playing), .pause,
                       "headphones out: pause, the sound is now going into the room")
        XCTAssertNil(policy.decide(.interruptionEnded(shouldResume: true), state: playing.pausedState()),
                     "nothing later resumes it by itself")
    }

    func testMediaServicesResetStopsRatherThanClaimingToPlay() {
        var policy = AudioSessionPolicy()
        let playing = PlayerState(queue: [PlayerTrack(source: "s", id: "i")], index: 0, paused: false)
        _ = policy.decide(.interruptionBegan, state: playing)
        XCTAssertEqual(policy.decide(.mediaServicesReset, state: playing), .stop,
                       "a reset session keeps no audio: stop, do not claim to play")
        XCTAssertFalse(policy.pausedForInterruption, "and it clears the interruption memory")
    }

    // MARK: - through the model

    func testAPhoneCallPausesAndResumesTheRealState() async {
        let rig = makeModel()
        defer { try? FileManager.default.removeItem(at: rig.root) }
        await rig.model.handlePageMessage(queueMessage())
        XCTAssertFalse(rig.model.controller.state.paused, "playing")

        await rig.model.handleSessionEvent(.interruptionBegan)
        XCTAssertTrue(rig.model.controller.state.paused, "the call paused it")

        await rig.model.handleSessionEvent(.interruptionEnded(shouldResume: true))
        XCTAssertFalse(rig.model.controller.state.paused, "the call ended, and the pause was ours: playing again")
    }

    func testUnpluggingTheHeadphonesPausesTheRealState() async {
        let rig = makeModel()
        defer { try? FileManager.default.removeItem(at: rig.root) }
        await rig.model.handlePageMessage(queueMessage())
        await rig.model.handleSessionEvent(.outputBecameUnavailable)
        XCTAssertTrue(rig.model.controller.state.paused, "the route went away, so the music stops")
    }

    func testAResetSessionStopsAndReportsAnEmptyQueue() async {
        let rig = makeModel()
        defer { try? FileManager.default.removeItem(at: rig.root) }
        await rig.model.handlePageMessage(queueMessage())
        XCTAssertEqual(rig.session.activations, 1, "the first play activates the session once")

        await rig.model.handleSessionEvent(.mediaServicesReset)
        // The reset's own stop must not activate anything: the session it invalidated is gone, and
        // re-latching here is how the next play would skip activation entirely.
        XCTAssertEqual(rig.session.activations, 1, "a reset does not activate a session on its stop")

        let state = rig.model.controller.state
        XCTAssertTrue(state.queue.isEmpty, "the page's stop clears the queue, as its own stop does")
        XCTAssertEqual(state.index, -1, "and nothing plays")

        // A reset session is gone: the next play has to activate a fresh one, which is what
        // AudioSessionEvents.swift promises. Without the latch being cleared it never asks again.
        await rig.model.handlePageMessage(queueMessage())
        XCTAssertEqual(rig.session.activations, 2, "the play after a reset activates a fresh session")
    }

    /// The phone's events take their turn. `AudioSessionPolicy` decides from the state the turn
    /// before it left, and remembers the answer: an interruption that begins and ends back to back
    /// must pause and then resume, not both decisions read the same pre-pause state — which left the
    /// audio paused forever (`interruptionEnded` deciding "we never paused it" and dropping the resume).
    func testAnInterruptionBeginningAndEndingBackToBackResumesRatherThanStickingPaused() async {
        let rig = makeModel()
        defer { try? FileManager.default.removeItem(at: rig.root) }
        await rig.model.handlePageMessage(queueMessage())
        XCTAssertFalse(rig.model.controller.state.paused, "playing before the call")

        // The synchronous door is the one the notification observer uses; both events are queued in
        // this order, and the decisions are taken inside each turn.
        rig.model.sessionEvent(.interruptionBegan)
        rig.model.sessionEvent(.interruptionEnded(shouldResume: true))
        // Drain: a message behind them waits for both, so when it returns the chain is empty. A seek
        // is the neutral one — it moves the position and leaves the play state exactly as it is.
        await rig.model.handlePageMessage(["type": "player", "op": "seek", "positionMs": 0.0])

        XCTAssertFalse(rig.model.controller.state.paused,
                       "the system's resume was applied, not dropped against a stale state")
    }
}

private extension PlayerState {
    /// The state after the pause the policy just asked for. The ops' own answer, not a copy of their logic: a policy
    /// test that hand-rolled `pausedState` would prove nothing about what the player then is.
    func pausedState() -> PlayerState {
        var after = self
        _ = PlayerOps.apply(["type": "player", "op": "pause"], to: &after)
        return after
    }
}
