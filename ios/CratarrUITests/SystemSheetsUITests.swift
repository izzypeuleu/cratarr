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
        // activity rows — lives in `app`, never in `web`. The sheet speaks the *device's* language, so
        // the Dutch names are carried too. Cheap `.exists` polls on a deadline: any `UICollectionView`
        // is satisfied by unrelated collection views, so only share-sheet-specific labels prove it
        // (and a 30 s `waitForExistence` would burn the budget before the fallback is even tried).
        let activityNames = ["Copy", "Kopieer", "Save to Files", "Bewaar in Bestanden",
                             "Print", "Afdrukken", "Reminders", "Herinneringen"]
        let shareDeadline = Date().addingTimeInterval(30)
        var stood = false
        while Date() < shareDeadline, !stood {
            for name in activityNames {
                if app.buttons[name].exists
                    || app.collectionViews.cells[name].exists { stood = true; break }
            }
            if !stood { Thread.sleep(forTimeInterval: 0.5) }
        }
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
        // beginning, never by a literal typed by hand. Its witness is not the menu closing: `Download…`
        // mounts its step, and the step's own two halves (`DownloadStep.svelte:41-55`) are what says it did.
        try pressEntry(in: web, beginning: "Download", witnessing: { page in
            let halves = ["For offline listening", "Export as files"]
            return halves.contains { name in
                page.switches.matching(NSPredicate(format: "label ==[c] %@", name)).firstMatch.exists
            }
        })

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
        // The export step's own first card: its format (`ExportStep.svelte:108`). Its presence is
        // what says the two sides are apart, so the row looked for below cannot be the offline one.
        let format = web.staticTexts.matching(NSPredicate(format: "label ==[c] %@", "Format")).firstMatch
        XCTAssertTrue(format.waitForExistence(timeout: 20),
                      "the export step's Format card never appeared. Page: \(everything(web))")
        shot(app, "3-export-step", tag: "system-sheets")

        // The export step's action row is named for the request: its label is `exportLabel(preview, req)`
        // (`web/src/lib/ExportStep.svelte:148`), the bare word `Download` until the preview resolves, then
        // `Download N tracks · about X MB` (`web/src/lib/exportChoices.ts:95`). The row is disabled until
        // the request is ready (`web/src/lib/ExportStep.svelte:150`, `disabled={!ready || starting}`) —
        // wait for it to be hittable, 120 s: a real encode of 22
        // tracks on a loaded Mac, not a hang.
        let row = exportRow(in: web, within: 120)
        guard let row = row else {
            XCTFail("the export step's Download row never became hittable. Page: \(everything(web)). App-level: \(appLabels(app))")
            return
        }
        row.tap()

        // `saveExport` presents `UIDocumentPickerViewController(forExporting:)` in the app's own
        // process: its chrome — `Cancel`, `Save`, the locations — is `app`'s, not `web`'s.
        let said = waitForFilesPicker(in: app, within: 120)
        shot(app, "4-files-picker", tag: "system-sheets")
        print("APPCHROME files: \(appLabels(app))")
        print("PICKER-NAME \(said ?? "none")")
        XCTAssertNotNil(said, "the Files save picker did not stand up. App-level: \(appLabels(app)). Page: \(everything(web))")

        pressPickerCancel(in: app)
        XCTAssertEqual(app.state, .runningForeground,
                       "the app did not survive the Files picker. App-level: \(appLabels(app))")
    }

    // MARK: - The walk to a record's menu sheet

    /// A walk that cannot go on: the sheet or entry never stood up. Thrown, not `XCTFail`ed, so the
    /// test stops at the real first failure instead of running on into a misleading second one.
    private struct SheetWalkError: Error { let said: String }

    /// A record's menu: the record view's own top-bar button, named for the record
    /// (`PlaylistView.svelte:2849`, `Menu of <title>`). The home screen's grid tiles carry none —
    /// their menus are row-only (`AlbumShelf.svelte`) — so a tile is pressed first (`View <title>`)
    /// to stand the record up, and the menu is looked for there.
    private func openARecordMenu(in web: XCUIElement) throws {
        let tiles = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'View '"))
        guard tiles.firstMatch.exists || tiles.firstMatch.waitForExistence(timeout: 30) else {
            throw SheetWalkError(said: "the home screen offers no record to open ('View …'). \(everything(web))")
        }
        // The first tile is the home's own status card; the second is a record of the server's.
        let index = tiles.count > 1 ? 1 : 0
        tiles.element(boundBy: index).tap()
        let menu = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Menu of '")).firstMatch
        guard menu.exists || menu.waitForExistence(timeout: 30) else {
            throw SheetWalkError(said: "the record view shows no menu ('Menu of …'). \(everything(web))")
        }
        menu.tap()
        // Settle: poll for the sheet's first entry instead of two back-to-back sleeps.
        let firstEntryDeadline = Date().addingTimeInterval(5)
        while Date() < firstEntryDeadline {
            if web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'Share'")).firstMatch.exists
                || web.staticTexts.matching(NSPredicate(format: "label BEGINSWITH[c] 'Download'")).firstMatch.exists {
                break
            }
            Thread.sleep(forTimeInterval: 0.3)
        }
    }

    /// The same, matched by the entry's beginning — for labels that carry a character (`…`) a hand
    /// should not have to type.
    ///
    /// The menu's lower entries sit below the sheet's fold, so the list has to be scrolled. A
    /// `press(forDuration:thenDragTo:)` that begins on the sheet's body is read as the sheet's own
    /// drag-to-close and the list does not move (measured 2026-12-26, four variants); a slow **swipe**
    /// of the web view is a scroll of the page's list, which is what a finger does.
    private func pressEntry(in web: XCUIElement, beginning: String) throws {
        try pressEntry(in: web, beginning: beginning, witnessing: { !self.showsEntry(in: $0, beginning: beginning) })
    }

    // MARK: - Pressing an entry, and knowing the press landed

    /// Press a menu entry and prove the page acted on it.
    ///
    /// Two traps, both measured on 2026-12-28 with the same symptom — the sheet never stands, the menu sits
    /// exactly as it was, and the same body passes alone and in a pair:
    ///
    /// * `isHittable` is true while the list is still settling. The swipe that finds the entry also scrolls
    ///   it, and a tap taken mid-scroll is read as nothing at all (`Share` sat at y=786 of a web view that
    ///   ends at 840; the tap did nothing, and the same press after the settle closed the menu).
    /// * a reference resolved before the page re-renders taps nothing (the trap `DeviceAreaUITests` records).
    ///
    /// So a press is never trusted on its own: the entry is re-resolved for every attempt, pressed only when
    /// its centre is inside the web view (a clipped row's centre is below the sheet's edge, where the tap
    /// lands on something else), and then waited on for the page's own *witness* — a consequence no tap can
    /// fake (`AlbumMenu.shareIt` closes the menu before it asks for the sheet; `Download…` mounts its step).
    /// A press with no witness is pressed again, at most three times, and which press landed is printed. A
    /// press that closes the menu but stands no sheet is not retried into silence: the caller's assertion
    /// still fails, so "the page took the press and the app did nothing" stays visible.
    private func pressEntry(in web: XCUIElement, beginning: String,
                            witnessing witness: @escaping (XCUIElement) -> Bool) throws {
        let deadline = Date().addingTimeInterval(60)
        var swipes = 0
        var presses = 0
        while Date() < deadline {
            if let entry = entryElement(in: web, beginning: beginning),
               entry.isHittable, tapPointIsInView(entry, of: web) {
                presses += 1
                entry.tap()
                let settled = Date().addingTimeInterval(6)
                while Date() < settled {
                    if witness(web) {
                        print("PRESS \(beginning): landed on press \(presses)")
                        return
                    }
                    Thread.sleep(forTimeInterval: 0.25)
                }
                print("PRESS \(beginning): press \(presses) left the page unchanged")
                if presses >= 3 { break }
            } else if swipes < 8 {
                web.swipeUp(velocity: .slow)
                swipes += 1
                Thread.sleep(forTimeInterval: 0.6)
            } else {
                Thread.sleep(forTimeInterval: 0.5)
            }
        }
        throw SheetWalkError(said: "the menu's entry beginning \(beginning) could not be pressed so the page acted on it (presses: \(presses), swipes: \(swipes)). \(everything(web))")
    }

    /// The element the entry's name resolves to, re-resolved on every call — the page re-renders the sheet
    /// after each press and a held reference taps nothing.
    private func entryElement(in web: XCUIElement, beginning: String) -> XCUIElement? {
        let button = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] %@", beginning)).firstMatch
        if button.exists { return button }
        let text = web.staticTexts.matching(NSPredicate(format: "label BEGINSWITH[c] %@", beginning)).firstMatch
        return text.exists ? text : nil
    }

    /// Whether the menu still shows an entry beginning with those words — the witness that a press did *not*
    /// land, for the entries whose handler closes the menu.
    private func showsEntry(in web: XCUIElement, beginning: String) -> Bool {
        entryElement(in: web, beginning: beginning) != nil
    }

    /// Whether the entry's own centre is inside the web view. A row clipped by the sheet's fold still reports
    /// `isHittable`, but its centre sits below the sheet's edge, where the tap lands on something else.
    private func tapPointIsInView(_ entry: XCUIElement, of web: XCUIElement) -> Bool {
        let frame = entry.frame
        let bounds = web.frame
        let centre = CGPoint(x: frame.midX, y: frame.midY)
        return centre.x > bounds.minX + 8 && centre.x < bounds.maxX - 8
            && centre.y > bounds.minY + 8 && centre.y < bounds.maxY - 8
    }

    /// The export step's action row, waited on until it is not only there but hittable — it is disabled
    /// until the preview is ready, and a disabled row's press is ignored.
    ///
    /// The row's real label is `exportLabel(preview, req)` (`web/src/lib/exportChoices.ts:95`): the bare
    /// word `Download` until the preview resolves, then `Download N tracks · about X MB`. Under load the
    /// bare, still-disabled `Download` (`ExportStep.svelte:148`, whose `disabled={!ready || starting}`
    /// is at `:150`) was
    /// pressed and the press was ignored — so only a *resolved* row counts: it must begin with
    /// `Download` and NOT be exactly that bare word (the playlist-file wording is accepted too), and be
    /// hittable. The press is never retried.
    private func exportRow(in web: XCUIElement, within seconds: TimeInterval) -> XCUIElement? {
        let deadline = Date().addingTimeInterval(seconds)
        while Date() < deadline {
            for query in [web.buttons, web.staticTexts, web.otherElements] {
                let row = query.matching(NSPredicate(
                    format: "label BEGINSWITH[c] 'Download' AND label !=[c] 'download'")).firstMatch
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
        // Only Files-picker chrome: `Cancel`/`Annuleer` exist on unrelated modals too, so they are
        // not proof of *this* picker.
        let names = ["Save", "Bewaar", "On My iPhone", "Op mijn iPhone",
                     "iCloud Drive", "Recents", "Recent"]
        while Date() < deadline {
            for name in names where app.buttons[name].exists { return name }
            Thread.sleep(forTimeInterval: 0.5)
        }
        return nil
    }

    /// Close a system sheet by its own close control when it has one, else by a tap outside it — near
    /// the top of the screen, where no sheet's own chrome reaches.
    private func dismissSystemSheet(in app: XCUIApplication) {
        for name in ["Cancel", "Close", "Done", "Annuleer", "Sluit", "Gereed"] {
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
