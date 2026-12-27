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

    // MARK: - S4 — the deck ops (PB-19…PB-23)

    /// `direction` — the tape's direction knob (StartStop.setDirection, StartStop.kt :415): R stores
    /// R; L is refused where nothing can be wound (the knob stays at R, the page told so — and this
    /// app cannot wind anything yet, `canWind` false until the wind stream exists); L where it can
    /// is stored; anything else is not a knob turn.
    func testDirectionStoresTheKnobAndRefusesWhereNothingCanBeWound() {
        // R: stored and answered.
        let (r, s1) = apply("direction", ["dir": "R"], to: playing())
        guard r == .directionSet(to: "R"), s1.direction == "R" else {
            fail("direction R: \(r), \(s1.direction)"); return
        }
        // L where nothing can be wound: refused, the knob stays at R (StartStop.kt :415,
        // "cannot wind here" — the refusal this app answers with until a wind stream exists).
        var unwound = playing()
        unwound.direction = "R"
        let (refused, s2) = apply("direction", ["dir": "L"], to: unwound)
        guard refused == .directionRefused, s2.direction == "R" else {
            fail("direction refused: \(refused), \(s2.direction)"); return
        }
        // L where a windable play stands: stored.
        var windable = playing()
        windable.canWind = true
        let (left, s3) = apply("direction", ["dir": "L"], to: windable)
        guard left == .directionSet(to: "L"), s3.direction == "L" else {
            fail("direction L: \(left), \(s3.direction)"); return
        }
        // Anything else is not a knob turn: the L that stands keeps standing.
        let (junk, s4) = apply("direction", ["dir": "sideways"], to: s3)
        guard case .ignored = junk, s4.direction == "L" else {
            fail("direction junk: \(junk), \(s4.direction)"); return
        }
    }

    /// A fresh queue starts forwards (StartStop.forwards, PlayerCommands' queue: the knob back at
    /// R, any backwards play dropped) — the one moment the setting changes but by a queue, not a turn.
    func testAFreshQueueStartsForwards() {
        var backwards = playing()
        backwards.direction = "L"
        let (_, s) = apply("queue", ["tracks": [["source": "server1", "id": "t1"]], "play": true], to: backwards)
        guard s.direction == "R" else { fail("a fresh queue must start forwards: \(s.direction)"); return }
    }

    /// `wind` — the hold (StartStop.windStart's phases, StartStop.kt :1227-1376): the wind's way
    /// carried with its ramp plan (`ms`, `full`); `phase: "stop"` is the let-go (windStop) and ends
    /// it. The sounding ramp (DCK-5) the AudioController emits beside the state, in the page's own
    /// `out`/`in` words.
    func testWindModelsTheHoldAndPhaseStopEndsIt() {
        let (started, s1) = apply("wind", ["dir": "back", "ms": 6_000, "full": 0.0], to: playing())
        guard started == .windStarted(dir: "back", ms: 6_000, full: 0.0) else {
            fail("wind start effect: \(started)"); return
        }
        guard let w = s1.wind, w.dir == "back", w.ms == 6_000, w.full == 0.0 else {
            fail("wind start state: \(String(describing: s1.wind))"); return
        }
        // Forward winds too, and a wind without a way is nothing.
        let (fwd, s2) = apply("wind", ["dir": "forward"], to: s1)
        guard case .windStarted(dir: "forward", _, _) = fwd, s2.wind?.dir == "forward" else {
            fail("wind forward: \(fwd), \(String(describing: s2.wind))"); return
        }
        // A wind with no way and no phase stop is nothing.
        let (none, s3) = apply("wind", [:], to: s2)
        guard case .ignored = none, s3.wind?.dir == "forward" else {
            fail("wind without a way: \(none), \(String(describing: s3.wind))"); return
        }
        // The let-go: phase stop ends the wind, whatever its way.
        let (stopped, s4) = apply("wind", ["phase": "stop"], to: s2)
        guard stopped == .windStopped, s4.wind == nil else {
            fail("wind stop: \(stopped), \(String(describing: s4.wind))"); return
        }
    }

    // MARK: - S11, the wind (PB-19, PB-20)

    /// S11 (PB-19) — `canWind` follows the item that plays (the audio layer's `windUrl != null`
    /// answer, the page's `windable(t)`): a windable playing item says yes and the knob's L is
    /// stored; a bandcamp item says no and the L is refused with the knob where it stood;
    /// nothing playing says no.
    func testCanWindFollowsAWindablePlayingItem() {
        // A server track plays: the answer is yes, and with it the knob's L stores.
        let windable = playing()
        guard PlayerOps.canWind(queue: windable.queue, index: windable.index) else {
            fail("a playing server track cannot be wound"); return
        }
        var withWind = windable
        withWind.canWind = true
        let (left, s1) = apply("direction", ["dir": "L"], to: withWind)
        guard left == .directionSet(to: "L"), s1.direction == "L" else {
            fail("direction L over a windable play: \(left), \(s1.direction)"); return
        }

        // A bandcamp item cannot be wound: the answer is no, and the L is refused.
        var band = playing()
        band.queue[band.index] = PlayerTrack(source: "bandcamp", id: "bc1")
        guard !PlayerOps.canWind(queue: band.queue, index: band.index) else {
            fail("a bandcamp item says windable"); return
        }
        let (refused, s2) = apply("direction", ["dir": "L"], to: band)
        guard refused == .directionRefused, s2.direction == "R", !s2.canWind else {
            fail("direction L over bandcamp: \(refused), \(s2.direction), \(s2.canWind)"); return
        }

        // Nothing playing: no item, no wind.
        guard !PlayerOps.canWind(queue: playing().queue, index: -1) else {
            fail("nothing playing says windable"); return
        }
    }

    /// S11 (PB-20) — a wind's position tells the truth: it travels at the wind's speed (4×, the
    /// page's HOLD_START), so 1 000 ms of wall time moves the playhead 4 000 ms — MORE than the
    /// wall time held. (The trap measured 2026-12-27: an assertion of "the hold's own length of
    /// travel" passes on ordinary 1× playback and proves nothing.) Back winds travel the other
    /// way; both ends clamp — never past the track's start, never past its length.
    func testAWindAdvancesThePositionFasterThanWallTime() {
        let travelled = PlayerOps.windPosition(fromMs: 5_000, dir: "forward", speed: 4,
                                               elapsedMs: 1_000, durationMs: 60_000)
        guard travelled == 9_000 else {
            fail("forward wind travel: \(travelled), wanted 9 000"); return
        }
        guard travelled - 5_000 > 1_000 else {
            fail("the wind did not outrun wall time: 4 000 ms of travel for 1 000 ms held"); return
        }

        // Back travels the other way, and both ends clamp.
        let back = PlayerOps.windPosition(fromMs: 5_000, dir: "back", speed: 4,
                                          elapsedMs: 1_000, durationMs: 60_000)
        guard back == 1_000 else { fail("back wind travel: \(back), wanted 1 000"); return }
        let atFloor = PlayerOps.windPosition(fromMs: 500, dir: "back", speed: 4,
                                             elapsedMs: 1_000, durationMs: 60_000)
        guard atFloor == 0 else { fail("back wind ran past the track's start: \(atFloor)"); return }
        let atCeiling = PlayerOps.windPosition(fromMs: 59_000, dir: "forward", speed: 4,
                                               elapsedMs: 1_000, durationMs: 60_000)
        guard atCeiling == 60_000 else {
            fail("forward wind ran past the track's length: \(atCeiling)"); return
        }
    }

    /// Minor, review round 3 — `windPosition` guards its inputs: a NaN `fromMs` or `speed` (or a
    /// non-finite anything) must come back as a FINITE clamped position, never NaN — a NaN
    /// bypasses both the `< 0` and the `> ceiling` clamp, and the state would carry a number the
    /// report (JSONSerialization) aborts the process on.
    func testWindPositionStaysFiniteWhateverTheInputs() {
        let fromNaN = PlayerOps.windPosition(fromMs: .nan, dir: "forward", speed: 4,
                                             elapsedMs: 1_000, durationMs: 60_000)
        guard fromNaN.isFinite, fromNaN >= 0, fromNaN <= 60_000 else {
            fail("a NaN fromMs came back as \(fromNaN), wanted a finite clamped position"); return
        }
        let speedNaN = PlayerOps.windPosition(fromMs: 5_000, dir: "back", speed: .nan,
                                              elapsedMs: 1_000, durationMs: 60_000)
        guard speedNaN.isFinite, speedNaN == 5_000 else {
            fail("a NaN speed came back as \(speedNaN), wanted the held 5 000"); return
        }
        let elapsedNaN = PlayerOps.windPosition(fromMs: 5_000, dir: "back", speed: 4,
                                                elapsedMs: .nan, durationMs: 60_000)
        guard elapsedNaN.isFinite, elapsedNaN == 5_000 else {
            fail("a NaN elapsed came back as \(elapsedNaN), wanted the held 5 000"); return
        }
        let fromInf = PlayerOps.windPosition(fromMs: .infinity, dir: "forward", speed: 4,
                                             elapsedMs: 1_000, durationMs: 60_000)
        guard fromInf.isFinite, fromInf >= 0, fromInf <= 60_000 else {
            fail("an infinite fromMs came back as \(fromInf), wanted a finite clamped position"); return
        }
    }

    /// `mode` — the player's mode (PagePlayer's switchMode): `cratarr` and `server:<id>` store;
    /// `device` is refused (decision 0052 — this app's local-mode surface is parked, deviceMusic is
    /// never granted here); anything else is not a mode.
    func testModeStoresCratarrAndServerAndRefusesDevice() {
        let (server, s1) = apply("mode", ["mode": "server:abc"], to: playing())
        guard server == .modeSet(to: "server:abc"), s1.mode == "server:abc" else {
            fail("mode server: \(server), \(s1.mode)"); return
        }
        let (home, s2) = apply("mode", ["mode": "cratarr"], to: s1)
        guard home == .modeSet(to: "cratarr"), s2.mode == "cratarr" else {
            fail("mode cratarr: \(home), \(s2.mode)"); return
        }
        // device: refused, the mode that stands keeps standing (the page hears it in the report).
        let (device, s3) = apply("mode", ["mode": "device"], to: s2)
        guard device == .modeRefused(to: "device"), s3.mode == "cratarr" else {
            fail("mode device: \(device), \(s3.mode)"); return
        }
        let (junk, s4) = apply("mode", ["mode": "tape"], to: s3)
        guard case .ignored = junk, s4.mode == "cratarr" else {
            fail("mode junk: \(junk), \(s4.mode)"); return
        }
    }

    /// An unknown wind direction is not silently a rewind: like directionOp/modeOp, the op
    /// validates and ignores (review round 1) — the wind state keeps whatever stood.
    func testAWindWithAnUnknownDirectionIsIgnoredNotCoerced() {
        let (effect, s) = apply("wind", ["dir": "sideways"], to: playing())
        guard case .ignored(let reason) = effect else {
            fail("an unknown wind dir became \(effect)"); return
        }
        guard s.wind == nil else { fail("the unknown dir left a wind standing: \(String(describing: s.wind))"); return }
        guard reason.contains("sideways") else { fail("the reason lost the dir: \(reason)"); return }
    }

    /// `preview` — a held track from `positionMs` (PagePlayer's preview(track, positionMs)): the
    /// stretch stored with the end its length names, and `previewAdvance` walks it there — the
    /// sprint gate: the clip reaches its stretch's end and stops. No track named: nothing.
    func testPreviewHoldsAStretchThatStopsAtItsEnd() {
        let (started, s1) = apply("preview", [
            "track": ["source": "server1", "id": "t1", "duration_secs": 10],
            "positionMs": 2_000,
        ], to: playing())
        guard case .previewStarted(let track, let atMs) = started else {
            fail("preview start effect: \(started)"); return
        }
        guard track.id == "t1", atMs == 2_000 else { fail("preview start facts: \(track) \(atMs)"); return }
        guard let p = s1.preview, p.atMs == 2_000, p.endsMs == 10_000, p.track.id == "t1" else {
            fail("preview start state: \(String(describing: s1.preview))"); return
        }

        // Walked past its end: the stretch stops (the gate's "plays and stops at its end").
        var mid = s1
        let (advanced) = PlayerOps.previewAdvance(&mid, byMs: 5_000)
        guard case .previewAdvanced(let toMs) = advanced, mid.preview?.atMs == 7_000 else {
            fail("preview advance: \(advanced), \(String(describing: mid.preview))"); return
        }
        let (ended) = PlayerOps.previewAdvance(&mid, byMs: 5_000)
        guard case .previewEnded = ended, mid.preview == nil else {
            fail("preview end at its stretch's end: \(ended), \(String(describing: mid.preview))"); return
        }

        // A stretch with no known length never ends by the clock alone (it ends at preview-end).
        let (openEnded, s2) = apply("preview", ["track": ["source": "server1", "id": "t2"], "positionMs": 0], to: playing())
        guard case .previewStarted = openEnded, s2.preview?.endsMs == nil else {
            fail("preview without a length: \(openEnded), \(String(describing: s2.preview))"); return
        }
        var open = s2
        let (openEffect) = PlayerOps.previewAdvance(&open, byMs: 600_000)
        guard case .previewAdvanced = openEffect, open.preview != nil else {
            fail("a lengthless stretch must not end by the clock: \(openEffect)"); return
        }

        // No track named: nothing (PagePlayer's preview returns on a null track).
        let (nothing, s3) = apply("preview", ["positionMs": 0], to: playing())
        guard case .ignored = nothing, s3.preview == nil else {
            fail("preview without a track: \(nothing), \(String(describing: s3.preview))"); return
        }
    }

    /// `preview-end` — the finger lifted (PagePlayer's previewEnd): the stretch goes.
    func testPreviewEndOpEndsTheStretch() {
        var holding = playing()
        holding.preview = PreviewStretch(track: PlayerTrack(source: "server1", id: "t1"), atMs: 1_000, endsMs: 9_000)
        let (ended, s) = apply("preview-end", [:], to: holding)
        guard ended == .previewEnded, s.preview == nil else {
            fail("preview-end: \(ended), \(String(describing: s.preview))"); return
        }
        // With no stretch standing, the op answers the same way and changes nothing.
        let (again, s2) = apply("preview-end", [:], to: playing())
        guard again == .previewEnded, s2.preview == nil else {
            fail("preview-end with nothing held: \(again)"); return
        }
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
