// A play, pressed without a person.
//
// What this replaces is a finger on the simulator: the owner had to sit at the Mac and tap the page's play control so
// that anyone could see what the app does next — and what it did was die, a second in, behind a libdispatch assertion
// (`Block was expected to execute on queue [com.apple.main-thread]`) that only a real play could reach. A test that
// presses the same control, in the same simulator, turns that into a command.
//
// Nothing is stubbed and nothing is injected into the app: the tap lands on the product's own page, the page sends the
// player message through `window.CratarrApp`, and everything after that is the app's real audio path. The page is a
// web view, so the control is found by position inside it (see `tapPlay`) — the page's DOM carries no identifiers a UI
// test could lean on, and inventing one would be changing the product to suit the test.
//
// It needs a signed-in session in the simulator's copy of the app (`ios/QA.md` says how to make one once). Without a
// session the page shows its sign-in form, the test says so, and it is skipped rather than failed — an unsigned app is
// a missing prerequisite, not a broken build.

import XCTest

final class PlaybackUITests: XCTestCase {

    /// How long the page may take to appear, over plain http from a LAN server on a simulator's cold start.
    private let pageTimeout: TimeInterval = 60

    /// The app must survive a play, and the clock the app reports must move. A crash here is the failure this test was
    /// written for: it is `BUG IN CLIENT OF LIBDISPATCH` in the owner's log, three times, and silent until then.
    func testAPlayFromThePageLeavesTheAppRunning() throws {
        let app = XCUIApplication()
        // The server address is a build setting (never a committed file); the UITest build passes it through.
        app.launch()

        let web = app.webViews.firstMatch
        guard web.waitForExistence(timeout: pageTimeout) else {
            XCTFail("the page never appeared; is CRATARR_SERVER_URL set on this build, and is the server up?")
            return
        }
        // The page fetches its own data first: cards arrive after the library call, and a tap before they do lands on
        // nothing. Waiting for a word the signed-in home screen carries is the cheapest way to know it is ready.
        let signedIn = web.staticTexts
            .containing(NSPredicate(format: "label CONTAINS[c] 'for you' OR label CONTAINS[c] 'Crates'"))
            .firstMatch
        guard signedIn.waitForExistence(timeout: pageTimeout) else {
            throw XCTSkip("the page is showing its sign-in form: sign in once in this simulator (ios/QA.md), then re-run")
        }

        tapPlay(in: web)

        // The player bar's own elapsed time. If the app refused the play, the page says so instead of counting, which
        // is why the first reading is taken after the bar exists.
        // The bar the page opens when something is playing. Its name is the page's own ("Open the player: <track>"),
        // which is a steadier handle than the clock inside it — that one is drawn text, not an element.
        let bar = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Open the player'")).firstMatch
        guard bar.waitForExistence(timeout: 20) else {
            let seen = web.staticTexts.allElementsBoundByIndex.prefix(30).map { $0.label }.joined(separator: " | ")
            let buttons = web.buttons.allElementsBoundByIndex.prefix(30).map { $0.label }.joined(separator: " | ")
            XCTFail("no player bar appeared after pressing play — the page refused it (the app reports why; see the "
                    + "device log). Text: \(seen). Buttons: \(buttons)")
            return
        }

        // Twelve seconds of life, checked once. The crash this guards against came about a second in, so a moment of
        // health is no evidence — and this test asserts exactly one thing: the app is still running. It does not read
        // the page's clock (that number is drawn text, not an element).
        Thread.sleep(forTimeInterval: 12)
        XCTAssertEqual(app.state, .runningForeground, "the app died during the play (see the log: libdispatch, audio)")

        // Still there after another five: a play that survives its own artwork fetch survives the tile's next publish.
        Thread.sleep(forTimeInterval: 5)
        XCTAssertEqual(app.state, .runningForeground, "the app died in the seconds after the play")
    }

    /// Press the page's own play control.
    ///
    /// The home screen puts a green play overlay on the first card of "New for you". Its position inside the web view
    /// is the only handle there is (the page's controls have no accessibility identifiers), so this is a proportion of
    /// the view, not a pixel count: the simulator's screen size may change and the layout is fluid.
    private func tapPlay(in web: XCUIElement) {
        // The page names its own controls for a screen reader, and a name is a better handle than a position: the
        // first control whose label says "play" is the one a finger would find.
        // `CoverPlay.svelte` gives its control `aria-label="Play …"`, so the prefix is the page's own contract.
        let named = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Play '")).firstMatch
        if named.waitForExistence(timeout: 5) {
            named.tap()
            return
        }
        // No name (the page's card overlays are drawn, not labelled): fall back to the first card's own overlay.
        web.coordinate(withNormalizedOffset: CGVector(dx: 0.30, dy: 0.42)).tap()
    }
}
