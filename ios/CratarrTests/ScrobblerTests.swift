import XCTest

@testable import Cratarr

/// LOC-5/LOC-6 — the `scrobblers` kind and its store: an empty store answers `here` nulls and
/// `queued` 0, a kept ListenBrainz token lands in the secret store and reports its name, a
/// forgotten service reports null again, the way and tracking are stored with tracking off
/// dropping the queue, the queue caps at 5000 and counts what waits, a flush sends one queued
/// play once and forgets it, a refused submit marks the sign-in broken with the service's own
/// message and keeps nothing lost, the Last.fm signature matches its documented vector, and the
/// `lastfm` op keeps the pending key and secret and a completing sign-in stores the session.
///
/// House rules are `KeptTests.swift`'s: never `throw` and never `XCTUnwrap` (a failing assertion
/// on this suite hangs), never force-unwrap, never `await fulfillment`; the store gets a temp
/// directory, its own defaults suite, an in-memory secret store, a recording transport and an
/// injected who closure, so no real identity, keychain or network is touched.
@MainActor
final class ScrobblerTests: XCTestCase {

    // MARK: - rigs

    /// The answer recorder: what `deliver` received, in order.
    private final class Recorder {
        var reports: [[String: Any]] = []

        func record(_ report: [String: Any]) {
            reports.append(report)
        }
    }

    /// The who the injected closure answers with, mutable so a test can change the account.
    private final class WhoBox: @unchecked Sendable {
        var who = "@ann"
    }

    /// The in-memory secret store: nothing secret ever lands in a plain file in a test.
    private final class MemorySecrets: SecretStoring, @unchecked Sendable {
        private let lock = NSLock()
        private var map: [String: String] = [:]

        func set(_ value: String, account: String) {
            lock.lock()
            defer { lock.unlock() }
            map[account] = value
        }

        func get(_ account: String) -> String? {
            lock.lock()
            defer { lock.unlock() }
            return map[account]
        }

        func delete(_ account: String) {
            lock.lock()
            defer { lock.unlock() }
            map[account] = nil
        }

        func value(_ account: String) -> String? { get(account) }
    }

    /// The transport fake: it records the requests and answers what the test told it to. An
    /// actor, because a lock is unavailable inside an async body (house rules).
    private actor FakeTransport: ScrobbleTransport {
        private var sent: [URLRequest] = []
        nonisolated(unsafe) var answer: @Sendable (URLRequest) -> (status: Int, body: Data) = { _ in
            (200, Data("{\"ok\":1}".utf8))
        }

        func send(_ request: URLRequest) async -> (status: Int, body: Data) {
            sent.append(request)
            return answer(request)
        }

        func requests() -> [URLRequest] {
            sent
        }
    }

    /// The Last.fm sign-in seam fake: it records the URL it was handed and completes with the
    /// token the test gives it.
    @MainActor
    private final class FakePresenter: LastFmSignInPresenting, @unchecked Sendable {
        private let lock = NSLock()
        private var handed: URL?
        var token: String? = "lftok"

        func present(url: URL, completion: @escaping @MainActor (String?) -> Void) {
            lock.lock()
            handed = url
            lock.unlock()
            let token = self.token
            Task { @MainActor in
                completion(token)
            }
        }

        func url() -> URL? {
            lock.lock()
            defer { lock.unlock() }
            return handed
        }
    }

