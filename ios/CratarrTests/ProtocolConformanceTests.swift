// P1.5: Swift conformance against the same fixtures the TypeScript guardrail
// (web/tests/app-fixtures.test.ts) checks, so all three languages agree on what
// conformance means. Everything is read from the test bundle: the simulator cannot
// read host paths (a host-path read hangs CoreSymbolication), and the repository
// files stay the single source of truth — nothing here duplicates them.
//
// The checks, mirroring the guardrail one for one:
//   1. the fixture count equals the number of live kinds, so a fixture silently
//      disappearing fails, and no fixture exists for a kind nobody sends;
//   2. every fixture is filed in the directory its kind.direction names, and its
//      `kind` block agrees with the file it sits in;
//   3. `message.type` is a kind the spec lists, and matches the file;
//   4. the direction implied by the directory is one the kind actually travels;
//   5. every top-level key of `message` is listed in types[kind].fields — a key the
//      spec does not list is a spec bug, and the failure says to fix the spec;
//   6. where a message carries an `op` and the kind has an ops list, the op is one
//      of the listed values.
//
// No test body throws and no XCTUnwrap is used: a thrown error on this simulator
// hangs CoreSymbolication for 10+ minutes. Every failure is a guard + XCTFail.

import XCTest
@testable import Cratarr

final class ProtocolConformanceTests: XCTestCase {

    // The arrow app.json uses in `directions`, and the directory each direction lives in.
    private static let pageToApp = "page\u{2192}app"
    private static let appToPage = "app\u{2192}page"
    private static let directories: [(direction: String, folder: String)] = [
        (pageToApp, "page-to-app"),
        (appToPage, "app-to-page"),
    ]

    /// How many live kinds README.md promises: one fixture per live kind.
    private static let expectedLiveKinds = 55
    /// The five dead kinds (README: page→app address/network/open/settings, app→page tape).
    private static let expectedDeadKinds = 5

    // MARK: loading the spec and the fixtures from the test bundle

