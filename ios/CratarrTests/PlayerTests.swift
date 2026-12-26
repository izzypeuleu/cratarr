import XCTest

@testable import Cratarr

/// P3.1 — the twelve player ops as pure state moves: one case per op asserting the effect and the state after, the
/// interactions (remove of the playing item, next at the end, previous near the start, move of the playing item),
/// and the one real fixture (`protocol/fixtures/page-to-app/player.json`, a seek) decoded from disk and applied.
///
/// House rules for this target (see BridgeTests.swift): never `throw` from a test body and never `XCTUnwrap` — a
/// thrown error here hangs CoreSymbolication for 10+ minutes — so every failure path is
/// `guard ... else { print; XCTFail; return }`.
final class PlayerTests: XCTestCase {

    private func fail(_ what: String) {
        print("PlayerTests FAIL: \(what)")
        XCTFail(what)
    }

    /// A queue of three tracks, playing the second, 10 s in, playing.
    private func playing() -> PlayerState {
        PlayerState(
            queue: [
                PlayerTrack(source: "server1", id: "t1"),
                PlayerTrack(source: "server1", id: "t2"),
                PlayerTrack(source: "server1", id: "t3"),
            ],
            index: 1,
            positionMs: 10_000,
            paused: false
        )
    }

    private func apply(_ op: String, _ extra: [String: Any] = [:], to initial: PlayerState) -> (PlayerEffect, PlayerState) {
        var state = initial
        var m: [String: Any] = ["type": "player", "op": op]
        for (k, v) in extra { m[k] = v }
        let effect = PlayerOps.apply(m, to: &state)
        return (effect, state)
    }

    private func tracks(_ ids: String...) -> [[String: Any]] {
        ids.map { ["source": "server1", "id": $0] }
    }

    // MARK: - queue (the page's op, Android's play)

    func testQueueReplacesTheQueueAndStartsAtTheIndexGiven() {
        let (effect, s) = apply("queue", ["tracks": tracks("a", "b", "c"), "index": 2, "positionMs": 500], to: playing())
        guard effect == .queued(count: 3, index: 2) else { fail("queue effect: \(effect)"); return }
        guard s.queue.map(\.id) == ["a", "b", "c"], s.index == 2, s.positionMs == 500 else {
            fail("queue state: \(s)"); return
        }
        guard s.paused == false else { fail("queue without play:false must play (commands.ts: paused = !play ?? true)"); return }
    }

    func testQueueWithPlayFalseLoadsPausedAndIndexClamps() {
        let (effect, s) = apply("queue", ["tracks": tracks("a", "b"), "index": 9, "play": false], to: playing())
        guard effect == .queued(count: 2, index: 1) else { fail("queue effect: \(effect)"); return }
        guard s.paused == true, s.index == 1, s.positionMs == 0 else { fail("queue state: \(s)"); return }
    }

    func testQueueWithNoTracksIsRefusedAndChangesNothing() {
        let before = playing()
        let (effect, s) = apply("queue", ["tracks": tracks()], to: before)
        guard case .ignored = effect else { fail("an empty queue was accepted: \(effect)"); return }
        guard s == before else { fail("a refused queue changed state: \(s)"); return }
    }

    // MARK: - add

    func testAddAppendsAtTheEndByDefaultAndLeavesThePlayAlone() {
        let (effect, s) = apply("add", ["tracks": tracks("d", "e")], to: playing())
        guard effect == .added(at: 3, count: 2, now: false) else { fail("add effect: \(effect)"); return }
        guard s.queue.map(\.id) == ["t1", "t2", "t3", "d", "e"] else { fail("add state: \(s)"); return }
        guard s.index == 1, s.positionMs == 10_000, !s.paused else { fail("add disturbed the play: \(s)"); return }
    }

    func testAddAtAPlaceShiftsTheCurrentIndex() {
        let (effect, s) = apply("add", ["tracks": tracks("d"), "at": 0], to: playing())
        guard effect == .added(at: 0, count: 1, now: false) else { fail("add effect: \(effect)"); return }
        guard s.queue.map(\.id) == ["d", "t1", "t2", "t3"], s.index == 2 else { fail("add state: \(s)"); return }
    }

    func testAddNowPlaysTheFirstAddedAtOnce() {
        let (_, s) = apply("add", ["tracks": tracks("d"), "at": 1, "now": true], to: playing())
        guard s.queue.map(\.id) == ["t1", "d", "t2", "t3"], s.index == 1, s.positionMs == 0, !s.paused else {
            fail("add now state: \(s)"); return
        }
    }

    // MARK: - move