    private func makeRig(_ label: String)
        -> (ScrobblersStore, ScrobblersSurface, MemorySecrets, FakeTransport, WhoBox, Recorder, URL)? {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("cratarr.tests.scrobblers.\(label).\(UUID().uuidString)")
        guard (try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)) != nil else {
            XCTFail("could not make the test's directory")
            return nil
        }
        guard let defaults = UserDefaults(suiteName: "cratarr.tests.scrobblers.\(label).\(UUID().uuidString)") else {
            XCTFail("could not build a defaults suite")
            return nil
        }
        let whoBox = WhoBox()
        let secrets = MemorySecrets()
        let transport = FakeTransport()
        let recorder = Recorder()
        let store = ScrobblersStore(storeRoot: dir, defaults: defaults, secrets: secrets,
                                    who: { whoBox.who }, transport: transport)
        let presenter = FakePresenter()
        let surface = ScrobblersSurface(store: store, presenter: presenter) { report in
            recorder.record(report)
        }
        return (store, surface, secrets, transport, whoBox, recorder, dir)
    }

    /// The report the surface's own handling ends with (its `handle` awaits the op).
    private func handled(_ surface: ScrobblersSurface, _ recorder: Recorder,
                         _ body: String) async -> [String: Any]? {
        await surface.handle(body, in: BridgeContext(webView: nil, player: nil, scrobblers: surface))
        return recorder.reports.last
    }

    /// The report the kind's handler ends with — polled, because the kind hops into a task.
    /// The seam is the context's own: the surface the handler falls back to is the injected one.
    private func answeredByKind(_ body: String, surface: ScrobblersSurface,
                                _ recorder: Recorder) async -> [String: Any]? {
        guard KindRegistry.handler(for: "scrobblers") != nil else {
            XCTFail("no live handler for scrobblers")
            return nil
        }
        ScrobblersKind().handle(body, in: BridgeContext(webView: nil, player: nil, scrobblers: surface))
        var rounds = 0
        while recorder.reports.isEmpty && rounds < 200 {
            try? await Task.sleep(nanoseconds: 20_000_000)
            rounds += 1
        }
        return recorder.reports.first
    }

    /// The `here` half of a report, as the page reads it.
    private func here(_ report: [String: Any]?) -> [String: Any] {
        (report?["here"] as? [String: Any]) ?? [:]
    }

    /// The queued count of a report.
    private func queued(_ report: [String: Any]?) -> Int {
        (report?["queued"] as? NSNumber)?.intValue ?? -1
    }

    /// A play to enqueue.
    private func play(_ id: String, at: Int64 = 1_000) -> ScrobblePlay {
        ScrobblePlay(id: id, at: at, artist: "Artist", title: "Title", album: "Album", duration_secs: 180)
    }

    // MARK: - the tests

    /// LOC-5/LOC-6: `list` answers `here` nulls and `queued` 0 on an empty store, and the kind
    /// has a live handler whose answer carries the type the page guards.
    func testListAnswersHereNullsAndQueuedZeroAndTheKindIsLive() async {
        guard let (_, surface, _, _, _, recorder, _) = makeRig("empty") else { return }
        guard KindRegistry.handler(for: "scrobblers") != nil else {
            XCTFail("no live handler for scrobblers")
            return
        }
        let report = await answeredByKind("{\"type\":\"scrobblers\",\"op\":\"list\"}", surface: surface, recorder)
        guard (report?["type"] as? String) == "scrobblers" else {
            XCTFail("the answer's type is \(String(describing: report?["type"]))")
            return
        }
        let h = here(report)
        guard h["listenbrainz"] is NSNull else {
            XCTFail("listenbrainz is \(String(describing: h["listenbrainz"]))")
            return
        }
        guard h["lastfm"] is NSNull else {
            XCTFail("lastfm is \(String(describing: h["lastfm"]))")
            return
        }
        guard queued(report) == 0 else {
            XCTFail("the empty store answers queued \(queued(report))")
            return
        }
    }

    /// `keep` stores the ListenBrainz token in the secret store and reports its name.
    func testKeepStoresTheListenBrainzTokenInTheSecretStoreAndReportsItsName() async {
        guard let (_, surface, secrets, _, _, recorder, _) = makeRig("keep") else { return }
        let report = await handled(surface, recorder,
                                   "{\"type\":\"scrobblers\",\"op\":\"keep\",\"service\":\"listenbrainz\",\"token\":\"lb-tok\",\"name\":\"ann\"}")
        guard secrets.value("@ann.listenbrainz.token") == "lb-tok" else {
            XCTFail("the token is not in the secret store")
            return
        }
        let lb = here(report)["listenbrainz"] as? [String: Any]
        guard (lb?["name"] as? String) == "ann" else {
            XCTFail("the report's name is \(String(describing: lb?["name"]))")
            return
        }
        guard lb?["broken"] is NSNull else {
            XCTFail("a fresh sign-in reports broken \(String(describing: lb?["broken"]))")
            return
        }
        guard queued(report) == 0 else {
            XCTFail("an empty queue answers queued \(queued(report))")
            return
        }
    }

    /// `forget` removes a service and the report says null again.
    func testForgetRemovesAServiceAndTheReportSaysNullAgain() async {
        guard let (_, surface, secrets, _, _, recorder, _) = makeRig("forget") else { return }
        _ = await handled(surface, recorder,
                          "{\"type\":\"scrobblers\",\"op\":\"keep\",\"service\":\"listenbrainz\",\"token\":\"lb-tok\",\"name\":\"ann\"}")
        let report = await handled(surface, recorder,
                                   "{\"type\":\"scrobblers\",\"op\":\"forget\",\"service\":\"listenbrainz\"}")
        guard here(report)["listenbrainz"] is NSNull else {
            XCTFail("a forgotten service still reports \(String(describing: here(report)["listenbrainz"]))")
            return
        }
        guard secrets.value("@ann.listenbrainz.token") == nil else {
            XCTFail("the forgotten token is still in the secret store")
            return
        }
    }

    /// `way` stores device/server and tracking, and turning tracking off drops the queue.
    func testWayStoresDeviceServerAndTrackingAndTurningTrackingOffDropsTheQueue() async {
        guard let (store, surface, _, _, _, recorder, _) = makeRig("way") else { return }
        _ = await handled(surface, recorder,
                          "{\"type\":\"scrobblers\",\"op\":\"keep\",\"service\":\"listenbrainz\",\"token\":\"lb-tok\",\"name\":\"ann\"}")
        await store.enqueue([play("t1"), play("t2", at: 2_000)])
        _ = await handled(surface, recorder,
                          "{\"type\":\"scrobblers\",\"op\":\"way\",\"way\":\"server\",\"tracking\":true}")
        guard await store.way() == "server", await store.tracking() == true else {
            XCTFail("the way is \(await store.way()) and tracking is \(await store.tracking())")
            return
        }
        guard await store.queueCount() == 2 else {
            XCTFail("tracking on lost the queue: \(await store.queueCount())")
            return
        }
        _ = await handled(surface, recorder,
                          "{\"type\":\"scrobblers\",\"op\":\"way\",\"way\":\"device\",\"tracking\":false}")
        guard await store.tracking() == false else {
            XCTFail("tracking off did not store")
            return
        }
        guard await store.queueCount() == 0 else {
            XCTFail("tracking off kept \(await store.queueCount()) plays")
            return
        }
    }

    /// The queue caps at 5000 and counts what waits.
    func testTheQueueCapsAtFiveThousandAndCountsWhatWaits() async {
        guard let (store, surface, _, _, _, recorder, _) = makeRig("cap") else { return }
        _ = await handled(surface, recorder,
                          "{\"type\":\"scrobblers\",\"op\":\"keep\",\"service\":\"listenbrainz\",\"token\":\"lb-tok\",\"name\":\"ann\"}")
        var plays: [ScrobblePlay] = []
        for i in 0..<5_010 {
            plays.append(play("t\(i)", at: Int64(1_000 + i)))
        }
        await store.enqueue(plays)
        guard await store.queueCount() == 5_000 else {
            XCTFail("the queue holds \(await store.queueCount()), expected the cap of 5000")
            return
        }
        let report = await handled(surface, recorder, "{\"type\":\"scrobblers\",\"op\":\"list\"}")
        guard queued(report) == 5_000 else {
            XCTFail("the report says queued \(queued(report))")
            return
        }
    }

    /// A flush sends one queued play once and forgets it: one ListenBrainz request, the token
    /// header on it, and the queue empty after.
    func testAFlushSendsOneQueuedPlayOnceAndForgetsIt() async {
        guard let (store, surface, _, transport, _, recorder, _) = makeRig("flush") else { return }
        _ = await handled(surface, recorder,
                          "{\"type\":\"scrobblers\",\"op\":\"keep\",\"service\":\"listenbrainz\",\"token\":\"lb-tok\",\"name\":\"ann\"}")
        await store.enqueue([play("t1")])
        await store.flush()
        let requests = await transport.requests()
        guard requests.count == 1 else {
            XCTFail("the flush sent \(requests.count) requests, expected one")
            return
        }
        guard requests[0].url?.absoluteString == "https://api.listenbrainz.org/1/submit-listens" else {
            XCTFail("the request went to \(String(describing: requests[0].url))")
            return
        }
        guard requests[0].value(forHTTPHeaderField: "Authorization") == "Token lb-tok" else {
            XCTFail("the Authorization header is \(String(describing: requests[0].value(forHTTPHeaderField: "Authorization")))")
            return
        }
        guard let bodyData = requests[0].httpBody,
              let body = String(data: bodyData, encoding: .utf8),
              body.contains("single") else {
            XCTFail("one play is not a single listen")
            return
        }
        guard await store.queueCount() == 0 else {
            XCTFail("a sent play is still queued: \(await store.queueCount())")
            return
        }
        // The next flush sends nothing — the play is forgotten, not sent twice.
        await store.flush()
        guard await transport.requests().count == 1 else {
            XCTFail("the second flush sent \(await transport.requests().count - 1) more")
            return
        }
    }

    /// A refused ListenBrainz submit (401) marks the sign-in broken with the service's own
    /// message and keeps nothing lost: the play stays queued.
    func testARefusedListenBrainzSubmitMarksTheSignInBrokenWithTheServicesMessageAndKeepsNothingLost() async {
        guard let (store, surface, _, transport, _, recorder, _) = makeRig("refused") else { return }
        transport.answer = { _ in
            (401, Data("{\"error\":\"invalid token\"}".utf8))
        }
        _ = await handled(surface, recorder,
                          "{\"type\":\"scrobblers\",\"op\":\"keep\",\"service\":\"listenbrainz\",\"token\":\"bad\",\"name\":\"ann\"}")
        await store.enqueue([play("t1")])
        await store.flush()
        let report = await handled(surface, recorder, "{\"type\":\"scrobblers\",\"op\":\"list\"}")
        let lb = here(report)["listenbrainz"] as? [String: Any]
        guard (lb?["broken"] as? String) == "invalid token" else {
            XCTFail("the broken reason is \(String(describing: lb?["broken"]))")
            return
        }
        guard await store.queueCount() == 1 else {
            XCTFail("the refused play was lost: \(await store.queueCount())")
            return
        }
    }

    /// The Last.fm signature matches its documented example (auth.getSession, the api key,
    /// the token and the shared secret, sorted by name, the secret appended, MD5 hex).
    func testSignatureMatchesTheQuotedVector() {
        let sig = ScrobblersStore.signature(params: [
            "method": "auth.getSession",
            "api_key": "cb8ce2406071e47cd463f43dff7bd507",
            "token": "7f341d52d4e3f49bbe63a4b0bb47d8e5",
        ], secret: "19a0c11d1f47be96858502ea9797ab8c")
        guard sig == "b266a3a11c928146b06bfa21882a7b9c" else {
            XCTFail("the signature is \(sig)")
            return
        }
    }

    /// The `lastfm` op keeps the pending key and secret, presents Last.fm's sign-in through the
    /// seam, and a completing sign-in stores the session and reports the name.
    func testTheLastfmOpKeepsThePendingKeySecretAndACompletingSignInStoresTheSessionAndReportsTheName() async {
        guard let (store, surface, secrets, transport, _, recorder, _) = makeRig("lastfm") else { return }
        transport.answer = { request in
            let body = String(data: request.httpBody ?? Data(), encoding: .utf8) ?? ""
            if body.contains("auth.getSession") {
                return (200, Data("{\"session\":{\"key\":\"sk-1\",\"name\":\"annfm\"}}".utf8))
            }
            return (200, Data("{\"ok\":1}".utf8))
        }
        await surface.handle(
            "{\"type\":\"scrobblers\",\"op\":\"lastfm\",\"key\":\"lf-key\",\"secret\":\"lf-secret\"}",
            in: BridgeContext(webView: nil, player: nil, scrobblers: surface))
        guard secrets.value("@ann.lastfm_pending.key") == "lf-key",
              secrets.value("@ann.lastfm_pending.secret") == "lf-secret" else {
            XCTFail("the pending key or secret is not in the secret store")
            return
        }
        var rounds = 0
        while recorder.reports.isEmpty && rounds < 200 {
            try? await Task.sleep(nanoseconds: 20_000_000)
            rounds += 1
        }
        let report = recorder.reports.last
        guard let report else {
            XCTFail("the lastfm op answered nothing")
            return
        }
        let lf = here(report)["lastfm"] as? [String: Any]
        guard (lf?["name"] as? String) == "annfm" else {
            XCTFail("the report's name is \(String(describing: lf?["name"]))")
            return
        }
        guard secrets.value("@ann.lastfm.session") == "sk-1",
              secrets.value("@ann.lastfm.key") == "lf-key" else {
            XCTFail("the session or key is not in the secret store")
            return
        }
        guard secrets.value("@ann.lastfm_pending.key") == nil else {
            XCTFail("the pending key survived the sign-in")
            return
        }
    }

    /// An unknown or missing op answers the report and changes nothing.
    func testUnknownOrMissingOpAnswersTheReportAndChangesNothing() async {
        guard let (_, surface, secrets, _, _, recorder, _) = makeRig("unknown") else { return }
        let report = await handled(surface, recorder,
                                   "{\"type\":\"scrobblers\",\"op\":\"bogus\"}")
        guard (report?["type"] as? String) == "scrobblers" else {
            XCTFail("the answer's type is \(String(describing: report?["type"]))")
            return
        }
        let bare = await handled(surface, recorder, "{\"type\":\"scrobblers\"}")
        guard (bare?["type"] as? String) == "scrobblers" else {
            XCTFail("the bare message answered \(String(describing: bare))")
            return
        }
        guard secrets.value("@ann.listenbrainz.token") == nil,
              secrets.value("@ann.lastfm.session") == nil else {
            XCTFail("an unknown op stored a sign-in")
            return
        }
    }
}
