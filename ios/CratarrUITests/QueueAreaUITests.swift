// The transport, pressed without a person: Next, and Previous.
//
// The owner's order is that a row a person can see is proven by a finger, not by a unit test. This file carries `PB-6`
// (next) with a real proof, and the half of `PB-7` (previous) that a finger can currently prove. Both are app-driven,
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
//          exactly three seconds steps back). The second half is proven here (a press 4 s in restarts the track at
//          0:00). **The first half is not**, and the row stays `Planned:` until it is — see below.
//
// What was measured on the first half, 2026-12-26, three ways, all on a signed-in simulator against the owner's server:
// pressing "Previous track" while the track is 0.5–2 s in left that same track playing and its clock running (it did not
// step back, and it did not restart either — so the press did not reach the app's `previous` at all). Tried and
// dropped: a stale element reference (re-resolved and tapped in one step, with `isHittable` asserted first), and a
// longer settle after Next. The app's own seam is unit-tested and green (`PlayerReportTests` asserts `previous` from
// track 1 back to 0), so the loss is between the page and the app and is not yet found. It is written down here rather
// than asserted, because a test that asserts it today would be red, and a test that skips it would be no proof at all.
//
// The handles (`signedInPage`, `control`, `press`, `wave`, `position`, `barLabel`, …) are in `PageHandles.swift`, shared
// with the other area tests so that "what the page calls this control" has one definition.
//
// It needs a signed-in session in the simulator's copy of the app (`ios/QA.md`). Without one the page shows its sign-in
// form, the test skips, and a skip is *no proof* — never a pass.

import XCTest

final class QueueAreaUITests: XCTestCase {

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
        Thread.sleep(forTimeInterval: 4)

        let beforeRestart = try XCTUnwrap(position(in: web), "the wave carries no position before Previous")
        XCTAssertGreaterThan(beforeRestart, 3, "the play had not reached the restart threshold: \(beforeRestart) s")
        try press(in: web, "Previous track")
        Thread.sleep(forTimeInterval: 0.8)
        let restarted = try XCTUnwrap(position(in: web), "the wave carries no position after the restart")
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
}
