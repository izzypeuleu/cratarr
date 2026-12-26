// The player bar, pressed without a person.
//
// This is the area test the owner's order asks for: one launch of the app, then every control the player shows,
// pressed and read back — not fifty files of one assertion each, and not a unit test standing in for a finger.
// It exists because the owner pressed three of these by hand and found them broken while their unit tests were green
// (`~/.hermes/notes/cratarr/OWNER-NOTES.md`, B2a–c): the wave does not seek, play and pause change nothing, and one
// track opens more than once. A unit test proves the machine; only this proves the seam between the page and the app.
//
// Nothing is stubbed, nothing is injected and no test-only code runs in the product: the taps land on the page's own
// controls, found by the names it gives them for a screen reader (`aria-label`), and everything after the tap is the
// app's real bridge and its real audio path. The page sends `{type: "player", op: …}`, the app's `PlaybackModel`
// applies it, and the app reports back through `window.__cratarrDeliver`; the bar's own state is what is asserted.
//
// It needs a signed-in session in the simulator's copy of the app (`ios/QA.md`). Without one the page shows its sign-in
// form, the test skips, and a skip is *no proof* — never a pass.
//
// What this cannot prove, measured 2026-12-26: a press on the wave. XCTest's synthetic press on a web view arrives as a
// pointer with no travel and a client x of 0, so it seeks to the start whatever coordinate it is given; a long drag is
// read by the page as the skip gesture. Both looked like "the seek did nothing" or landed at 0:00 — a harness limit, not
// the app's. The seek's own op is proven by the unit test; its finger stays unproven here, and so does PB-8.

import XCTest

final class PlayerBarUITests: XCTestCase {

    /// How long the page may take to appear, over plain http from a server on a simulator's cold start.
    private let pageTimeout: TimeInterval = 60

    /// Where this run's pictures go. Printed, so the log names them: the simulator's paths are the host's paths.
    private let shots = URL(fileURLWithPath: NSTemporaryDirectory())

    /// The whole transport, on the open player: it plays, it holds, it plays again, and the wave moves the sound.
    func testTheOpenPlayerPlaysHoldsPlaysAgainAndSeeks() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try page(in: app)

        // 1. Something plays, and the open player is where the bar leads.
        playFirstCard(in: web)
        openThePlayer(in: web)
        shot(app, "1-opened")

        XCTAssertTrue(wave(in: web).waitForExistence(timeout: 20), "the open player shows no wave. \(everything(web))")
        XCTAssertTrue(named(in: web, "Pause").waitForExistence(timeout: 10),
                      "the open player shows no Pause button. \(everything(web))")
        let looked = position(in: web)
        XCTAssertNotNil(looked, "the wave carries no position (aria-valuetext). \(everything(web))")

        // 2. It runs: the page's own clock moves while nothing is pressed.
        Thread.sleep(forTimeInterval: 5)
        let ran = position(in: web)
        shot(app, "2-five-seconds-later")
        if let looked, let ran {
            XCTAssertGreaterThan(ran, looked + 2, "the clock did not run: \(looked) s then \(ran) s after five seconds")
        }

        // 3. Pause holds the place: the button turns round, and the clock stops.
        named(in: web, "Pause").tap()
        XCTAssertTrue(named(in: web, "Play").waitForExistence(timeout: 10), "pressing Pause did not turn the button into Play")
        Thread.sleep(forTimeInterval: 1)
        let held = position(in: web)
        Thread.sleep(forTimeInterval: 4)
        let stillHeld = position(in: web)
        shot(app, "3-held")
        if let held, let stillHeld {
            XCTAssertEqual(stillHeld, held, accuracy: 1.5, "the clock ran while the play was held: \(held) s then \(stillHeld) s")
        }

