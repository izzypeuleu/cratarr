// The tape deck's direction knob, pressed without a person — `PB-19` (`direction`).
//
// The knob is the page's own control (`web/src/lib/TapeDeck.svelte`): a `role="switch"` button named
// `Play backwards`, drawn only while the deck shows **and** the tape can be turned — so this body
// first reaches the deck through the product's own Tape sheet (a long press on the open player's main
// Play/Pause opens it, `NowPlaying.svelte:714`/`use:longpress`): `Tape winding` on, and its `Player`
// group's `Animation` set to `Always` (that is `prefs.tapeDeck`, the only thing that draws the deck
// with no effect running — `NowPlaying.svelte:83`). Both are given back at the end, read back on the
// sheet rather than assumed, because the next body inherits this page's stored preferences.
//
// **What this body proves, and what it does not.** The knob's wanted direction is the page's, but its
// *state* is the app's: the page sets it from every player report's `direction` field
// (`web/src/lib/localPlayer.svelte.ts:1653`), reporting once a second. So a knob left at `L` after a
// report is the app having accepted `direction: {dir: "L"}`; had it refused (`.directionRefused`,
// `PlayerOps.swift:612`, answered when `canWind` is false), the report would carry `R` and the page
// would flip the knob back inside a second. That is why the assertion is *still L four seconds later*,
// not the flip itself — the flip alone is the page's own optimistic press and proves nothing about the
// app.
//
// It does **not** prove the audio sounds backwards: this app stores and reports the direction, and its
// reverse is the wind stream S11 brought (`PB-20`), not a continuous 1× backwards play. The knob's
// state is the row's visible effect, and this body is the proof of that.
//
// One body, one launch: it opens the app once and never re-launches between assertions.
// It needs a signed-in session in the simulator's copy of the app (`ios/QA.md`). Without one the page
// shows its sign-in form, the test skips, and a skip is *no proof* — never a pass.

import XCTest

@MainActor
final class DirectionAreaUITests: XCTestCase {

    /// One launch per body: the body opens the app once and never re-launches between assertions.
    private lazy var app: XCUIApplication = {
        let application = XCUIApplication()
        application.launch()
        return application
    }()

    override func tearDown() {
        app.terminate()
        super.tearDown()
    }

