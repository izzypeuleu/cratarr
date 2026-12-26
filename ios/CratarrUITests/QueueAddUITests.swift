// Adding a record to the queue, pressed without a person: the append, and the play that goes on.
//
// The owner's order is that a row a person can see is proven by a finger, not by a unit test. `PB-2` — "Append
// (`index` places it, `now` plays the first added)" — had only its unit body
// (`testAddAppendsAtTheEndByDefaultAndLeavesThePlayAlone`): the machine proved, the seam not.
//
// This file presses the page's own path, on the screen that offers it: a record's head menu — its button is named
// "Menu of " followed by the record's title (`PlaylistView.svelte:2849`) — and that menu's large action
// `Add to queue` (`TrackMenu.svelte:751`, `queue('last')`), which reaches the app as `hand('add', { at, tracks })`
// with no `now` (`localPlayer.svelte.ts:2325`). The app's answer is what the page draws, so a queue that grew and a
// bar that kept its name can only have come back over the bridge. Nothing is stubbed, nothing is injected, no
// test-only code runs in the product.
//
// What this proves, and what it leaves to the unit body: the list reached the app and was appended — the queue grew
// by exactly the record's own track count, and the bar still names the track that was playing. *Where* in the queue
// it landed (the end, not the playing track's shoulder) is what `testAddAppendsAtTheEndByDefaultAndLeavesThePlayAlone`
// decides: the count alone cannot tell an append from an insert-next, and this file does not claim it can.
//
// Measured the hard way in this bundle (2026-12-26), so the next reader does not repeat it:
//   * a *queue* row's menu does NOT offer `Add to queue` — it offers `Play now`, `Play next`, `Start radio`,
//     `Edit`, `Find a better copy…`, `Remove from queue` (`TrackMenu.svelte:737-742`), so the append has to be
//     pressed on a record's menu;
//   * a track row's ⋮ is not used either: on this server's mix views the rows sit below the fold and a half-drawn
//     row's press lands nowhere, while the record's head menu is already on screen;
//   * the home screen's mini bar carries no `Queue` control — the sheet opens from the open player
//     (`NowPlaying.svelte:772`), so every reading here is taken with the player open;
//   * reading the queue sheet by walking every static text lost the app's connection on a 200-track queue; one
//     anchored predicate match reads the count line instead.
//
// The queue's length is the sheet's own count line (`QueueSheet.svelte:416`, a plain div whose text reads
// "1 of 200 · 18:26:43 · until 16:04" — parsed, never matched exactly, because the "until" clock changes every
// second).
//
// It needs a signed-in session in the simulator's copy of the app (`ios/QA.md`). Without one the page shows its
// sign-in form, the test skips, and a skip is *no proof* — never a pass.

import XCTest

final class QueueAddUITests: XCTestCase {

    /// `PB-2`: the record's tracks reach the app as an append, and the playing track keeps playing.
    ///
    /// The playing track's name is the mini player's own label, "Open the player: <track>" (`MiniPlayer.svelte:194`);
    /// the queue's length is the sheet's own count line; the appended list's size is the record view's own count
    /// ("22 tracks"), required — never defaulted — because a zero would let an `add` that did nothing pass.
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
        guard add.waitForExistence(timeout: 15) else {
            shot(app, "no-add-to-queue", tag: "queue-add")
            XCTFail("\"Add to queue\" never appeared in the record's menu. \(everything(web))")
            return
        }
        add.tap()

        // The page's own word for it: the toast, `role=status` (`Toasts.svelte:51`, text from `TrackMenu.svelte:539`).
        let toast = web.descendants(matching: .any)
            .matching(NSPredicate(format: "label ==[c] 'Added to the queue.'")).firstMatch
        XCTAssertTrue(toast.waitForExistence(timeout: 10),
                      "no \"Added to the queue.\" toast after the press. \(everything(web))")

        // The play goes on: the bar says the same track, whatever was appended.
        XCTAssertEqual(barLabel(in: web), playingBar,
                       "adding a track changed what plays: the bar says \(barLabel(in: web)), not \(playingBar)")

        // The queue grew by exactly the appended list, which is the app's answer to the op: a page that believed its
        // own request would have grown nothing, because the sheet draws the app's reports. (`Where` it landed is the
        // unit body's claim -- a count cannot tell an append from an insert-next.)
        openThePlayer(in: web)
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
        // The view's own count of what it holds, waited for and required: it is the growth the append must cause, and
        // a silent zero would let an `add` that grew nothing pass the assertion below.
        let countText = web.staticTexts.matching(NSPredicate(format: "label MATCHES %@", "^[0-9]+ tracks?$")).firstMatch
        guard countText.waitForExistence(timeout: 30) else {
            XCTFail("the record \(title) states no track count. \(everything(web))")
            throw XCTSkip("no track count")
        }
        let tracks = try XCTUnwrap(Int(countText.label.split(separator: " ").first ?? ""),
                                   "the count reads '\(countText.label)', not a number of tracks")
        XCTAssertGreaterThan(tracks, 0, "the record \(title) says it holds \(tracks) tracks")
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
