// The identity the app supplies, pressed without a person.
//
// This file carries `SYS-2` (the `app` answer: what this app is, drawn on the About sheet).
//
// `DEV-8` (`keyboard`) was written here too and withdrawn: this simulator shows no software keyboard
// at all (`app.keyboards` sits at a frame below the window — measured minY 918 on an 874-point screen —
// and the typed field did not move), so the row cannot be proven here. A first version compared the
// wrong element to that off-screen frame and read green while proving nothing (review, 2026-12-26);
// the row stays `Planned: S8` until a run has a software keyboard to lift the page above.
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
        // The sheet shows the SERVER's version in a chip (`AboutSheet.svelte:81`, `chips={[about.version]}`)
        // before the `App` row (`:87-89`), so the first dotted text on screen is not the app's. The app's
        // value is the one on the `App` label's own row: paired by frame (same line, to its right).
        var appLabel: XCUIElement?
        var read: String?
        let deadline = Date().addingTimeInterval(30)
        while Date() < deadline, read == nil {
            appLabel = web.staticTexts.matching(NSPredicate(format: "label ==[c] %@", "App")).firstMatch
            if let label = appLabel, label.exists {
                let dotted = NSPredicate(format: "label MATCHES %@", #"^\d+(\.\d+)+$"#)
                for candidate in web.staticTexts.matching(dotted).allElementsBoundByIndex {
                    let row = candidate.frame
                    // The value cell sits on the label's line, to its right (`dl` is a two-column grid).
                    if row.minX > label.frame.minX, abs(row.midY - label.frame.midY) < 12 {
                        read = candidate.label
                        break
                    }
                }
            }
            if read == nil { Thread.sleep(forTimeInterval: 0.5) }
        }
        shot(app, "0-about-sheet", tag: "identity-area")
        print("IDENTITY about App row: [\(read ?? "none")] label [\(appLabel?.label ?? "none")]")
        guard read != nil else {
            print("the About sheet shows no value on its App row. \(everything(web))")
            XCTFail("the About sheet shows no value on its App row — the app's `version` is not on the screen")
            return
        }

        // Put the page back where it was found: the sheet's own close, then the walk home.
        if let close = control(in: web, "Close") ?? control(in: web, "Close the About") {
            close.tap()
        } else {
            web.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.06)).tap()
        }
    }
}
