// The transport, pressed without a person: Next, and Previous.
//
// The owner's order is that a row a person can see is proven by a finger, not by a unit test. This file carries `PB-6`
// (next) and `PB-7` (previous), each with a real proof. Both are app-driven,
// which is what makes a tap real evidence here: while the app's player is the one playing, the page's own
// `next()`/`previous()` only send the op (`web/src/lib/localPlayer.svelte.ts:2507`, `:2529`) and wait for the app's
// report — so a track name that changes, or a position that drops to zero, can only have come back from the app over
// the bridge. Nothing is stubbed, nothing is injected, and no test-only code runs in the product.
//
//   PB-6 — "The track after, at its start." Proven: the clock is allowed to pass six seconds on the playing track, so
//          the reading taken after the press can only be the next track's — and it is below that mark, which is what
//          "at its start" means.
//   PB-7 — "three seconds in or less, the track before; past three, the same track again from its start"
//          (`PlayerTests.testPreviousPastTheRestartThresholdRestartsTheCurrentTrack`,
//          `…NearTheStartOfTheTrackGoesToTheTrackBefore`, `…AtExactlyTheRestartThresholdStepsBack`: the rule is `>`, so
//          exactly three seconds steps back). Both halves are proven here now: a press 4 s in restarts the track at
//          0:00, and a press with the play held at 0:00 goes to the track before.
//
// What the earlier "Previous inside three seconds does nothing" (2026-12-26, three reproductions) turned out to be,
// measured from the app's own clock rather than the page: the harness, not the app. Resolving a control in this web
// view costs ~1.1 s and one interaction ~2–3 s, so a press aimed at the playing track's first second was delivered at
// 4 539 ms (the app logged `next` at 12 097 ms and `previous` at 4 539 ms of the track after it, while the page's
// readout still said 1 s). Past three seconds a *restart* of the same track is the correct answer, so the app did
// exactly the right thing and the observation read as "nothing happened". The page's own readout cannot time a press
// either: across a track change it was seen to reset, to lag about two seconds, and to freeze at the old track's time
// (15 s) in three consecutive runs. So the window is made, not timed — the play is held and moved on while held, which
// puts the position the app reads at 0:00 whatever the tap latency is. The probe that produced those numbers
// (`NSLog` of every op and tick in `PlaybackModel`) is not in this diff.
//
// The handles (`signedInPage`, `control`, `press`, `wave`, `position`, `barLabel`, …) are in `PageHandles.swift`, shared
// with the other area tests so that "what the page calls this control" has one definition.
//
// It needs a signed-in session in the simulator's copy of the app (`ios/QA.md`). Without one the page shows its sign-in
// form, the test skips, and a skip is *no proof* — never a pass.

import XCTest

final class QueueAreaUITests: XCTestCase {

    /// Waits until the wave's own position satisfies `ok`, or gives up and returns the last reading.
    ///
    /// The page's readout is what it is: measured 2026-12-26, across a track change it resets, lags about two seconds and
    /// can freeze at the old track's time. On a quiet host a fixed sleep usually outlasts that; with the scheme's four
    /// parallel clones it does not — a four-second sleep read exactly 3.0 s, so a body that sleeps and then asserts
    /// reports "the play had not reached the threshold" on a host that is merely busy (one run in three, 2026-12-26).
    /// So the window is waited for rather than slept through, and the assertions are the same ones.
    func waitForPosition(in web: XCUIElement, within seconds: TimeInterval, until ok: (Double) -> Bool) -> Double? {
        let deadline = Date().addingTimeInterval(seconds)
        var last = position(in: web)
        while Date() < deadline {
            if let p = last, ok(p) { return p }
            Thread.sleep(forTimeInterval: 0.5)
            last = position(in: web)
        }
        return last
    }

    /// `PB-6`: Next goes to the track after, at its start.
    ///
    /// One launch, one play, then the control the open player carries — named by the page itself "Next track"
    /// (`NowPlaying.svelte:721`; the car layout repeats it at `:560`). The playing track's name is read from the mini
    /// player's own label, "Open the player: <track>" (`MiniPlayer.svelte:194`), which changes exactly when the app
    /// reports a different index; the position is the wave's `aria-valuetext`, which is the app's own report.
    func testNextMovesOnAndStartsTheTrackItReaches() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try signedInPage(in: app)