    private func loadSpec() -> [String: Any]? {
        let bundle = Bundle(for: ProtocolConformanceTests.self)
        guard let url = bundle.url(forResource: "app", withExtension: "json"),
              let data = try? Data(contentsOf: url),
              let spec = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            XCTFail("protocol/app.json is not in the test bundle (check ios/project.yml resources)")
            return nil
        }
        return spec
    }

    /// Every fixture as (kind name from the filename, direction from the directory, parsed JSON).
    private func loadFixtures() -> [(name: String, direction: String, json: [String: Any])]? {
        let bundle = Bundle(for: ProtocolConformanceTests.self)
        var found: [(name: String, direction: String, json: [String: Any])] = []
        for entry in Self.directories {
            guard let dirURL = bundle.url(forResource: entry.folder, withExtension: nil),
                  let names = try? FileManager.default.contentsOfDirectory(atPath: dirURL.path) else {
                XCTFail("fixtures directory \(entry.folder) is not in the test bundle (check ios/project.yml resources)")
                return nil
            }
            for name in names.sorted() where name.hasSuffix(".json") {
                let kindName = String(name.dropLast(".json".count))
                let url = dirURL.appendingPathComponent(name)
                guard let data = try? Data(contentsOf: url),
                      let json = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
                    XCTFail("\(entry.folder)/\(name): does not parse as a JSON object (fix the fixture)")
                    continue
                }
                found.append((kindName, entry.direction, json))
            }
        }
        return found
    }

    // MARK: helpers over the spec

    /// One (kind, direction) pair that a sending side actually fills — the unit a fixture exists for.
    struct LiveKind: Hashable, Comparable {
        let direction: String
        let kind: String

        /// The directory a fixture for this pair belongs in.
        var folder: String { direction == ProtocolConformanceTests.pageToApp ? "page-to-app" : "app-to-page" }

        static func < (a: LiveKind, b: LiveKind) -> Bool {
            (a.direction, a.kind) < (b.direction, b.kind)
        }
    }

    /// The pairs whose sending side actually has a sender, per `senders`.
    private func liveKindDirections(_ spec: [String: Any]) -> Set<LiveKind> {
        guard let types = spec["types"] as? [String: Any] else { return [] }
        var live: Set<LiveKind> = []
        for (kind, value) in types {
            guard let info = value as? [String: Any],
                  let directions = info["directions"] as? [String],
                  let senders = info["senders"] as? [String: Bool] else { continue }
            for direction in directions {
                let sender = direction == Self.pageToApp ? "page" : "android"
                if senders[sender] == true {
                    live.insert(LiveKind(direction: direction, kind: kind))
                }
            }
        }
        return live
    }

    private func typeInfo(_ spec: [String: Any], _ kind: String) -> [String: Any]? {
        (spec["types"] as? [String: Any])?[kind] as? [String: Any]
    }

    // MARK: 1 — the fixture population

    func testFixturePopulationMatchesLiveKinds() {
        guard let spec = loadSpec(), let fixtures = loadFixtures() else { return }
        let live = liveKindDirections(spec)
        guard !live.isEmpty else {
            XCTFail("app.json yields no live kinds — the spec structure changed")
            return
        }

        // Exactly one fixture per live kind, none for a dead kind.
        var seen: Set<LiveKind> = []
        for fixture in fixtures {
            let key = LiveKind(direction: fixture.direction, kind: fixture.name)
            if live.contains(key) {
                guard !seen.contains(key) else {
                    XCTFail("duplicate fixture for \(key.kind) (\(key.direction))")
                    continue
                }
                seen.insert(key)
                continue
            }
            XCTFail("protocol/fixtures/\(key.folder)/\(key.kind).json: fixture for a kind nobody sends " +
                    "(dead or unknown) — delete the fixture, or add the sender in app.json")
        }
        for key in live.subtracting(seen).sorted() {
            XCTFail("live kind \(key.kind) (\(key.direction)) has no fixture — " +
                    "add protocol/fixtures/\(key.folder)/\(key.kind).json (one file per live kind, see protocol/fixtures/README.md)")
        }
        guard seen.count == live.count else {
            XCTFail("fixture count \(seen.count) does not equal live-kind count \(live.count) — expected \(Self.expectedLiveKinds)")
            return
        }

        // The numbers README.md documents: a fixture silently disappearing fails here,
        // and so does a kind gaining or losing its only sender without the fixture following.
        XCTAssertEqual(fixtures.count, Self.expectedLiveKinds,
                       "expected \(Self.expectedLiveKinds) fixtures, found \(fixtures.count)")
        var deadKinds = 0
        if let types = spec["types"] as? [String: Any] {
            for (_, value) in types {
                guard let info = value as? [String: Any],
                      let directions = info["directions"] as? [String],
                      let senders = info["senders"] as? [String: Bool] else { continue }
                for direction in directions {
                    let sender = direction == Self.pageToApp ? "page" : "android"
                    if senders[sender] != true { deadKinds += 1 }
                }
            }
        }
        XCTAssertEqual(deadKinds, Self.expectedDeadKinds,
                       "expected \(Self.expectedDeadKinds) dead (kind, direction) pairs per protocol/fixtures/README.md, found \(deadKinds)")
    }

    // MARK: 2–4 — filing, message type, direction

    func testEveryFixtureIsFiledAndTypedCorrectly() {
        guard let spec = loadSpec(), let fixtures = loadFixtures() else { return }
        let folderOf = [Self.pageToApp: "page-to-app", Self.appToPage: "app-to-page"]
        for fixture in fixtures {
            let path = "\(folderOf[fixture.direction] ?? "?")/\(fixture.name).json"

            guard let kind = fixture.json["kind"] as? [String: Any] else {
                XCTFail("\(path): has no kind object")
                continue
            }
            // (a) the directory matches the kind named inside the message
            if kind["type"] as? String != fixture.name {
                XCTFail("\(path): kind.type is \(kind["type"] ?? "nil"), filed as \(fixture.name) — fix the fixture or its filename")
            }
            if kind["direction"] as? String != fixture.direction {
                XCTFail("\(path): kind.direction is \(kind["direction"] ?? "nil"), filed under \(fixture.direction)")
            }

            // (b) message.type is a kind the spec lists — and the kind it is filed under
            guard let message = fixture.json["message"] as? [String: Any] else {
                XCTFail("\(path): has no message object")
                continue
            }
            guard let messageType = message["type"] as? String else {
                XCTFail("\(path): message carries no type")
                continue
            }
            if messageType != fixture.name {
                XCTFail("\(path): message.type is \(messageType), filed as \(fixture.name)")
            }

            // (d) the direction implied by the directory is one this kind travels
            guard let info = typeInfo(spec, messageType) else {
                XCTFail("\(path): message.type \"\(messageType)\" is not a kind in app.json types — fix the fixture or add the kind to the spec")
                continue
            }
            let directions = (info["directions"] as? [String]) ?? []
            if !directions.contains(fixture.direction) {
                XCTFail("\(path): kind \(messageType) does not travel \(fixture.direction) (app.json directions: \(directions)) — fix the fixture's directory or the spec")
            }
        }
    }

    // MARK: 5 — every message key is listed in the spec

    func testEveryMessageKeyIsListedInTheSpec() {
        guard let spec = loadSpec(), let fixtures = loadFixtures() else { return }
        let folderOf = [Self.pageToApp: "page-to-app", Self.appToPage: "app-to-page"]
        for fixture in fixtures {
            guard let message = fixture.json["message"] as? [String: Any] else { continue }
            let path = "\(folderOf[fixture.direction] ?? "?")/\(fixture.name).json"
            guard let info = typeInfo(spec, fixture.name) else { continue }
            let listed = Set((info["fields"] as? [String]) ?? [])
            // `type` is how the message says what it is; app.json lists it as the kind, not a field.
            let extra = message.keys.filter { $0 != "type" && !listed.contains($0) }.sorted()
            if !extra.isEmpty {
                XCTFail("\(path): key(s) \(extra.joined(separator: ", ")) not in types.\(fixture.name).fields — " +
                        "a fixture key the spec does not list is a spec bug: fix protocol/app.json, not the fixture")
            }
        }
    }

    // MARK: 6 — op values are listed where the spec lists ops

    func testMessageOpsAreListedInTheSpec() {
        guard let spec = loadSpec(), let fixtures = loadFixtures() else { return }
        guard let ops = spec["ops"] as? [String: [String]] else {
            XCTFail("app.json has no ops map — the spec structure changed")
            return
        }
        let folderOf = [Self.pageToApp: "page-to-app", Self.appToPage: "app-to-page"]
        for fixture in fixtures {
            guard let message = fixture.json["message"] as? [String: Any],
                  let op = message["op"] as? String else { continue }
            let path = "\(folderOf[fixture.direction] ?? "?")/\(fixture.name).json"
            guard let allowed = ops[fixture.name] else { continue }
            if !allowed.contains(op) {
                XCTFail("\(path): op \"\(op)\" is not in ops.\(fixture.name) (\(allowed.joined(separator: ", "))) — " +
                        "fix the fixture or the spec's ops list")
            }
        }
    }
}
