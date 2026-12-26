// The transport, pressed without a person: Next, and Previous.
//
// The owner's order is that a row a person can see is proven by a finger, not by a unit test. This file carries `PB-6`
// (next) with a real proof, and the half of `PB-7` (previous) that a finger can currently prove. Both are app-driven,
// which is what makes a tap real evidence here: while the app's player is the one playing, the page's own
// `next()`/`previous()` only send the op (`web/src/lib/localPlayer.svelte.ts:2507`, `:2529`) and wait for the app's
// report — so a track name that changes, or a position that drops to zero, can only have come back from the app over
// the bridge. Nothing is stubbed, nothing is injected, and no test-only code runs in the product.
//
//   PB-6 — "The track after, at its start." Pressing Next changes what the page says plays, and the new track starts at
//          its beginning rather than at the old track's position. Proven.
//   PB-7 — "under three seconds in, the track before; past three, the same track again from its start"
//          (`PlayerTests.testPreviousPastTheRestartThresholdRestartsTheCurrentTrack`, `…NearTheStartOfTheTrackGoesToTheTrackBefore`).
//          The second half is proven here (a press 8 s in restarts the track at 0:00). **The first half is not**, and
//          the row stays `Planned:` until it is — see below.
//
// What was measured on the first half, 2026-12-26, three ways, all on a signed-in simulator against the owner's server:
// pressing "Previous track" while the track is 0.5–2 s in left that same track playing and its clock running (it did not
// step back, and it did not restart either — so the press did not reach the app's `previous` at all). Tried and
// dropped: a stale element reference (re-resolved and tapped in one step, with `isHittable` asserted first), and a
// longer settle after Next. The app's own seam is unit-tested and green (`PlayerReportTests` asserts `previous` from
// track 1 back to 0), so the loss is between the page and the app and is not yet found. It is written down here rather
// than asserted, because a test that asserts it today would be red, and a test that skips it would be no proof at all.
//
// It needs a signed-in session in the simulator's copy of the app (`ios/QA.md`). Without one the page shows its sign-in
// form, the test skips, and a skip is *no proof* — never a pass.

import XCTest

final class QueueAreaUITests: XCTestCase {

    /// How long the page may take to appear, over plain http from a server on a simulator's cold start.
    private let pageTimeout: TimeInterval = 60

    /// Where this run's pictures go. Printed, so the log names them: the simulator's paths are the host's paths.
    private let shots = URL(fileURLWithPath: NSTemporaryDirectory())

    /// `PB-6`: Next goes to the track after, at its start.
    ///
    /// One launch, one play, then the control the open player carries — named by the page itself "Next track"
    /// (`NowPlaying.svelte:556`). The playing track's name is read from the mini player's own label, "Open the player:
    /// <track>" (`MiniPlayer.svelte:194`), because that string changes exactly when the app reports a different index;
    /// the position is the wave's `aria-valuetext`, which is the app's own report.
    func testNextMovesOnAndStartsTheTrackItReaches() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try page(in: app)

        playFirstCard(in: web)
        XCTAssertTrue(waitForBar(in: web), "no player bar appeared after pressing play. \(everything(web))")
        let first = barLabel(in: web)
        XCTAssertFalse(first.isEmpty, "the player bar carries no name. \(everything(web))")

