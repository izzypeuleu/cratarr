// The identity the app supplies, pressed without a person.
//
// This file carries `SYS-2` (the `app` answer: what this app is, drawn on the About sheet) and `DEV-8`
// (the `keyboard` answer: the page's bottom glass stands above the on-screen keyboard, and the page is
// not made smaller for it). Nothing is stubbed, nothing is injected: every press lands on the page's
// own `aria-label`, and the proof is a value or a frame the page itself holds.
//
// The walk to Settings is the one measured in `DeviceAreaUITests.swift` (the bottom bar's `More`, the
// `Settings` link in the `More pages` sheet, then the list); its private helpers are copied here rather
// than shared, so the diff stays additive and that file's own proof is untouched.
//
// It needs a signed-in session in the simulator's copy of the app (`ios/QA.md`). Without one the page
// shows its sign-in form, the test skips, and a skip is *no proof* — never a pass.

import XCTest

final class IdentityAreaUITests: XCTestCase {

    // MARK: - The walk's own handles (copied from DeviceAreaUITests.swift; additive, no edits there)

    private struct SheetWalkError: Error { let said: String }

    /// A control by the page's own name, right now, with no wait at all.
    private func fast(in web: XCUIElement, _ label: String) -> XCUIElement? {
        for query in [web.buttons, web.switches, web.otherElements] {
            let element = query.matching(NSPredicate(format: "label ==[c] %@", label)).firstMatch
            if element.exists { return element }
        }
        return nil
    }

    /// Whether a control of that name is on the page right now — probed with `.exists`, never waited on.
    private func shows(in web: XCUIElement, _ label: String) -> Bool {
        fast(in: web, label) != nil
    }

    /// The *shortest* element in a query that matches — the payload, not a container.
    private func shortest(_ query: XCUIElementQuery, _ format: String, _ value: String) -> XCUIElement? {
        let matches = query.matching(NSPredicate(format: format, value))
        guard matches.count > 0 else { return nil }
        var best = matches.element(boundBy: 0)
        for index in 1..<matches.count {
            let candidate = matches.element(boundBy: index)
            if candidate.label.count < best.label.count { best = candidate }
        }
        return best
    }

    /// The shortest match across the kinds this web view gives a row.
    private func shortestRow(in web: XCUIElement, begins: String) -> XCUIElement? {
        shortest(web.switches, "label BEGINSWITH[c] %@", begins)
            ?? shortest(web.buttons, "label BEGINSWITH[c] %@", begins)
            ?? shortest(web.otherElements, "label BEGINSWITH[c] %@", begins)
            ?? shortest(web.staticTexts, "label BEGINSWITH[c] %@", begins)
    }

