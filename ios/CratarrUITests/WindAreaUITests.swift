// The tape's wind, pressed without a person — `PB-20` (wind).
//
// The page's own name is the handle: the hold lives on the open player's Next/Previous
// (`NowPlaying.svelte:710`/`:721`, `use:holdWind`). The hold is a null hold while Tape winding is
// off (`holdWind.ts:holdsHere` → `windsBy`), so the body first turns that preference on — through
// the product's own UI, never a stored value: a long press on the open player's main Play/Pause
// button opens the `Tape` sheet (`NowPlaying.svelte:714`, `use:longpress`; `StartStopSheet` →
// `TapeItems`), whose `Tape winding` switch is pressed there. `lib/longpress.ts` fires at 500 ms and
// swallows the ending click, so the press never toggles playback.
//
// **The trap this file exists for, measured 2026-12-27:** a hold on Next played at 1× — 9.0 s of
// playhead travel in 8.5 s of wall time — because the app had no wind stream. And an older shape of
// this test passed on exactly that: a 20 s polling window with a predicate of `start + held + 1`
// lets ordinary 1× playback (control lookup ~1.1 s, press 3 s, then up to 20 s of polling) drift
// past `start + 4.1` with no wind at all. So the proof is the playhead's travel against THE WALL
// CLOCK THE TEST ITSELF MEASURED — `travel > wallElapsed + 4` — never "it moved by about the hold's
// length" and never a target poll: at the wind's 4× a 3 s hold travels ~12-14 s of tape against a
// ~7-8 s threshold, and 1× can only reach ~5.7 s inside the same window, which fails.
//
// One body, one launch: the body opens the app once and never re-launches between assertions.
// It needs a signed-in session in the simulator's copy of the app (`ios/QA.md`). Without one the
// page shows its sign-in form, the test skips, and a skip is *no proof* — never a pass.

import XCTest

@MainActor
final class WindAreaUITests: XCTestCase {

    /// One launch per body (`XCTestCase` makes a new instance per test): the body opens the app
    /// once and never re-launches between assertions.
    private lazy var app: XCUIApplication = {
        let application = XCUIApplication()
        application.launch()
        return application
    }()

    override func tearDown() {
        app.terminate()
        super.tearDown()
    }