    /// `PB-19` — the knob turns to `L`, the app's own report keeps it there, and it turns back to `R`
    /// and stays there too.
    func testTheKnobTurnsBackwardsAndTheAppKeepsItThere() throws {
        let app = self.app
        let web = try signedInPage(in: app)

        // Something playing: the deck is the open player's, and a knob needs a tape under it.
        if !waitForBar(in: web) {
            playFirstCard(in: web)
            XCTAssertTrue(waitForBar(in: web), "no player bar appeared after pressing play. \(everything(web))")
        }
        openThePlayer(in: web)
        XCTAssertTrue(wave(in: web).waitForExistence(timeout: 20),
                      "the open player shows no wave. \(everything(web))")

        // The tape's two preferences, through the product's own Tape sheet.
        guard let main = mainPlayPause(in: web) else {
            XCTFail("no main Play/Pause button on the open player. \(everything(web))")
            return
        }
        main.press(forDuration: 1.0)
        guard let winding = windingRow(in: web) else {
            XCTFail("the Tape sheet shows no Tape winding row after a long press on the main button. "
                    + "\(everything(web))")
            return
        }
        guard let windingWasOn = switchState(winding) else {
            XCTFail("the Tape winding row carries no readable state (want \"1\"/\"0\"); "
                    + "value=\(winding.value ?? "nil"). \(everything(web))")
            return
        }
        if !windingWasOn {
            XCTAssertTrue(winding.isHittable, "the Tape winding row is not hittable. \(everything(web))")
            winding.tap()
            XCTAssertTrue(waitForWinding(in: web, on: true),
                          "Tape winding never read \"1\" after the tap: \(windingState(in: web)). "
                          + "\(everything(web))")
            print("DIRECTION tape winding: turned on, read back \(windingState(in: web))")
        } else {
            print("DIRECTION tape winding: already on, left on")
        }

        // The deck's showing: its own `Animation` row, and `Always` in the sheet it opens.
        let animationWas = setAnimation(in: web, to: "Always")
        // Whatever this body changed, given back — before `tearDown` terminates the app, so the page
        // is still there to read. A sheet may be open at this point; the restore opens its own.
        defer { restore(in: web, windingWasOn: windingWasOn, animationWas: animationWas) }

        closeSheet(in: web)
        // The sheet sat over the open player, so the player is what a person sees once it goes — the
        // bar underneath is not hittable while it is up (measured: `Open the player: …` exists but is
        // covered). Only open the player anew when it really is not there.
        if !wave(in: web).waitForExistence(timeout: 5) { openThePlayer(in: web) }

        // The knob: the page's own name for it, in whichever kind this web view gave a `role=switch`.
        guard let knob = knobRow(in: web, within: 30) else {
            XCTFail("the tape deck's `Play backwards` knob never appeared, though Animation is Always "
                    + "and Tape winding is on. \(everything(web))")
            return
        }
        guard let startsForwards = switchState(knob) else {
            XCTFail("the knob carries no readable state (want \"1\"/\"0\"); value=\(knob.value ?? "nil") "
                    + "label=\(knob.label). \(everything(web))")
            return
        }
        XCTAssertFalse(startsForwards,
                       "the knob reads L before it was touched: a fresh queue starts forwards "
                       + "(PlayerOps: a new queue resets the direction to R)")

        // To L, and left there across a report.
        XCTAssertTrue(knob.isHittable, "the knob is not hittable. \(everything(web))")
        knob.tap()
        XCTAssertTrue(waitForKnob(in: web, on: true),
                      "the knob never read \"1\" after the press: \(knobState(in: web)). \(everything(web))")
        print("DIRECTION knob: pressed, read back \(knobState(in: web))")
        // The app reports once a second and the page takes the knob's direction from that report, so
        // four seconds is several chances for a refusal to flip it back.
        Thread.sleep(forTimeInterval: 4)
        guard let keptBackwards = knobRow(in: web, within: 5), let nowBackwards = switchState(keptBackwards) else {
            XCTFail("the knob left the tree after the press. \(everything(web))")
            return
        }
        XCTAssertTrue(nowBackwards,
                      "the knob read R again four seconds after being turned to L: the app refused the "
                      + "direction (`.directionRefused`) and its report put the knob back. "
                      + "\(knobState(in: web))")
        print("DIRECTION knob: still L after 4 s (the app's report kept it): \(knobState(in: web))")

        // And back to R, held the same way — the assertion is not one-sided.
        guard let backwards = knobRow(in: web, within: 5) else {
            XCTFail("the knob is gone before the way back. \(everything(web))")
            return
        }
        XCTAssertTrue(backwards.isHittable, "the knob is not hittable on the way back. \(everything(web))")
        backwards.tap()
        XCTAssertTrue(waitForKnob(in: web, on: false),
                      "the knob never read \"0\" after the second press: \(knobState(in: web)). "
                      + "\(everything(web))")
        Thread.sleep(forTimeInterval: 4)
        guard let keptForwards = knobRow(in: web, within: 5), let nowForwards = switchState(keptForwards) else {
            XCTFail("the knob left the tree after the second press. \(everything(web))")
            return
        }
        XCTAssertFalse(nowForwards, "the knob read L again four seconds after being turned back to R: "
                       + "\(knobState(in: web))")
        print("DIRECTION knob: read 0 -> 1 and held 4 s; back to 0 and held 4 s")
    }

    // MARK: - the Tape sheet's own rows and its Animation sheet

    /// The `Tape winding` row: the shortest element in a kind this web view gives a `role=switch`
    /// row — a container that merely joins the words is longer than the row itself.
    private func windingRow(in web: XCUIElement) -> XCUIElement? {
        shortestRow(in: web, begins: "Tape winding")
    }

    /// Waits until the winding row (re-resolved on every poll — the page re-renders it after a press,
    /// and a reference taken before it carries the state from before it) reads `on`.
    private func waitForWinding(in web: XCUIElement, on: Bool, within: TimeInterval = 20) -> Bool {
        let deadline = Date().addingTimeInterval(within)
        while Date() < deadline {
            if let row = windingRow(in: web), switchState(row) == on { return true }
            Thread.sleep(forTimeInterval: 0.5)
        }
        return false
    }

    /// The winding row's state for a failure a person can read.
    private func windingState(in web: XCUIElement) -> String {
        guard let row = windingRow(in: web) else { return "row gone" }
        return "value=\(row.value ?? "nil") label=\(row.label)"
    }

