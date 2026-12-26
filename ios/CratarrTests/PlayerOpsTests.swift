import XCTest

@testable import Cratarr

/// S3 — the six ops above the twelve (`repeat`, `radio`, `autoplay`, `sleep`, `skip_favourites`,
/// `upcoming`) as pure state moves, one test per op: the effect named, the state after read back,
/// the crate's answers (`upcomingStart`, and via its rules the drops) not second-guessed here.
/// The contract is Android's (Repeat.kt, Radio.kt, Autoplay.kt, SkipFavourites.kt, Sleep.kt,
/// PlayerCommands' `upcoming`) and the page's (web/src/lib/player/commands.ts).
///
/// House rules (see PlayerTests.swift): never `throw`, never `XCTUnwrap`, never force-unwrap, and
/// no wall clock — sleep's timer is judged by `SleepTimer.isDue` over an injected epoch, never by
/// `Date`.
final class PlayerOpsTests: XCTestCase {

    private func fail(_ what: String) {
        print("PlayerOpsTests FAIL: \(what)")
        XCTFail(what)
    }

    /// A queue of four tracks, playing the second, playing.
    private func playing() -> PlayerState {
        PlayerState(
            queue: [
                PlayerTrack(source: "server1", id: "t1"),
                PlayerTrack(source: "server1", id: "t2"),
                PlayerTrack(source: "server1", id: "t3"),
                PlayerTrack(source: "server1", id: "t4"),
            ],
            index: 1,
            positionMs: 1_000,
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

    // MARK: - repeat

    func testRepeatSetsTheModeAndRepeatAllTurnsAutoplayOff() {
        var start = playing()
        start.autoplay = AutoplaySetting(mode: "similar", albums: false, restart: false, seed: [], withinJSON: nil)

        let (one, s1) = apply("repeat", ["mode": "one"], to: start)
        guard one == .repeatSet(to: .one) else { fail("repeat one effect: \(one)"); return }
        guard s1.repeatMode == .one, s1.autoplay != nil else { fail("repeat one state: \(s1)"); return }

        // Repeat all turns Autoplay off (decision 0036: both say what comes after the queue).
        let (all, s2) = apply("repeat", ["mode": "all"], to: s1)
        guard all == .repeatSet(to: .all) else { fail("repeat all effect: \(all)"); return }
        guard s2.repeatMode == .all, s2.autoplay == nil else { fail("repeat all state: \(s2)"); return }

        // Anything else is off (Repeat.set: not ONE, not ALL → OFF).
        let (off, s3) = apply("repeat", ["mode": "nonsense"], to: s2)
        guard off == .repeatSet(to: .off), s3.repeatMode == .off else { fail("repeat off: \(off), \(s3.repeatMode)"); return }
    }

    // MARK: - radio

    func testRadioStoresOnByAndCountAndTurningOffDropsItsInsertsAhead() {
        var start = playing()
        // Radio's inserts still to come, after what plays (the page sends the lane with the track).
        start.queue.insert(PlayerTrack(source: "server1", id: "r1", lane: "radio"), at: 2)
        start.queue.insert(PlayerTrack(source: "server1", id: "r2", lane: "radio"), at: 3)

        let (on, s1) = apply("radio", ["on": true, "by": "artist", "count": 3], to: start)
        guard on == .radioSet(on: true, by: "artist", count: 3) else { fail("radio on effect: \(on)"); return }
        guard s1.radioOn, s1.radioBy == "artist", s1.radioCount == 3 else { fail("radio on state: \(s1)"); return }
        guard s1.queue.count == 6 else { fail("radio on must not drop inserts: \(s1.queue.map(\.id))"); return }

        // Off: the inserts still to come go (Radio.set), what plays stays.
        let (off, s2) = apply("radio", ["on": false], to: s1)
        guard case .radioSet(on: false, _, _) = off else { fail("radio off effect: \(off)"); return }
        guard !s2.radioOn else { fail("radio off state: \(s2)"); return }
        guard s2.queue.map(\.id) == ["t1", "t2", "t3", "t4"] else {
            fail("radio off dropped its lane: \(s2.queue.map(\.id))"); return
        }
        guard s2.index == 1, !s2.paused else { fail("radio off disturbed the play: \(s2)"); return }

        // A by/count outside the page's words keeps the one that stood (Radio.set only takes its BYS).
        let (_, s3) = apply("radio", ["on": true, "by": "genre", "count": 0], to: s2)
        guard s3.radioBy == "track", s3.radioCount == 5 else { fail("radio defaults kept: \(s3.radioBy) \(s3.radioCount)"); return }
    }

    // MARK: - autoplay

    func testAutoplayStoresItsSettingAndStopClearsItAndRepeatAllTurnsItOff() {
        // mode "stop" with nothing standing: off, and nothing else stored.
        let (off, s0) = apply("autoplay", ["mode": "stop"], to: playing())
        guard off == .autoplaySet(on: false), s0.autoplay == nil else { fail("autoplay stop: \(off)"); return }

        // On: the setting stored; a field left out keeps its default (Autoplay.command's merge).
        let (on, s1) = apply("autoplay", ["mode": "era", "albums": true], to: playing())
        guard on == .autoplaySet(on: true) else { fail("autoplay on effect: \(on)"); return }
        guard let a = s1.autoplay, a.mode == "era", a.albums, !a.restart, a.seed.isEmpty else {
            fail("autoplay on state: \(String(describing: s1.autoplay))"); return
        }

        // A later op names only what changed: the rest stands (the page's partial update).
        let (again, s2) = apply("autoplay", ["mode": "random", "seed": ["server1/t1"]], to: s1)
        guard case .autoplaySet(on: true) = again else { fail("autoplay update effect: \(again)"); return }
        guard let b = s2.autoplay, b.mode == "random", b.albums, b.seed == ["server1/t1"] else {
            fail("autoplay merge state: \(String(describing: s2.autoplay))"); return
        }

        // Stop: off, and its tail still to come goes (Autoplay.set drops the lane ahead).
        var tailed = s2
        tailed.queue.append(PlayerTrack(source: "server1", id: "a1", lane: "autoplay"))
        tailed.queue.append(PlayerTrack(source: "server1", id: "a2", lane: "autoplay"))
        let (stopped, s3) = apply("autoplay", ["mode": "stop"], to: tailed)
        guard case .autoplaySet(on: false) = stopped else { fail("autoplay stop effect: \(stopped)"); return }
        guard s3.autoplay == nil, s3.queue.map(\.id) == ["t1", "t2", "t3", "t4"] else {
            fail("autoplay stop dropped its lane: \(s3.queue.map(\.id))"); return
        }

        // Repeat all turns Autoplay off (Repeat.set), the other way round than the repeat test's.
        let (_, s4) = apply("repeat", ["mode": "all"], to: s3)
        guard s4.repeatMode == .all, s4.autoplay == nil else { fail("repeat all over autoplay: \(s4)"); return }
    }

    // MARK: - sleep

    func testSleepSetsTheTimerAndClearsItAndFiresByTheInjectedClock() {
        // At a time (epoch ms), and the end of the track: both carried (Sleep.set).
        let (set, s1) = apply("sleep", ["atMs": 1_234, "endOfTrack": true], to: playing())
        guard set == .sleepSet(on: true) else { fail("sleep set effect: \(set)"); return }
        guard let t = s1.sleep, t.atMs == 1_234, t.endOfTrack else { fail("sleep set state: \(String(describing: s1.sleep))"); return }

        // The pure timing: an injected epoch before the time is not due, at or past it is. The
        // end-of-track half is the track boundary's answer, never the clock's.
        guard !t.isDue(at: 1_233) else { fail("sleep fired early"); return }
        guard t.isDue(at: 1_234) else { fail("sleep did not fire at its time"); return }

        // Neither a time nor the end of the track: the timer clears (Sleep.set's rule).
        let (cleared, s2) = apply("sleep", ["atMs": NSNull(), "endOfTrack": false], to: s1)
        guard cleared == .sleepSet(on: false), s2.sleep == nil else { fail("sleep clear: \(cleared), \(String(describing: s2.sleep))"); return }

        // A timer waiting only for the track's end stands, and the clock never fires it.
        let (_, s3) = apply("sleep", ["endOfTrack": true], to: s2)
        guard let e = s3.sleep, e.atMs == nil, e.endOfTrack, !e.isDue(at: Int64.max) else {
            fail("end-of-track timer: \(String(describing: s3.sleep))"); return
        }
    }

    // MARK: - skip_favourites

    func testSkipFavouritesSetsTheFlagAndDropsBothLanesAhead() {
        var start = playing()
        start.queue.append(PlayerTrack(source: "server1", id: "r1", lane: "radio"))
        start.queue.append(PlayerTrack(source: "server1", id: "a1", lane: "autoplay"))
        start.queue.append(PlayerTrack(source: "server1", id: "t5"))

        let (on, s1) = apply("skip_favourites", ["on": true], to: start)
        guard on == .skipFavouritesSet(on: true) else { fail("skip on effect: \(on)"); return }
        guard s1.skipFavourites else { fail("skip on state: \(s1)"); return }
        // Both lanes' tracks still to come go (SkipFavourites.set); the queue's own stay.
        guard s1.queue.map(\.id) == ["t1", "t2", "t3", "t4", "t5"] else {
            fail("skip dropped both lanes: \(s1.queue.map(\.id))"); return
        }

        let (off, s2) = apply("skip_favourites", ["on": false], to: s1)
        guard off == .skipFavouritesSet(on: false), !s2.skipFavourites else { fail("skip off: \(off)"); return }
    }

    // MARK: - autoplay's within

    /// `within` answers the page's JSON, not its absence: an explicit `null` clears what stood
    /// (Autoplay.command), a field left out preserves it (the page's partial update).
    func testAutoplayWithinNullClearsItAndOmittedPreservesIt() {
        let (on, s1) = apply("autoplay", ["mode": "similar", "within": ["artists": ["a1"]]], to: playing())
        guard case .autoplaySet(on: true) = on else { fail("autoplay on effect: \(on)"); return }
        guard let a = s1.autoplay, a.withinJSON != nil else {
            fail("within stored: \(String(describing: s1.autoplay))"); return
        }

        // Explicit null clears it — a JSON null is an answer, not an omission.
        let (nulled, s2) = apply("autoplay", ["within": NSNull()], to: s1)
        guard case .autoplaySet(on: true) = nulled else { fail("autoplay null effect: \(nulled)"); return }
        guard let b = s2.autoplay, b.withinJSON == nil else {
            fail("within null must clear: \(String(describing: s2.autoplay))"); return
        }

        // After the clear, an omitted within has nothing to preserve: it stays clear.
        let (_, s3) = apply("autoplay", ["mode": "similar"], to: s2)
        guard let c = s3.autoplay, c.withinJSON == nil else {
            fail("a cleared within must not come back: \(String(describing: s3.autoplay))"); return
        }

        // …and after a set, the omission keeps what stood (the page's partial update).
        let (_, s4) = apply("autoplay", ["mode": "era"], to: s1)
        guard let d = s4.autoplay, d.mode == "era", d.withinJSON != nil else {
            fail("an omitted within must stand: \(String(describing: s4.autoplay))"); return
        }
    }

    // MARK: - queueTracks' place

    /// A queue item's `n` — its place in the album or playlist, as Android's Repeat.kt reads it —
    /// rides the message's tracks and lands on the QueueTrack repeat all's next round reads.
    func testQueueTracksDecodeTheItemsPlaceNFromTheMessage() {
        let (_, s) = apply("queue", ["tracks": [
            ["source": "server1", "id": "t1", "n": 3],
            ["source": "server1", "id": "t2"],
            ["source": "server1", "id": "t3", "lane": "radio", "n": 0],
        ]], to: playing())
        let tracks = PlayerOps.queueTracks(of: s)
        guard tracks.count == 3 else { fail("queueTracks count: \(tracks.count)"); return }
        XCTAssertEqual(tracks[0].place, 3, "the item's own n is its place")
        XCTAssertNil(tracks[1].place, "no n, no place")
        XCTAssertEqual(tracks[2].place, 0, "place 0 is a place, not an absence")
        XCTAssertEqual(tracks[2].lane, .radio, "the lane rides beside the place")
    }

    // MARK: - upcoming

    func testUpcomingReplacesEverythingAfterThePlayingTrackByTheCrateSplit() {
        // The crate decides where what plays ends and what comes starts (upcomingStart: right
        // after it); this test does not second-guess the number, it reads the effect.
        let (effect, s) = apply("upcoming", ["tracks": [["source": "server1", "id": "x"], ["source": "server1", "id": "y"]]], to: playing())
        guard case .upcomingReplaced(let from, let count) = effect else { fail("upcoming effect: \(effect)"); return }
        guard from == PlayerOps.upcomingSplit(current: 1, queueLength: 4) else {
            fail("upcoming split \(from) is not the crate's \(PlayerOps.upcomingSplit(current: 1, queueLength: 4))"); return
        }
        guard from == 2, count == 2 else { fail("upcoming from/count: \(from) \(count)"); return }
        guard s.queue.map(\.id) == ["t1", "t2", "x", "y"] else { fail("upcoming queue: \(s.queue.map(\.id))"); return }
        guard s.index == 1, s.positionMs == 1_000, !s.paused else { fail("upcoming disturbed the play: \(s)"); return }

        // Nothing plays: the whole queue is what comes (the crate's split from 0).
        let (empty, s2) = apply("upcoming", ["tracks": [["source": "server1", "id": "z"]]], to: PlayerState())
        guard case .upcomingReplaced(0, 1) = empty else { fail("upcoming without a play: \(empty)"); return }
        guard s2.queue.map(\.id) == ["z"], s2.index == -1 else { fail("upcoming empty state: \(s2)"); return }

        // A clear keeps the queue up to the split (the crate's rule) — nothing after what plays.
        let (clear, s3) = apply("upcoming", ["tracks": []], to: playing())
        guard case .upcomingReplaced(2, 0) = clear else { fail("upcoming clear effect: \(clear)"); return }
        guard s3.queue.map(\.id) == ["t1", "t2"] else { fail("upcoming clear queue: \(s3.queue.map(\.id))"); return }
    }
}
