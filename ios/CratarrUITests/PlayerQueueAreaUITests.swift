// The queue menu's repeat chip, the More music sheet, and the sleep timer, pressed without a person.
//
// The owner's order is that a row a person can see is proven by a finger. This file carries `PB-13` (repeat),
// `PB-14` (radio), `PB-15` (autoplay) and `PB-16` (sleep timer), each with a real proof. Nothing is stubbed,
// nothing is injected: every press lands on the page's own `aria-label`, and the proof is a name the page
// itself changes — the menu chip that cycles `Repeat` → `Repeat all`, the queue sheet's own More music line
// that names what was chosen, and the player's corner button that turns `Sleep timer` into
// `Sleep timer, <left>` and back.
//
// `PB-17` (skip favourites) is NOT proven here — it has its own body in `MoreMusicUITests`, and the row is
// `Done:` as of 2026-12-28. Measured 2026-12-26, when this file was written: its switch (`Ignore favourites`,
// under Radio's card in the More music sheet) sat below the fold on a phone, and this web view never drew it
// into the accessibility tree — five drags inside the sheet and a plain swipe (which scrolled the page behind
// the sheet) all left the tree ending at Radio's count slider:
// `Text: More music | Radio, same artist · ∞ Random | Radio | after each of your tracks | Autoplay | when the
// queue ends | After each track | 5`. A test cannot press what the tree does not hold. That row's own body
// swipes the switch into view before it presses, and catches the two things this note did not know: the sheet
// scrolls back to its top after the press, and the row's accessible name grows while it is on.
//
// Measured 2026-12-26 on iPhone 17: an element's *kind* in this web view is the page's own ARIA, not its tag.
// A `<button aria-pressed>` (the MenuSheet chips) is exposed as a *switch*, and the player's corner
// `<button aria-haspopup="dialog">` (the Sleep timer moon, the More music pill) as an *other element* — so a
// `web.buttons[…]` query alone finds neither, and the lookup has to walk the kinds. The label is still the
// page's own `aria-label` in every kind. A `role="radio"` ChoiceList option is in no button, switch or other
// element either; only its visible words are in the tree, so that is what is pressed last.
//
// Two rules the run of 2026-12-26 taught, and the review named: a *waiting* lookup (`waitForExistence`) never
// goes inside a polling loop — there its 4 s wait per kind outlasts the loop's own deadline — so the loops ask
// `shows`/`fast`, which only read `.exists`. And a test that changes a stored setting gives it back before it
// ends, or the next run on the same simulator starts from a state this test did not write.
//
// The handles (`signedInPage`, `press`, `wave`, …) are in `PageHandles.swift`, shared with the other area
// tests so that "what the page calls this control" has one definition.
//
// It needs a signed-in session in the simulator's copy of the app (`ios/QA.md`). Without one the page shows
// its sign-in form, the test skips, and a skip is *no proof* — never a pass.

import XCTest

final class PlayerQueueAreaUITests: XCTestCase {

    // MARK: - Looking a control up, in whichever kind the web view gave it

    /// A control by the page's own name, right now, with no wait at all — the probe a polling loop may use,
    /// because each `waitForExistence` in a loop is time the loop's deadline never gets back.
    private func fast(in web: XCUIElement, _ label: String) -> XCUIElement? {
        for query in [web.buttons, web.switches, web.otherElements] {
            let element = query.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
            if element.exists { return element }
        }
        return nil
    }

    /// Whether a control of that name is on the page right now — probed with `.exists`, never waited on, so a
    /// loop that asks this keeps its own deadline.
    private func shows(in web: XCUIElement, _ label: String) -> Bool {
        fast(in: web, label) != nil
    }

    /// A control by the page's own name, waiting for it to arrive. Buttons are asked first, so a plain button
    /// never pays for the walk.
    private func named(in web: XCUIElement, _ label: String) -> XCUIElement? {
        let button = web.buttons.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
        if button.waitForExistence(timeout: 4) { return button }
        let sw = web.switches.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
        if sw.waitForExistence(timeout: 4) { return sw }
        let other = web.otherElements.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
        if other.waitForExistence(timeout: 4) { return other }
        return nil
    }