    /// Presses the Tape sheet's `Animation` row and picks `to` in the sheet it opens, answering the
    /// value that stood before (read from the sheet's own checked entry, `role=menuitemradio`), or nil
    /// when it could not be read — the row's own value sits in an `aria-hidden` end button
    /// (`settings/Item.svelte`), so the entries are the only place it can be read.
    @discardableResult
    private func setAnimation(in web: XCUIElement, to choice: String) -> String? {
        guard let row = shortestRow(in: web, begins: "Animation") else {
            print("DIRECTION the Tape sheet shows no Animation row. \(everything(web))")
            return nil
        }
        if !row.isHittable { web.swipeUp(); Thread.sleep(forTimeInterval: 0.5) }
        row.tap()

        // The sheet's entries. `role=menuitemradio` is not a `button` to this web view's tree (measured
        // 2026-12-27: `web.buttons` is empty while the sheet is up), so they are looked up by label
        // across every kind.
        var was: String?
        for option in ["Off", "Effects", "Always"] {
            guard let entry = anyRow(in: web, begins: option, within: 10) else { continue }
            let checked = (entry.value as? String) == "1" || entry.isSelected
            print("DIRECTION Animation entry \(option): type=\(entry.elementType.rawValue) "
                  + "value=\(entry.value ?? "nil") selected=\(entry.isSelected) label=\(entry.label)")
            if checked { was = option }
        }

        guard let target = anyRow(in: web, begins: choice, within: 20) else {
            print("DIRECTION the Animation sheet shows no `\(choice)` entry.")
            dumpAny(in: web)
            return was
        }
        if !target.isHittable { web.swipeUp(); Thread.sleep(forTimeInterval: 0.5) }
        XCTAssertTrue(target.isHittable, "the `\(choice)` entry is not hittable. \(animationState(in: web))")
        target.tap()
        // The sheet closes itself on a pick (`TapeItems.svelte`: set, then `choosing = null`).
        var settled = false
        let deadline = Date().addingTimeInterval(20)
        while Date() < deadline {
            if anyRow(in: web, begins: choice, within: 0) == nil { settled = true; break }
            Thread.sleep(forTimeInterval: 0.5)
        }
        XCTAssertTrue(settled, "the Animation sheet did not close after picking `\(choice)`: "
                      + "\(animationState(in: web))")
        print("DIRECTION Animation: set to \(choice) (was \(was ?? "unreadable")). \(animationState(in: web))")
        return was
    }

    /// What the page's texts hold right now, for a failure a person can read.
    private func animationState(in web: XCUIElement) -> String {
        let titles = web.staticTexts.allElementsBoundByIndex.prefix(10).map { $0.label }.joined(separator: " | ")
        return "Texts: \(titles)"
    }

    /// Every element's label, once, when a sheet's rows cannot be found — the tree this web view
    /// really gave, so the next reader does not have to guess at a kind.
    private func dumpAny(in web: XCUIElement) {
        let all = web.descendants(matching: .any).allElementsBoundByIndex.prefix(40)
        let named = all.filter { !$0.label.isEmpty }.map { "\($0.elementType.rawValue):\($0.label)" }
        print("DIRECTION dump .any: \(named.joined(separator: " | "))")
    }

    /// Gives back whatever this body changed, read back rather than assumed. A failure here is a
    /// print, not an assertion: the row's own proof has already been made or not, and a restore that
    /// fails must not turn a pass into a red for the wrong reason — but it must be visible.
    private func restore(in web: XCUIElement, windingWasOn: Bool, animationWas: String?) {
        guard let main = mainPlayPause(in: web) else {
            print("DIRECTION restore: no Play/Pause to reopen the Tape sheet; nothing given back")
            return
        }
        main.press(forDuration: 1.0)
        guard windingRow(in: web) != nil else {
            print("DIRECTION restore: the Tape sheet did not open; nothing given back")
            return
        }
        if let was = animationWas {
            setAnimation(in: web, to: was)
            print("DIRECTION restore: Animation back to \(was)")
        } else {
            print("DIRECTION restore: Animation's value could not be read before the press; left as it "
                  + "stands (\(animationState(in: web)))")
        }
        if !windingWasOn, let row = windingRow(in: web), switchState(row) == true {
            row.tap()
            print("DIRECTION restore: Tape winding given back: \(waitForWinding(in: web, on: false))")
        }
        closeSheet(in: web)
    }

    // MARK: - the handles