    func testMoveMovesTheItemAndKeepsThePlayingItemPlaying() {
        // The playing item moved: the index follows it (ExoPlayer's moveMediaItem keeps the item current).
        let (effect, s) = apply("move", ["from": 1, "to": 0], to: playing())
        guard effect == .moved(from: 1, to: 0, index: 0) else { fail("move effect: \(effect)"); return }
        guard s.queue.map(\.id) == ["t2", "t1", "t3"], s.index == 0, !s.paused else { fail("move state: \(s)"); return }
    }

    func testMoveAcrossThePlayingItemShiftsItsIndex() {
        let (effect, s) = apply("move", ["from": 2, "to": 0], to: playing())
        guard effect == .moved(from: 2, to: 0, index: 2) else { fail("move effect: \(effect)"); return }
        guard s.queue.map(\.id) == ["t3", "t1", "t2"], s.index == 2 else { fail("move state: \(s)"); return }
    }

    func testMoveOutOfReachOrOntoItselfChangesNothing() {
        let before = playing()
        for (f, t) in [(0, 9), (-1, 0), (1, 1)] {
            let (effect, s) = apply("move", ["from": f, "to": t], to: before)
            guard case .ignored = effect else { fail("move \(f)→\(t) was accepted: \(effect)"); return }
            guard s == before else { fail("move \(f)→\(t) changed state: \(s)"); return }
        }
    }

    // MARK: - remove

    func testRemoveOfAPrecedingTrackShiftsTheIndexBack() {
        let (effect, s) = apply("remove", ["index": 0], to: playing())
        guard effect == .removed(at: 0, index: 0, emptied: false) else { fail("remove effect: \(effect)"); return }
        guard s.queue.map(\.id) == ["t2", "t3"], s.index == 0, s.queue[s.index].id == "t2" else {
            fail("remove state: \(s)"); return
        }
    }

    func testRemoveOfThePlayingTrackStartsTheTrackNowAtThatPlace() {
        let (effect, s) = apply("remove", ["index": 1], to: playing())
        guard effect == .removed(at: 1, index: 1, emptied: false) else { fail("remove effect: \(effect)"); return }
        guard s.queue.map(\.id) == ["t1", "t3"], s.index == 1, s.queue[s.index].id == "t3", s.positionMs == 0 else {
            fail("remove of the playing track state: \(s)"); return
        }
    }

    func testRemoveOfAComingTrackLeavesThePlayAlone() {
        let (effect, s) = apply("remove", ["index": 2], to: playing())
        guard effect == .removed(at: 2, index: 1, emptied: false) else { fail("remove effect: \(effect)"); return }
        guard s.queue.map(\.id) == ["t1", "t2"], s.index == 1, s.positionMs == 10_000 else {
            fail("remove of a coming track must not disturb the play: \(s)"); return
        }
    }

    /// The last track playing is removed: the play lands on whatever is now last, from its start.
    /// (The earlier version of this test removed a *coming* track, so this branch was never run.)
    func testRemoveOfTheLastPlayingTrackLandsOnTheNewLast() {
        var before = playing()
        before.index = 2
        before.positionMs = 5_000
        let (effect, s) = apply("remove", ["index": 2], to: before)
        guard effect == .removed(at: 2, index: 1, emptied: false) else { fail("remove effect: \(effect)"); return }
        guard s.queue.map(\.id) == ["t1", "t2"], s.index == 1, s.positionMs == 0 else {
            fail("remove of the last playing track state: \(s)"); return
        }
    }

    func testRemoveOfEverythingEndsThePlay() {
        let (effect, s) = apply("remove", ["index": 0], to: PlayerState(queue: [PlayerTrack(source: "s", id: "only")], index: 0, positionMs: 4_000, paused: false))
        guard effect == .removed(at: 0, index: -1, emptied: true) else { fail("remove effect: \(effect)"); return }
        guard s.queue.isEmpty, s.index == -1, s.positionMs == 0, s.paused else { fail("remove state: \(s)"); return }
    }

    func testRemoveOutOfRangeChangesNothing() {
        let before = playing()
        let (effect, s) = apply("remove", ["index": 7], to: before)
        guard case .ignored = effect else { fail("remove 7 was accepted: \(effect)"); return }
        guard s == before else { fail("a refused remove changed state: \(s)"); return }
    }

    // MARK: - jump

    func testJumpGoesToTheTrackAtItsStartPlaying() {
        let (effect, s) = apply("jump", ["index": 2], to: playing())
        guard effect == .jumped(to: 2) else { fail("jump effect: \(effect)"); return }
        guard s.index == 2, s.positionMs == 0, !s.paused else { fail("jump state: \(s)"); return }
    }

