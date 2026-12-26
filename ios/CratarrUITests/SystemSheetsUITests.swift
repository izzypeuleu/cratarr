// The system sheets, opened by the page's own controls and pressed without a person.
//
// Two rows the owner's order hands to a finger: `DEV-9`, the page's `Share` entry must stand the *system*
// share sheet up (`UIActivityViewController` inside the app's own process), and `KPT-11`, the page's
// `Download…` entry must walk the export step and present the Files save picker
// (`UIDocumentPickerViewController(forExporting:)`, also the app's own). A unit test proves the bridge
// hands the title, the text or the file over; only a tap on the page inside the app proves the page's
// control reaches the sheet.
//
// Nothing is stubbed, nothing is injected, no test-only code runs in the product: the taps land on the
// page's own `aria-label`s, and the proof after each tap is chrome only the system sheet itself draws
// (`Copy`, `Cancel`, `On My iPhone`), looked for in `app` — the sheet is the app's, not the web view's,
// so its buttons are the app's, not `web`'s.
//
// Two traps measured along the way, both recorded in the helpers below: a menu sheet's entries can be
// plain StaticTexts rather than buttons (`DeviceAreaUITests` says the same of the `More` sheet), and a
// reference to a web element held across the page's own re-render taps nothing — so each press
// re-resolves the element immediately before tapping it.
//
// It needs a signed-in session in the simulator's copy of the app (`ios/QA.md`). Without one the page
// shows its sign-in form, the test skips, and a skip is *no proof* — never a pass.

import XCTest

final class SystemSheetsUITests: XCTestCase {

    /// `DEV-9`: the record menu's `Share` entry stands the system share sheet up inside the app.
    func testTheShareMenuOpensTheSystemSheet() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try signedInPage(in: app)

        try openARecordMenu(in: web)
        shot(app, "1-record-menu", tag: "system-sheets")
        try pressEntry(in: web, beginning: "Share")

        // The share sheet is `UIActivityViewController` in the app's own process: its chrome — the
        // `Copy` activity and the activities' collection — lives in `app`, never in `web`.
        let copy = app.buttons["Copy"]
        let activities = app.collectionViews.firstMatch
        let stood = copy.waitForExistence(timeout: 30) || activities.waitForExistence(timeout: 1)
        shot(app, "2-share-sheet", tag: "system-sheets")
        print("APPCHROME share: \(appLabels(app))")
        XCTAssertTrue(stood, "the system share sheet did not stand up. App-level: \(appLabels(app)). Page: \(everything(web))")