    /// A row of a sheet by the beginning of its own name, across the kinds this web view gives one.
    private func shortestRow(in web: XCUIElement, begins: String) -> XCUIElement? {
        for query in [web.switches, web.buttons, web.otherElements, web.staticTexts] {
            let matches = query.matching(NSPredicate(format: "label BEGINSWITH[c] %@", begins))
            guard matches.count > 0 else { continue }
            var best = matches.element(boundBy: 0)
            for index in 1..<matches.count {
                let candidate = matches.element(boundBy: index)
                if candidate.label.count < best.label.count { best = candidate }
            }
            return best
        }
        return nil
    }

    /// An element by the beginning of its label, of ANY kind, waited for up to `within` — the
    /// `role=menuitemradio` entries of a sheet are not buttons to this web view (measured 2026-12-27).
    private func anyRow(in web: XCUIElement, begins: String, within: TimeInterval) -> XCUIElement? {
        let deadline = Date().addingTimeInterval(within)
        repeat {
            let found = web.descendants(matching: .any)
                .matching(NSPredicate(format: "label BEGINSWITH[c] %@", begins))
            if found.count > 0 {
                // The shortest match is the row itself; a container that joins the row's words is longer.
                var best = found.element(boundBy: 0)
                for index in 1..<found.count {
                    let candidate = found.element(boundBy: index)
                    if candidate.label.count < best.label.count { best = candidate }
                }
                return best
            }
            if within > 0 { Thread.sleep(forTimeInterval: 0.5) }
        } while Date() < deadline
        return nil
    }

    /// The tape deck's direction knob (`TapeDeck.svelte`: `aria-label="Play backwards"`,
    /// `role="switch"`), waited for up to `within`: a `role=switch` has come to this tree as both a
    /// switch and a button, so both are asked.
    private func knobRow(in web: XCUIElement, within: TimeInterval) -> XCUIElement? {
        let deadline = Date().addingTimeInterval(within)
        repeat {
            for query in [web.switches, web.buttons] {
                let element = query.matching(NSPredicate(format: "label ==[c] %@", "Play backwards")).firstMatch
                if element.exists { return element }
            }
            if within > 0 { Thread.sleep(forTimeInterval: 0.5) }
        } while Date() < deadline
        return nil
    }

    /// Waits until the knob (re-resolved on every poll) reads `on`.
    private func waitForKnob(in web: XCUIElement, on: Bool, within: TimeInterval = 20) -> Bool {
        let deadline = Date().addingTimeInterval(within)
        while Date() < deadline {
            if let knob = knobRow(in: web, within: 0), switchState(knob) == on { return true }
            Thread.sleep(forTimeInterval: 0.5)
        }
        return false
    }

    /// The knob's state for a failure a person can read.
    private func knobState(in web: XCUIElement) -> String {
        guard let knob = knobRow(in: web, within: 0) else { return "knob gone" }
        return "value=\(knob.value ?? "nil") label=\(knob.label)"
    }

    /// An `aria-checked` as the value `"1"`/`"0"`; nil when this web view does not say — a state that
    /// cannot be read is not silently "off" (`DeviceAreaUITests` measures the same mapping).
    private func switchState(_ element: XCUIElement) -> Bool? {
        switch (element.value as? String)?.trimmingCharacters(in: .whitespaces) ?? "" {
        case "1": return true
        case "0": return false
        default: return nil
        }
    }

    /// The open player's main Play/Pause (`NowPlaying.svelte:714`): the one whose label is exactly
    /// `Play` or `Pause`. Card overlays are named `Play <label>`, so an exact match cannot reach them;
    /// the last match in document order is the player's own.
    private func mainPlayPause(in web: XCUIElement) -> XCUIElement? {
        let matches = web.buttons.matching(NSPredicate(
            format: "label ==[c] 'Play' OR label ==[c] 'Pause'"))
        guard matches.count > 0 else { return nil }
        return matches.element(boundBy: matches.count - 1)
    }

    /// The sheet rises from the bottom; a tap on the backdrop near the top closes it
    /// (`MenuSheet.svelte`, its own `onclose`). Tapped until the Tape sheet's own row is gone, and
    /// said so when it is not: a sheet left up covers the player's bar, and the next press then fails
    /// on a control that is there but cannot be hit (measured 2026-12-27, in the full suite).
    private func closeSheet(in web: XCUIElement) {
        for _ in 0..<3 {
            if windingRow(in: web) == nil { return }
            web.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.04)).tap()
            Thread.sleep(forTimeInterval: 1)
        }
        XCTAssertNil(windingRow(in: web), "the Tape sheet is still up after three taps on its backdrop. "
                      + "\(everything(web))")
    }
}
