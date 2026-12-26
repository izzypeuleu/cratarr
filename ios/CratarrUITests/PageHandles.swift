// The handles every UI test in this bundle needs, in one place.
//
// Each area test opens the page once and reads it back through the page's own `aria-label`s — never a pixel, never a
// stub, never an injected DOM. Those handles had been copied from file to file (`PlayerBarUITests` -> `QueueAreaUITests`
// was ~100 lines of the same), and a copy is a second definition of "what the page calls this control", which is exactly
// the kind of drift that makes one area test find a button another cannot. They live here now, on `XCTestCase`, so a new
// area test starts with the handles and only writes what is peculiar to its own screen.
//
// Nothing here touches the product: these are queries and taps on a web view whose accessible names are the page's own.

import XCTest

extension XCTestCase {

    /// How long the page may take to appear, over plain http from a server on a simulator's cold start.
    var pageAppearTimeout: TimeInterval { 60 }

    /// Open the app and hand back its page, skipping when the page shows its sign-in form.
    ///
    /// A skip is *no proof*: the owner's order counts a row as proven only by a run that actually pressed it, so a caller
    /// that skips has proven nothing and must say so (`ios/SPEC.md`, `ios/QA.md`).
    func signedInPage(in app: XCUIApplication) throws -> XCUIElement {
        let web = app.webViews.firstMatch
        guard web.waitForExistence(timeout: pageAppearTimeout) else {
            XCTFail("the page never appeared; is CRATARR_SERVER_URL set on this build, and is the server up?")
            throw XCTSkip("no page")
        }
        let signedIn = web.staticTexts
            .containing(NSPredicate(format: "label CONTAINS[c] 'for you' OR label CONTAINS[c] 'Crates'"))
            .firstMatch
        guard signedIn.waitForExistence(timeout: pageAppearTimeout) else {
            throw XCTSkip("the page is showing its sign-in form: sign in once in this simulator (ios/QA.md), then re-run")
        }
        return web
    }

    /// Press the first card's play overlay. `CoverPlay.svelte` names it `Play <label>`, so the name is the contract.
    func playFirstCard(in web: XCUIElement) {
        let first = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Play '")).firstMatch
        if first.waitForExistence(timeout: 20) {
            first.tap()
            return
        }
        web.coordinate(withNormalizedOffset: CGVector(dx: 0.30, dy: 0.42)).tap()
    }

    /// What the bar says plays now: its own name, "Open the player: <track>" (`MiniPlayer.svelte:194`). A record taking
    /// the play changes this string; nothing else does.
    func barLabel(in web: XCUIElement) -> String {
        web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Open the player'")).firstMatch.label
    }

    /// The bar the page opens when something plays (`MiniPlayer.svelte:194`).
    @discardableResult
    func waitForBar(in web: XCUIElement) -> Bool {
        web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Open the player'")).firstMatch
            .waitForExistence(timeout: 30)
    }

    /// The bar's own name for itself is the way in: pressing it opens the player.
    func openThePlayer(in web: XCUIElement) {
        let bar = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Open the player'")).firstMatch
        guard bar.waitForExistence(timeout: 30) else {
            XCTFail("no player bar to open. \(everything(web))")
            return
        }
        bar.tap()
    }

    /// Close the open player: its own corner button (`NowPlaying.svelte:514`).
    func closeThePlayer(in web: XCUIElement) {
        let close = control(in: web, "Close the player")
        if close?.exists == true {
            close?.tap()
        } else {
            web.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.04)).tap()
        }
        Thread.sleep(forTimeInterval: 1)
    }

    /// A control by the page's own `aria-label`, exactly. A web view exposes that name as the element's *label*, not
    /// its identifier, so `web.buttons["Next track"]` (which matches identifiers) finds nothing — measured 2026-12-26.
    func control(in web: XCUIElement, _ label: String) -> XCUIElement? {
        let button = web.buttons.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
        return button.waitForExistence(timeout: 10) ? button : nil
    }

    /// A control pressed at the last possible moment: resolved and tapped in one step, because a reference held across
    /// a second of the page's own re-render is a reference to a node that has gone, and a tap on that node does nothing
    /// — which reads exactly like an app that ignored the press.
    func press(in web: XCUIElement, _ label: String) throws {
        let button = try XCTUnwrap(control(in: web, label), "the page shows no \(label). \(everything(web))")
        XCTAssertTrue(button.isHittable, "\(label) is not hittable. \(everything(web))")
        button.tap()
    }

    /// The wave is the page's one readout of where the play is: `SeekWave.svelte:434`. It renames itself when the play
    /// is held — "Track position, paused" — so the name is matched by its beginning, not exactly; an exact match made a
    /// whole pause step read as "the wave is gone" once (measured 2026-12-26).
    func wave(in web: XCUIElement) -> XCUIElement {
        let slider = web.sliders.matching(NSPredicate(format: "label BEGINSWITH[c] 'Track position'")).firstMatch
        return slider.exists
            ? slider
            : web.progressIndicators.matching(NSPredicate(format: "label BEGINSWITH[c] 'Track position'")).firstMatch
    }

    /// The wave's own position, in seconds, read from the `aria-valuetext` the page gives a screen reader
    /// ("1:23 of 4:05"). nil when the wave is not there or does not carry a time it can parse.
    func position(in web: XCUIElement) -> Double? {
        let element = wave(in: web)
        guard element.exists else { return nil }
        return seconds(element.value as? String)
    }

    /// "1:23 of 4:05" (or "1:23") as seconds; nil when any part is not a number, so a placeholder readout cannot pass
    /// as 0:00 and make a clock that never ran look like a clock at the start.
    func seconds(_ text: String?) -> Double? {
        guard let first = text?.split(separator: " ").first else { return nil }
        var total: Double = 0
        for part in first.split(separator: ":") {
            guard let value = Int(part) else { return nil }
            total = total * 60 + Double(value)
        }
        return total
    }

    /// What the screen holds, for a failure a person can read: the first names of every kind that carries one.
    func everything(_ web: XCUIElement) -> String {
        let buttons = web.buttons.allElementsBoundByIndex.prefix(20).map { $0.label }.joined(separator: " | ")
        let texts = web.staticTexts.allElementsBoundByIndex.prefix(20).map { $0.label }.joined(separator: " | ")
        return "Buttons: \(buttons). Text: \(texts)"
    }

    /// A picture of what the screen shows right now, written where the host can read it and printed so the log names it.
    func shot(_ app: XCUIApplication, _ name: String, tag: String = "ui") {
        let png = XCUIScreen.main.screenshot().pngRepresentation
        let url = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("\(tag)-\(name).png")
        try? png.write(to: url)
        print("SHOT \(url.path)")
    }
}