    /// Press a control by name, whatever kind the web view gave it — the visible words are the last
    /// resort, because the `More` menu's entries are plain text in the tree, not buttons.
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
        throw SheetWalkError(said: "the page shows no \(label) to press, in any kind. \(everything(web))")
    }

    /// The Settings list's device row, found by its line (the name in front of it is the device's own).
    private func deviceRow(in web: XCUIElement) -> XCUIElement? {
        shortest(web.buttons, "label CONTAINS[c] %@", "Android may stop it")
            ?? shortest(web.switches, "label CONTAINS[c] %@", "Android may stop it")
            ?? shortest(web.otherElements, "label CONTAINS[c] %@", "Android may stop it")
            ?? shortest(web.staticTexts, "label CONTAINS[c] %@", "Android may stop it")
    }

    /// Bottom bar `More` → the `More pages` sheet's `Settings` link → the Settings list. Same settle-then-pace
    /// rule as the measured walk: poll ~5 s before the first slow swipe, then at most one swipe per ~2 s.
    private func openSettings(in app: XCUIApplication, _ web: XCUIElement) throws {
        try press(in: web, "More")
        let settingsDeadline = Date().addingTimeInterval(45)
        var polls = 0
        var swipes = 0
        while Date() < settingsDeadline {
            if shows(in: web, "Settings") { break }
            if polls >= 12, swipes < 4, polls % 4 == 0 {
                web.swipeUp(velocity: .slow)
                swipes += 1
            }
            Thread.sleep(forTimeInterval: 0.4)
            polls += 1
        }
        try pressAny(in: web, "Settings")
        let rowDeadline = Date().addingTimeInterval(45)
        var rowPolls = 0
        var rowSwipes = 0
        while Date() < rowDeadline {
            if deviceRow(in: web) != nil { break }
            if rowPolls >= 12, rowSwipes < 4, rowPolls % 4 == 0 {
                web.swipeUp(velocity: .slow)
                rowSwipes += 1
            }
            Thread.sleep(forTimeInterval: 0.4)
            rowPolls += 1
        }
        guard deviceRow(in: web) != nil else {
            throw SheetWalkError(said: "the Settings list shows no device row naming Android may stop it. \(everything(web))")
        }
    }

    // MARK: - SYS-2 (`app`)

    /// The About sheet draws the app's answer: an `App` row whose value is `appInfo.version`, which the
    /// app fills from `CFBundleShortVersionString`. The page cannot know that bundle value — its own
    /// fallback word is absent — so a dotted version on screen is the app's `app` message having arrived.
    /// The number is matched, never pinned: the build's marketing version is XcodeGen's to change.
    /// The Settings list's device row is held to the simulator's own device name for the same reason:
    /// the page's own fallback is `This device`, so the real name is proof the app supplied `player`.
    func testTheAppSaysWhatItIsOnItsAboutSheet() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try signedInPage(in: app)
        try openSettings(in: app, web)

        // The device row names this device: the app's `player` (its fallback is `UIDevice.current.name`).
        let row = try XCTUnwrap(deviceRow(in: web),
                                "the Settings list shows no device row. \(everything(web))")
        let device = UIDevice.current.name
        print("IDENTITY device row: [\(row.label)] — device name [\(device)]")
        XCTAssertTrue(row.label.contains(device),
                      "the Settings device row does not name this device (\(device)); the app's `player` never arrived. \(row.label)")

        // The Settings pill's `About` page action (`Settings.svelte:199`) opens the About sheet.
        try pressAny(in: web, "About")
        let deadline = Date().addingTimeInterval(20)
        var shown: String?
        while Date() < deadline, shown == nil {
            let version = NSPredicate(format: "label MATCHES %@", #"^\d+(\.\d+)+$"#)
            let texts = web.staticTexts.matching(version)
            if texts.count > 0 { shown = texts.element(boundBy: 0).label }
            if shown == nil { Thread.sleep(forTimeInterval: 0.5) }
        }
        shot(app, "0-about-sheet", tag: "identity-area")
        let read = try XCTUnwrap(shown,
                                 "the About sheet shows no dotted version for its App row. \(everything(web))")
        print("IDENTITY about App value: \(read)")

        // Put the page back where it was found: the sheet's own close, then the walk home.
        if let close = control(in: web, "Close") ?? control(in: web, "Close the About") {
            close.tap()
        } else {
            web.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.06)).tap()
        }
    }

    // MARK: - DEV-8 (`keyboard`)

    /// With the keyboard up, the page's bottom glass stands just above it and the page itself is not
    /// made smaller: the app tells the keyboard's height (`keyboard`) and the page lifts its glass by
    /// it (`--kb`), it does not resize. Proof: the bar's `maxY` at or above the keyboard's `minY`, and
    /// the web view's frame height unchanged from before the tap. A simulator with a hardware keyboard
    /// attached shows no software keyboard and proves nothing — the test says so and skips.
    func testTheKeyboardLiftsTheBarAboveIt() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try signedInPage(in: app)

        // The home search: the magnifier names itself `Search everything` (`pageView.svelte.ts`'s
        // `searchFor('home')`), and pressing it opens the field over the row.
        try press(in: web, "Search everything")

        let field = web.searchFields.firstMatch.exists
            ? web.searchFields.firstMatch
            : web.textFields.matching(NSPredicate(format: "label CONTAINS[c] 'Search'")).firstMatch
        guard field.exists, field.isHittable else {
            throw SheetWalkError(said: "the search field never opened. \(everything(web))")
        }
        let pageHeightBefore = web.frame.height
        field.tap()

        // The keyboard: waited for, not slept to — and a simulator with a hardware keyboard shows
        // none, which is no proof of anything, so the test skips rather than fails.
        let keyboard = app.keyboards.firstMatch
        let up = keyboard.waitForExistence(timeout: 10)
        shot(app, "1-keyboard", tag: "identity-area")
        guard up else {
            throw XCTSkip("no proof: no software keyboard in this simulator (a hardware keyboard is attached)")
        }
        print("IDENTITY keyboard frame: \(keyboard.frame); web frame: \(web.frame)")

        // The lower glass row: the bar's `More` button while nothing plays, the player bar otherwise.
        let bar: XCUIElement?
        if let more = fast(in: web, "More") {
            bar = more
        } else {
            let player = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Open the player'")).firstMatch
            bar = player.exists ? player : nil
        }
        let barFrame = try XCTUnwrap(bar?.frame, "no bottom-bar control to hold to the keyboard. \(everything(web))")
        print("IDENTITY bar maxY: \(barFrame.maxY), keyboard minY: \(keyboard.frame.minY)")
        XCTAssertLessThanOrEqual(barFrame.maxY, keyboard.frame.minY,
                                 "the bottom bar runs under the keyboard: \(barFrame) vs \(keyboard.frame)")

        // The page stands, it is not shrunk: the app answers the keyboard, not the layout.
        let pageHeightAfter = web.frame.height
        XCTAssertEqual(pageHeightAfter, pageHeightBefore,
                       "the web view was resized for the keyboard (\(pageHeightBefore) → \(pageHeightAfter)); the page must be lifted, not shrunk")
    }
}
