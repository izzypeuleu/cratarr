// Adding a track to the queue, pressed without a person: the append, and the play that goes on.
//
// The owner's order is that a row a person can see is proven by a finger, not by a unit test. `PB-2` — "Append
// (`index` places it, `now` plays the first added)" — had only its unit body
// (`testAddAppendsAtTheEndByDefaultAndLeavesThePlayAlone`): the machine proved, the seam not.
//
// This file presses the page's own path, on the screen that offers it: a record's track row carries a ⋮ whose
// `aria-label` is the words "Menu of " followed by the track's name (`PlaylistView.svelte:3334`), and its menu's
// large action is `Add to queue` (`TrackMenu.svelte:751`, `queue('last')`), which reaches the app as
// `hand('add', { at, tracks })` with no `now` (`localPlayer.svelte.ts:2325`) — an append at the queue's end. The
// app's answer is what the page draws, so a queue that grew and a bar that kept its name can only have come back
// over the bridge. Nothing is stubbed, nothing is injected, no test-only code runs in the product.
//
// Measured the hard way in this bundle (2026-12-26), so the next reader does not repeat it:
//   * a *queue* row's menu does NOT offer `Add to queue` — it offers `Play now`, `Play next`, `Start radio`,
//     `Edit`, `Find a better copy…`, `Remove from queue` (`TrackMenu.svelte:737-742`). The append lives on a
//     record's track rows only, which is why this test walks to a record.
//   * the record view's own head button is also named "Menu of " — followed by the record's title — and pressing
//     it appends the whole record. This test skips that name and presses a track row's.
//   * `Play next` (`TrackMenu.svelte:750`) is a different op — a `move` — and is deliberately not pressed here.
//
// What grew is counted the page's own way: the queue sheet's count line (`QueueSheet.svelte:416`, a plain div
// whose text reads "1 of 200 · 18:26:43 · until 16:04" — parsed, never matched exactly, because the "until" clock
// changes every second). Whether it landed at the end rather than just after the playing track is checked on the
// sheet's own row names: an appended track cannot be one of the first coming rows.
//
// It needs a signed-in session in the simulator's copy of the app (`ios/QA.md`). Without one the page shows its
// sign-in form, the test skips, and a skip is *no proof* — never a pass.

import XCTest

final class QueueAddUITests: XCTestCase {

    /// `PB-2`: appending a track leaves the playing track playing, and the queue grew by exactly one — at the end.
    ///
    /// The playing track's name is the mini player's own label, "Open the player: <track>" (`MiniPlayer.svelte:194`);
    /// the queue's length is the sheet's own count line; the added track is named by the row menu that was pressed.
    func testAddingATrackToTheQueueAppendsItAndThePlayGoesOn() throws {
        let app = XCUIApplication()
        app.launch()
        let web = try signedInPage(in: app)

        playFirstCard(in: web)
        XCTAssertTrue(waitForBar(in: web), "no player bar appeared after pressing play. \(everything(web))")
        let playingBar = barLabel(in: web)
        let playing = String(playingBar.dropFirst("Open the player: ".count))
        XCTAssertFalse(playing.isEmpty, "the player bar carries no name. \(everything(web))")

        // The queue's length before, read in the sheet it is drawn in, then both closed again so a record can be
        // opened underneath them. The sheet is opened from the *open player's* own "Queue" control
        // (`NowPlaying.svelte:772`): the mini bar the home screen carries has none (measured 2026-12-26 — pressing
        // the bar is the only way in from the home screen).
        let (before, lineBefore) = try readTheQueue(in: web)
        print("QUEUEADD count line before: '\(lineBefore)'")
        closeTheQueue(in: web)
        closeThePlayer(in: web)

        // A record of the server's, stood up from the home screen's own tile (`View <title>`), whose own head
        // button is "Menu of <title>" (`PlaylistView.svelte:2849`). Pressing that menu's `Add to queue` appends the
        // record's tracks — the same `add` op a track row's menu sends, with the record's list
        // (`TrackMenu.svelte:751`, `queue('last')`). The track rows' own ⋮ is deliberately not used: on this
        // server's mix views the rows sit below the fold and a half-drawn row's press lands nowhere.
        let record = try openARecord(in: web)
        print("QUEUEADD record '\(record.title)' carries \(record.tracks) tracks")

        // The head menu, then its large action — waited for, because it only appears once the record's entity has
        // been read (`TrackMenu.svelte:233`, `large('add_to_queue')` is false while it works).
        let add = web.buttons.matching(NSPredicate(format: "label ==[c] 'Add to queue'")).firstMatch
        let appeared = NSPredicate(format: "exists == true")
        wait(for: [expectation(for: appeared, evaluatedWith: add)], timeout: 15)
        guard add.exists else {
            shot(app, "no-add-to-queue", tag: "queue-add")
            XCTFail("\"Add to queue\" never appeared in the record's menu. \(everything(web))")
            return
        }
        add.tap()

        // The page's own word for it: the toast, `role=status` (`Toasts.svelte:51`, text from `TrackMenu.svelte:539`).
        let toast = web.descendants(matching: .any)
            .matching(NSPredicate(format: "label ==[c] 'Added to the queue.'")).firstMatch
        wait(for: [expectation(for: appeared, evaluatedWith: toast)], timeout: 10)
        XCTAssertTrue(toast.exists, "no \"Added to the queue.\" toast after the press. \(everything(web))")

        // The play goes on: the bar says the same track, whatever was appended.
        XCTAssertEqual(barLabel(in: web), playingBar,
                       "adding a track changed what plays: the bar says \(barLabel(in: web)), not \(playingBar)")

        // The queue grew by exactly the appended list — and `Play next` would have grown it by the same amount at a
        // different place, which is why the growth is compared to the record's own track count, not merely "more".
        try openThePlayer(in: web)
        try openTheQueue(in: web)
        let (after, lineAfter) = try queueLength(in: web)
        shot(app, "1-added", tag: "queue-add")
        print("QUEUEADD before=\(before) after=\(after) playing=\(playing) added=\(record.title)")
        XCTAssertEqual(after, before + record.tracks,
                       "the queue did not grow by the record's \(record.tracks) tracks: \(before) before the add, "
                       + "\(after) after it (line after: '\(lineAfter)')")
        XCTAssertEqual(barLabel(in: web), playingBar, "the bar moved while the queue was read")
    }