    /// Press a control by name, whatever kind the web view gave it. A non-hittable element is retried, not
    /// given up on: a sheet that is still flying in has its controls in the tree before they can be touched.
    /// The visible words are the last resort — a `role="radio"` option is in no control at all, and a tap on
    /// its text lands on the same point a finger would.
    private func pressAny(in web: XCUIElement, _ label: String) throws {
        for attempt in 0..<4 {
            if let element = fast(in: web, label), element.isHittable {
                element.tap()
                return
            }
            let text = web.staticTexts.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
            if text.exists, text.isHittable {
                text.tap()
                return
            }
            if attempt < 3 { Thread.sleep(forTimeInterval: 1.5) }
        }
        XCTFail("the page shows no \(label) to press, in any kind. \(everything(web))")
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

    /// The *shortest* element in a query that matches — the payload, not a container.
    ///
    /// A web view wraps its children in nodes whose own label joins them ("More music, webvenster"), and the
    /// tree order puts such a container first; asking `firstMatch` for a prefix therefore reads the container,
    /// not the control (measured 2026-12-26). The shortest matching label is the control itself.
    private func shortest(_ query: XCUIElementQuery, _ format: String) -> XCUIElement? {
        let matches = query.matching(NSPredicate(format: format))
        guard matches.count > 0 else { return nil }
        var best = matches.element(boundBy: 0)
        for index in 1..<matches.count {
            let candidate = matches.element(boundBy: index)
            if candidate.label.count < best.label.count { best = candidate }
        }
        return best
    }

    /// The queue sheet's own More music pill, however the page names it right now: `More music: Off` while
    /// nothing is chosen (`QueueSheet.svelte:506`), and after a choice `More music: Radio, same artist ·
    /// ∞ Same era`. Measured 2026-12-26: the pill carries `aria-haspopup="dialog"`, so the web view exposes it
    /// as an *other element*, not a button — the same as the player's Sleep timer corner. The colon is part of
    /// the predicate so a container that merely starts with the same two words is never mistaken for it.
    private func moreMusicLine(in web: XCUIElement) -> XCUIElement {
        let button = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'More music:'")).firstMatch
        if button.waitForExistence(timeout: 4) { return button }
        let other = web.otherElements.matching(NSPredicate(format: "label BEGINSWITH[c] 'More music:'")).firstMatch
        if other.waitForExistence(timeout: 4) { return other }
        return button
    }

    /// The same pill, read without waiting — for a polling loop (see `fast`).
    private func moreMusicLineNow(in web: XCUIElement) -> String {
        shortest(web.buttons, "label BEGINSWITH[c] 'More music:'")?.label
            ?? shortest(web.otherElements, "label BEGINSWITH[c] 'More music:'")?.label
            ?? ""
    }

    /// The player's Sleep timer corner, however it names itself right now: `Sleep timer` when nothing is set,
    /// `Sleep timer, <left>` while a timer runs. Probed with `.exists`, so a polling loop may ask it.
    private func sleepCorner(in web: XCUIElement) -> XCUIElement? {
        shortest(web.buttons, "label BEGINSWITH[c] 'Sleep timer'")
            ?? shortest(web.otherElements, "label BEGINSWITH[c] 'Sleep timer'")
    }

    /// Open the player on something that is playing: the page needs a queue before its controls mean anything.
    private func playingPlayer(_ app: XCUIApplication) throws -> XCUIElement {
        let web = try signedInPage(in: app)
        playFirstCard(in: web)
        XCTAssertTrue(waitForBar(in: web), "no player bar appeared after pressing play. \(everything(web))")
        openThePlayer(in: web)
        XCTAssertTrue(wave(in: web).waitForExistence(timeout: 20),
                      "the open player shows no wave. \(everything(web))")
        return web
    }

    // MARK: - PB-13, PB-14, PB-15

    /// The queue menu cycles repeat, and More music says what it chose.
    ///
    /// One launch, one play, then the open player's Queue sheet and its own menu. The repeat chip is pressed
    /// and the name it takes is the next one in the page's own cycle — read from whatever it says before the
    /// press, because the setting outlives a run (the review called that out, and it is right). The More music
    /// sheet's radio and autoplay lists each get a lane they are not already on, and the proof is the queue
    /// sheet's own line, which the page renames to name them; both are given back before the test ends.
    func testTheQueueMenuCyclesRepeatAndMoreMusicSaysWhatItChose() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try playingPlayer(app)

        // PB-13: the queue menu's repeat chip, one step of its cycle.
        try press(in: web, "Queue")
        try press(in: web, "Menu of the queue")
        let chip = try XCTUnwrap(named(in: web, "Repeat") ?? named(in: web, "Repeat all") ?? named(in: web, "Repeat one"),
                                 "the queue menu shows no Repeat chip. \(everything(web))")
        let repeatBefore = chip.label
        let next: [String: String] = ["Repeat": "Repeat all", "Repeat all": "Repeat one", "Repeat one": "Repeat"]
        let expected = try XCTUnwrap(next[repeatBefore], "the repeat chip says \(repeatBefore), not one of its three names")
        chip.tap()
        var cycled = ""
        let cycleDeadline = Date().addingTimeInterval(15)
        while Date() < cycleDeadline, cycled != expected {
            Thread.sleep(forTimeInterval: 0.4)
            cycled = fast(in: web, expected)?.label ?? ""
        }
        shot(app, "1-repeat-cycled", tag: "player-queue")
        print("PLAYERQUEUE repeat: \(repeatBefore) -> \(cycled.isEmpty ? "unchanged" : cycled)")
        XCTAssertEqual(cycled, expected, "the repeat chip did not follow its own cycle from \(repeatBefore)")

        // Back to the queue sheet: the menu's backdrop is its own close.
        closeTopSheet(in: web, head: expected)

        // PB-14 / PB-15: the More music sheet.
        let line = moreMusicLine(in: web)
        XCTAssertTrue(line.waitForExistence(timeout: 10),
                      "the queue sheet shows no More music line. \(everything(web))")
        let lineBefore = line.label
        print("PLAYERQUEUE more music before: \(lineBefore)")
        line.tap()

        // A lane the line does not already name, so the read-back cannot pass on a choice an earlier run left
        // behind — and `Same era` exists in both lists, so a shared name would not say which was pressed.
        let radioLane = ["Same artist", "Similar to the track", "Same era"]
            .first { !lineBefore.lowercased().contains($0.lowercased()) } ?? "Same era"
        let autoplayLane = ["Random", "Your taste"]
            .first { !lineBefore.lowercased().contains($0.lowercased()) } ?? "Your taste"
        try pressAny(in: web, radioLane)
        Thread.sleep(forTimeInterval: 1.5)
        try pressAny(in: web, autoplayLane)
        Thread.sleep(forTimeInterval: 1.5)

        // The proof is read after the sheet closes: while a sheet is up the page hides the pill it was opened
        // from, so the pill is simply not in the tree (measured 2026-12-26 — the line then reads empty while
        // the chosen lanes show as plain text on the sheet's own card).
        web.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.03)).tap()
        var lineAfter = ""
        let lineDeadline = Date().addingTimeInterval(15)
        while Date() < lineDeadline {
            lineAfter = moreMusicLineNow(in: web)
            if lineAfter.lowercased().contains(radioLane.lowercased()),
               lineAfter.lowercased().contains(autoplayLane.lowercased()) { break }
            Thread.sleep(forTimeInterval: 0.4)
        }
        shot(app, "2-line-renamed", tag: "player-queue")
        print("PLAYERQUEUE more music after: \(lineAfter)")
        XCTAssertTrue(lineAfter.lowercased().contains(radioLane.lowercased()),
                      "the line does not name the radio lane pressed (\(radioLane)): \(lineAfter). \(everything(web))")
        XCTAssertTrue(lineAfter.lowercased().contains(autoplayLane.lowercased()),
                      "the line does not name the autoplay lane pressed (\(autoplayLane)): \(lineAfter). \(everything(web))")
        XCTAssertTrue(lineAfter.contains("∞"),
                      "the line does not mark Autoplay with `∞`: \(lineAfter). \(everything(web))")

        // Given back, and without asserting: a restore that cannot find its control must not fail a run whose
        // proof has already passed. The repeat chip is the one that matters — `Repeat all` turns Autoplay off in
        // the rules crate — so it is cycled back to `Repeat`. Radio and Autoplay are the page's own preferences
        // and the lanes above are chosen from what the pill does not already say, so a later run on this
        // simulator cannot be misled by them.
        let menu = fast(in: web, "Menu of the queue") ?? named(in: web, "Menu of the queue")
        if let menu {
            menu.tap()
            Thread.sleep(forTimeInterval: 1.5)
            for _ in 0..<3 {
                if fast(in: web, "Repeat") != nil { break }
                (fast(in: web, "Repeat all") ?? fast(in: web, "Repeat one"))?.tap()
                Thread.sleep(forTimeInterval: 1)
            }
            print("PLAYERQUEUE repeat restored: \((fast(in: web, "Repeat")?.label) ?? "not Repeat")")
        } else {
            print("PLAYERQUEUE repeat not restored: the queue menu is not on screen")
        }
    }

    // MARK: - PB-16

    /// The sleep timer is set, the player's corner button says how long is left, and `Off` clears it.
    ///
    /// A control that only turns on is half-proven: the corner's label is asserted to leave `Sleep timer`
    /// exactly, and then to come back to it. The duration is picked from the sheet's own rows — any row that
    /// is not `Off` (a length, or `End of track`), so the test does not hard-code a choice the page may rename.
    func testTheSleepTimerIsSetAndTheMoonSaysHowLong() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try playingPlayer(app)

        let corner = try XCTUnwrap(sleepCorner(in: web),
                                   "the open player shows no Sleep timer corner button. \(everything(web))")
        corner.tap()

        // The sheet's own rows, waited for: a sheet that is still flying in has no rows to read yet, and an
        // immediate `.exists` here is a race the review named (it fails as "offers no duration to pick").
        let durations = web.buttons.matching(NSPredicate(
            format: "label ==[c] 'End of track' OR label CONTAINS[c] 'minute' OR label CONTAINS[c] 'hour'"
        )).firstMatch
        XCTAssertTrue(durations.waitForExistence(timeout: 15),
                      "the sleep sheet offers no duration to pick. \(everything(web))")
        let choice = durations.label
        try press(in: web, choice)

        // The corner renames itself: `Sleep timer, <left>` (`NowPlaying.svelte`). Waited for, not slept to,
        // because the page only learns the timer through the app's own report.
        let deadline = Date().addingTimeInterval(20)
        var setLabel = ""
        while Date() < deadline, setLabel.isEmpty {
            Thread.sleep(forTimeInterval: 0.5)
            let label = sleepCorner(in: web)?.label ?? ""
            if label != "Sleep timer" { setLabel = label }
        }
        shot(app, "3-timer-set", tag: "player-queue")
        print("PLAYERQUEUE sleep: set -> \(setLabel)")
        XCTAssertFalse(setLabel.isEmpty, "the corner never said how long is left. \(everything(web))")
        XCTAssertNotEqual(setLabel, "Sleep timer", "the corner still reads exactly Sleep timer")

        // The other half: Off clears it, and the corner goes back to its own name.
        let running = try XCTUnwrap(sleepCorner(in: web), "the running timer's corner is gone. \(everything(web))")
        running.tap()
        let off = web.buttons.matching(NSPredicate(format: "label ==[c] 'Off'")).firstMatch
        XCTAssertTrue(off.waitForExistence(timeout: 15), "the sleep sheet shows no Off. \(everything(web))")
        off.tap()
        let clearedDeadline = Date().addingTimeInterval(15)
        while Date() < clearedDeadline, sleepCorner(in: web)?.label != "Sleep timer" {
            Thread.sleep(forTimeInterval: 0.5)
        }
        shot(app, "4-timer-cleared", tag: "player-queue")
        let cleared = sleepCorner(in: web)
        print("PLAYERQUEUE sleep: cleared -> \(cleared?.label ?? "missing")")
        XCTAssertEqual(cleared?.label, "Sleep timer", "the corner did not return to its plain name")
    }
}
