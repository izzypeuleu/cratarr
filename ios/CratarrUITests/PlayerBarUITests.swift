// The player bar, pressed without a person.
//
// This is the area test the owner's order asks for: one launch of the app, then the controls the player bar shows,
// pressed and read back — not fifty files of one assertion each, and not a unit test standing in for a finger. It
// exists because the owner pressed these by hand and found them broken while their unit tests were green (his notes
// of 2026-12-26: play and pause changed nothing, the wave did not seek, one track opened more than once). A unit test
// proves the machine; only a tap on the page inside the app proves the seam between them.
//
// Nothing is stubbed, nothing is injected and no test-only code runs in the product: the taps land on the page's own
// controls, found by the names it gives a screen reader (`aria-label`), and everything after the tap is the app's real
// bridge and its real audio path. Which op each control sends is not guessed here — it is what the page sends:
// the Play/Pause button sends `toggle` (`web/src/lib/localPlayer.svelte.ts:2446`) and a card's overlay sends `queue`
// (`:2209`), which is why `ios/SPEC.md` names `PB-11` and `PB-1` and not `play`, `pause` or `add`.
//
// It needs a signed-in session in the simulator's copy of the app (`ios/QA.md`). Without one the page shows its sign-in
// form, the test skips, and a skip is *no proof* — never a pass.
//
// What this cannot prove, measured 2026-12-26: a press on the wave. XCTest's synthetic press on a web view arrives as a
// pointer with no travel and a client x of 0, so it seeks to the start whatever coordinate it is given; a long drag is
// read by the page as the skip gesture. Both looked like "the seek did nothing" or landed at 0:00 — a harness limit, not
// the app's. The seek's own op is proven by the unit test; its finger stays unproven here, and so does `PB-8`.

import XCTest

final class PlayerBarUITests: XCTestCase {

    /// The transport: it plays, it holds, and it plays again from where it was held.
    ///
    /// The Play/Pause button is one control flipping either way (`toggle`), so the row this proves is `PB-11`, and the
    /// clock and the button's own name are the report it proves (`PB-24`). Both `MiniPlayer` and the open `NowPlaying`
    /// expose a control with the same `aria-label`s and both run the same handler, so which of the two a query finds
    /// cannot change the verdict; the wave exists only in the open player, so the position read is the overlay's.
    func testTheOpenPlayerPlaysHoldsAndPlaysAgain() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try signedInPage(in: app)

        playFirstCard(in: web)
        openThePlayer(in: web)
        shot(app, "1-opened", tag: "player-bar")

        XCTAssertTrue(wave(in: web).waitForExistence(timeout: 20), "the open player shows no wave. \(everything(web))")
        XCTAssertTrue(named(in: web, "Pause").waitForExistence(timeout: 10),
                      "the open player shows no Pause button. \(everything(web))")
        let looked = try XCTUnwrap(position(in: web), "the wave carries no position (aria-valuetext). \(everything(web))")

        // It runs while nothing is pressed.
        Thread.sleep(forTimeInterval: 5)
        let ran = try XCTUnwrap(position(in: web), "the wave lost its position while playing")
        shot(app, "2-five-seconds-later", tag: "player-bar")
        XCTAssertGreaterThan(ran, looked + 2, "the clock did not run: \(looked) s then \(ran) s after five seconds")

        // Pause holds the place: the button turns round and the clock stops.
        named(in: web, "Pause").tap()
        XCTAssertTrue(named(in: web, "Play").waitForExistence(timeout: 10), "pressing Pause did not turn the button into Play")
        Thread.sleep(forTimeInterval: 1)
        let held = try XCTUnwrap(position(in: web), "the wave lost its position when the play was held")
        Thread.sleep(forTimeInterval: 4)
        let stillHeld = try XCTUnwrap(position(in: web), "the wave lost its position while the play was held")
        shot(app, "3-held", tag: "player-bar")
        XCTAssertEqual(stillHeld, held, accuracy: 1.5, "the clock ran while the play was held: \(held) s then \(stillHeld) s")