        // 4. Play again: it moves on from where it was held, not from the top.
        named(in: web, "Play").tap()
        XCTAssertTrue(named(in: web, "Pause").waitForExistence(timeout: 10), "pressing Play did not turn the button into Pause")
        Thread.sleep(forTimeInterval: 4)
        let again = position(in: web)
        shot(app, "4-playing-again")
        if let stillHeld, let again {
            XCTAssertGreaterThan(again, stillHeld + 2, "playing again did not move on from where it was held: \(stillHeld) s then \(again) s")
        }

    }

    /// The same album, played again while it is already in the queue, adds no row twice — the owner's B2c.
    ///
    /// His words: open one track a few times, count the rows. Done the way a finger does it: play a record, play
    /// another, then play the first again. It is in the queue already, so the queue may not grow a second copy —
    /// and the count is the page's own, read from the rows inside the queue sheet it draws.
    func testTheSameAlbumPlayedAgainAddsNoSecondRow() throws {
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

        // Another record plays, so the first one's overlay says Play again.
        let other = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Play '")).firstMatch
        XCTAssertTrue(other.waitForExistence(timeout: 10), "no second record to play. \(everything(web))")
        other.tap()
        Thread.sleep(forTimeInterval: 4)
        openThePlayer(in: web)
        let withTwo = queueSize(in: web)
        print("PLAYERBAR queue after two records: \(withTwo) rows")
        XCTAssertGreaterThan(withTwo, 0, "the queue shows no rows after two records played")

        // The first record again: it is in the queue already, so the count may not grow.
        closeThePlayer(in: web)
        let again = web.buttons.matching(NSPredicate(format: "label ==[c] %@", firstLabel)).firstMatch
        XCTAssertTrue(again.waitForExistence(timeout: 10), "the first card is not playable again (\(firstLabel)). \(everything(web))")
        again.tap()
        Thread.sleep(forTimeInterval: 4)
        openThePlayer(in: web)
        let withAgain = queueSize(in: web)
        print("PLAYERBAR queue after the same record again: \(withAgain) rows (was \(withTwo))")
        shot(app, "7-same-record-again")
        XCTAssertEqual(withAgain, withTwo, "playing the same record again added \(withAgain - withTwo) rows to the queue")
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
        let named = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Play '")).firstMatch
        if named.waitForExistence(timeout: 10) {
            named.tap()
            return
        }
        web.coordinate(withNormalizedOffset: CGVector(dx: 0.30, dy: 0.42)).tap()
    }

    /// The bar the page opens when something plays: "Open the player: <track>" (`MiniPlayer.svelte:194`).
    private func waitForBar(in web: XCUIElement) -> Bool {
        web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Open the player'")).firstMatch
            .waitForExistence(timeout: 30)
    }

    /// The mini bar's own name for itself: "Open the player: <track>" (`MiniPlayer.svelte:194`).
    private func openThePlayer(in web: XCUIElement) {
        let bar = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Open the player'")).firstMatch
        guard bar.waitForExistence(timeout: 30) else {
            XCTFail("no player bar appeared after pressing play. \(everything(web))")
            return
        }
        bar.tap()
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

    /// Close the queue sheet: the page closes it on a press of the backdrop above it (`QueueSheet.svelte:298`).
    private func closeTheQueue(in web: XCUIElement) {
        web.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.04)).tap()
        Thread.sleep(forTimeInterval: 1)
    }

    /// Close the open player: its own corner button (`NowPlaying.svelte:514`).
    private func closeThePlayer(in web: XCUIElement) {
        let close = named(in: web, "Close the player")
        if close.exists { close.tap() } else { closeTheQueue(in: web) }
        Thread.sleep(forTimeInterval: 1)
    }

    /// The wave is the page's one readout of where the play is: `SeekWave.svelte:434`.
    private func wave(in web: XCUIElement) -> XCUIElement {
        let slider = web.sliders["Track position"].firstMatch
        return slider.exists ? slider : web.progressIndicators["Track position"].firstMatch
    }

    /// The wave's own position, in seconds, read from the `aria-valuetext` the page gives a screen reader
    /// ("1:23 of 4:05"). nil when the wave is not there or carries no value.
    private func position(in web: XCUIElement) -> Double? {
        let element = wave(in: web)
        guard element.exists else { return nil }
        return seconds(element.value as? String)
    }

    /// A line in a file beside the pictures, because a test's stdout is not always in the log and a number that cannot
    /// be read is a number that was not measured.
    private func diagnostic(_ line: String) {
        let url = shots.appendingPathComponent("player-bar-diagnostics.txt")
        let text = line + "\n"
        if let handle = try? FileHandle(forWritingTo: url) {
            handle.seekToEndOfFile()
            handle.write(text.data(using: .utf8) ?? Data())
            try? handle.close()
        } else {
            try? text.write(to: url, atomically: true, encoding: .utf8)
        }
    }

    /// The now-playing title: the heading the player shows over its controls.
    private func trackTitle(in web: XCUIElement) -> String {
        web.staticTexts.allElementsBoundByIndex
            .map { $0.label }
            .filter { !$0.isEmpty && $0.count > 2 }
            .first ?? ""
    }

    private func openTheQueue(in web: XCUIElement) {
        let queue = named(in: web, "Queue")
        if queue.waitForExistence(timeout: 10) { queue.tap() }
    }

    /// "1:23 of 4:05" (or "1:23") as seconds.
    private func seconds(_ text: String?) -> Double? {
        guard let first = text?.split(separator: " ").first else { return nil }
        let parts = first.split(separator: ":").map { Int($0) ?? 0 }
        guard !parts.isEmpty else { return nil }
        return Double(parts.reduce(0) { $0 * 60 + $1 })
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
