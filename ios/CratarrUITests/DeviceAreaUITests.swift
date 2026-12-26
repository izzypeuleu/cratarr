// The Device part of Settings, pressed without a person.
//
// The owner's order is that a row a person can see is proven by a finger. This file carries `DEV-1` (the
// `device` answer drawn on screen), `DEV-2` (`device-set` applied and reported back through `Stay ready`)
// and `DEV-7` (`battery`: `batteryAllowed: false`, in the page's own words). Nothing is stubbed, nothing is
// injected: every press lands on the page's own `aria-label`, and the proof is a name or a switch state the
// page itself holds.
//
// The walk, measured 2026-12-26 on iPhone 17: the bottom bar's `More` button, the `Settings` link in the
// `More pages` sheet, then the Settings list's device row — named after the device (`deviceName()`, never
// `This device` in the app), whose line carries `Android may stop it`. Pressing it opens the Device part,
// whose `Stay ready` and `Background` rows are `role=switch` buttons, i.e. elements of `web.switches`
// whose accessible label joins the row's name and its line.
//
// The handles (`signedInPage`, `press`, `shot`, …) are in `PageHandles.swift`, shared with the other area
// tests so that "what the page calls this control" has one definition. A *waiting* lookup never sits inside
// a polling loop — the loops here ask `fast`, which only reads `.exists`. A test that changes a stored
// setting gives it back before it ends.
//
// It needs a signed-in session in the simulator's copy of the app (`ios/QA.md`). Without one the page shows
// its sign-in form, the test skips, and a skip is *no proof* — never a pass.

import XCTest

final class DeviceAreaUITests: XCTestCase {

    // MARK: - Looking a control up, in whichever kind the web view gave it

    /// A walk that cannot go on: the sheet or entry never stood up. Thrown, not `XCTFail`ed, so the
    /// test stops at the real first failure instead of running on into a misleading cascade.
    private struct SheetWalkError: Error { let said: String }

    /// A control by the page's own name, right now, with no wait at all — the probe a polling loop may use,
    /// because each `waitForExistence` in a loop is time the loop's deadline never gets back.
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

    /// The *shortest* element in a query that matches — the payload, not a container. A web view wraps its
    /// children in nodes whose own label joins them, and the tree order puts such a container first
    /// (`PlayerQueueAreaUITests.shortest`, measured 2026-12-26). The predicate's arguments are passed as
    /// `%@` values, never formatted into the predicate string.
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

    /// The shortest match across the kinds this web view gives a row — a container that merely *contains*
    /// the words is longer than the row itself.
    private func shortestRow(in web: XCUIElement, begins: String) -> XCUIElement? {
        shortest(web.switches, "label BEGINSWITH[c] %@", begins)
            ?? shortest(web.buttons, "label BEGINSWITH[c] %@", begins)
            ?? shortest(web.otherElements, "label BEGINSWITH[c] %@", begins)
            ?? shortest(web.staticTexts, "label BEGINSWITH[c] %@", begins)
    }

