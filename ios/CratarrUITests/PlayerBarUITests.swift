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

    /// How long the page may take to appear, over plain http from a server on a simulator's cold start.
    private let pageTimeout: TimeInterval = 60

    /// Where this run's pictures go. Printed, so the log names them: the simulator's paths are the host's paths.
    private let shots = URL(fileURLWithPath: NSTemporaryDirectory())

    /// The transport: it plays, it holds, and it plays again from where it was held.
    ///
    /// The Play/Pause button is one control flipping either way (`toggle`), so the row this proves is `PB-11`, and the
    /// clock and the button's own name are the report it proves (`PB-24`). Both `MiniPlayer` and the open `NowPlaying`
    /// expose a control with the same `aria-label`s and both run the same handler, so which of the two a query finds
    /// cannot change the verdict; the wave exists only in the open player, so the position read is the overlay's.
    func testTheOpenPlayerPlaysHoldsAndPlaysAgain() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try page(in: app)

        playFirstCard(in: web)
        openThePlayer(in: web)
        shot(app, "1-opened")

        XCTAssertTrue(wave(in: web).waitForExistence(timeout: 20), "the open player shows no wave. \(everything(web))")
        XCTAssertTrue(named(in: web, "Pause").waitForExistence(timeout: 10),
                      "the open player shows no Pause button. \(everything(web))")
        let looked = try XCTUnwrap(position(in: web), "the wave carries no position (aria-valuetext). \(everything(web))")

        // It runs while nothing is pressed.
        Thread.sleep(forTimeInterval: 5)
        let ran = try XCTUnwrap(position(in: web), "the wave lost its position while playing")
        shot(app, "2-five-seconds-later")
        XCTAssertGreaterThan(ran, looked + 2, "the clock did not run: \(looked) s then \(ran) s after five seconds")

        // Pause holds the place: the button turns round and the clock stops.
        named(in: web, "Pause").tap()
        XCTAssertTrue(named(in: web, "Play").waitForExistence(timeout: 10), "pressing Pause did not turn the button into Play")
        Thread.sleep(forTimeInterval: 1)
        let held = try XCTUnwrap(position(in: web), "the wave lost its position when the play was held")
        Thread.sleep(forTimeInterval: 4)
        let stillHeld = try XCTUnwrap(position(in: web), "the wave lost its position while the play was held")
        shot(app, "3-held")
        XCTAssertEqual(stillHeld, held, accuracy: 1.5, "the clock ran while the play was held: \(held) s then \(stillHeld) s")

        // Play again: it turns back and moves on from where it was held, not from the top.
        named(in: web, "Play").tap()
        XCTAssertTrue(named(in: web, "Pause").waitForExistence(timeout: 10), "pressing Play did not turn the button into Pause")
        Thread.sleep(forTimeInterval: 4)
        let again = try XCTUnwrap(position(in: web), "the wave lost its position after playing again")
        shot(app, "4-playing-again")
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
        let web = try page(in: app)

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
        other.tap()
        Thread.sleep(forTimeInterval: 4)
        let otherPlaying = barLabel(in: web)
        XCTAssertNotEqual(otherPlaying, firstPlaying,
                          "the second record did not take the play: the bar still says \(otherPlaying)")
        openThePlayer(in: web)
        let otherRows = queueSize(in: web)
        print("PLAYERBAR the second record's queue: \(otherRows) rows")
        closeThePlayer(in: web)

        // The first record again, from its own overlay.
        let again = web.buttons.matching(NSPredicate(format: "label ==[c] %@", firstLabel)).firstMatch
        XCTAssertTrue(again.waitForExistence(timeout: 10),
                      "the first card is not playable again (\(firstLabel)). \(everything(web))")
        again.tap()
        Thread.sleep(forTimeInterval: 4)
        let againPlaying = barLabel(in: web)
        XCTAssertEqual(againPlaying, firstPlaying,
                       "the first record did not take the play back: the bar says \(againPlaying), not \(firstPlaying)")
        openThePlayer(in: web)
        let againRows = queueSize(in: web)
        print("PLAYERBAR the same record again: \(againRows) rows (was \(itsRows))")
        shot(app, "5-same-record-again")
        XCTAssertEqual(againRows, itsRows,
                       "playing the same record again left \(againRows) rows where its first play left \(itsRows)")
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

    /// What the bar says plays now: its own name, "Open the player: <track>" (`MiniPlayer.svelte:194`). A record
    /// taking the play changes this string; nothing else does.
    private func barLabel(in web: XCUIElement) -> String {
        web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Open the player'")).firstMatch.label
    }

    /// The bar the page opens when something plays: "Open the player: <track>" (`MiniPlayer.svelte:194`).
    private func waitForBar(in web: XCUIElement) -> Bool {
        web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Open the player'")).firstMatch
            .waitForExistence(timeout: 30)
    }

    /// The bar's own name for itself is the way in: pressing it opens the player.
    private func openThePlayer(in web: XCUIElement) {
        let bar = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Open the player'")).firstMatch
        guard bar.waitForExistence(timeout: 30) else {
            XCTFail("no player bar appeared after pressing play. \(everything(web))")
            return
        }
        bar.tap()
    }

    /// Close the open player: its own corner button (`NowPlaying.svelte:514`).
    private func closeThePlayer(in web: XCUIElement) {
        let close = named(in: web, "Close the player")
        if close.exists {
            close.tap()
        } else {
            web.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.04)).tap()
        }
        Thread.sleep(forTimeInterval: 1)
    }

    /// How many rows the open queue holds, counted from the page's own queue sheet.
    ///
    /// The sheet is drawn over the page, so both trees are in the accessibility snapshot at once and the sheet has no
    /// handle this test can lean on (its dialog role is not exposed as one). What it does carry is a name on every row
    /// — "Menu of <track>" (`QueueSheet.svelte:288`) — and one of its own, "Menu of the queue" (`:352`), which only
    /// exists while the sheet is open. So the rows are the menus counted with the sheet open, less those on the page
    /// behind it, less the sheet's own. Counting is used rather than listing: a queue can hold hundreds of rows, and
    /// one number is one snapshot instead of hundreds.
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

    /// The wave is the page's one readout of where the play is: `SeekWave.svelte:434`. It renames itself when the play
    /// is held — "Track position, paused" — so the name is matched by its beginning, not exactly; an exact match made
    /// the whole pause step read as "the wave is gone" once (measured 2026-12-26).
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

    /// A control by the page's own `aria-label`, exactly. A web view exposes that name as the element's *label*, not
    /// its identifier, so `web.buttons["Pause"]` (which matches identifiers) finds nothing — measured 2026-12-26.
    private func named(in web: XCUIElement, _ label: String) -> XCUIElement {
        web.buttons.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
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
        let url = shots.appendingPathComponent("player-bar-\(name).png")
        try? png.write(to: url)
        print("PLAYERBAR shot \(url.path)")
    }
}
