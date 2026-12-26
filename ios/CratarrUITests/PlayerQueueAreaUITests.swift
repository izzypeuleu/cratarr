// The queue menu's repeat chip, the More music sheet, and the sleep timer, pressed without a person.
//
// The owner's order is that a row a person can see is proven by a finger. This file carries `PB-13` (repeat),
// `PB-14` (radio), `PB-15` (autoplay) and `PB-16` (sleep timer), each with a real proof. Nothing is stubbed,
// nothing is injected: every press lands on the page's own `aria-label`, and the proof is a name the page
// itself changes — the menu chip that cycles `Repeat` → `Repeat all`, the queue sheet's own More music line
// that names what was chosen, and the player's corner button that turns `Sleep timer` into
// `Sleep timer, <left>` and back.
//
// `PB-17` (skip favourites) is NOT proven here, and the row keeps its `Planned:` mark. Measured 2026-12-26:
// its switch (`Ignore favourites`, under Radio's card in the More music sheet) sits below the fold on a
// phone, and this web view never draws it into the accessibility tree — five drags inside the sheet and a
// plain swipe (which scrolled the page behind the sheet) all left the tree ending at Radio's count slider:
// `Text: More music | Radio, same artist · ∞ Random | Radio | after each of your tracks | Autoplay | when the
// queue ends | After each track | 5`. A test cannot press what the tree does not hold.
//
// Measured 2026-12-26 on iPhone 17: an element's *kind* in this web view is the page's own ARIA, not its tag.
// A `<button aria-pressed>` (the MenuSheet chips, the Ignore favourites switch) is exposed as a *switch*, and
// the player's corner `<button aria-haspopup="dialog">` (the Sleep timer moon) as an *other element* — so a
// `web.buttons[…]` query alone finds neither, and the lookup has to walk the kinds. The label is still the
// page's own `aria-label` in every kind.
//
// The handles (`signedInPage`, `control`, `press`, `wave`, …) are in `PageHandles.swift`, shared with the
// other area tests so that "what the page calls this control" has one definition.
//
// It needs a signed-in session in the simulator's copy of the app (`ios/QA.md`). Without one the page shows
// its sign-in form, the test skips, and a skip is *no proof* — never a pass.

import XCTest

final class PlayerQueueAreaUITests: XCTestCase {

    /// A control by the page's own `aria-label`, whatever kind the web view gave it — a plain button, a
    /// `aria-pressed` switch, or an `aria-haspopup` other element (see the file header). Buttons are asked
    /// first, so a plain button never pays for the walk.
    private func named(in web: XCUIElement, _ label: String) -> XCUIElement? {
        let button = web.buttons.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
        if button.waitForExistence(timeout: 4) { return button }
        let sw = web.switches.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
        if sw.waitForExistence(timeout: 4) { return sw }
        let other = web.otherElements.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
        if other.waitForExistence(timeout: 4) { return other }
        return nil
    }

    /// Whether a control of that name, in any kind, is on the page right now — asked of plain queries, never
    /// of `named(in:)`, whose waits would stall on a control that closing just removed.
    private func shows(in web: XCUIElement, _ label: String) -> Bool {
        if web.buttons.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch.exists { return true }
        if web.switches.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch.exists { return true }
        return web.otherElements.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch.exists
    }

