// The More music sheet's `Ignore favourites` switch: the control `PB-17` (`skip_favourites`) is.
//
// Why this file exists: `PB-17` stayed `Planned:` because the switch could not be reached. The measurement of
// 2026-12-26 recorded it below the fold and absent from `WKWebView`'s accessibility tree, and the press that
// would open the sheet at all threw `each_key_duplicate` — a server bug, `#127` (`9ccaacb7`): `/api/albums`
// listed a library twice when it lived both in the settings and under the own-music folder, and a keyed `{#each}`
// on the library id threw. `#127` is deployed (`cratarr:06946058`, measured 2026-12-28), and the sheet now opens:
// with Radio on, `Ignore favourites` is a `Switch` in the tree at a reachable frame, and turning it flips its own
// `aria-checked`. This body is that proof — a finger presses the switch, the page's own value moves, and it is
// pressed back so the next run starts where this one did.
//
// It needs a signed-in session in the simulator's copy of the app (`ios/QA.md`). Without one the page shows its
// sign-in form, the test skips, and a skip is *no proof* — never a pass.

import XCTest

final class MoreMusicUITests: XCTestCase {

    /// A control by the page's own name, in whichever kind the web view gave it (`Switch`, button, other element).
    private func anyControl(in web: XCUIElement, _ label: String) -> XCUIElement? {
        for query in [web.switches, web.buttons, web.otherElements] {
            let e = query.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
            if e.exists { return e }
        }
        return nil
    }

    /// A `role="radio"` option of the sheet is in no control at all — only its words are in the tree, so a tap on
    /// the text lands where a finger would.
    private func pressWords(in web: XCUIElement, _ label: String) throws {
        for attempt in 0..<4 {
            if let e = anyControl(in: web, label), e.isHittable { e.tap(); return }
            let t = web.staticTexts.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
            if t.exists, t.isHittable { t.tap(); return }
            if attempt < 3 { Thread.sleep(forTimeInterval: 1.5) }
        }
        XCTFail("the page shows no \(label) to press, in any kind. \(everything(web))")
    }

    /// The queue sheet's own More music pill, however it names itself right now. `aria-haspopup="dialog"` makes it
    /// an *other element* (`PlayerQueueAreaUITests` measured the same), so both kinds are asked.
    private func moreMusicPill(in web: XCUIElement) -> XCUIElement {
        let button = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'More music:'")).firstMatch
        if button.waitForExistence(timeout: 4) { return button }
        return web.otherElements.matching(NSPredicate(format: "label BEGINSWITH[c] 'More music:'")).firstMatch
    }

    /// `Ignore favourites`, waited for: the switch only shows while Radio or Autoplay is on, so a caller turns one
    /// on first. Returns the switch with its current `aria-checked` value ("0"/"1").
    ///
    /// Matched by the page's own name as a PREFIX, not an exact label: the row's accessible name grows once it is
    /// pressed — measured 2026-12-28, `Ignore favourites` becomes `Ignore favourites Radio and Autoplay leave out
    /// your hearted tracks.` — and an equality query then finds nothing while the switch is still standing.
    private func ignoreSwitch(in web: XCUIElement) -> XCUIElement? {
        let sw = web.switches.matching(NSPredicate(format: "label BEGINSWITH[c] 'Ignore favourites'")).firstMatch
        return sw.waitForExistence(timeout: 10) ? sw : nil
    }

    /// `Ignore favourites`'s current value right now, read without waiting — for a poll loop, where each wait per
    /// turn would outlast the loop's own deadline.
    private func ignoreValue(in web: XCUIElement) -> String {
        let sw = web.switches.matching(NSPredicate(format: "label BEGINSWITH[c] 'Ignore favourites'")).firstMatch
        return sw.exists ? (sw.value as? String ?? "") : ""
    }

    /// Every switch the page currently offers, label and value — what a failing poll prints, so the log says whether
    /// the switch went away or merely changed its name.
    private func switchInventory(_ web: XCUIElement) -> String {
        let all = web.switches.allElementsBoundByIndex.prefix(10)
        guard !all.isEmpty else { return "(no switches)" }
        return all.map { "\($0.label)=\($0.value as? String ?? "?")" }.joined(separator: " | ")
    }

