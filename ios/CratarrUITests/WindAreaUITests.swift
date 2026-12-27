// The tape's wind, pressed without a person — `PB-20` (wind).
//
// The page's own name is the handle: the hold lives on the open player's Next/Previous
// (`NowPlaying.svelte:710`/`:721`, `use:holdWind`). `PB-19`'s direction knob is not reachable from
// this screen — the deck draws it only while the tape deck is shown and Tape winding is on
// (`TapeDeck.svelte:155`, `NowPlaying.svelte:673`), two preferences a test would have to flip
// first — so that row keeps its `Planned:` mark with the measurement beside it. Nothing is stubbed and
// nothing is injected: a tap or a press lands on the product's own page, the page sends the
// player message through `window.CratarrApp`, and what comes back is the app's own answer — the
// page mirrors the app's report, so its knob and its elapsed time are the app saying so, not the
// page's optimism.
//
// **The trap this file exists for, measured 2026-12-27:** a hold on Next played at 1× — 9.0 s of
// playhead travel in 8.5 s of wall time — because the app had no wind stream. So the proof is
// travel > wall time, never "it moved by about the hold's length" (that passes on ordinary
// playback and proves nothing).
//
// One launch per body: each opens the app once and never re-launches between assertions.
// It needs a signed-in session in the simulator's copy of the app (`ios/QA.md`). Without one the
// page shows its sign-in form, the test skips, and a skip is *no proof* — never a pass.

import XCTest

@MainActor
final class WindAreaUITests: XCTestCase {

    /// One launch per body (`XCTestCase` makes a new instance per test): the two bodies each open
    /// the app once and never re-launch between assertions.
    private lazy var app: XCUIApplication = {
        let application = XCUIApplication()
        application.launch()
        return application
    }()

    override func tearDown() {
        app.terminate()
        super.tearDown()
    }

    /// `PB-20` — a hold on Next travels FURTHER than the wall time it held, and a hold on
    /// Previous travels backwards. The page's wave is the readout (its `aria-valuetext`, what a
    /// screen reader is given — `SeekWave.svelte`), and the page's clock is the app's report,
    /// so a wave that outran the wall is the app's wind standing.
    func testAHoldOnNextTravelsFurtherThanTheWallTimeAndPreviousTravelsBackwards() throws {
        let app = self.app
        let web = try signedInPage(in: app)

        // The class's queue may already play (one launch for the class); a cold first body
        // starts it.
        if !waitForBar(in: web) {
            playFirstCard(in: web)
            XCTAssertTrue(waitForBar(in: web), "no player bar appeared after pressing play. \(everything(web))")
        }
        openThePlayer(in: web)
        XCTAssertTrue(wave(in: web).waitForExistence(timeout: 20),
                      "the open player shows no wave. \(everything(web))")
        let length = try XCTUnwrap(duration(in: web),
                                   "the wave does not say how long the track is. \(everything(web))")

        // Headroom: the hold needs a track with more than the wind's travel left in it, so the
        // play is sought to 20% first (a place, not a button — the wave is a slider).
        wave(in: web).coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: 0.5)).tap()
        let start = try XCTUnwrap(
            waitForPosition(in: web, within: 20) { abs($0 - 0.2 * length) < 0.1 * length },
            "the play never settled near the 20% mark before the hold. \(everything(web))")
        print("WIND next: holding at \(start) s of \(length) s")

        // The press: three seconds held on the open player's Next (the row whose button carries
        // the hold — `holdControl` takes the LAST match in document order, NowPlaying.svelte:721).
        let held: TimeInterval = 3
        guard let next = holdControl(in: web, "Next track") else {
            XCTFail("no Next track control. \(everything(web))")
            return
        }
        next.press(forDuration: held)

        // Travel must outrun the wall: at the wind's 4×, three seconds held is ~12 s of tape.
        // The brake on the let-go keeps moving the playhead on, so the honest window is
        // travel > hold — never an exact figure.
        let moved = try XCTUnwrap(
            waitForPosition(in: web, within: 20) { $0 > start + held + 1 },
            "after a \(held) s hold the playhead stood at \(String(describing: position(in: web))) s "
            + "(from \(start) s): it did not travel more than the wall time held — a 1× hold, "
            + "which is the defect S11 fixes")
        print("WIND next: \(start) s -> \(moved) s after a \(held) s hold (travel > time)")

        // And backwards: a hold on Previous takes the playhead back past where the forward hold
        // landed it — the same truth, the other way.
        guard let previous = holdControl(in: web, "Previous track") else {
            XCTFail("no Previous track control. \(everything(web))")
            return
        }
        previous.press(forDuration: held)
        let landed = try XCTUnwrap(
            waitForPosition(in: web, within: 20) { $0 < moved - 3 },
            "after a \(held) s hold on Previous the playhead stood at "
            + "\(String(describing: position(in: web))) s (from \(moved) s): it did not travel backwards")
        print("WIND previous: \(moved) s -> \(landed) s after a \(held) s hold")
    }

    // MARK: - the handles

    /// The transport button that carries the hold. The player has TWO rows named alike — the
    /// car view's plain buttons (`NowPlaying.svelte:556`/`:560`, tap-only) and the open player's
    /// hold row (`:710`/`:721`, `use:holdWind`). The hold lives on the LAST in document order.
    private func holdControl(in web: XCUIElement, _ label: String) -> XCUIElement? {
        let matches = web.buttons.matching(NSPredicate(format: "label ==[c] %@", label))
        guard matches.count > 0 else { return nil }
        return matches.element(boundBy: matches.count - 1)
    }
}