    func testJumpOutOfRangeChangesNothing() {
        let before = playing()
        let (effect, s) = apply("jump", ["index": 5], to: before)
        guard case .ignored = effect else { fail("jump 5 was accepted: \(effect)"); return }
        guard s == before else { fail("a refused jump changed state: \(s)"); return }
    }

    // MARK: - next

    func testNextGoesToTheTrackAfterAtItsStart() {
        let (effect, s) = apply("next", [:], to: playing())
        guard effect == .advanced(to: 2) else { fail("next effect: \(effect)"); return }
        guard s.index == 2, s.positionMs == 0 else { fail("next state: \(s)"); return }
    }

    func testNextAtTheEndOfTheQueueDoesNotMove() {
        var before = playing()
        before.index = 2
        let (effect, s) = apply("next", [:], to: before)
        guard effect == .advanced(to: nil) else { fail("next at the end: \(effect)"); return }
        guard s == before else { fail("next at the end changed state: \(s)"); return }
    }

    // MARK: - previous

    func testPreviousPastTheRestartThresholdRestartsTheCurrentTrack() {
        // 10 s in, well past ExoPlayer's 3000 ms: the same track, back to its start.
        let (effect, s) = apply("previous", [:], to: playing())
        guard effect == .previous(restarted: true, to: 1) else { fail("previous effect: \(effect)"); return }
        guard s.index == 1, s.positionMs == 0 else { fail("previous state: \(s)"); return }
    }

    func testPreviousNearTheStartOfTheTrackGoesToTheTrackBefore() {
        var before = playing()
        before.positionMs = 1_000
        let (effect, s) = apply("previous", [:], to: before)
        guard effect == .previous(restarted: false, to: 0) else { fail("previous effect: \(effect)"); return }
        guard s.index == 0, s.positionMs == 0 else { fail("previous state: \(s)"); return }
    }

    func testPreviousOnTheFirstTrackAlwaysRestartsIt() {
        var before = playing()
        before.index = 0
        before.positionMs = 500
        let (effect, s) = apply("previous", [:], to: before)
        guard effect == .previous(restarted: true, to: 0) else { fail("previous effect: \(effect)"); return }
        guard s.index == 0, s.positionMs == 0 else { fail("previous state: \(s)"); return }
    }

    // MARK: - seek

    func testSeekSetsThePositionOfThePlayingTrack() {
        let (effect, s) = apply("seek", ["positionMs": 42_000], to: playing())
        guard effect == .seeked(toMs: 42_000) else { fail("seek effect: \(effect)"); return }
        guard s.positionMs == 42_000, s.index == 1, !s.paused else { fail("seek state: \(s)"); return }
    }

    func testSeekBelowZeroClampsToZero() {
        let (effect, s) = apply("seek", ["positionMs": -5], to: playing())
        guard effect == .seeked(toMs: 0), s.positionMs == 0 else { fail("seek effect: \(effect)"); return }
    }

    /// The one real fixture: protocol/fixtures/page-to-app/player.json, decoded from disk and applied. The test
    /// fails when the file is gone, has drifted from `{"op":"seek","positionMs":42000}`, or the op does nothing.

    // MARK: - effects that must not claim more than they did

    func testAddWithNoTracksAddsNothingAndJumpsNowhere() {
        let before = playing()
        let (effect, s) = apply("add", ["tracks": [[String: Any]](), "now": true], to: before)
        guard effect == .added(at: 3, count: 0, now: false) else {
            fail("an add of nothing claimed something happened: \(effect)"); return
        }
        guard s == before else { fail("an add of nothing changed the state: \(s)"); return }
    }

    // MARK: - boundaries and guards

    /// Exactly the restart threshold steps back: the rule is `> threshold`, and this is the edge that
    /// decides between `>` and `>=`.
    func testPreviousAtExactlyTheRestartThresholdStepsBack() {
        var before = playing()
        before.positionMs = 3_000
        let (effect, s) = apply("previous", to: before)
        guard effect == .previous(restarted: false, to: 0) else { fail("previous at 3000ms: \(effect)"); return }
        guard s.index == 0, s.positionMs == 0 else { fail("previous at 3000ms state: \(s)"); return }
    }

    /// `positionMs` is 0 whenever nothing plays, so a seek with an empty queue must not invent one.
    func testSeekWithNothingPlayingIsIgnored() {
        let empty = PlayerState(queue: [], index: -1, positionMs: 0, paused: true)
        let (effect, s) = apply("seek", ["positionMs": 42_000], to: empty)
        guard case .ignored = effect else { fail("a seek with no queue was accepted: \(effect)"); return }
        guard s.positionMs == 0 else { fail("a seek with no queue invented a position: \(s)"); return }
    }