        openThePlayer(in: web)
        XCTAssertTrue(wave(in: web).waitForExistence(timeout: 20), "the open player shows no wave. \(everything(web))")
        let next = try XCTUnwrap(control(in: web, "Next track"), "the open player shows no Next. \(everything(web))")
        XCTAssertTrue(next.isEnabled, "Next is disabled: the first card's record has one track, nothing to move on to")
        next.tap()
        Thread.sleep(forTimeInterval: 0.5)
        let atStart = try XCTUnwrap(position(in: web), "the wave carries no position after Next. \(everything(web))")
        shot(app, "1-after-next")
        closeThePlayer(in: web)
        XCTAssertTrue(waitForBar(in: web), "the player bar went away after Next. \(everything(web))")
        let second = barLabel(in: web)
        print("QUEUEAREA next: \(first) -> \(second), \(atStart) s in")
        XCTAssertNotEqual(second, first, "Next did not change what plays: the bar still says \(second)")
        XCTAssertLessThan(atStart, 6, "the track after did not start at its beginning: \(atStart) s in half a second after Next")
    }

    /// The half of `PB-7` a finger can prove: past the three-second restart threshold, the same track again from its
    /// start. The track is deliberately not the queue's first, where "restart" is the only thing `previous` can do
    /// (the row's own unit body), so the press has a track before it and a restart is a real choice.
    func testPreviousPastTheThresholdRestartsTheTrack() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try page(in: app)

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
        shot(app, "2-restarted")
        print("QUEUEAREA previous past the threshold: \(beforeRestart) s -> \(restarted) s")
        XCTAssertLessThan(restarted, 2, "Previous past the threshold did not restart the track: \(restarted) s in")

        // The same track, not the one before: the audio went back to this track's start, which is what the row says.
        closeThePlayer(in: web)
        XCTAssertTrue(waitForBar(in: web), "the player bar went away after Previous. \(everything(web))")
        let after = barLabel(in: web)
        XCTAssertNotEqual(after, first, "Previous past the threshold left the track for the one before it: \(after)")
        XCTAssertFalse(after.isEmpty, "the player bar carries no name after Previous")
    }

    // MARK: - the page's own handles

    private func page(in app: XCUIApplication) throws -> XCUIElement {
        let web = app.webViews.firstMatch
        guard web.waitForExistence(timeout: pageTimeout) else {
            XCTFail("the page never appeared; is CRATARR_SERVER_URL set on this build, and is the server up?")
            throw XCTSkip("no page")
        }
        let signedIn = web.staticTexts
            .containing(NSPredicate(format: "label CONTAINS[c] 'for you' OR label CONTAINS[c] 'Crates'"))
            .firstMatch
        guard signedIn.waitForExistence(timeout: pageTimeout) else {
            throw XCTSkip("the page is showing its sign-in form: sign in once in this simulator (ios/QA.md), then re-run")
        }
        return web
    }

    /// Press the first card's play overlay. `CoverPlay.svelte` names it `Play <label>`, so the name is the contract.
    private func playFirstCard(in web: XCUIElement) {
        let first = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Play '")).firstMatch
        if first.waitForExistence(timeout: 20) {
            first.tap()
            return
        }
        web.coordinate(withNormalizedOffset: CGVector(dx: 0.30, dy: 0.42)).tap()
    }

    /// What the bar says plays now: its own name, "Open the player: <track>" (`MiniPlayer.svelte:194`).
    private func barLabel(in web: XCUIElement) -> String {
        web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Open the player'")).firstMatch.label
    }

    private func waitForBar(in web: XCUIElement) -> Bool {
        web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Open the player'")).firstMatch
            .waitForExistence(timeout: 30)
    }

    /// The bar's own name for itself is the way in: pressing it opens the player.
    private func openThePlayer(in web: XCUIElement) {
        let bar = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Open the player'")).firstMatch
        guard bar.waitForExistence(timeout: 30) else {
            XCTFail("no player bar to open. \(everything(web))")
            return
        }
        bar.tap()
    }

    /// Close the open player: its own corner button (`NowPlaying.svelte:514`).
    private func closeThePlayer(in web: XCUIElement) {
        let close = web.buttons.matching(NSPredicate(format: "label ==[c] 'Close the player'")).firstMatch
        if close.exists {
            close.tap()
        } else {
            web.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.04)).tap()
        }
        Thread.sleep(forTimeInterval: 1)
    }

    /// A control by the page's own `aria-label`, exactly. A web view exposes that name as the element's *label*, not
    /// its identifier, so `web.buttons["Next track"]` (which matches identifiers) finds nothing — measured 2026-12-26.
    private func control(in web: XCUIElement, _ label: String) -> XCUIElement? {
        let button = web.buttons.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
        return button.waitForExistence(timeout: 10) ? button : nil
    }

    /// A control pressed at the last possible moment: resolved and tapped in one step, because a reference held across
    /// a second of the page's own re-render is a reference to a node that has gone, and a tap on that node does nothing
    /// — which reads exactly like an app that ignored the press.
    private func press(in web: XCUIElement, _ label: String) throws {
        let button = try XCTUnwrap(control(in: web, label), "the open player shows no \(label). \(everything(web))")
        XCTAssertTrue(button.isHittable, "\(label) is not hittable. \(everything(web))")
        button.tap()
    }

    /// The wave is the page's one readout of where the play is: `SeekWave.svelte:434`. It renames itself when the play
    /// is held — "Track position, paused" — so the name is matched by its beginning, not exactly.
    private func wave(in web: XCUIElement) -> XCUIElement {
        let slider = web.sliders.matching(NSPredicate(format: "label BEGINSWITH[c] 'Track position'")).firstMatch
        return slider.exists
            ? slider
            : web.progressIndicators.matching(NSPredicate(format: "label BEGINSWITH[c] 'Track position'")).firstMatch
    }

    /// The wave's own position, in seconds, read from the `aria-valuetext` the page gives a screen reader
    /// ("1:23 of 4:05"). nil when the wave is not there or does not carry a time it can parse.
    private func position(in web: XCUIElement) -> Double? {
        let element = wave(in: web)
        guard element.exists else { return nil }
        return seconds(element.value as? String)
    }

    /// "1:23 of 4:05" (or "1:23") as seconds; nil when any part is not a number, so a placeholder readout cannot pass
    /// as 0:00 and make a clock that never ran look like a clock at the start.
    private func seconds(_ text: String?) -> Double? {
        guard let first = text?.split(separator: " ").first else { return nil }
        var total: Double = 0
        for part in first.split(separator: ":") {
            guard let value = Int(part) else { return nil }
            total = total * 60 + Double(value)
        }
        return total
    }

    /// What the screen holds, for a failure a person can read: the first names of every kind that carries one.
    private func everything(_ web: XCUIElement) -> String {
        let buttons = web.buttons.allElementsBoundByIndex.prefix(20).map { $0.label }.joined(separator: " | ")
        let texts = web.staticTexts.allElementsBoundByIndex.prefix(20).map { $0.label }.joined(separator: " | ")
        return "Buttons: \(buttons). Text: \(texts)"
    }

    /// A picture of what the screen shows right now, written where the host can read it and printed so the log names it.
    private func shot(_ app: XCUIApplication, _ name: String) {
        let png = XCUIScreen.main.screenshot().pngRepresentation
        let url = shots.appendingPathComponent("queue-area-\(name).png")
        try? png.write(to: url)
        print("QUEUEAREA shot \(url.path)")
    }
}