    /// `PB-20` — a hold on Next travels FURTHER than the wall time it held (measured, not the
    /// hold's nominal length), and a hold on Previous travels backwards past where the forward
    /// hold landed. The page's wave is the readout (its `aria-valuetext`, what a screen reader is
    /// given — `SeekWave.svelte`), and the page's clock is the app's report, so a wave that outran
    /// the wall is the app's wind standing.
    func testAHoldOnNextTravelsFurtherThanTheWallTimeAndPreviousTravelsBackwards() throws {
        let app = self.app
        let web = try signedInPage(in: app)

        // The class's queue may already play (one launch per class); a cold first body starts it.
        if !waitForBar(in: web) {
            playFirstCard(in: web)
            XCTAssertTrue(waitForBar(in: web), "no player bar appeared after pressing play. \(everything(web))")
        }
        openThePlayer(in: web)
        XCTAssertTrue(wave(in: web).waitForExistence(timeout: 20),
                      "the open player shows no wave. \(everything(web))")
        let length = try XCTUnwrap(duration(in: web),
                                   "the wave does not say how long the track is. \(everything(web))")

        // The hold carries a wind only while Tape winding is on: turned on here through the
        // product's own Tape sheet, and given back at the end if this body turned it on.
        let rewindWasOn = try setTapeWinding(in: web, on: true)
        // Safety net: even if an assertion above fires after the switch moved, the preference goes
        // back. A `defer` runs at the body's exit — before `tearDown` terminates the app — so the
        // page is still there to read.
        defer {
            if !rewindWasOn, let row = windingSwitch(in: web), switchIsOn(row) == true {
                print("WIND restore (defer): Tape winding was still on; taking it back off")
                row.tap()
                _ = waitForWinding(in: web, on: false)
                print("WIND restore (defer) read back: \(windingState(in: web))")
            }
        }

        // Headroom: the hold needs a track with more than the wind's travel left in it, so the
        // play is sought to 20% first (a place, not a button — the wave is a slider). With the
        // winding on, a seek winds to the place sought (`TapeItems.svelte`), which still lands here.
        wave(in: web).coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: 0.5)).tap()
        let start = try XCTUnwrap(
            waitForPosition(in: web, within: 20) { abs($0 - 0.2 * length) < 0.1 * length },
            "the play never settled near the 20% mark before the hold. \(everything(web))")
        print("WIND next: holding at \(start) s of \(length) s")

        // The press: three seconds held on the open player's Next (the row whose button carries
        // the hold — `holdControl` takes the LAST match in document order, NowPlaying.svelte:721).
        // The wall clock starts IMMEDIATELY before the press and stops when it returns: the
        // assertion below compares travel against THIS number, so the lookup's seconds are inside
        // the denominator and a 1× play can never outrun the bar.
        let held: TimeInterval = 3
        guard let next = holdControl(in: web, "Next track") else {
            XCTFail("no Next track control. \(everything(web))")
            return
        }
        let wallStart = Date()
        next.press(forDuration: held)
        let wallElapsed = Date().timeIntervalSince(wallStart)

        // Let the let-go settle (its brake keeps moving the playhead on for a beat), then read the
        // page's position ONCE — a reading, not a target poll; up to 2 s only for the read itself.
        Thread.sleep(forTimeInterval: 0.5)
        let moved = try XCTUnwrap(readPosition(in: web, within: 2),
                                  "the wave gave no position after the hold. \(everything(web))")
        // At the wind's 4×: ~12-14 s of tape against a bar of wallElapsed + 4 (~7-8 s). On 1× the
        // same window reaches only ~5.7 s — which fails, as it must.
        XCTAssertTrue(moved - start > wallElapsed + 4,
                      "a \(held) s hold travelled \(moved - start) s of tape (from \(start) s to \(moved) s) "
                      + "in \(wallElapsed) s of wall time: the bar is \(wallElapsed + 4) s and the travel did not "
                      + "clear it — a 1× hold, not a wind")
        print("WIND next: \(start) s -> \(moved) s = \(moved - start) s of travel in \(wallElapsed) s of wall")

        // And backwards: a hold on Previous takes the playhead back past where the forward hold
        // landed it — the same wall-clock truth, the other way. `landed > 1.0` kills the false
        // green of a *tap* on Previous (a press shorter than the hold fires the button's own tap,
        // which restarts the track to 0 over a 3 s press — huge "backwards travel", no wind).
        guard let previous = holdControl(in: web, "Previous track") else {
            XCTFail("no Previous track control. \(everything(web))")
            return
        }
        let backWallStart = Date()
        previous.press(forDuration: held)
        let backWallElapsed = Date().timeIntervalSince(backWallStart)
        Thread.sleep(forTimeInterval: 0.5)
        let landed = try XCTUnwrap(readPosition(in: web, within: 2),
                                   "the wave gave no position after the hold on Previous. \(everything(web))")
        XCTAssertTrue(landed > 1.0,
                      "the hold on Previous landed at \(landed) s: at or before 1.0 s reads as the button's "
                      + "own tap restarting the track, not a backwards wind")
        XCTAssertTrue(moved - landed > backWallElapsed + 4,
                      "a \(held) s hold on Previous travelled \(moved - landed) s of tape (from \(moved) s down to "
                      + "\(landed) s) in \(backWallElapsed) s of wall time: the bar is \(backWallElapsed + 4) s and "
                      + "the travel did not clear it — a 1× hold, not a wind")
        print("WIND previous: \(moved) s -> \(landed) s = \(moved - landed) s of travel in \(backWallElapsed) s of wall")

        // Given back, when it was this body that moved it: read back, not assumed.
        if !rewindWasOn {
            try setTapeWinding(in: web, on: false)
            print("WIND restore: given back (it was read as \"0\" on the sheet before it closed; found on: \(rewindWasOn))")
        } else {
            print("WIND restore: Tape winding was already on; left on")
        }
    }

    // MARK: - the Tape winding preference (the product's own UI)

    /// Turns Tape winding on or off through the Tape sheet, and answers whether it was ALREADY in
    /// that state (so the caller knows whether a restore is owed). The sheet opens on a long press
    /// of the main Play/Pause button — `longpress.ts` fires at 500 ms and swallows the ending
    /// click, so playback never toggles.
    @discardableResult
    private func setTapeWinding(in web: XCUIElement, on: Bool) throws -> Bool {
        guard let main = mainPlayPause(in: web) else {
            XCTFail("no main Play/Pause button on the open player. \(everything(web))")
            throw WindWalkError(said: "cannot reach the Tape sheet")
        }
        main.press(forDuration: 1.0)
        guard let row = windingSwitch(in: web) else {
            XCTFail("the Tape sheet shows no Tape winding switch after a long press on the main button. "
                    + "\(everything(web))")
            throw WindWalkError(said: "cannot reach the Tape winding switch")
        }
        let wasOn = switchIsOn(row)
        guard let wasOn else {
            XCTFail("the Tape winding switch carries no readable state (want \"1\"/\"0\"). "
                    + "value=\(row.value ?? "nil") label=\(row.label). \(everything(web))")
            throw WindWalkError(said: "cannot read the Tape winding switch")
        }
        if wasOn == on {
            closeTapeSheet(in: web)
            return true
        }
        XCTAssertTrue(row.isHittable, "the Tape winding switch is not hittable. \(everything(web))")
        row.tap()
        let settled = waitForWinding(in: web, on: on)
        XCTAssertTrue(settled, "the Tape winding switch never read \(on ? "1" : "0") after the tap: "
            + "read back \(windingState(in: web)). \(everything(web))")
        // Read back on the sheet, before it closes: the value the page itself now holds.
        print("WIND tape winding read back after the tap: \(windingState(in: web))")
        closeTapeSheet(in: web)
        return false
    }

    /// The `Tape winding` switch, in whichever kind this web view gives a `role=switch` row — its
    /// `aria-checked` is exposed as the value `"1"`/`"0"`, as `DeviceAreaUITests` measures. The
    /// shortest match wins: a container that merely joins the words is longer than the row itself.
    private func windingSwitch(in web: XCUIElement) -> XCUIElement? {
        for query in [web.switches, web.buttons, web.otherElements, web.staticTexts] {
            let matches = query.matching(NSPredicate(format: "label BEGINSWITH[c] %@", "Tape winding"))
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

    /// Waits until the switch (re-resolved on every poll — the page re-renders the row after a
    /// press, and a reference taken before it carries the state from before it) reads `on`.
    private func waitForWinding(in web: XCUIElement, on: Bool, within: TimeInterval = 20) -> Bool {
        let deadline = Date().addingTimeInterval(within)
        while Date() < deadline {
            if let row = windingSwitch(in: web), switchIsOn(row) == on { return true }
            Thread.sleep(forTimeInterval: 0.5)
        }
        return false
    }

    /// The switch's state for a failure a person can read.
    private func windingState(in web: XCUIElement) -> String {
        guard let row = windingSwitch(in: web) else { return "row gone" }
        return "value=\(row.value ?? "nil") label=\(row.label)"
    }

    /// An `aria-checked` as the value `"1"`/`"0"`; nil when this web view does not say — a state
    /// that cannot be read is not silently "off".
    private func switchIsOn(_ element: XCUIElement) -> Bool? {
        switch (element.value as? String)?.trimmingCharacters(in: .whitespaces) ?? "" {
        case "1": return true
        case "0": return false
        default: return nil
        }
    }

    /// The main Play/Pause button of the open player (`NowPlaying.svelte:714`): the one whose label
    /// is exactly `Play` or `Pause`. Card overlays are named `Play <label>`, so an exact match
    /// cannot reach them; the last match is the player's own.
    private func mainPlayPause(in web: XCUIElement) -> XCUIElement? {
        let matches = web.buttons.matching(NSPredicate(
            format: "label ==[c] 'Play' OR label ==[c] 'Pause'"))
        guard matches.count > 0 else { return nil }
        return matches.element(boundBy: matches.count - 1)
    }

    /// The sheet rises from the bottom; a tap on the backdrop near the top closes it
    /// (`MenuSheet.svelte`, as `MenuSheet`'s own `onclose`).
    private func closeTapeSheet(in web: XCUIElement) {
        web.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.04)).tap()
        Thread.sleep(forTimeInterval: 1)
    }

    /// A walk that cannot go on.
    private struct WindWalkError: Error { let said: String }

    // MARK: - the handles

    /// The transport button that carries the hold. The player has TWO rows named alike — the
    /// car view's plain buttons (`NowPlaying.svelte:556`/`:560`, tap-only) and the open player's
    /// hold row (`:710`/`:721`, `use:holdWind`). The hold lives on the LAST in document order.
    private func holdControl(in web: XCUIElement, _ label: String) -> XCUIElement? {
        let matches = web.buttons.matching(NSPredicate(format: "label ==[c] %@", label))
        guard matches.count > 0 else { return nil }
        return matches.element(boundBy: matches.count - 1)
    }

    /// One reading of the page's position, allowed up to `within` for a non-nil read — never a
    /// poll for a target: the value read is the assertion's business, not the waiting's.
    private func readPosition(in web: XCUIElement, within: TimeInterval) -> Double? {
        let deadline = Date().addingTimeInterval(within)
        var last = position(in: web)
        while Date() < deadline, last == nil {
            Thread.sleep(forTimeInterval: 0.25)
            last = position(in: web)
        }
        return last
    }
}