        playFirstCard(in: web)
        XCTAssertTrue(waitForBar(in: web), "no player bar appeared after pressing play. \(everything(web))")
        let first = barLabel(in: web)
        XCTAssertFalse(first.isEmpty, "the player bar carries no name. \(everything(web))")

        openThePlayer(in: web)
        XCTAssertTrue(wave(in: web).waitForExistence(timeout: 20), "the open player shows no wave. \(everything(web))")

        // The clock is let past six seconds on the playing track first. Without that, a reading below six seconds would
        // also be what a slow report of the *old* track looks like, and the assertion below would prove nothing
        // (review of #81).
        Thread.sleep(forTimeInterval: 7)
        let beforeNext = try XCTUnwrap(position(in: web), "the wave carries no position before Next. \(everything(web))")
        XCTAssertGreaterThan(beforeNext, 6, "the playing track never passed six seconds: \(beforeNext) s")

        let next = try XCTUnwrap(control(in: web, "Next track"), "the open player shows no Next. \(everything(web))")
        XCTAssertTrue(next.isEnabled, "Next is disabled: the first card's record has one track, nothing to move on to")
        next.tap()
        Thread.sleep(forTimeInterval: 1)
        let atStart = try XCTUnwrap(position(in: web), "the wave carries no position after Next. \(everything(web))")
        shot(app, "1-after-next", tag: "queue-area")
        print("QUEUEAREA next: \(first) -> ?, \(beforeNext) s -> \(atStart) s")
        XCTAssertLessThan(atStart, 6,
                          "the track after did not start at its beginning: the clock read \(beforeNext) s before the press "
                          + "and \(atStart) s after it")