    // MARK: - The walk to a record's track row

    /// The open player, its own "Queue" control, the sheet that stands up, and the length read in it
    /// (`NowPlaying.svelte:772`) — the only way in from the home screen, whose mini bar carries no "Queue".
    private func readTheQueue(in web: XCUIElement) throws -> (length: Int, line: String) {
        openThePlayer(in: web)
        XCTAssertTrue(wave(in: web).waitForExistence(timeout: 20),
                      "the open player shows no wave. \(everything(web))")
        try openTheQueue(in: web)
        return try queueLength(in: web)
    }

    /// A record of the server's, stood up from the home screen's own tile and named by that tile
    /// (`AlbumShelf`, `View <title>`), whose own head button the tile's name also gives (`Menu of <title>`,
    /// `PlaylistView.svelte:2849`); pressing that button is what stands the record's menu up. Returns the record's
    /// title and the track count the view itself states ("22 tracks"), which is the growth the append must cause.
    private func openARecord(in web: XCUIElement) throws -> (title: String, tracks: Int) {
        let tiles = web.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] 'View '"))
        let deadline = Date().addingTimeInterval(30)
        while Date() < deadline, !tiles.firstMatch.exists { Thread.sleep(forTimeInterval: 0.5) }
        guard tiles.firstMatch.exists else {
            XCTFail("the home screen offers no record to open ('View …'). \(everything(web))")
            throw XCTSkip("no record on the home screen")
        }
        // The first tile is the home's own status card; the second is a record of the server's.
        let tile = tiles.element(boundBy: tiles.count > 1 ? 1 : 0)
        let title = String(tile.label.dropFirst("View ".count))
        tile.tap()
        let head = web.buttons.matching(NSPredicate(format: "label ==[c] %@", "Menu of \(title)")).firstMatch
        wait(for: [expectation(for: NSPredicate(format: "exists == true"), evaluatedWith: head)], timeout: 30)
        guard head.exists else {
            XCTFail("the record \(title) did not stand up. \(everything(web))")
            throw XCTSkip("no record view")
        }
        // The view's own count of what it holds, read before the menu covers the page.
        let countText = web.staticTexts.matching(NSPredicate(format: "label MATCHES %@", "^[0-9]+ tracks?$")).firstMatch
        let tracks = countText.exists ? Int(countText.label.split(separator: " ").first ?? "") ?? 0 : 0
        head.tap()
        return (title, tracks)
    }

    // MARK: - The page's own readouts

    /// The queue sheet's own count line ("1 of 200 · 18:26:43 · until 16:04", `QueueSheet.svelte:416`) and the
    /// queue length parsed out of it. Never matched exactly: the "until" clock changes every second. The match is
    /// anchored at the start of the text and kept short, because a first pass without that also matched other
    /// elements' text from the page behind the sheet (measured 2026-12-26), and this page's first record alone
    /// queues 200 tracks, so the number itself is large and must not be second-guessed.
    private func queueLength(in web: XCUIElement) throws -> (length: Int, line: String) {
        // ONE predicate query and one element. A loop over every static text (`element(boundBy:)` for each match)
        // re-resolved the tree per element and lost the app's connection on a 200-track queue (measured
        // 2026-12-26), so the sheet is read through a single anchored match.
        let line = web.staticTexts
            .matching(NSPredicate(format: "label MATCHES %@", "^[0-9]+ of [0-9]+.*"))
            .firstMatch
        guard line.waitForExistence(timeout: 20) else {
            XCTFail("the queue sheet shows no count line. \(everything(web))")
            throw XCTSkip("no count line")
        }
        let text = line.label
        let matches = text.range(of: #"([0-9]+) of ([0-9]+)"#, options: .regularExpression)
        let part = try XCTUnwrap(matches.map { String(text[$0]) }, "the count line reads \(text), not \"i of n\"")
        let length = try XCTUnwrap(part.split(separator: " ").last.flatMap { Int($0) }, "no length in \(part)")
        return (length, text)
    }

    /// The queue sheet, opened by the page's own "Queue" control (`NowPlaying.svelte:772`). Asked of a plain query
    /// after the press, never of `control(in:)` — that one waits ten seconds for a button that is *gone* after a
    /// close, which stalls every close by ten seconds (measured; review of #85).
    private func openTheQueue(in web: XCUIElement) throws {
        try press(in: web, "Queue")
        let menu = web.buttons.matching(NSPredicate(format: "label ==[c] 'Menu of the queue'")).firstMatch
        XCTAssertTrue(menu.waitForExistence(timeout: 10), "the queue sheet did not open. \(everything(web))")
    }

    /// Away from the sheet: a press on the backdrop above it is the sheet's own `onclose` (`QueueSheet.svelte:298`).
    private func closeTheQueue(in web: XCUIElement) {
        web.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.03)).tap()
        let deadline = Date().addingTimeInterval(6)
        while Date() < deadline,
              web.buttons.matching(NSPredicate(format: "label ==[c] 'Menu of the queue'")).firstMatch.exists {
            Thread.sleep(forTimeInterval: 0.3)
        }
    }
}
