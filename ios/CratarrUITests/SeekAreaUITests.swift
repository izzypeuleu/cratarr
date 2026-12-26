// The wave, pressed without a person — `PB-8`: "move the audio, not only the report".
//
// The owner's note of 2026-12-26 is the reason this file exists: "click the waveform does not seek", reproduced by
// hand at ~14:00 on a row whose unit test (`testSeekActsOnTheAudioNotOnlyTheReport`) was green. A unit test proves
// the machine; only a press on the page inside the app proves the seam between them, and that seam is exactly where
// the three owner-found defects of 2026-12-26 lived.
//
// **A place, not a button.** The wave is the page's own `role="slider"`, named "Track position" ("…, paused" when the
// play is held) in `web/src/lib/SeekWave.svelte:432-434`, and it seeks on `pointerup` at where the finger was
// (`seekState.svelte.ts:167`, `end`). XCTest cannot press what has no accessibility node, but it can always press a
// place: the element that does exist (the wave) is pressed at a fraction of its own width
// (`PageHandles.shot`'s neighbour, `ios/OWNER-NOTES` "Tapping a thing that is not a button"), so the test survives a
// layout change and never counts a pixel.
//
// **The proof is the move, in both directions.** A reading near 72% of the track can only be the app's own report: the
// page's clock is the app's `player` report while the app's player plays, so a tap that the bridge dropped would leave
// the position where it was. Both are asserted — the play must move on, and it must arrive near where the finger was,
// so "it jumped somewhere" is not mistaken for "it seeked there".
//
// It needs a signed-in session in the simulator's copy of the app (`ios/QA.md`). Without one the page shows its sign-in
// form, the test skips, and a skip is *no proof* — never a pass.

import XCTest

final class SeekAreaUITests: XCTestCase {

    /// `PB-8`: a press on the wave moves the play to the place pressed.
    func testTappingTheWaveMovesThePlay() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try signedInPage(in: app)

        playFirstCard(in: web)
        XCTAssertTrue(waitForBar(in: web), "no player bar appeared after pressing play. \(everything(web))")
        openThePlayer(in: web)
        XCTAssertTrue(wave(in: web).waitForExistence(timeout: 20), "the open player shows no wave. \(everything(web))")

        let length = try XCTUnwrap(duration(in: web), "the wave does not say how long the track is. \(everything(web))")
        XCTAssertGreaterThan(length, 20,
                             "the first card's track is \(length) s long: too short to tell a seek from a report")

        // A real position before the press, so a reading of 0 afterwards cannot be mistaken for "nothing moved".
        let before = try XCTUnwrap(waitForPosition(in: web, within: 20) { $0 > 1 },
                                   "the play never left the track's start, so a seek could not be told from nothing. "
                                   + "\(everything(web))")
        print("SEEK before: \(before) s of \(length) s")

        // Where the finger goes: 72% along the wave. Deliberately not near the playing position — the wave snaps a
        // press within 12 px of the playhead onto it and then seeks nowhere (`seekState.svelte.ts:88`, `:169`), which
        // is the page's design and would make this test pass while proving nothing.
        let place = 0.72
        wave(in: web).coordinate(withNormalizedOffset: CGVector(dx: place, dy: 0.5)).tap()

        let wanted = place * length
        let arrived = try XCTUnwrap(waitForPosition(in: web, within: 20) { abs($0 - wanted) < 0.15 * length },
                                    "the play did not arrive near \(Int(wanted)) s after the press. \(everything(web))")
        let atSettle = position(in: web) ?? arrived
        shot(app, "1-after-the-press", tag: "seek-area")
        print("SEEK press at \(place): \(before) s -> \(arrived) s (wanted \(wanted) s), settled \(atSettle) s")

        XCTAssertGreaterThan(arrived, before + 0.4 * length,
                             "the press did not move the play on: \(before) s before it, \(arrived) s after it, "
                             + "on a \(length) s track")
        XCTAssertLessThan(abs(arrived - wanted), 0.15 * length,
                          "the play went to \(arrived) s, not the place pressed (\(wanted) s) on a \(length) s track")

        // And it stays there. The wave's readout is briefly the page's own *sought* value, not the app's report
        // (`seekState.svelte.ts:176`: `sought` holds the bar at the place let go until the player is there, at most 3 s),
        // so the honest reading is taken a few seconds later, once the app's own report has taken the readout over.
        var series: [Double] = []
        for _ in 0..<8 {
            Thread.sleep(forTimeInterval: 0.5)
            if let p = position(in: web) { series.append(p) }
        }
        print("SEEK the series after the press, every half second: \(series.map { Int($0) })")
        let settled = try XCTUnwrap(series.last, "the wave lost its position after the seek. \(everything(web))")
        XCTAssertGreaterThan(settled, arrived - 0.2 * length,
                             "the play did not stay where it was sought: \(arrived) s at the press, then "
                             + "\(series.map { Int($0) }) — it fell back to \(settled) s")
    }
}
