// P6.1 — the rules crate in the app: the Swift bindings are compiled into the target, the Rust
// behind them is linked in, and the app's own levelling seam answers FROM it rather than from a
// copy of the formula.
//
// What this proves, and what it cannot:
//
//  - the crate's answers, through the bindings, are `shared/rules.json`'s own rows — the table the
//    page, the Android app and the server check their implementations against;
//  - `RulesLevel` (the app's `LevellingRules`) is the crate: for every row it returns exactly what
//    the crate returns, so a leftover hand-written formula would disagree somewhere;
//  - `scripts/rules-ios.sh` builds the device slice too (`aarch64-apple-ios`), but only the
//    simulator slice can be LINKED here: a device build needs a device this Mac cannot sign for.
//    The row's "simulator and device" is therefore half-measured, and this file says so.
//
// House rules: never throw, never XCTUnwrap, never force-unwrap in a test body.

import XCTest

@testable import Cratarr

final class RulesTests: XCTestCase {

    /// The shared table, as the repository has it (`ios/project.yml` copies it into the bundle).
    private func sharedTable() -> [String: Any]? {
        guard let url = Bundle(for: RulesTests.self).url(forResource: "rules", withExtension: "json") else {
            XCTFail("shared/rules.json is not in the test bundle"); return nil
        }
        guard let data = try? Data(contentsOf: url),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let level = object["level"] as? [String: Any] else {
            XCTFail("shared/rules.json is not the level table this test expects")
            return nil
        }
        return level
    }

    /// Every `level` row, answered by the CRATE (`level(...)`, the generated binding), factor,
    /// shown dB and whether it counts as measured.
    func testTheCrateAnswersEveryLevelRowOfTheSharedTable() {
        guard let table = sharedTable(), let rows = table["level"] as? [[String: Any]] else { return }
        var checked = 0
        for row in rows {
            let name = row["row"] as? String ?? "?"
            guard let albumWise = row["album_wise"] as? Bool,
                  let unknown = row["unknown"] as? String,
                  let factor = row["factor"] as? Double,
                  let shown = row["shown_db"] as? Double,
                  let known = row["known"] as? Bool else {
                XCTFail("row \(name) is not shaped as the table says"); return
            }
            let answer = level(trackDown: row["track"] as? Double,
                               albumDown: row["album"] as? Double,
                               albumWise: albumWise,
                               typical: unknown == "typical")
            XCTAssertEqual(answer.factor, factor, accuracy: 1e-9, "row \(name): the factor")
            XCTAssertEqual(answer.shownDb, shown, accuracy: 1e-9, "row \(name): the dB shown")
            XCTAssertEqual(answer.known, known, "row \(name): whether it is measured")
            checked += 1
        }
        XCTAssertEqual(checked, rows.count, "every row was read")
        XCTAssertGreaterThanOrEqual(checked, 11, "the shared table's level rows")
    }

    /// Every `album_wise` row, answered by the crate.
    func testTheCrateAnswersEveryAlbumOrderRowOfTheSharedTable() {
        guard let table = sharedTable(), let rows = table["album_wise"] as? [[String: Any]] else { return }
        func neighbour(_ value: Any?) -> LevelNeighbour? {
            guard let object = value as? [String: Any] else { return nil }
            return LevelNeighbour(album: object["album"] as? String, lane: object["lane"] as? Bool ?? false)
        }
        var checked = 0
        for row in rows {
            let name = row["row"] as? String ?? "?"
            guard let shuffled = row["shuffled"] as? Bool, let inOrder = row["in_order"] as? Bool else {
                XCTFail("row \(name) is not shaped as the table says"); return
            }
            let answer = levelAlbumWise(album: row["album"] as? String,
                                        prev: neighbour(row["prev"]),
                                        next: neighbour(row["next"]),
                                        shuffled: shuffled)
            XCTAssertEqual(answer, inOrder, "row \(name): in its album's order")
            checked += 1
        }
        XCTAssertEqual(checked, rows.count, "every row was read")
    }

    /// Levelling switched on or off glides over the table's own duration (`level.switch_ms`), and
    /// that number comes from the crate, not from this app.
    func testTheCrateOwnsTheSwitchDuration() {
        guard let table = sharedTable(), let ms = table["switch_ms"] as? Double else {
            XCTFail("the table has no switch_ms"); return
        }
        XCTAssertEqual(Double(levelSwitchMs()), ms, "the switch is the crate's own duration")
    }

    /// The app's seam IS the crate: for every row, `RulesLevel` answers exactly what the binding
    /// answers. This is what makes S3's levelling (which asks the seam) go through the crate
    /// instead of a copy of the formula — the copy is deleted, and a test that only proved the
    /// crate's own arithmetic would not notice a second implementation coming back.
    func testTheAppsSeamAnswersFromTheCrate() {
        guard let table = sharedTable(), let rows = table["level"] as? [[String: Any]] else { return }
        let seam = RulesLevel()
        var checked = 0
        for row in rows {
            let name = row["row"] as? String ?? "?"
            guard let albumWise = row["album_wise"] as? Bool, let unknown = row["unknown"] as? String else {
                XCTFail("row \(name) is not shaped as the table says"); return
            }
            let track = row["track"] as? Double
            let album = row["album"] as? Double
            let viaSeam = seam.level(trackDown: track, albumDown: album,
                                     albumWise: albumWise, typical: unknown == "typical")
            let viaCrate = level(trackDown: track, albumDown: album,
                                 albumWise: albumWise, typical: unknown == "typical")
            XCTAssertEqual(viaSeam.factor, viaCrate.factor, accuracy: 0, "row \(name): the same factor, bit for bit")
            XCTAssertEqual(viaSeam.shownDB, viaCrate.shownDb, accuracy: 0, "row \(name): the same dB")
            XCTAssertEqual(viaSeam.known, viaCrate.known, "row \(name): the same word on whether it is measured")
            checked += 1
        }
        XCTAssertEqual(checked, rows.count, "every row was read")

        // Album order too, through the seam's own neighbour type.
        let neighbours: [(String?, TrackNeighbour?, TrackNeighbour?, Bool, Bool)] = [
            ("a", TrackNeighbour(album: "a"), TrackNeighbour(album: "x"), false, true),
            ("a", nil, TrackNeighbour(album: "a"), false, true),
            ("a", TrackNeighbour(album: "a", lane: true), TrackNeighbour(album: "a", lane: true), false, false),
            ("a", TrackNeighbour(album: "a"), TrackNeighbour(album: "a"), true, false),
            ("", nil, TrackNeighbour(album: ""), false, false),
            ("a", TrackNeighbour(album: "x"), TrackNeighbour(album: "y"), false, false),
        ]
        for (album, prev, next, shuffled, expected) in neighbours {
            XCTAssertEqual(seam.albumWise(album: album, prev: prev, next: next, shuffled: shuffled), expected,
                           "album \(album ?? "nil") prev \(String(describing: prev?.album)) next \(String(describing: next?.album)) shuffled \(shuffled)")
        }
    }