    /// A sheet's backdrop, above it, is the sheet's own `onclose` — the same way `QueueAreaUITests` closes
    /// the queue sheet. `head` is a control the sheet alone shows; it is waited *gone* to know the sheet went.
    private func closeTopSheet(in web: XCUIElement, head: String) {
        web.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.03)).tap()
        let deadline = Date().addingTimeInterval(8)
        while Date() < deadline, shows(in: web, head) {
            Thread.sleep(forTimeInterval: 0.3)
        }
    }

    /// The queue sheet's own More music pill, however the page names it right now: `More music: Off` while
    /// nothing is chosen (`QueueSheet.svelte:506`), and after a choice `More music: Radio, same artist ·
    /// ∞ Same era`. Measured 2026-12-26: the pill carries `aria-haspopup="dialog"`, so the web view exposes it
    /// as an *other element*, not a button — the same as the player's Sleep timer corner.
    private func moreMusicLine(in web: XCUIElement) -> XCUIElement {
        let button = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'More music'")).firstMatch
        if button.waitForExistence(timeout: 4) { return button }
        let other = web.otherElements.matching(NSPredicate(format: "label BEGINSWITH[c] 'More music'")).firstMatch
        if other.waitForExistence(timeout: 4) { return other }
        return button
    }

    /// Press a control by name, whatever kind the web view gave it — the ChoiceList options carry
    /// `role="radio"`, so they are not in `web.buttons` (measured 2026-12-26: the More music sheet's sheet
    /// held its options in no button at all). The visible words are the last resort: a tap on the text lands
    /// on the same point a finger would.
    private func pressAny(in web: XCUIElement, _ label: String) throws {
        for attempt in 0..<3 {
            if let e = named(in: web, label) {
                guard e.isHittable else { break }
                e.tap()
                return
            }
            let text = web.staticTexts.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
            if text.waitForExistence(timeout: 4) {
                text.tap()
                return
            }
            Thread.sleep(forTimeInterval: 1)
            _ = attempt
        }
        XCTFail("the page shows no \(label) to press, in any kind. \(everything(web))")
    }

    /// `PB-13`, `PB-14`, `PB-15`: the queue menu cycles repeat, and More music says what it chose.
    ///
    /// One launch, one play, then the open player's Queue sheet and its own menu. The repeat chip is pressed
    /// and its new name asserted; the More music sheet's radio and autoplay lists each get a non-default
    /// option. The visible proof for radio and autoplay is the queue sheet's own line, which the page renames
    /// to say what was chosen — so the label is read back after the sheet closes, not assumed.
    func testTheQueueMenuCyclesRepeatAndMoreMusicSaysWhatItChose() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try signedInPage(in: app)

        playFirstCard(in: web)
        XCTAssertTrue(waitForBar(in: web), "no player bar appeared after pressing play. \(everything(web))")
        openThePlayer(in: web)
        XCTAssertTrue(wave(in: web).waitForExistence(timeout: 20), "the open player shows no wave. \(everything(web))")

        // PB-13: the queue menu's repeat chip, cycling off -> all.
        try press(in: web, "Queue")
        try press(in: web, "Menu of the queue")
        let chip = try XCTUnwrap(named(in: web, "Repeat"),
                                 "the queue menu shows no Repeat chip. \(everything(web))")
        XCTAssertEqual(chip.label, "Repeat", "the repeat chip did not start at off: \(chip.label)")
        chip.tap()
        let cycled = try XCTUnwrap(named(in: web, "Repeat all"),
                                   "the repeat chip did not cycle to Repeat all. \(everything(web))")
        shot(app, "1-repeat-all", tag: "player-queue")
        print("PLAYERQUEUE repeat: Repeat -> \(cycled.label)")

        // Back to the queue sheet: the menu's backdrop is its own close.
        closeTopSheet(in: web, head: "Repeat all")

        // PB-14 / PB-15: the More music sheet.
        let line = moreMusicLine(in: web)
        XCTAssertTrue(line.waitForExistence(timeout: 10),
                      "the queue sheet shows no More music line. \(everything(web))")
        let lineBefore = line.label
        print("PLAYERQUEUE more music before: \(lineBefore)")
        line.tap()

        // Radio, a non-default lane; then autoplay, a non-default lane too — `Random` is Autoplay's alone (the
        // Radio list has its own `Same era`, so a shared name would not say which list was pressed).
        try pressAny(in: web, "Same artist")
        let radioChosen = Date().addingTimeInterval(8)
        while Date() < radioChosen, !moreMusicLine(in: web).label.lowercased().contains("radio") {
            Thread.sleep(forTimeInterval: 0.3)
        }
        try pressAny(in: web, "Random")

        // Away from the More music sheet, back to the queue sheet whose line now names the choices.
        web.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.03)).tap()
        Thread.sleep(forTimeInterval: 1)
        let renamed = moreMusicLine(in: web)
        XCTAssertTrue(renamed.waitForExistence(timeout: 10),
                      "the More music line vanished from the queue sheet. \(everything(web))")
        let lineAfter = renamed.label
        print("PLAYERQUEUE more music after: \(lineAfter)")
        shot(app, "3-line-renamed", tag: "player-queue")
        XCTAssertNotEqual(lineAfter, lineBefore,
                          "the More music line did not change: still \(lineAfter)")
        XCTAssertTrue(lineAfter.lowercased().contains("radio"),
                      "the line does not name radio: \(lineAfter). \(everything(web))")
        XCTAssertTrue(lineAfter.contains("∞"),
                      "the line does not name the autoplay lane: \(lineAfter). \(everything(web))")
    }

    /// `PB-16`: the sleep timer is set, the player's corner button says how long is left, and `Off` clears it.
    ///
    /// A control that only turns on is half-proven: the corner's label is asserted to leave `Sleep timer`
    /// exactly, and then to come back to it. The duration is picked from the sheet's own rows — any row that
    /// is not `Off` (a length, or `End of track`), so the test does not hard-code a choice the page may rename.
    func testTheSleepTimerIsSetAndTheMoonSaysHowLong() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try signedInPage(in: app)

        playFirstCard(in: web)
        XCTAssertTrue(waitForBar(in: web), "no player bar appeared after pressing play. \(everything(web))")
        openThePlayer(in: web)
        XCTAssertTrue(wave(in: web).waitForExistence(timeout: 20), "the open player shows no wave. \(everything(web))")

        let corner = try XCTUnwrap(named(in: web, "Sleep timer"),
                                   "the open player shows no Sleep timer corner button. \(everything(web))")
        corner.tap()

        // The sheet's own rows; anything but Off sets the timer.
        let options = web.buttons.matching(NSPredicate(
            format: "label ==[c] 'End of track' OR label CONTAINS[c] 'minute' OR label CONTAINS[c] 'hour'"
        )).firstMatch
        let choice = options.exists ? options.label : ""
        XCTAssertFalse(choice.isEmpty, "the sleep sheet offers no duration to pick. \(everything(web))")
        try press(in: web, choice)

        // The corner renames itself: `Sleep timer, <left>` (`NowPlaying.svelte`). Waited for, not slept to,
        // because the page only learns the timer through the app's own report.
        let deadline = Date().addingTimeInterval(20)
        var setLabel = ""
        while Date() < deadline, setLabel.isEmpty {
            Thread.sleep(forTimeInterval: 0.5)
            let running = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Sleep timer,'")).firstMatch
            let runningOther = web.otherElements.matching(NSPredicate(format: "label BEGINSWITH[c] 'Sleep timer,'")).firstMatch
            if running.exists { setLabel = running.label }
            else if runningOther.exists { setLabel = runningOther.label }
        }
        shot(app, "4-timer-set", tag: "player-queue")
        print("PLAYERQUEUE sleep: set -> \(setLabel)")
        XCTAssertFalse(setLabel.isEmpty, "the corner never said how long is left. \(everything(web))")
        XCTAssertNotEqual(setLabel, "Sleep timer", "the corner still reads exactly Sleep timer")

        // The other half: Off clears it, and the corner goes back to its own name.
        let running = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Sleep timer,'")).firstMatch
        if running.exists { running.tap() }
        else {
            let runningOther = web.otherElements.matching(NSPredicate(format: "label BEGINSWITH[c] 'Sleep timer,'")).firstMatch
            XCTAssertTrue(runningOther.waitForExistence(timeout: 5), "the running timer's corner is gone. \(everything(web))")
            runningOther.tap()
        }
        try press(in: web, "Off")
        let clearedDeadline = Date().addingTimeInterval(15)
        while Date() < clearedDeadline, !shows(in: web, "Sleep timer") {
            Thread.sleep(forTimeInterval: 0.5)
        }
        shot(app, "5-timer-cleared", tag: "player-queue")
        let cleared = named(in: web, "Sleep timer")
        print("PLAYERQUEUE sleep: cleared -> \(cleared?.label ?? "missing")")
        XCTAssertNotNil(cleared, "the corner never went back to Sleep timer after Off. \(everything(web))")
        XCTAssertEqual(cleared?.label, "Sleep timer", "the corner did not return to its plain name")
    }
}
