// P3.3 — the reporter's gate, headless and deterministic: emissions on every op
// that changes state, once a second of the injected clock while the page is
// visible, silence while it is not, and thirty simulated minutes with the
// reported positionMs never more than 1 ms off the simulated audio clock.
//
// No clock, no sleep, no semaphore: `now` is an injected closure the tests
// advance by hand, so thirty minutes run in microseconds and the cadence is
// decided by numbers. No test body throws and no XCTUnwrap is used (a thrown
// error on this simulator hangs CoreSymbolication); every failure is a guard
// + XCTFail. The spec (app.json) is read from the test bundle exactly the way
// ProtocolConformanceTests reads it — no host paths.

import XCTest
@testable import Cratarr

final class PlayerReportTests: XCTestCase {

    // MARK: - a reporter over a recording sink and a hand-advanced clock

    /// The captured emissions, parsed. `strings` keeps the raw JSON for the key
    /// conformance check; `objects` is what the assertions read.
    private final class Emissions {
        var strings: [String] = []
        var objects: [[String: Any]] = []

        func append(_ json: String) {
            strings.append(json)
            if let data = json.data(using: .utf8),
               let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] {
                objects.append(object)
            }
        }

        var count: Int { strings.count }
        var last: [String: Any]? { objects.last }
    }

    private func makeReporter(clock: Clock, emissions: Emissions) -> PlayerReporter {
        PlayerReporter(now: { clock.t }, sink: { emissions.append($0) })
    }

    /// A hand-advanced clock. `t` is seconds.
    private final class Clock {
        var t: TimeInterval = 0
        func advance(_ seconds: TimeInterval) { t += seconds }
    }

    /// One tick of the app layer's 1 Hz beat: advance the clock a second, tick.
    private func beat(_ reporter: PlayerReporter, _ clock: Clock, _ state: PlayerState,
                      durationMs: Double? = nil) {
        clock.advance(1)
        reporter.tick(state: state, durationMs: durationMs)
    }

    /// A three-track queue to run ops against, playing track 0.
    private var playing: PlayerState {
        PlayerState(
            queue: [
                PlayerTrack(source: "library", id: "1"),
                PlayerTrack(source: "library", id: "2"),
                PlayerTrack(source: "library", id: "3"),
            ],
            index: 0, positionMs: 0, paused: false)
    }

    // MARK: 1 — a report on every state change

    /// Applies one op to a fresh copy of `playing` and reports it, asserting the
    /// emission count grew by exactly one and returning the emitted object.
    private func opAndReport(_ message: [String: Any], state: PlayerState,
                             reporter: PlayerReporter, emissions: Emissions,
                             label: String) -> [String: Any]? {
        var state = state
        let before = emissions.count
        PlayerOps.apply(message, to: &state)
        reporter.change(to: state)
        guard emissions.count == before + 1 else {
            XCTFail("\(label): emissions grew by \(emissions.count - before), expected 1")
            return nil
        }
        return emissions.last
    }

    func testEmitOnChangeForEveryOp() {
        let clock = Clock()
        let emissions = Emissions()
        let reporter = makeReporter(clock: clock, emissions: emissions)
        reporter.isVisible = true // visibility set before any state: the didSet has nothing yet to sync

        // queue: replaces the queue, lands on index, position and paused as the op says.
        var state = PlayerState()
        let queueMessage: [String: Any] = [
            "type": "player", "op": "queue",
            "tracks": [["source": "library", "id": "1"], ["source": "library", "id": "2"]],
            "index": 1, "positionMs": 0, "play": true,
        ]
        PlayerOps.apply(queueMessage, to: &state)
        reporter.change(to: state)
        guard let report = emissions.last else { return XCTFail("queue emitted nothing") }
        XCTAssertEqual(report["type"] as? String, "player")
        XCTAssertEqual(report["index"] as? Int, 1)
        // The queue items carry their identities, not just the right count.
        let queueItems = report["queue"] as? [[String: Any]]
        XCTAssertEqual(queueItems?[0]["source"] as? String, "library")
        XCTAssertEqual(queueItems?[0]["id"] as? String, "1")
        XCTAssertEqual(queueItems?[1]["source"] as? String, "library")
        XCTAssertEqual(queueItems?[1]["id"] as? String, "2")
        XCTAssertEqual(report["paused"] as? Bool, false)

        // add (playNow): the new track at the end jumps to playing.
        state = playing
        var addMessage: [String: Any] = [
            "type": "player", "op": "add",
            "tracks": [["source": "library", "id": "9"]],
        ]
        addMessage["now"] = true
        guard let add = opAndReport(addMessage, state: state, reporter: reporter,
                                    emissions: emissions, label: "add") else { return }
        XCTAssertEqual(add["index"] as? Int, 3)
        XCTAssertEqual((add["queue"] as? [[String: Any]])?.count, 4)
        XCTAssertEqual((add["queue"] as? [[String: Any]])?[3]["id"] as? String, "9")
        XCTAssertEqual(add["paused"] as? Bool, false)

        // move: the playing item's index follows it (0 → 2, item 1 stays playing).
        state = playing
        guard let move = opAndReport(["type": "player", "op": "move", "from": 0, "to": 2],
                                     state: state, reporter: reporter,
                                     emissions: emissions, label: "move") else { return }
        XCTAssertEqual(move["index"] as? Int, 2)
        XCTAssertEqual((move["queue"] as? [[String: Any]])?[2]["id"] as? String, "1")

        // remove: the index moves with the removal.
        state = playing
        guard let remove = opAndReport(["type": "player", "op": "remove", "index": 0],
                                       state: state, reporter: reporter,
                                       emissions: emissions, label: "remove") else { return }
        XCTAssertEqual(remove["index"] as? Int, 0)
        XCTAssertEqual((remove["queue"] as? [[String: Any]])?.count, 2)

        // jump: index moves, position back to 0, playing.
        state = playing
        guard let jump = opAndReport(["type": "player", "op": "jump", "index": 2],
                                     state: state, reporter: reporter,
                                     emissions: emissions, label: "jump") else { return }
        XCTAssertEqual(jump["index"] as? Int, 2)
        XCTAssertEqual(jump["positionMs"] as? Double, 0)

        // next: on to the track after, at its start.
        state = playing
        guard let next = opAndReport(["type": "player", "op": "next"],
                                     state: state, reporter: reporter,
                                     emissions: emissions, label: "next") else { return }
        XCTAssertEqual(next["index"] as? Int, 1)
        XCTAssertEqual(next["positionMs"] as? Double, 0)

        // previous: from track 1 back to track 0, at its start.
        state = playing
        state.index = 1
        guard let previous = opAndReport(["type": "player", "op": "previous"],
                                         state: state, reporter: reporter,
                                         emissions: emissions, label: "previous") else { return }
        XCTAssertEqual(previous["index"] as? Int, 0)
        XCTAssertEqual(previous["positionMs"] as? Double, 0)

        // seek: the position the op asked for. The state starts at 0 so the report
        // can only carry 42_000 if the seek actually moved it.
        state = playing
        state.positionMs = 0
        guard let seek = opAndReport(["type": "player", "op": "seek", "positionMs": 42_000],
                                     state: state, reporter: reporter,
                                     emissions: emissions, label: "seek") else { return }
        XCTAssertEqual(seek["positionMs"] as? Double, 42_000)

        // play: unpaused.
        state = playing
        state.paused = true
        guard let play = opAndReport(["type": "player", "op": "play"],
                                     state: state, reporter: reporter,
                                     emissions: emissions, label: "play") else { return }
        XCTAssertEqual(play["paused"] as? Bool, false)

        // pause: paused where it stands.
        state = playing
        state.positionMs = 5_000
        guard let pause = opAndReport(["type": "player", "op": "pause"],
                                      state: state, reporter: reporter,
                                      emissions: emissions, label: "pause") else { return }
        XCTAssertEqual(pause["paused"] as? Bool, true)
        XCTAssertEqual(pause["positionMs"] as? Double, 5_000)

        // toggle: paused flips, and the report says to what.
        state = playing
        guard let toggle = opAndReport(["type": "player", "op": "toggle"],
                                       state: state, reporter: reporter,
                                       emissions: emissions, label: "toggle") else { return }
        XCTAssertEqual(toggle["paused"] as? Bool, true)

        // stop: empty queue, nothing playing.
        state = playing
        guard let stop = opAndReport(["type": "player", "op": "stop"],
                                     state: state, reporter: reporter,
                                     emissions: emissions, label: "stop") else { return }
        XCTAssertEqual(stop["index"] as? Int, -1)
        XCTAssertEqual((stop["queue"] as? [[String: Any]])?.count, 0)
        XCTAssertEqual(stop["paused"] as? Bool, true)

        // Errors travel: set the audio layer's error and it is on the report; clear it
        // and the report is back to the fixture's healthy null.
        state = playing
        let beforeError = emissions.count
        reporter.setError("cannot open track.flac", state: state)
        XCTAssertEqual(emissions.count, beforeError + 1, "setError speaks once")
        guard let errored = emissions.last else { return XCTFail("error emitted nothing") }
        XCTAssertEqual(errored["error"] as? String, "cannot open track.flac")
        reporter.clearError(state: state)
        XCTAssertEqual(emissions.count, beforeError + 2, "clearError speaks once")
        guard let healthy = emissions.last else { return XCTFail("clear emitted nothing") }
        if healthy["error"] is NSNull {
            // the healthy shape
        } else {
            XCTFail("a cleared error should report null, got \(healthy["error"] ?? "nil")")
        }
    }

    // MARK: 2 — every top-level key is one app.json lists for the player kind

    func testEveryReportedKeyIsInTheSpec() {
        let clock = Clock()
        let emissions = Emissions()
        let reporter = makeReporter(clock: clock, emissions: emissions)
        reporter.isVisible = true

        let spec = loadSpec()
        guard let spec = spec else { return } // loadSpec already failed loudly
        guard let info = (spec["types"] as? [String: Any])?["player"] as? [String: Any],
              let listed = (info["fields"] as? [String]) else {
            XCTFail("app.json has no types.player.fields — the spec structure changed")
            return
        }
        let allowed = Set(listed)

        // Every kind of report the reporter can make: a change with and without a
        // duration, a tick, an error.
        var state = playing
        reporter.change(to: state, durationMs: 214_000)
        state.paused.toggle()
        reporter.change(to: state)
        beat(reporter, clock, state, durationMs: 214_000)
        reporter.setError("boom", state: state, durationMs: 214_000)

        guard !emissions.objects.isEmpty else { return XCTFail("no emissions to check") }
        for (i, report) in emissions.objects.enumerated() {
            let extra = report.keys.filter { $0 != "type" && !allowed.contains($0) }.sorted()
            XCTAssertTrue(extra.isEmpty,
                          "emission \(i): key(s) \(extra.joined(separator: ", ")) not in types.player.fields — " +
                          "a key the spec does not list is a spec gap, not something to invent")
        }
    }

    // MARK: 3 — hidden: nothing at all; visible: once per second, no more

    func testNothingEmittedWhileHiddenEvenOnChange() {
        let clock = Clock()
        let emissions = Emissions()
        let reporter = makeReporter(clock: clock, emissions: emissions)
        // Deliberately hidden (isVisible == false): the page is not there to read a
        // report, so change and tick both stay silent. The choice runs through
        // `change` too — reporting into a hidden page would be bridge traffic for
        // nobody; when visibility returns, the didSet syncs the current state at once.
        var state = playing
        state.positionMs = 1_000
        reporter.change(to: state, durationMs: 214_000)
        beat(reporter, clock, state)
        beat(reporter, clock, state)
        state.paused = true
        reporter.change(to: state)
        XCTAssertEqual(emissions.count, 0, "a hidden page must receive nothing, not even on change")
    }

    func testVisibleEmitsOncePerSecondNoMore() {
        let clock = Clock()
        let emissions = Emissions()
        let reporter = makeReporter(clock: clock, emissions: emissions)
        reporter.isVisible = true

        let state = playing
        // Ten seconds, ticked every half second: a beat faster than 1 Hz must not
        // flood the page. Ten due seconds, twenty ticks, ten reports.
        for _ in 0..<20 {
            clock.advance(0.5)
            reporter.tick(state: state, durationMs: 214_000)
        }
        XCTAssertEqual(emissions.count, 10, "one report per second of the injected clock, no more")

        // Sub-second ticks do not speak at all. Last emission was at t = 9.5; a tick
        // 0.4 s later is 0.9 s past it: silent. The tick 0.1 s after that is exactly
        // a full second past 9.5: it speaks, once.
        emissions.strings.removeAll()
        emissions.objects.removeAll()
        clock.advance(0.4) // t = 10.4
        reporter.tick(state: state, durationMs: 214_000)
        XCTAssertEqual(emissions.count, 0, "less than a second since the last speaking tick: no report")
        clock.advance(0.1) // t = 10.5, a full second since the last report
        reporter.tick(state: state, durationMs: 214_000)
        XCTAssertEqual(emissions.count, 1, "a full second since the last report: exactly one report")

        // Gaining visibility reports the current state at once, so a returning page
        // resumes tracking from the truth instead of waiting a second.
        emissions.strings.removeAll()
        emissions.objects.removeAll()
        reporter.isVisible = false
        var moved = state
        moved.index = 2
        reporter.change(to: moved) // hidden: silent
        XCTAssertEqual(emissions.count, 0)
        clock.advance(0) // visibility returns inside the same second of the tick clock
        reporter.isVisible = true
        guard let sync = emissions.last else { return XCTFail("gaining visibility emitted nothing") }
        XCTAssertEqual(sync["index"] as? Int, 2, "the sync on return carries the current state")
        // The sync restarted the tick clock: a tick 0.1 s after it must stay silent,
        // so a returning page does not hear the same truth twice in quick succession.
        clock.advance(0.1)
        reporter.tick(state: moved, durationMs: 214_000)
        XCTAssertEqual(emissions.count, 1, "a tick right after the visibility sync must not speak again")
    }

    // MARK: 3b — non-finite numbers report as their honest floor, never crash

    /// `CMTimeGetSeconds` answers NaN or ±Infinity for an unready, live or
    /// indefinite item, and `JSONSerialization` raises an ObjC exception (not a
    /// Swift error, so `try?` cannot catch it) on either — a crash of the whole
    /// process, not a failing test. The report must carry 0 for an unknown
    /// position and omit an unknown duration instead.
    func testNonFinitePositionAndDurationSerializeCleanly() {
        let clock = Clock()
        let emissions = Emissions()
        let reporter = makeReporter(clock: clock, emissions: emissions)
        reporter.isVisible = true

        // NaN position, infinite duration.
        var state = playing
        state.positionMs = .nan
        reporter.change(to: state, durationMs: .infinity)
        XCTAssertEqual(emissions.count, 1, "a NaN position must still report, not crash")
        var report = emissions.last ?? [String: Any]()
        XCTAssertEqual(report["positionMs"] as? Double, 0, "an unknown position reports 0")
        XCTAssertNil(report["durationMs"], "an infinite duration is an unknown duration: omitted")

        // Infinite position, NaN duration.
        emissions.strings.removeAll()
        emissions.objects.removeAll()
        state.positionMs = .infinity
        reporter.change(to: state, durationMs: .nan)
        XCTAssertEqual(emissions.count, 1, "an infinite position must still report, not crash")
        report = emissions.last ?? [String: Any]()
        XCTAssertEqual(report["positionMs"] as? Double, 0, "an unknown position reports 0")
        XCTAssertNil(report["durationMs"], "a NaN duration is an unknown duration: omitted")

        // The emitted JSON itself is clean: no NaN/Infinity token anywhere in it.
        for json in emissions.strings {
            XCTAssertFalse(json.contains("NaN") || json.contains("Infinity"),
                           "emitted JSON carries a non-finite token: \(json)")
        }
    }

    // MARK: 4 — THE GATE: thirty simulated minutes of cadence, conformance, round-trip

    /// What this proves — and what it does not. With the clock and the positions
    /// both injected, it proves the cadence rule (one report per second, thirty
    /// minutes long), that every reported key is one app.json lists, and that the
    /// serialized positionMs round-trips losslessly. It does NOT prove anything
    /// about real audio-clock drift: no AVFoundation clock, no real player feeds
    /// it. That proof is the wiring lane's (P3.4); this gate stays open until it
    /// lands.
    func testThirtyMinutesOfTicksTrackTheAudioClockWithinOneMillisecond() {
        let clock = Clock()
        let emissions = Emissions()
        let reporter = makeReporter(clock: clock, emissions: emissions)
        reporter.isVisible = true

        // The spec's key list, for the conformance half of the gate.
        guard let spec = loadSpec(),
              let info = (spec["types"] as? [String: Any])?["player"] as? [String: Any],
              let listed = info["fields"] as? [String] else {
            XCTFail("app.json types.player.fields unreadable in the test bundle")
            return
        }
        let allowed = Set(listed)

        // The simulated audio clock: unpaused, the position advances exactly with the
        // injected clock. Every tick reports the state as the clock left it.
        let state = playing // paused: false, position 0 at t = 0
        var maxDivergenceMs: Double = 0
        var reports = 0

        // t = 0 speaks (first tick of a visible session), then every second to t = 1800.
        for second in 0...1800 {
            clock.t = TimeInterval(second) // the audio clock advances a second per tick
            var now = state
            now.positionMs = Double(second) * 1000 // 1 second of audio per second of clock
            reporter.tick(state: now, durationMs: 214_000)
            guard let report = emissions.objects.last, emissions.count == reports + 1 else {
                XCTFail("second \(second): the tick spoke \(emissions.count - reports) times, expected 1")
                return
            }
            reports = emissions.count
            guard let reportedMs = report["positionMs"] as? Double else {
                XCTFail("second \(second): report carries no positionMs")
                return
            }
            maxDivergenceMs = max(maxDivergenceMs, abs(reportedMs - Double(second) * 1000))
            let extra = report.keys.filter { $0 != "type" && !allowed.contains($0) }.sorted()
            XCTAssertTrue(extra.isEmpty,
                          "second \(second): key(s) \(extra.joined(separator: ", ")) not in types.player.fields")
        }

        XCTAssertEqual(reports, 1801, "one report per second over thirty minutes, no more")
        XCTAssertLessThanOrEqual(maxDivergenceMs, 1.0,
                                 "reported positionMs diverged from the audio clock by \(maxDivergenceMs) ms")
    }

    // MARK: 5 — the six S3 ops are reported under the spec's names

    /// The report carries repeat, sleep, radio, radioBy, radioCount, autoplay and skipFavourites —
    /// the fields protocol/app.json lists for the player kind, Android's report at PagePlayer.kt
    /// :200-206. The ops are applied to the state first, so the report can only carry them if the
    /// reporter reads them off the state.
    func testTheSixS3OpsAreReportedUnderTheSpecNames() {
        let clock = Clock()
        let emissions = Emissions()
        let reporter = makeReporter(clock: clock, emissions: emissions)
        reporter.isVisible = true

        let spec = loadSpec()
        guard let spec = spec else { return }
        guard let info = (spec["types"] as? [String: Any])?["player"] as? [String: Any],
              let listed = info["fields"] as? [String] else {
            XCTFail("app.json has no types.player.fields")
            return
        }
        for name in ["repeat", "sleep", "radio", "radioBy", "radioCount", "autoplay", "skipFavourites"] {
            XCTAssertTrue(listed.contains(name), "app.json does not list \(name) — the spec is the gate, add it there first")
        }

        var state = playing
        PlayerOps.apply(["type": "player", "op": "repeat", "mode": "all"], to: &state)
        PlayerOps.apply(["type": "player", "op": "sleep", "atMs": 500_000, "endOfTrack": false], to: &state)
        PlayerOps.apply(["type": "player", "op": "radio", "on": true, "by": "era", "count": 3], to: &state)
        PlayerOps.apply(["type": "player", "op": "autoplay", "mode": "random", "seed": ["library/1"]], to: &state)
        PlayerOps.apply(["type": "player", "op": "skip_favourites", "on": true], to: &state)
        reporter.change(to: state)

        guard let report = emissions.last else { return XCTFail("the S3 state emitted nothing") }
        XCTAssertEqual(report["repeat"] as? String, "all")
        XCTAssertEqual(report["radio"] as? Bool, true)
        XCTAssertEqual(report["radioBy"] as? String, "era")
        XCTAssertEqual(report["radioCount"] as? Int, 3)
        XCTAssertEqual(report["skipFavourites"] as? Bool, true)
        guard let sleep = report["sleep"] as? [String: Any] else { return XCTFail("sleep reported as \(String(describing: report["sleep"]))") }
        XCTAssertEqual(sleep["atMs"] as? Int, 500_000)
        XCTAssertEqual(sleep["endOfTrack"] as? Bool, false)
        guard let autoplay = report["autoplay"] as? [String: Any] else { return XCTFail("autoplay reported as \(String(describing: report["autoplay"]))") }
        XCTAssertEqual(autoplay["mode"] as? String, "random")
        XCTAssertEqual((autoplay["seed"] as? [String]) ?? [], ["library/1"])

        // Off again: nulls, not invented objects (Android's JSONObject.NULL shapes).
        PlayerOps.apply(["type": "player", "op": "autoplay", "mode": "stop"], to: &state)
        PlayerOps.apply(["type": "player", "op": "sleep", "atMs": NSNull(), "endOfTrack": false], to: &state)
        reporter.change(to: state)
        guard let quiet = emissions.last else { return XCTFail("the cleared state emitted nothing") }
        XCTAssertTrue(quiet["autoplay"] is NSNull, "autoplay off reports null, got \(String(describing: quiet["autoplay"]))")
        XCTAssertTrue(quiet["sleep"] is NSNull, "sleep cleared reports null, got \(String(describing: quiet["sleep"]))")

        // Every key this report carried is one the spec lists (PB-24's gate, over the new keys too).
        for (key, _) in quiet {
            guard key != "type" else { continue }
            XCTAssertTrue(listed.contains(key), "key \(key) not in types.player.fields")
        }
    }

    // MARK: 6 — S4 — the deck ops are reported under the spec's names

    /// The report carries `direction`, `mode` and `rewinding` — the deck's fields, as Android's
    /// report carries them (PagePlayer.kt :193-201: `direction`, `mode`, `rewinding`) and
    /// protocol/app.json lists for the player kind. PB-24's key gate runs over the new keys too.
    func testTheDeckOpsAreReportedUnderTheSpecNames() {
        let clock = Clock()
        let emissions = Emissions()
        let reporter = makeReporter(clock: clock, emissions: emissions)
        reporter.isVisible = true

        let spec = loadSpec()
        guard let spec = spec else { return }
        guard let info = (spec["types"] as? [String: Any])?["player"] as? [String: Any],
              let listed = info["fields"] as? [String] else {
            XCTFail("app.json has no types.player.fields")
            return
        }
        for name in ["direction", "mode", "rewinding"] {
            XCTAssertTrue(listed.contains(name), "app.json does not list \(name) — the spec is the gate, add it there first")
        }

        var state = playing
        PlayerOps.apply(["type": "player", "op": "direction", "dir": "R"], to: &state)
        PlayerOps.apply(["type": "player", "op": "mode", "mode": "server:abc"], to: &state)
        PlayerOps.apply(["type": "player", "op": "wind", "dir": "back", "ms": 6_000, "full": 0.0], to: &state)
        reporter.change(to: state)

        guard let report = emissions.last else { return XCTFail("the deck state emitted nothing") }
        XCTAssertEqual(report["direction"] as? String, "R", "the knob the page was answered")
        XCTAssertEqual(report["mode"] as? String, "server:abc")
        XCTAssertEqual(report["rewinding"] as? Bool, true, "a wind standing reports rewinding")

        // The let-go, and the refusal: rewinding back to false, the refused mode's mode still standing.
        PlayerOps.apply(["type": "player", "op": "wind", "phase": "stop"], to: &state)
        PlayerOps.apply(["type": "player", "op": "mode", "mode": "device"], to: &state)
        reporter.change(to: state)
        guard let quiet = emissions.last else { return XCTFail("the settled state emitted nothing") }
        XCTAssertEqual(quiet["rewinding"] as? Bool, false)
        XCTAssertEqual(quiet["mode"] as? String, "server:abc", "a refused mode keeps the one that stands")

        // Every key this report carried is one the spec lists (PB-24's gate, over the deck keys too).
        for (key, _) in quiet {
            guard key != "type" else { continue }
            XCTAssertTrue(listed.contains(key), "key \(key) not in types.player.fields")
        }
    }

    // MARK: - the spec, from the test bundle (ProtocolConformanceTests's way)

    private func loadSpec() -> [String: Any]? {
        let bundle = Bundle(for: PlayerReportTests.self)
        guard let url = bundle.url(forResource: "app", withExtension: "json"),
              let data = try? Data(contentsOf: url),
              let spec = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            XCTFail("protocol/app.json is not in the test bundle (check ios/project.yml resources)")
            return nil
        }
        return spec
    }
}