        dismissSystemSheet(in: app)
        XCTAssertEqual(app.state, .runningForeground,
                       "the app did not survive the share sheet. App-level: \(appLabels(app))")
    }

    /// `KPT-11`: the record menu's `Download…` entry walks the export step and presents the Files save
    /// picker inside the app.
    func testTheExportSavesThroughTheFilesPicker() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try signedInPage(in: app)

        try openARecordMenu(in: web)
        // `AlbumMenu.svelte:320` says `Download…` — the character is an ellipsis, so the match is by
        // beginning, never by a literal typed by hand.
        try pressEntry(in: web, beginning: "Download")

        // `Download…` opens `DownloadStep`, whose first row asks *where* (`DownloadStep.svelte:41-55`):
        // "For offline listening" (the page's own download, `DownloadEntry` — a row that starts
        // downloading the album to this device) or "Export as files" (this test's path). That row only
        // stands once the export's preview has answered (`what`), so it is waited for rather than
        // assumed — measured 2026-12-26: pressing the other side's row queued 22 tracks for download.
        // The two halves are `Seg` choices in a `role="group"`: WebKit exposes an `aria-pressed` button as a
        // *switch*, not a button (measured 2026-12-26 — the whole sheet's tree: `Other 'Where'`, then
        // `Switch 'For offline listening' value 1` and `Switch 'Export as files' value 0`), so `web.buttons`
        // finds neither of them.
        let seg = web.switches.matching(NSPredicate(format: "label ==[c] %@", "Export as files")).firstMatch
        guard seg.waitForExistence(timeout: 30) else {
            XCTFail("the Download step never offered 'Export as files'. Page: \(everything(web)). App-level: \(appLabels(app))")
            return
        }
        seg.tap()
        Thread.sleep(forTimeInterval: 1)
        // The export step's own first card: its format (`ExportStep.svelte:110-120`). Its presence is
        // what says the two sides are apart, so the row looked for below cannot be the offline one.
        let format = web.staticTexts.matching(NSPredicate(format: "label ==[c] %@", "Format")).firstMatch
        XCTAssertTrue(format.waitForExistence(timeout: 20),
                      "the export step's Format card never appeared. Page: \(everything(web))")
        shot(app, "3-export-step", tag: "system-sheets")

        // The export step's action row is named for the request (`ExportStep.svelte:146`: the bare word
        // `Download` until the preview resolves, then `Download N tracks · about X MB`) and is disabled
        // until the request is ready — wait for it to be hittable, up to a minute.
        let row = exportRow(in: web, within: 60)
        guard let row = row else {
            XCTFail("the export step's Download row never became hittable. Page: \(everything(web)). App-level: \(appLabels(app))")
            return
        }
        row.tap()

        // `saveExport` presents `UIDocumentPickerViewController(forExporting:)` in the app's own
        // process: its chrome — `Cancel`, `Save`, the locations — is `app`'s, not `web`'s.
        let said = waitForFilesPicker(in: app, within: 45)
        shot(app, "4-files-picker", tag: "system-sheets")
        print("APPCHROME files: \(appLabels(app))")
        print("PICKER-NAME \(said ?? "none")")
        XCTAssertNotNil(said, "the Files save picker did not stand up. App-level: \(appLabels(app)). Page: \(everything(web))")

        pressPickerCancel(in: app)
        XCTAssertEqual(app.state, .runningForeground,
                       "the app did not survive the Files picker. App-level: \(appLabels(app))")
    }

    // MARK: - The walk to a record's menu sheet

    /// A record's menu: the record view's own top-bar button, named for the record
    /// (`PlaylistView.svelte:2849`, `Menu of <title>`). The home screen's grid tiles carry none —
    /// their menus are row-only (`AlbumShelf.svelte`) — so a tile is pressed first (`View <title>`)
    /// to stand the record up, and the menu is looked for there.
    private func openARecordMenu(in web: XCUIElement) throws {
        let tiles = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'View '"))
        guard tiles.firstMatch.waitForExistence(timeout: 30) else {
            XCTFail("the home screen offers no record to open ('View …'). \(everything(web))")
            return
        }
        // The first tile is the home's own status card; the second is a record of the server's.
        let index = tiles.count > 1 ? 1 : 0
        tiles.element(boundBy: index).tap()
        let menu = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Menu of '")).firstMatch
        guard menu.waitForExistence(timeout: 30) else {
            XCTFail("the record view shows no menu ('Menu of …'). \(everything(web))")
            return
        }
        menu.tap()
        Thread.sleep(forTimeInterval: 2)
        Thread.sleep(forTimeInterval: 1)
    }

    /// The same, matched by the entry's beginning — for labels that carry a character (`…`) a hand
    /// should not have to type.
    ///
    /// The menu's lower entries sit below the sheet's fold, so the list has to be scrolled. A
    /// `press(forDuration:thenDragTo:)` that begins on the sheet's body is read as the sheet's own
    /// drag-to-close and the list does not move (measured 2026-12-26, four variants); a slow **swipe**
    /// of the web view is a scroll of the page's list, which is what a finger does.
    private func pressEntry(in web: XCUIElement, beginning: String) throws {
        let deadline = Date().addingTimeInterval(30)
        var swipes = 0
        while Date() < deadline {
            let button = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] %@", beginning)).firstMatch
            if button.exists, button.isHittable { button.tap(); return }
            let text = web.staticTexts.matching(NSPredicate(format: "label BEGINSWITH[c] %@", beginning)).firstMatch
            if text.exists, text.isHittable { text.tap(); return }
            if swipes < 6 {
                web.swipeUp(velocity: .slow)
                swipes += 1
                Thread.sleep(forTimeInterval: 0.6)
            } else {
                Thread.sleep(forTimeInterval: 0.5)
            }
        }
        XCTFail("the menu shows no entry beginning \(beginning), as button or text. \(everything(web))")
    }

    /// The export step's action row, waited on until it is not only there but hittable — it is disabled
    /// until the preview is ready, and a disabled row's press is ignored.
    private func exportRow(in web: XCUIElement, within seconds: TimeInterval) -> XCUIElement? {
        let deadline = Date().addingTimeInterval(seconds)
        while Date() < deadline {
            for query in [web.buttons, web.staticTexts, web.otherElements] {
                let row = query.matching(NSPredicate(format: "label BEGINSWITH[c] 'Download'")).firstMatch
                if row.exists, row.isHittable { return row }
            }
            Thread.sleep(forTimeInterval: 1)
        }
        return nil
    }

    // MARK: - The system sheets' own chrome

    /// The share sheet's or the Files picker's chrome, in `app` — the sheets are presented by the app,
    /// not the web view, so their buttons are the app's.
    private func appLabels(_ app: XCUIApplication) -> String {
        let buttons = app.buttons.allElementsBoundByIndex.prefix(25).map { $0.label }.joined(separator: " | ")
        let cells = app.collectionViews.cells.allElementsBoundByIndex.prefix(15).map { $0.label }.joined(separator: " | ")
        let texts = app.staticTexts.allElementsBoundByIndex.prefix(15).map { $0.label }.joined(separator: " | ")
        return "Buttons: \(buttons). Cells: \(cells). Text: \(texts)"
    }

    /// Whether the Files picker stands, and which of its own words said so.
    ///
    /// The picker is a system view and speaks the *device's* language: on the simulator used here it says
    /// `Bewaar`, `Annuleer`, `Op mijn iPhone` (measured 2026-12-26, from its own screenshot), so a list of
    /// English names alone would pass on something else entirely — which is exactly what happened before
    /// this list carried both.
    private func waitForFilesPicker(in app: XCUIApplication, within seconds: TimeInterval) -> String? {
        let deadline = Date().addingTimeInterval(seconds)
        let names = ["Save", "Bewaar", "Cancel", "Annuleer", "On My iPhone", "Op mijn iPhone",
                     "Recents", "Recent", "iCloud Drive"]
        while Date() < deadline {
            for name in names where app.buttons[name].exists { return name }
            Thread.sleep(forTimeInterval: 0.5)
        }
        return nil
    }

    /// Close a system sheet by its own close control when it has one, else by a tap outside it — near
    /// the top of the screen, where no sheet's own chrome reaches.
    private func dismissSystemSheet(in app: XCUIApplication) {
        for name in ["Cancel", "Close", "Done"] {
            let close = app.buttons[name].firstMatch
            if close.exists, close.isHittable {
                close.tap()
                Thread.sleep(forTimeInterval: 1)
                return
            }
        }
        app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.04)).tap()
        Thread.sleep(forTimeInterval: 1)
    }

    /// The Files picker's own Cancel — `Annuleer` on a Dutch device, `Cancel` on an English one; both are
    /// tried, because the picker speaks the device's language and not the page's.
    private func pressPickerCancel(in app: XCUIApplication) {
        for name in ["Annuleer", "Cancel", "Sluit", "Close"] {
            let cancel = app.buttons[name].firstMatch
            if cancel.exists, cancel.isHittable {
                cancel.tap()
                Thread.sleep(forTimeInterval: 1)
                return
            }
        }
        app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.04)).tap()
        Thread.sleep(forTimeInterval: 1)
    }
}