        // Play again: it turns back and moves on from where it was held, not from the top.
        named(in: web, "Play").tap()
        XCTAssertTrue(named(in: web, "Pause").waitForExistence(timeout: 10), "pressing Play did not turn the button into Pause")
        Thread.sleep(forTimeInterval: 4)
        let again = try XCTUnwrap(position(in: web), "the wave lost its position after playing again")
        shot(app, "4-playing-again", tag: "player-bar")
        XCTAssertGreaterThan(again, stillHeld + 2,
                             "playing again did not move on from where it was held: \(stillHeld) s then \(again) s")
    }

    /// The same record, played again, leaves the queue as it was — the owner's "one track opens more than once".
    ///
    /// A card's overlay sends `queue`, which replaces the queue rather than appending to it, so re-opening a record must
    /// land on that record's own rows and not on its rows plus another copy. The count is the page's own, read from the
    /// rows inside the queue sheet it draws.
    func testPlayingTheSameRecordAgainLeavesTheSameQueue() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try signedInPage(in: app)

        // A card's play overlay is named for its record: "Play <record>". The name is kept so the same one can be
        // pressed again after another record has taken the play.
        let first = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Play '")).firstMatch
        XCTAssertTrue(first.waitForExistence(timeout: 20), "the home screen offers nothing to play. \(everything(web))")
        let firstLabel = first.label
        first.tap()
        XCTAssertTrue(waitForBar(in: web), "no player bar appeared after pressing play. \(everything(web))")
        let firstPlaying = barLabel(in: web)

        openThePlayer(in: web)
        let itsRows = queueSize(in: web)
        print("PLAYERBAR the first record's queue: \(itsRows) rows")
        XCTAssertGreaterThan(itsRows, 0, "the queue shows no rows after a record started")

        // Another record is what the page plays next; the first one's overlay says Play again by then.
        closeThePlayer(in: web)
        let other = web.buttons
            .matching(NSPredicate(format: "label BEGINSWITH[c] 'Play ' AND label !=[c] %@", firstLabel))
            .firstMatch
        XCTAssertTrue(other.waitForExistence(timeout: 10), "no second record to play. \(everything(web))")
        let otherLabel = other.label
        let otherPlaying = try pressPlay(otherLabel, in: web, until: { $0 != firstPlaying },
                                     what: "the play never left \(firstPlaying)")
        XCTAssertNotEqual(otherPlaying, firstPlaying,
                          "the second record did not take the play: the bar still says \(otherPlaying)")
        openThePlayer(in: web)
        let otherRows = queueSize(in: web)
        print("PLAYERBAR the second record's queue: \(otherRows) rows")
        closeThePlayer(in: web)

        // The first record again, from its own overlay.
        let againPlaying = try pressPlay(firstLabel, in: web, until: { $0 == firstPlaying },
                                     what: "the play never returned to \(firstPlaying)")
        XCTAssertEqual(againPlaying, firstPlaying,
                       "the first record did not take the play back: the bar says \(againPlaying), not \(firstPlaying)")
        openThePlayer(in: web)
        let againRows = queueSize(in: web)
        print("PLAYERBAR the same record again: \(againRows) rows (was \(itsRows))")
        shot(app, "5-same-record-again", tag: "player-bar")
        XCTAssertEqual(againRows, itsRows,
                       "playing the same record again left \(againRows) rows where its first play left \(itsRows)")
    }

    /// Every body in this area polls the bar helper while the page re-renders, and a poll that lands in the gap —
    /// a re-render has emptied the tree and not yet painted it back — raises a snapshot failure that reads as an app
    /// fault and is not: a raised "Failed to get matching snapshot: No matches found" mid-poll is a false red. This
    /// body pins the helper's contract — a read of a page with no bar answers "(no player bar)" instead of raising.
    /// It reads the real bar first, so the sentinel cannot be what the helper always says, then reads a name no
    /// control in the page carries.
    func testAMissingBarReadsAsAbsentInsteadOfRaising() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try signedInPage(in: app)

        playFirstCard(in: web)
        XCTAssertTrue(waitForBar(in: web), "no player bar appeared after pressing play. \(everything(web))")
        let real = barLabel(in: web)
        XCTAssertTrue(real.hasPrefix("Open the player"),
                      "the bar does not read as the bar: \(real) — the sentinel below proves nothing")

        let absent = barLabel(in: web, matching: "label ==[c] 'no control in this page carries this name'")
        XCTAssertEqual(absent, "(no player bar)",
                       "reading a name nothing carries raised or answered \(absent) instead of \"(no player bar)\"")
    }

    /// The press that did not take the play, thrown so the body stops instead of walking on into the queue
    /// assertion with the wrong record playing — the shape `SystemSheetsUITests` uses for the same reason.
    private struct PressError: Error { let said: String }

    /// Press the card whose overlay reads `label`, and require the bar to take the play where `until` says.
    ///
    /// A card the home screen draws is often **not on the screen**: measured 2026-12-28, the second record's
    /// overlay sat at y=1495 in a web view 778 high, so it was in the tree and nowhere near the viewport. A bare
    /// `.tap()` scrolls it into view itself, and that scroll racing the page's own re-render is what swallowed a
    /// press: the full suite (`ios/check.sh`, this body red at 42 s) left the bar on the *second* record and the
    /// queue at that record's 5 rows, which reads exactly like "re-opening a record appends its rows" and is not.
    ///
    /// So a press is never trusted on its own, and `SystemSheetsUITests.pressEntry` is the shape followed here:
    /// the card is scrolled to deliberately (a reading of its own frame decides which way), re-resolved for every
    /// attempt, pressed only when it is hittable and its centre is inside the web view (a shelf scrolls sideways,
    /// and a clipped card's centre lands on its neighbour), and then waited on for the page's own *witness* — the
    /// bar naming another record, a consequence no tap can fake. Every attempt is printed.
    ///
    /// It throws rather than returning, so a press the page never took cannot fall through into the queue count and
    /// accuse the app of appending rows.
    private func pressPlay(_ label: String, in web: XCUIElement, until: (String) -> Bool,
                           what: String) throws -> String {
        var presses = 0
        for attempt in 1...3 {
            let card = web.buttons.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
            let exists = card.waitForExistence(timeout: 10)
            if exists { scrollToTheCard(card, in: web) }
            let frame = exists ? card.frame : .zero
            let bounds = web.frame
            let hittable = exists && card.isHittable
            guard hittable, centreIsOnThePage(frame, of: bounds) else {
                print("PLAYERBAR attempt \(attempt): \(label) not pressed — exists \(exists), hittable \(hittable),"
                      + " frame \(frame) in web \(bounds)")
                Thread.sleep(forTimeInterval: 0.5)
                continue
            }
            presses += 1
            card.tap()
            let deadline = Date().addingTimeInterval(8)
            while Date() < deadline {
                let now = barLabel(in: web)
                if until(now) { return now }
                Thread.sleep(forTimeInterval: 0.5)
            }
            print("PLAYERBAR press \(presses) of \(label) did not take the play: the bar says \(barLabel(in: web))")
        }
        throw PressError(said: "the press on \(label) was delivered \(presses) time(s) and \(what);"
                         + " the bar says \(barLabel(in: web)). \(everything(web))")
    }

    /// Scroll the card into the viewport, along the axis that is out of it. Bounded, and it gives up as soon as a
    /// gesture moves nothing — a page that will not move is a card that cannot be reached, and the caller fails
    /// with its frame printed.
    ///
    /// The home screen is a vertical list *of* sideways shelves, so the axes are not interchangeable: the vertical
    /// one is settled first, and only then a sideways-clipped card is turned into view. A drag at a clamped height
    /// would otherwise turn whatever shelf happens to be at that height instead of this card's row (raised by
    /// #152's review; the horizontal case has not been reproduced — no card in these runs was clipped sideways).
    ///
    /// One snapshot per iteration: `before` and `bounds` are read once and used for the decision, the gesture and
    /// the "did it move" test, so a re-render cannot make the comparison disagree with the condition.
    private func scrollToTheCard(_ card: XCUIElement, in web: XCUIElement) {
        for _ in 1...12 {
            guard card.exists else { return }
            let before = card.frame
            let bounds = web.frame
            if card.isHittable, centreIsOnThePage(before, of: bounds) { return }
            if before.midY < bounds.minY + 8 {
                web.swipeDown(velocity: .slow)
            } else if before.midY > bounds.maxY - 8 {
                web.swipeUp(velocity: .slow)
            } else if before.midX > bounds.maxX - 8 || before.midX < bounds.minX + 8 {
                turnTheShelf(before, in: web, bounds: bounds)
            } else {
                return // inside the viewport on both axes: nothing to scroll, and the caller's guard says why
            }
            Thread.sleep(forTimeInterval: 0.6)
            if card.exists, card.frame == before { return }
        }
    }

    /// Turn the shelf the card is in: a drag at the card's own height, rightward cards pulled left. The height is
    /// clamped because a coordinate outside the web view would not be delivered at all.
    private func turnTheShelf(_ frame: CGRect, in web: XCUIElement, bounds: CGRect) {
        guard bounds.height > 0 else { return }
        let y = min(max((frame.midY - bounds.minY) / bounds.height, 0.1), 0.9)
        let leftward = frame.midX > bounds.maxX - 8
        let from = web.coordinate(withNormalizedOffset: CGVector(dx: leftward ? 0.85 : 0.15, dy: y))
        let to = web.coordinate(withNormalizedOffset: CGVector(dx: leftward ? 0.15 : 0.85, dy: y))
        from.press(forDuration: 0.05, thenDragTo: to)
    }

    /// A card's own centre has to sit inside the web view: a shelf scrolls sideways, and a clipped card is
    /// hittable while its centre is over its neighbour (the trap `SystemSheetsUITests.tapPointIsInView` records
    /// for a sheet row, here for a shelf).
    private func centreIsOnThePage(_ frame: CGRect, of bounds: CGRect) -> Bool {
        frame.midX > bounds.minX + 8 && frame.midX < bounds.maxX - 8
            && frame.midY > bounds.minY + 8 && frame.midY < bounds.maxY - 8
    }

    private func queueSize(in web: XCUIElement) -> Int {
        let behind = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Menu of '")).count
        openTheQueue(in: web)
        let sheet = web.buttons.matching(NSPredicate(format: "label ==[c] 'Menu of the queue'")).firstMatch
        guard sheet.waitForExistence(timeout: 15) else {
            XCTFail("the queue did not open. \(everything(web))")
            return -1
        }
        let withSheet = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Menu of '")).count
        closeTheQueue(in: web)
        return max(0, withSheet - behind - 1)
    }

    private func openTheQueue(in web: XCUIElement) {
        let queue = named(in: web, "Queue")
        if queue.waitForExistence(timeout: 10) { queue.tap() }
    }

    /// Close the queue sheet: the page closes it on a press of the backdrop above it (`QueueSheet.svelte:298`).
    private func closeTheQueue(in web: XCUIElement) {
        web.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.04)).tap()
        Thread.sleep(forTimeInterval: 1)
    }

    /// A control by the page's own `aria-label`, exactly. A web view exposes that name as the element's *label*, not
    /// its identifier, so `web.buttons["Pause"]` (which matches identifiers) finds nothing — measured 2026-12-26.
    private func named(in web: XCUIElement, _ label: String) -> XCUIElement {
        web.buttons.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
    }
}