    /// Press a control by name, whatever kind the web view gave it — the visible words are the last resort,
    /// because the `More` menu's entries are plain text in the tree (`Home | Crates | … | Settings`), not
    /// buttons (measured 2026-12-26).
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
        // Thrown, not `XCTFail`ed and returned: a returned failure lets the test run on into a
        // misleading cascade of second failures far from the real one.
        throw SheetWalkError(said: "the page shows no \(label) to press, in any kind. \(everything(web))")
    }

    /// The Settings list's device row: named after the device, never `This device` in the app, and its line
    /// carries `Android may stop it` while `batteryAllowed` is false. `contains`, not `beginsWith`, because
    /// the name is the device's own.
    private func deviceRow(in web: XCUIElement) -> XCUIElement? {
        shortest(web.buttons, "label CONTAINS[c] %@", "Android may stop it")
            ?? shortest(web.switches, "label CONTAINS[c] %@", "Android may stop it")
            ?? shortest(web.otherElements, "label CONTAINS[c] %@", "Android may stop it")
            ?? shortest(web.staticTexts, "label CONTAINS[c] %@", "Android may stop it")
    }

    /// A switch's own on/off, and `nil` when this web view does not say — a `role=switch` carries its
    /// `aria-checked` as the value, `"1"`/`"0"` (measured 2026-12-26). A state that cannot be read is *not*
    /// silently "off": that would let a row nobody can see satisfy a test asserting it stays off, and would
    /// make a restore pass on a switch that never moved.
    private func switchIsOn(_ element: XCUIElement) -> Bool? {
        switch (element.value as? String)?.trimmingCharacters(in: .whitespaces) ?? "" {
        case "1": return true
        case "0": return false
        default: return nil
        }
    }

    /// Waits until the `Stay ready` switch reads `on`, re-resolved on every poll: the page re-renders the row
    /// after each press, and a reference taken before a press carries the state from before it.
    private func waitForStayReady(in web: XCUIElement, on: Bool, within: TimeInterval = 20) -> Bool {
        let deadline = Date().addingTimeInterval(within)
        while Date() < deadline {
            if let now = shortestRow(in: web, begins: "Stay ready"), switchIsOn(now) == on { return true }
            Thread.sleep(forTimeInterval: 0.5)
        }
        return false
    }

    // MARK: - The walk to the Device part

    /// Bottom bar `More` → the `More pages` sheet's `Settings` link → the Settings list's device row.
    /// Returns the device row's own label (the device's name joined with its line), for the tests to hold
    /// the page to.
    private func openDevicePart(in app: XCUIApplication, _ web: XCUIElement) throws -> String {
        try press(in: web, "More")
        // The `More` sheet's `Settings` link under load: cheap `.exists` polls on a 45 s deadline. The
        // sheet first gets a settle window — the old loop's first swipe fired ~0 ms after the `More` tap,
        // so under load all four could burn while the sheet was still animating (or land on the previous
        // screen, or read as a dismiss on the backdrop). Poll for `Settings` for up to ~5 s without
        // touching the page; only then scroll, at most one slow swipe per ~2 s of polling (every 4th
        // poll of 0.4 s). Absent is concluded only after the deadline *and* the swipes.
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
        print("DEVICE after More: \(everything(web))")
        try pressAny(in: web, "Settings")

        // The Settings list's device row: 45 s under load, with the same settle-then-pace rule as the
        // sheet above — ~5 s of polling before the first swipe, then at most one swipe per ~2 s.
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
        let row = try XCTUnwrap(deviceRow(in: web),
                                "the Settings list shows no device row naming Android may stop it. \(everything(web))")
        print("DEVICE settings row: \(row.label)")
        let rowLabel = row.label
        row.tap()

        let partDeadline = Date().addingTimeInterval(20)
        while Date() < partDeadline, shortestRow(in: web, begins: "Stay ready") == nil {
            Thread.sleep(forTimeInterval: 0.5)
        }
        shot(app, "0-device-part", tag: "device-area")
        print("DEVICE part: \(everything(web))")
        return rowLabel
    }

    // MARK: - DEV-1 (`device`)

    /// The Device part draws the app's `device` answer: the rows that only render in the app are on screen,
    /// and the player name they show is the app's own — the same name the Settings list's device row is
    /// titled with (`deviceName()` = `appInfo.player` in the app).
    func testTheDevicePartShowsWhatTheAppSays() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try signedInPage(in: app)
        let listRowLabel = try openDevicePart(in: app, web)

        // The device's own name, from the list row's title (its label is the name joined with its line).
        let playerRow = try XCTUnwrap(shortestRow(in: web, begins: "Player name"),
                                      "the Device part shows no Player name row. \(everything(web))")
        print("DEVICE player name row: value=\(playerRow.value ?? "nil") label=\(playerRow.label)")
        var listTitle = listRowLabel
        for line in ["Android may stop it", "Stays ready", "No levelling", "Its own music", "Default"] {
            listTitle = listTitle
                .replacingOccurrences(of: line, with: "")
                .replacingOccurrences(of: "·", with: "")
                .trimmingCharacters(in: .whitespaces)
        }
        XCTAssertFalse(listTitle.isEmpty, "the Settings list device row had no name to hold the part to")
        // The row's value sits in an `aria-hidden` end button, so the tree does not carry it; the name the
        // page shows is read in the row's own rename sheet, whose field is labelled `Player name`
        // (`ValueSheet.svelte`). `Cancel` gives it back untouched.
        try pressAny(in: web, "Player name")
        let fieldDeadline = Date().addingTimeInterval(15)
        var fieldValue = ""
        while Date() < fieldDeadline, fieldValue.isEmpty {
            Thread.sleep(forTimeInterval: 0.5)
            let field = web.textFields.matching(NSPredicate(format: "label ==[c] 'Player name'")).firstMatch.exists
                ? web.textFields.matching(NSPredicate(format: "label ==[c] 'Player name'")).firstMatch
                : web.textViews.matching(NSPredicate(format: "label ==[c] 'Player name'")).firstMatch
            if field.exists { fieldValue = (field.value as? String) ?? "" }
        }
        shot(app, "1-player-name-sheet", tag: "device-area")
        print("DEVICE player name field: \(fieldValue)")
        XCTAssertTrue(fieldValue.contains(listTitle),
                      "the Player name sheet shows \(fieldValue), not the device the list row named (\(listTitle)). \(everything(web))")
        try pressAny(in: web, "Cancel")

        // The rows that only render when the app answered: `Stay ready` and `Background` are behind
        // `{#if inApp}` in `DevicePart.svelte`, so their presence *is* the answer having arrived.
        let stay = try XCTUnwrap(shortestRow(in: web, begins: "Stay ready"),
                                 "the Device part shows no Stay ready row — the app's device answer never arrived. \(everything(web))")
        let background = try XCTUnwrap(shortestRow(in: web, begins: "Background"),
                                       "the Device part shows no Background row. \(everything(web))")
        print("DEVICE stay ready: [\(stay.value ?? "nil")] \(stay.label)")
        print("DEVICE background: [\(background.value ?? "nil")] \(background.label)")
        XCTAssertTrue(background.label.contains("Android may stop Cratarr"),
                      "the Background row does not say the page's own words for batteryAllowed: false. \(background.label)")
    }

    // MARK: - DEV-2 (`device-set`)

    /// Pressing `Stay ready` reaches the app (`device-set`) and comes back through it (`app`): the switch's
    /// own state follows what the app reports, not what the page hoped. Whatever state the test found is
    /// given back before it ends.
    func testStayReadyTurnsOnAndTheDeviceRowSaysSo() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try signedInPage(in: app)
        _ = try openDevicePart(in: app, web)

        let found = try XCTUnwrap(shortestRow(in: web, begins: "Stay ready"),
                                  "the Device part shows no Stay ready switch. \(everything(web))")
        guard let onWhenFound = switchIsOn(found) else {
            return XCTFail("the Stay ready switch carries no readable state. \(everything(web))")
        }
        print("DEVICE stay ready found: on=\(onWhenFound) value=\(found.value ?? "nil") label=\(found.label)")

        // If the switch was already on, take it off first: the proof below must be a press the *test* made,
        // not a state an earlier run left behind.
        if onWhenFound {
            guard let off = shortestRow(in: web, begins: "Stay ready"), off.isHittable else {
                return XCTFail("the Stay ready switch is not hittable to take its state back")
            }
            off.tap()
            guard waitForStayReady(in: web, on: false) else {
                return XCTFail("pressing Stay ready never took it off — the app ignored the device-set. \(everything(web))")
            }
        }

        // The press: `setDevice({ stayReady: true })`, and the app must apply it and report it back.
        let press = try XCTUnwrap(shortestRow(in: web, begins: "Stay ready"), "the Stay ready switch is gone")
        XCTAssertTrue(press.isHittable, "the Stay ready switch is not hittable. \(everything(web))")
        press.tap()
        let turnedOn = waitForStayReady(in: web, on: true)
        shot(app, "1-stay-ready-on", tag: "device-area")
        let after = shortestRow(in: web, begins: "Stay ready")
        print("DEVICE stay ready pressed: on=\(String(describing: after.flatMap { switchIsOn($0) })) value=\(after?.value ?? "nil") label=\(after?.label ?? "gone")")
        XCTAssertTrue(turnedOn, "the Stay ready switch never turned on — the app did not apply the change. \(everything(web))")

        // The other direction, which is also how the switch is put back: a control proven one way only is
        // half-proven (`PB-16`'s sleep timer is held to the same rule). `setDevice({ stayReady: false })` has
        // to come back as an off switch, or "on" would be a switch this app cannot unset.
        let release = try XCTUnwrap(shortestRow(in: web, begins: "Stay ready"), "the Stay ready switch is gone")
        XCTAssertTrue(release.isHittable, "the Stay ready switch is not hittable. \(everything(web))")
        release.tap()
        let turnedOff = waitForStayReady(in: web, on: false)
        print("DEVICE stay ready off: \(turnedOff)")
        XCTAssertTrue(turnedOff, "the Stay ready switch never turned back off — the app did not apply the change. \(everything(web))")

        // Given back: the press the test made is the one it takes back, and only when the switch is not
        // already where it was found — pressing unconditionally turned an `on` finding off and then failed
        // its own restore (review round 1).
        var restored = true
        if let now = shortestRow(in: web, begins: "Stay ready"), switchIsOn(now) != onWhenFound, now.isHittable {
            now.tap()
            restored = waitForStayReady(in: web, on: onWhenFound)
        }
        print("DEVICE stay ready restored to on=\(onWhenFound): \(restored)")
        XCTAssertTrue(restored, "the Stay ready switch did not return to the state the test found (on=\(onWhenFound))")
    }

    // MARK: - DEV-7 (`battery`)

    /// iOS has no battery-optimisation exemption, so the app answers `batteryAllowed: false`: the
    /// `Background` row says so in the page's own words, and pressing its switch leaves it off — a press
    /// that changes nothing is the answer, because there is nothing to allow.
    func testTheBackgroundRowSaysIosMayStopItAndItsSwitchStaysOff() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try signedInPage(in: app)
        _ = try openDevicePart(in: app, web)

        let background = try XCTUnwrap(shortestRow(in: web, begins: "Background"),
                                       "the Device part shows no Background switch. \(everything(web))")
        print("DEVICE background before: on=\(String(describing: switchIsOn(background))) value=\(background.value ?? "nil") label=\(background.label)")
        XCTAssertEqual(switchIsOn(background), false,
                       "the Background switch is on or unreadable, but the app answers batteryAllowed: false. \(background.label)")
        XCTAssertTrue(background.label.contains("Android may stop Cratarr"),
                      "the Background row does not say the page's own words for batteryAllowed: false. \(background.label)")

        // The press must change nothing — and "nothing" is a window, not one reading: a switch that turned on
        // half a second later would pass a single early poll. Every poll in the window must read off and the
        // same sentence (review round 1). A row that is briefly gone while the page re-renders is retried, not
        // read as a change.
        XCTAssertTrue(background.isHittable, "the Background switch is not hittable. \(everything(web))")
        background.tap()
        var stillOff = true
        var missing = 0
        let settleDeadline = Date().addingTimeInterval(8)
        while Date() < settleDeadline {
            Thread.sleep(forTimeInterval: 0.5)
            guard let now = shortestRow(in: web, begins: "Background") else {
                missing += 1
                if missing > 2 { stillOff = false; break }
                continue
            }
            missing = 0
            if switchIsOn(now) != false || !now.label.contains("Android may stop Cratarr") {
                stillOff = false
                break
            }
        }
        shot(app, "2-background-press", tag: "device-area")
        let after = shortestRow(in: web, begins: "Background")
        print("DEVICE background after: on=\(String(describing: after.flatMap { switchIsOn($0) })) label=\(after?.label ?? "gone")")
        XCTAssertTrue(stillOff,
                      "pressing Background turned it on or changed its line, but iOS answers batteryAllowed: false. \(after?.label ?? "row gone") \(everything(web))")
    }
}