    func testPlayAndToggleWithNoQueueAreIgnored() {
        let empty = PlayerState(queue: [], index: -1, positionMs: 0, paused: true)
        for op in ["play", "toggle", "pause"] {
            let (effect, s) = apply(op, to: empty)
            guard case .ignored = effect else { fail("\(op) with no queue was accepted: \(effect)"); return }
            guard s.paused else { fail("\(op) with no queue unpaused an empty player: \(s)"); return }
        }
    }

    /// A JSON boolean is not a number: `{"at": true}` must not mean "insert at 1".
    func testABooleanWhereANumberBelongsIsNotReadAsOne() {
        let (effect, s) = apply("add", ["tracks": tracks("new"), "at": true], to: playing())
        guard case .added(let at, _, _) = effect else { fail("add with a boolean at: \(effect)"); return }
        guard at == 3 else { fail("a boolean was read as the number 1: inserted at \(at)"); return }
        guard s.queue.map(\.id) == ["t1", "t2", "t3", "new"] else { fail("add state: \(s)"); return }
    }

    func testTheRealSeekFixtureAppliesFromDisk() {
        // The fixture is bundled with the tests (project.yml): the file as it is in the repository, decoded here.
        guard let fixture = Bundle(for: PlayerTests.self).url(forResource: "player", withExtension: "json") else {
            fail("the player fixture is not in the test bundle"); return
        }
        guard let data = try? Data(contentsOf: fixture) else {
            fail("the fixture is unreadable at \(fixture.path)"); return
        }
        guard let decoded = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            fail("the fixture is not a JSON object"); return
        }
        guard let kind = decoded["kind"] as? [String: Any], kind["type"] as? String == "player", kind["direction"] as? String == "page→app" else {
            fail("the fixture's kind is not a page→app player message: \(decoded)"); return
        }
        guard let m = decoded["message"] as? [String: Any] else {
            fail("the fixture has no message"); return
        }
        guard m["type"] as? String == "player", m["op"] as? String == "seek", (m["positionMs"] as? NSNumber)?.intValue == 42_000 else {
            fail("the fixture's message drifted: \(m)"); return
        }
        var state = playing()
        let effect = PlayerOps.apply(m, to: &state)
        guard effect == .seeked(toMs: 42_000) else { fail("the fixture's seek did nothing: \(effect)"); return }
        guard state.positionMs == 42_000, state.index == 1 else { fail("the fixture's seek state: \(state)"); return }
    }

    // MARK: - play, pause, toggle, stop

    func testPlayResumes() {
        var before = playing()
        before.paused = true
        let (effect, s) = apply("play", [:], to: before)
        guard effect == .resumed else { fail("play effect: \(effect)"); return }
        guard s.paused == false, s.positionMs == 10_000 else { fail("play state: \(s)"); return }
    }

    func testPauseHoldsWhereItIs() {
        let (effect, s) = apply("pause", [:], to: playing())
        guard effect == .pausedNow else { fail("pause effect: \(effect)"); return }
        guard s.paused == true, s.positionMs == 10_000, s.index == 1 else { fail("pause state: \(s)"); return }
    }

    func testToggleFlipsEitherWay() {
        let (effect, s) = apply("toggle", [:], to: playing())
        guard effect == .toggled(toPaused: true), s.paused == true else { fail("toggle effect: \(effect)"); return }
        let (effect2, s2) = apply("toggle", [:], to: s)
        guard effect2 == .toggled(toPaused: false), s2.paused == false else { fail("toggle back effect: \(effect2)"); return }
    }

    func testStopClearsTheQueueAndEndsThePlay() {
        let (effect, s) = apply("stop", [:], to: playing())
        guard effect == .stopped else { fail("stop effect: \(effect)"); return }
        guard s.queue.isEmpty, s.index == -1, s.positionMs == 0, s.paused else { fail("stop state: \(s)"); return }
    }

    // MARK: - not one of the twelve

    func testUnknownOpsAndShapesAreIgnoredWithoutTouchingState() {
        let before = playing()
        for m: [String: Any] in [
            ["type": "snippet", "stop": true],
            // (`sleep` left this list in S3: it is one of the six ops now, under SPEC PB-16.)
            ["type": "player", "op": "mode", "mode": "server1"],
            ["type": "player"],
            ["op": "next"],
        ] {
            var s = before
            let effect = PlayerOps.apply(m, to: &s)
            guard case .ignored = effect else { fail("\(m) was accepted: \(effect)"); return }
            guard s == before else { fail("\(m) changed state: \(s)"); return }
        }
    }
}