    /// Nothing is decided in Swift any more: the rule's one home is the crate, so the app's seam
    /// carries no constant of its own — the typical level comes back from the crate even when the
    /// seam is asked for it.
    func testTheTypicalLevelComesFromTheCrate() {
        let answer = RulesLevel().level(trackDown: nil, albumDown: nil, albumWise: false, typical: true)
        XCTAssertEqual(answer.shownDB, -6.0, accuracy: 1e-9, "the crate's UNKNOWN_DB, through the seam")
        XCTAssertFalse(answer.known, "not measured")
        XCTAssertLessThan(answer.factor, 1.0, "and it lowers the track")
    }

    /// Where the tracks after the playing one start (`upcoming_start`): the crate's own unit-test
    /// answers (`a_clear_keeps_the_playing_track_and_undo_puts_back_what_was_to_come` in
    /// `server/rules/src/lib.rs`), through the generated binding.
    func testTheCrateAnswersWhereTheUpcomingTracksStart() {
        XCTAssertEqual(upcomingStart(current: 2, len: 10), 3, "right after the playing one")
        XCTAssertEqual(upcomingStart(current: -1, len: 10), 0, "nothing plays: all of it")
        XCTAssertEqual(upcomingStart(current: 9, len: 5), 5, "past the end: the queue's length")
    }

    /// Repeat all's next round (`nextRound`): radio.rs's own fixtures, the album's own by place,
    /// those added by hand not again, with a fixed draw.
    func testTheCrateAnswersTheNextRoundOfRepeatAll() {
        let queue = [
            QueueTrack(key: "c", place: 2, lane: .own),
            QueueTrack(key: "n", place: 9, lane: .next),
            QueueTrack(key: "a", place: 0, lane: .own),
            QueueTrack(key: "r", place: nil, lane: .radio),
            QueueTrack(key: "b", place: 1, lane: .own),
        ]
        XCTAssertEqual(nextRound(queue: queue, playing: 4, shuffled: false, draw: 1), [2, 4, 0],
                       "the album's own by place, the hand-added one not again")
        XCTAssertTrue(nextRound(queue: queue, playing: 3, shuffled: false, draw: 1).isEmpty,
                      "only while the last plays")
        XCTAssertTrue(nextRound(queue: [], playing: 0, shuffled: false, draw: 1).isEmpty,
                      "an empty queue: no round")
    }

    /// Autoplay asks now (`autoplayDue`) and how much it appends (`autoplayBatch`): the crate's
    /// own answers (`autoplay_asks_when_fewer_than_three_are_left_ahead` in `radio.rs`).
    func testTheCrateAnswersWhenAutoplayAsksAndHowMuch() {
        XCTAssertFalse(autoplayDue(count: 0, playing: 0), "an empty queue asks nothing")
        XCTAssertTrue(autoplayDue(count: 1, playing: 0))
        XCTAssertTrue(autoplayDue(count: 3, playing: 0), "two left")
        XCTAssertFalse(autoplayDue(count: 4, playing: 0), "three left")
        XCTAssertTrue(autoplayDue(count: 4, playing: 1))
        XCTAssertTrue(autoplayDue(count: 4, playing: 3))
        XCTAssertEqual(autoplayBatch(), 5, "the crate's DEFAULT_COUNT")
    }

    /// Where Radio's inserts go (`radioPlace`): radio.rs's own fixtures, after the playing track
    /// and its hand-added run, none where they would not.
    func testTheCrateAnswersWhereRadiosInsertsGo() {
        XCTAssertEqual(radioPlace(lanes: [.own, .own], playing: 0), 1)
        XCTAssertEqual(radioPlace(lanes: [.own, .next, .next, .own], playing: 0), 3)
        XCTAssertEqual(radioPlace(lanes: [.own, .next], playing: 0), 2, "at the end")
        XCTAssertEqual(radioPlace(lanes: [.own, .autoplay], playing: 0), 1, "before Autoplay's")
        XCTAssertNil(radioPlace(lanes: [.own, .radio, .own], playing: 0), "there already")
        XCTAssertNil(radioPlace(lanes: [.own, .next, .radio], playing: 0), "after its run too")
        XCTAssertNil(radioPlace(lanes: [.radio, .own], playing: 0), "only the queue's own get inserts")
        XCTAssertNil(radioPlace(lanes: [.next, .own], playing: 0))
        XCTAssertNil(radioPlace(lanes: [.own], playing: 3), "no such place")
    }
}