    /// Toggle `Ignore favourites` and read its value back, waited for: the flip is a value the page's own
    /// `aria-checked` changes, and the app echoes the op back (`skip_favourites`), so it must still read the new
    /// value after a moment of settling rather than snapping to the optimistic one and back. The page sets
    /// `local.skipFavourites` before it sends the message, so the optimistic flip is instant — the point of the hold
    /// below is the *app's* 1 Hz report keeping it, which is what `DirectionAreaUITests` holds the knob for too.
    /// The switch is re-read by query on every turn — pressing it re-renders the node, so a reference held from
    /// before the press is a reference to a node that has gone. The press also scrolls the sheet back to its top,
    /// which is why a turn with no switch swipes the body up before the next read.
    private func toggleAndConfirm(in web: XCUIElement, to want: String) -> String {
        guard let sw = ignoreSwitch(in: web) else { return "" }
        print("MOREMUSIC tapping at frame \(sw.frame)")
        sw.tap()
        let deadline = Date().addingTimeInterval(30)
        let hold = 4.0
        var value = ""
        var wantSince: Date?
        var wantReads = 0
        var scrolls = 0
        while Date() < deadline {
            value = ignoreValue(in: web)
            if value == want {
                wantReads += 1
                if wantSince == nil {
                    wantSince = Date()
                    print("MOREMUSIC read \(want); holding \(Int(hold)) s for the app's report")
                }
                // A hold is several of the app's own 1 Hz reports, and six sightings: a
                // `skip_favourites` the app ignored is put back by one of them, and this is where
                // that shows. Time with the switch out of the tree does not count — the sheet
                // scrolls itself back, and a reading we could not take is not evidence it held.
                if wantReads >= 6, let since = wantSince, Date().timeIntervalSince(since) >= hold {
                    print("MOREMUSIC \(want) held for \(Int(hold)) s in \(wantReads) readings (the app's report kept it)")
                    return value
                }
            } else if !value.isEmpty {
                if wantSince != nil { print("MOREMUSIC the page put it back to \(value) after the press") }
                wantSince = nil
                wantReads = 0
            }
            if value.isEmpty {
                if scrolls == 0 { print("MOREMUSIC switches after the press: \(switchInventory(web))") }
                if scrolls < 8 {
                    web.swipeUp()
                    scrolls += 1
                }
            }
            Thread.sleep(forTimeInterval: 0.5)
        }
        print("MOREMUSIC gave up: switches \(switchInventory(web)); screen \(everything(web))")
        // Fail closed: the last reading before the deadline was transient, and a transient
        // reading must never be returned as if it were proof.
        return ""
    }

    func testTheMoreMusicSheetTogglesIgnoreFavourites() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try signedInPage(in: app)

        playFirstCard(in: web)
        XCTAssertTrue(waitForBar(in: web), "no player bar appeared after pressing play. \(everything(web))")
        openThePlayer(in: web)
        XCTAssertTrue(wave(in: web).waitForExistence(timeout: 20), "the open player shows no wave. \(everything(web))")

        // The queue sheet, then its own More music pill — the sheet that carries `PB-17`'s switch.
        try press(in: web, "Queue")
        let pill = moreMusicPill(in: web)
        XCTAssertTrue(pill.waitForExistence(timeout: 10), "the queue sheet shows no More music pill. \(everything(web))")
        let pillBefore = pill.label
        pill.tap()

        // `Ignore favourites` shows only while Radio or Autoplay is on. If it is already there, the pill was in a
        // lane that mounts it; otherwise a radio lane turns Radio on, which reveals it.
        var sw = ignoreSwitch(in: web)
        if sw == nil {
            for lane in ["Same artist", "Similar to the track", "Same era"] {
                if anyControl(in: web, lane) != nil || web.staticTexts.matching(NSPredicate(format: "label ==[c] %@", lane)).firstMatch.exists {
                    try pressWords(in: web, lane)
                    Thread.sleep(forTimeInterval: 1.2)
                    break
                }
            }
            sw = ignoreSwitch(in: web)
        }
        let ignore = try XCTUnwrap(sw, "the More music sheet shows no Ignore favourites switch (pill was '\(pillBefore)'). \(everything(web))")

        // The switch sits below the sheet's clip on a phone; a swipe up on the sheet body scrolls it into view, so a
        // finger can reach it. The switch is re-resolved each step: a reference held across a scroll is a reference
        // to a node that has moved, and a tap on that does nothing (which reads like an app that ignored the press).
        var reachable = ignore
        if !reachable.isHittable {
            for _ in 0..<6 where !reachable.isHittable {
                web.swipeUp()
                Thread.sleep(forTimeInterval: 0.8)
                if let again = ignoreSwitch(in: web) { reachable = again }
            }
        }
        XCTAssertTrue(reachable.isHittable, "the Ignore favourites switch is in the tree but not hittable after scrolling. \(everything(web))")
        let ignoreNow = reachable

        let before = ignoreNow.value as? String ?? ""
        XCTAssertFalse(before.isEmpty, "the Ignore favourites switch carries no value to read")
        let want = before == "1" ? "0" : "1"
        print("MOREMUSIC ignore before: \(before) (want \(want))")

        let flipped = toggleAndConfirm(in: web, to: want)
        shot(app, "1-ignore-flipped", tag: "moremusic")
        print("MOREMUSIC ignore after flip: \(flipped)")
        XCTAssertEqual(flipped, want, "pressing Ignore favourites did not move its own aria-checked from \(before)")

        // Pressed back: a stored setting given back, so the next run on this simulator starts here.
        let restored = toggleAndConfirm(in: web, to: before)
        print("MOREMUSIC ignore restored: \(restored)")
        XCTAssertEqual(restored, before, "Ignore favourites did not return to \(before) after a second press")
    }
}