        closeThePlayer(in: web)
        XCTAssertTrue(waitForBar(in: web), "the player bar went away after Next. \(everything(web))")
        let second = barLabel(in: web)
        print("QUEUEAREA next: \(first) -> \(second) at \(atStart) s")
        XCTAssertNotEqual(second, first, "Next did not change what plays: the bar still says \(second)")
    }

    /// The half of `PB-7` a finger can prove: past the three-second restart threshold, the same track again from its
    /// start. The track is deliberately not the queue's first, where "restart" is the only thing `previous` can do
    /// (the row's own unit body), so the press has a track before it and a restart is a real choice.
    func testPreviousPastTheThresholdRestartsTheTrack() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try signedInPage(in: app)

        playFirstCard(in: web)
        XCTAssertTrue(waitForBar(in: web), "no player bar appeared after pressing play. \(everything(web))")
        let first = barLabel(in: web)

        // Onto the track after, so a step back is possible at all.
        openThePlayer(in: web)
        XCTAssertTrue(wave(in: web).waitForExistence(timeout: 20), "the open player shows no wave. \(everything(web))")
        let next = try XCTUnwrap(control(in: web, "Next track"), "the open player shows no Next. \(everything(web))")
        XCTAssertTrue(next.isEnabled, "Next is disabled: the first card's record has one track, nothing to move on to")
        next.tap()
        let beforeRestart = try XCTUnwrap(waitForPosition(in: web, within: 20) { $0 > 3 },
                                          "the wave carries no position before Previous")
        XCTAssertGreaterThan(beforeRestart, 3, "the play had not reached the restart threshold in twenty seconds: \(beforeRestart) s")
        try press(in: web, "Previous track")
        let restarted = try XCTUnwrap(waitForPosition(in: web, within: 15) { $0 < 2 },
                                      "the wave carries no position after the restart")
        shot(app, "2-restarted", tag: "queue-area")
        print("QUEUEAREA previous past the threshold: \(beforeRestart) s -> \(restarted) s")
        XCTAssertLessThan(restarted, 2, "Previous past the threshold did not restart the track: \(restarted) s in")

        // The same track, not the one before: the audio went back to this track's start, which is what the row says.
        closeThePlayer(in: web)
        XCTAssertTrue(waitForBar(in: web), "the player bar went away after Previous. \(everything(web))")
        let after = barLabel(in: web)
        XCTAssertNotEqual(after, first, "Previous past the threshold left the track for the one before it: \(after)")
        XCTAssertFalse(after.isEmpty, "the player bar carries no name after Previous")
    }

    /// `PB-7`, the other half: three seconds in or less, the track before — proved by the bar's own name coming back
    /// to the track the first card started.
    ///
    /// The three-second window cannot be *timed* by this harness, only made. Measured 2026-12-26 from the app's own
    /// clock log: resolving a control in this web view costs ~1.1 s and one interaction ~2–3 s, so a press aimed at a
    /// running track's first second landed at 4 539 ms — past the threshold, where a restart of the same track is the
    /// *correct* answer and proves nothing (this is what the two earlier "Previous does nothing" reproductions were).
    /// The page's readout is no help either: across a track change it was seen to reset, lag about two seconds, and
    /// freeze at the old track's time in three consecutive runs.
    ///
    /// So the play is held where the rule reads: paused, and moved on while paused — `next` on a held queue lands the
    /// track after at 0:00 and stays held — so the position the app sees when Previous arrives is 0 however long the
    /// harness takes to tap. `previous` reads `positionMs` and the index, and nothing else, which is why this exercises
    /// the same decision a finger at one second does.
    ///
    /// The bar's name is the proof: a press that did nothing leaves the bar on the second track, and a press that
    /// restarted it leaves it there too. Only a step back says the first track's name again.
    func testPreviousWithinThreeSecondsGoesToTheTrackBefore() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try signedInPage(in: app)

        playFirstCard(in: web)
        XCTAssertTrue(waitForBar(in: web), "no player bar appeared after pressing play. \(everything(web))")
        let first = barLabel(in: web)
        XCTAssertFalse(first.isEmpty, "the player bar carries no name. \(everything(web))")

        openThePlayer(in: web)
        XCTAssertTrue(wave(in: web).waitForExistence(timeout: 20), "the open player shows no wave. \(everything(web))")

        // The record has a track after this one, or a step back could not be told from nothing at all.
        let next = try XCTUnwrap(control(in: web, "Next track"), "the open player shows no Next. \(everything(web))")
        XCTAssertTrue(next.isEnabled, "Next is disabled: the first card's record has one track, nothing to step back from")

        // Hold the play first, then move on: `next` on a held queue lands the track after at 0:00 and stays held, so
        // the position the app will read when Previous arrives is 0 whatever the harness spends on its taps.
        try press(in: web, "Pause")
        let held = web.sliders.matching(NSPredicate(format: "label BEGINSWITH[c] 'Track position, paused'")).firstMatch
        XCTAssertTrue(held.waitForExistence(timeout: 15), "the play was not held after Pause. \(everything(web))")

        try press(in: web, "Next track")
        Thread.sleep(forTimeInterval: 1)
        let onSecond = barLabel(in: web)
        XCTAssertNotEqual(onSecond, first, "Next did not change what plays: the bar still says \(onSecond)")
        let atPress = try XCTUnwrap(waitForPosition(in: web, within: 10) { $0 < 1 },
                                    "the wave carries no position on the track after Next")
        XCTAssertLessThan(atPress, 1, "the held track after Next did not start at its beginning: it reads \(atPress) s")

        try press(in: web, "Previous track")
        Thread.sleep(forTimeInterval: 2)
        shot(app, "3-step-back", tag: "queue-area")
        closeThePlayer(in: web)
        XCTAssertTrue(waitForBar(in: web), "the player bar went away after Previous. \(everything(web))")
        let back = barLabel(in: web)
        print("QUEUEAREA previous within three: \(first) -> held at \(atPress) s -> \(back)")
        XCTAssertEqual(back, first,
                       "Previous within three seconds did not go to the track before: the play was held at \(atPress) s "
                       + "and the bar says \(back), not \(first)")
    }
}
