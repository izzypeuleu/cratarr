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
        XCTAssertEqual((report["queue"] as? [[String: Any]])?.count, 2)
        XCTAssertEqual(report["paused"] as? Bool, false)

        // add (playNow): the new track at the end jumps to playing.
        state = playing
        var addMessage: [String: Any] = [
            "type": "player", "op": "add",
            "tracks": [["source": "library", "id": "9"]],
        ]
        addMessage["now"] = true
        PlayerOps.apply(addMessage, to: &state)
        reporter.change(to: state)
        guard let add = emissions.last else { return XCTFail("add emitted nothing") }
        XCTAssertEqual(add["index"] as? Int, 3)
        XCTAssertEqual((add["queue"] as? [[String: Any]])?.count, 4)
        XCTAssertEqual(add["paused"] as? Bool, false)

        // remove: the index moves with the removal.
        state = playing
        let removeMessage: [String: Any] = ["type": "player", "op": "remove", "index": 0]
        PlayerOps.apply(removeMessage, to: &state)
        reporter.change(to: state)
        guard let remove = emissions.last else { return XCTFail("remove emitted nothing") }
        XCTAssertEqual(remove["index"] as? Int, 0)
        XCTAssertEqual((remove["queue"] as? [[String: Any]])?.count, 2)

        // jump: index moves, position back to 0, playing.
        state = playing
        let jumpMessage: [String: Any] = ["type": "player", "op": "jump", "index": 2]
        PlayerOps.apply(jumpMessage, to: &state)
        reporter.change(to: state)
        guard let jump = emissions.last else { return XCTFail("jump emitted nothing") }
        XCTAssertEqual(jump["index"] as? Int, 2)
        XCTAssertEqual(jump["positionMs"] as? Double, 0)

        // seek: the position the op asked for.
        state = playing
        state.positionMs = 42_000
        let seekMessage: [String: Any] = ["type": "player", "op": "seek", "positionMs": 42_000]
        PlayerOps.apply(seekMessage, to: &state)
        reporter.change(to: state)
        guard let seek = emissions.last else { return XCTFail("seek emitted nothing") }
        XCTAssertEqual(seek["positionMs"] as? Double, 42_000)

        // play: unpaused.
        state = playing
        state.paused = true
        PlayerOps.apply(["type": "player", "op": "play"], to: &state)
        reporter.change(to: state)
        guard let play = emissions.last else { return XCTFail("play emitted nothing") }
        XCTAssertEqual(play["paused"] as? Bool, false)

        // pause: paused where it stands.
        state = playing
        state.positionMs = 5_000
        PlayerOps.apply(["type": "player", "op": "pause"], to: &state)
        reporter.change(to: state)
        guard let pause = emissions.last else { return XCTFail("pause emitted nothing") }
        XCTAssertEqual(pause["paused"] as? Bool, true)
        XCTAssertEqual(pause["positionMs"] as? Double, 5_000)

        // toggle: paused flips, and the report says to what.
        state = playing
        PlayerOps.apply(["type": "player", "op": "toggle"], to: &state)
        reporter.change(to: state)
        guard let toggle = emissions.last else { return XCTFail("toggle emitted nothing") }
        XCTAssertEqual(toggle["paused"] as? Bool, true)

        // stop: empty queue, nothing playing.
        state = playing
        PlayerOps.apply(["type": "player", "op": "stop"], to: &state)
        reporter.change(to: state)
        guard let stop = emissions.last else { return XCTFail("stop emitted nothing") }
        XCTAssertEqual(stop["index"] as? Int, -1)
        XCTAssertEqual((stop["queue"] as? [[String: Any]])?.count, 0)
        XCTAssertEqual(stop["paused"] as? Bool, true)

        // Errors travel: set the audio layer's error and it is on the report; clear it
        // and the report is back to the fixture's healthy null.
        state = playing
        reporter.setError("cannot open track.flac", state: state)
        guard let errored = emissions.last else { return XCTFail("error emitted nothing") }
        XCTAssertEqual(errored["error"] as? String, "cannot open track.flac")
        reporter.clearError(state: state)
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
    }

    // MARK: 4 — THE GATE: thirty simulated minutes, no divergence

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
