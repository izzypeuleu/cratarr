import Network
import WebKit
import XCTest

@testable import Cratarr

/// KPT-1/6/7/8/9 — the page's Downloads surface: the `downloads` ask answered (tracks, bytes,
/// `who`), `download` enqueued with the session's identity, `download-remove` (ids and `all`)
/// taking files and queue entries, `account-downloads-remove` taking only one account's.
///
/// House rules for this target (see BridgeTests.swift): never `throw` and never `XCTUnwrap`, so
/// every failure path is `guard ... else { XCTFail; return }`; never `await fulfillment(of:)` —
/// the web-view round trip polls the parked reply on the main queue with a runloop wait; no
/// network (the queue's transport is a fake that serves nothing, and the identity is fixed or a
/// recording fetcher).
@MainActor
final class KindsTests: XCTestCase {

    // MARK: - rigs

    /// A transport for tests that never start a transfer (enqueue/remove/report only): any
    /// attempt fails loudly instead of touching a network.
    private final class NoTransport: DownloadTransporting, @unchecked Sendable {
        func run(_ request: URLRequest,
                 onHead: @escaping @Sendable (DownloadResponseHead) throws -> Void,
                 onBodyFile: @escaping @Sendable (URL) throws -> Void) async throws {
            throw URLError(.unsupportedURL)
        }
    }

    /// The identity the page told the app has — fixed, so no server is asked.
    private func fixedSurface(who: String?, dir: String) -> DownloadsSurface? {
        guard let root = makeTempDir(dir), let base = URL(string: "http://127.0.0.1:1/") else {
            XCTFail("could not build the surface's fixtures"); return nil
        }
        let identity = SessionIdentity(fixedWho: who)
        return DownloadsSurface(manager: DownloadManager(storeRoot: root, transport: NoTransport()),
                                serverBase: base, identity: identity)
    }

    private func makeTempDir(_ label: String) -> URL? {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("cratarr.tests.kinds.\(label).\(UUID().uuidString)")
        guard (try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)) != nil else {
            return nil
        }
        return dir
    }

    private func seedFile(_ root: URL, source: String, id: String, bytes: Int) -> Bool {
        guard let url = Store.fileURL(root: root, source: source, id: id),
              (try? FileManager.default.createDirectory(
                  at: url.deletingLastPathComponent(), withIntermediateDirectories: true)) != nil,
              (try? Data(repeating: 7, count: bytes).write(to: url)) != nil else {
            return false
        }
        return true
    }

    /// The identity's read, scripted: `failures` reads cannot be made (offline, timeout —
    /// they throw, they are not answers), then each read consumes the next answer (the last
    /// repeats). The call count is the test's evidence.
    private final class ScriptedFetcher: MeFetching, @unchecked Sendable {
        private var answers: [String?]
        private var answered = 0
        private var failuresLeft: Int
        private(set) var calls = 0
        init(failures: Int = 0, answers: [String?]) {
            self.failuresLeft = failures
            self.answers = answers
        }
        func name(cookieHeader: String?, serverBase: URL) async throws -> String? {
            defer { calls += 1 }
            if failuresLeft > 0 {
                failuresLeft -= 1
                throw MeReadError.unavailable
            }
            let answer = answers[min(answered, answers.count - 1)]
            answered += 1
            return answer
        }
        func script(_ answer: String?) { answers = [answer]; answered = 0 }
    }

    private func identity(fetcher: MeFetching) -> SessionIdentity? {
        guard let base = URL(string: "http://127.0.0.1:1/") else {
            XCTFail("could not build fixtures"); return nil
        }
        return SessionIdentity(cookies: nil, fetcher: fetcher, serverBase: base)
    }

    /// A read that failed once (offline, timeout, 5xx) is NOT an answer: the next ask must
    /// ask the server again, and see the account that is there by then.
    func testAFailedReadIsNotCachedAndTheNextAskAsksAgain() async {
        let fetcher = ScriptedFetcher(failures: 1, answers: ["alice"])
        guard let identity = identity(fetcher: fetcher) else { return }
        let first = await identity.whoKey()
        guard first == "-", fetcher.calls == 1 else {
            XCTFail("the failed ask did not answer nobody: \(first), calls=\(fetcher.calls)"); return
        }
        let second = await identity.whoKey()
        guard fetcher.calls == 2 else {
            XCTFail("a failed read was cached: the second ask made no read (calls=\(fetcher.calls))"); return
        }
        guard second == "@alice" else {
            XCTFail("the retry did not see the account that is there now: \(second)"); return
        }
    }

    /// The authoritative not-signed-in answer (nobody) IS an answer: it caches, and the next
    /// ask makes no read.
    func testAnAuthoritativeNobodyAnswerCaches() async {
        let fetcher = ScriptedFetcher(answers: [nil])
        guard let identity = identity(fetcher: fetcher) else { return }
        let first = await identity.whoKey()
        let second = await identity.whoKey()
        guard fetcher.calls == 1 else {
            XCTFail("the authoritative answer was not cached: calls=\(fetcher.calls)"); return
        }
        guard first == "-", second == "-" else {
            XCTFail("nobody's key is not -: \(first)/\(second)"); return
        }
    }

    /// `invalidate()` forgets the cached read, so the next ask reads again and an account
    /// switch is visible at the next attribution.
    func testInvalidateForgetsTheCachedReadSoASwitchIsSeen() async {
        let fetcher = ScriptedFetcher(answers: ["alice"])
        guard let identity = identity(fetcher: fetcher) else { return }
        let before = await identity.whoKey()
        guard before == "@alice", fetcher.calls == 1 else {
            XCTFail("the first ask did not read and answer alice: \(before)"); return
        }
        fetcher.script("bob")
        let stillCached = await identity.whoKey()
        guard stillCached == "@alice", fetcher.calls == 1 else {
            XCTFail("the cache did not hold between asks: \(stillCached)"); return
        }
        identity.invalidate()
        let after = await identity.whoKey()
        guard after == "@bob", fetcher.calls == 2 else {
            XCTFail("invalidate() left the old account cached: \(after), calls=\(fetcher.calls)"); return
        }
    }

    // MARK: - the registry

    /// All four downloads kinds have live handlers, and the generated table carries them.
    func testTheDownloadsKindsHaveLiveHandlers() {
        for kind in ["downloads", "download", "download-remove", "account-downloads-remove"] {
            guard KindRegistry.handler(for: kind) != nil else {
                XCTFail("no live handler for \(kind)")
                return
            }
            guard KindTable.implemented.contains(kind) else {
                XCTFail("KindTable.implemented does not carry \(kind)")
                return
            }
        }
    }

    // MARK: - KPT-6: `download` attributes the session identity and the track facts

    func testEnqueueAttributesTheSessionIdentityAndTheTrackFacts() async {
        guard let root = makeTempDir("attrib"), let base = URL(string: "http://127.0.0.1:1/") else {
            XCTFail("could not build fixtures"); return
        }
        let manager = DownloadManager(storeRoot: root, transport: NoTransport())
        guard let job = manager.enqueue(source: "cratarr", id: "t1", serverBase: base,
                                        account: "@alice", name: "Song", artist: "The A",
                                        album: "The L", albumId: "l-1") else {
            XCTFail("enqueue refused a well-formed track"); return
        }
        guard job.account == "@alice", job.name == "Song", job.artist == "The A",
              job.album == "The L", job.albumId == "l-1" else {
            XCTFail("the job lost the identity or the track facts: \(job)"); return
        }
        // The queue document a previous version of the app wrote (no account, no facts) still
        // loads, with the account read as nobody's.
        let legacy: [String: Any] = ["source": "cratarr", "id": "old", "serverBase": "http://127.0.0.1:1/",
                                     "etag": NSNull(), "bytesOnDisk": 0, "state": "pending", "lastError": NSNull()]
        guard let data = try? JSONSerialization.data(withJSONObject: [legacy]),
              (try? data.write(to: root.appendingPathComponent("downloads.json"))) != nil else {
            XCTFail("could not write a legacy queue document"); return
        }
        let reloaded = DownloadManager(storeRoot: root, transport: NoTransport())
        let old = reloaded.snapshot().first { $0.key == "cratarr/old" }
        guard let old else {
            XCTFail("the legacy queue document did not load"); return
        }
        guard old.account == nil, old.name == nil else {
            XCTFail("a legacy job must read as nobody's, got \(old.account ?? "?")/\(old.name ?? "?")"); return
        }
    }

    // MARK: - KPT-7: `download-remove` by account is not a thing — but scoping is (KPT-8's engine)

    func testRemovingAnAccountTakesOnlyItsJobsAndFiles() {
        guard let root = makeTempDir("byaccount"), let base = URL(string: "http://127.0.0.1:1/") else {
            XCTFail("could not build fixtures"); return
        }
        let manager = DownloadManager(storeRoot: root, transport: NoTransport())
        for (key, account) in [("cratarr/a1", "@alice"), ("cratarr/b1", "@bob"), ("cratarr/n1", nil)] {
            guard manager.enqueue(source: "cratarr", id: String(key.split(separator: "/")[1]),
                                  serverBase: base, account: account) != nil,
                  seedFile(root, source: "cratarr", id: String(key.split(separator: "/")[1]), bytes: 16) else {
                XCTFail("could not seed \(key)"); return
            }
        }
        let removed = manager.remove(account: "@alice")
        guard removed == ["cratarr/a1"] else {
            XCTFail("remove(account:) took \(removed), expected only alice's"); return
        }
        let left = Set(manager.snapshot().map(\.key))
        guard left == ["cratarr/b1", "cratarr/n1"] else {
            XCTFail("remove(account:) left \(left)"); return
        }
        guard Store.fileURL(root: root, source: "cratarr", id: "a1").map({ !FileManager.default.fileExists(atPath: $0.path) }) == true,
              Store.fileURL(root: root, source: "cratarr", id: "b1").map({ FileManager.default.fileExists(atPath: $0.path) }) == true,
              Store.fileURL(root: root, source: "cratarr", id: "n1").map({ FileManager.default.fileExists(atPath: $0.path) }) == true else {
            XCTFail("remove(account:) touched the wrong files"); return
        }
    }

    /// `download-remove` with `all: true` takes every job and file, whoever holds them.
    func testRemoveAllTakesEveryJobAndFile() {
        guard let root = makeTempDir("removeall"), let base = URL(string: "http://127.0.0.1:1/") else {
            XCTFail("could not build fixtures"); return
        }
        let manager = DownloadManager(storeRoot: root, transport: NoTransport())
        for id in ["a1", "b1"] {
            guard manager.enqueue(source: "cratarr", id: id, serverBase: base, account: "@alice") != nil,
                  seedFile(root, source: "cratarr", id: id, bytes: 16) else {
                XCTFail("could not seed cratarr/\(id)"); return
            }
        }
        let removed = manager.removeAll()
        guard Set(removed) == ["cratarr/a1", "cratarr/b1"] else {
            XCTFail("removeAll took \(removed)"); return
        }
        guard manager.snapshot().isEmpty else {
            XCTFail("removeAll left \(manager.snapshot().count) jobs"); return
        }
        for id in ["a1", "b1"] {
            guard Store.fileURL(root: root, source: "cratarr", id: id).map({ !FileManager.default.fileExists(atPath: $0.path) }) == true else {
                XCTFail("removeAll left the file of cratarr/\(id)"); return
            }
        }
    }

    /// The page sends the bare name it displayed (SyncPart.svelte:49/:90) — the handler must
    /// normalize it to the store's key form before removing, the way Android's
    /// `Who.keyOf` does (MainActivity.kt:556). `""` is nobody's key.
    func testAccountDownloadsRemoveTakesTheBareNamesJobsAndTheEmptyStringTakesNobodys() async {
        guard let root = makeTempDir("baremove"), let base = URL(string: "http://127.0.0.1:1/") else {
            XCTFail("could not build fixtures"); return
        }
        let surface = DownloadsSurface(manager: DownloadManager(storeRoot: root, transport: NoTransport()),
                                       serverBase: base, identity: SessionIdentity(fixedWho: "@alice"))
        for (id, account) in [("a1", "@alice"), ("b1", "@bob"), ("n1", "-")] {
            guard surface.manager.enqueue(source: "cratarr", id: id, serverBase: surface.serverBase,
                                          account: account) != nil,
                  seedFile(root, source: "cratarr", id: id, bytes: 16) else {
                XCTFail("could not seed cratarr/\(id)"); return
            }
        }
        await surface.accountRemove(body: "{\"type\":\"account-downloads-remove\",\"account\":\"alice\"}",
                                    in: BridgeContext(webView: nil, player: nil))
        let left = Set(surface.manager.snapshot().map(\.key))
        guard left == ["cratarr/b1", "cratarr/n1"] else {
            XCTFail("the bare name alice did not take exactly alice's jobs: left \(left)"); return
        }
        await surface.accountRemove(body: "{\"type\":\"account-downloads-remove\",\"account\":\"\"}",
                                    in: BridgeContext(webView: nil, player: nil))
        let after = Set(surface.manager.snapshot().map(\.key))
        guard after == ["cratarr/b1"] else {
            XCTFail("the empty string did not take nobody's jobs: left \(after)"); return
        }
    }

    // MARK: - KPT-1/9: the answer, its percent and whose it is

    /// Percent comes from a response total only when one named it; `who` keeps the other
    /// accounts' tracks out.
    func testReportCarriesPercentOnlyWhenATotalNamedItAndScopesToWho() async {
        guard let root = makeTempDir("percent"), let base = URL(string: "http://127.0.0.1:1/") else {
            XCTFail("could not build fixtures"); return
        }
        // j1: a 206 that names a total of 100 but delivered 50 — percent 50, still waiting.
        // j2: a 200 with no Content-Length — no total, so no percent.
        struct Plan { let head: DownloadResponseHead; let body: Data? }
        let plans: [String: Plan] = [
            "cratarr/p1": Plan(head: DownloadResponseHead(statusCode: 206, etag: nil,
                                                  contentRange: "bytes 0-49/100",
                                                  contentLength: 50),
                       body: Data(repeating: 1, count: 50)),
            "cratarr/p2": Plan(head: DownloadResponseHead(statusCode: 200, etag: nil,
                                                  contentRange: nil, contentLength: nil),
                       body: Data(repeating: 2, count: 10)),
        ]
        final class PlannedTransport: DownloadTransporting, @unchecked Sendable {
            let plans: [String: Plan]
            init(plans: [String: Plan]) { self.plans = plans }
            func run(_ request: URLRequest,
                     onHead: @escaping @Sendable (DownloadResponseHead) throws -> Void,
                     onBodyFile: @escaping @Sendable (URL) throws -> Void) async throws {
                let token = request.url?.pathComponents.suffix(2).joined(separator: "/") ?? ""
                guard let plan = plans[token] else { throw URLError(.unsupportedURL) }
                try onHead(plan.head)
                if let body = plan.body {
                    let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
                    guard (try? body.write(to: url)) != nil else { throw URLError(.cannotCreateFile) }
                    try onBodyFile(url)
                    try? FileManager.default.removeItem(at: url)
                }
            }
        }
        let manager = DownloadManager(storeRoot: root,
                                      transport: PlannedTransport(plans: plans))
        manager.enqueue(source: "cratarr", id: "p1", serverBase: base, account: "@alice")
        // j2 is another account's, so `who` is what keeps it off alice's page.
        manager.enqueue(source: "cratarr", id: "p2", serverBase: base, account: "@bob")
        manager.start()
        await manager.waitUntilIdle()
        let jobs = manager.snapshot()
        guard jobs.count == 2 else {
            XCTFail("expected two jobs, got \(jobs.count)"); return
        }
        guard let j1 = jobs.first(where: { $0.key == "cratarr/p1" }),
              j1.totalBytes == 100, j1.bytesOnDisk == 50 else {
            XCTFail("p1 did not record the response total: \(jobs)"); return
        }
        guard let j2 = jobs.first(where: { $0.key == "cratarr/p2" }), j2.totalBytes == nil else {
            XCTFail("p2 invented a total: \(jobs)"); return
        }

        // The page's message: alice's tracks only, the percent only where a total named it.
        let message = DownloadsReport.message(jobs: jobs, who: "@alice")
        guard (try? JSONSerialization.data(withJSONObject: message)) != nil else {
            XCTFail("the report is not valid JSON: \(message)"); return
        }
        guard (message["type"] as? String) == "downloads" else {
            XCTFail("the report's type is \(String(describing: message["type"]))"); return
        }
        guard (message["who"] as? String) == "@alice" else {
            XCTFail("the report's who is \(String(describing: message["who"]))"); return
        }
        guard let tracks = message["tracks"] as? [[String: Any]], tracks.count == 1 else {
            XCTFail("the report carries \((message["tracks"] as? [[String: Any]])?.count ?? -1) tracks for @alice, expected 1"); return
        }
        let track = tracks[0]
        guard (track["id"] as? String) == "p1", (track["source"] as? String) == "cratarr",
              (track["manual"] as? Bool) == true else {
            XCTFail("the track lost its identity or manual mark: \(track)"); return
        }
        guard let download = track["download"] as? [String: Any],
              (download["id"] as? String) == "cratarr/p1",
              (download["state"] as? String) == "waiting",
              (download["bytes"] as? Int64) == 50 || (download["bytes"] as? Int) == 50,
              (download["percent"] as? Double) == 50 else {
            XCTFail("the download object is wrong: \(String(describing: track["download"]))"); return
        }
        // 60 bytes on disk, and nobody's jobs belong to nobody's page.
        let nobody = DownloadsReport.message(jobs: jobs, who: "-")
        guard (nobody["tracks"] as? [[String: Any]] ?? []).isEmpty,
              (nobody["bytes"] as? Int) == 0 || (nobody["bytes"] as? Int64) == 0 else {
            XCTFail("nobody's page must not see alice's tracks: \(nobody)"); return
        }
    }

    /// A done job reports as `done`, with the track facts the page described at `download`.
    func testDoneJobReportsItsTrackFactsAndState() async {
        guard let surface = fixedSurface(who: "@alice", dir: "done") else { return }
        guard surface.manager.enqueue(source: "cratarr", id: "t1", serverBase: surface.serverBase,
                                      account: "@alice", name: "Song", artist: "The A",
                                      album: "The L", albumId: "l-1") != nil else {
            XCTFail("enqueue refused"); return
        }
        // Mark it done the way a finished transfer would, without a server.
        let finished = surface.manager.markDone(key: "cratarr/t1", bytes: 4096, total: 4096)
        guard finished else {
            XCTFail("markDone refused a live key"); return
        }
        let message = DownloadsReport.message(jobs: surface.manager.snapshot(), who: "@alice")
        guard let tracks = message["tracks"] as? [[String: Any]], tracks.count == 1 else {
            XCTFail("expected alice's one track, got \(message)"); return
        }
        let track = tracks[0]
        guard (track["name"] as? String) == "Song", (track["artist"] as? String) == "The A",
              (track["album"] as? String) == "The L", (track["album_id"] as? String) == "l-1" else {
            XCTFail("the track facts did not survive to the page: \(track)"); return
        }
        guard let download = track["download"] as? [String: Any],
              (download["state"] as? String) == "done",
              (download["bytes"] as? Int) == 4096 || (download["bytes"] as? Int64) == 4096,
              (download["percent"] as? Double) == 100 else {
            XCTFail("a done track must report done at 100: \(String(describing: track["download"]))"); return
        }
        guard (message["bytes"] as? Int) == 4096 || (message["bytes"] as? Int64) == 4096 else {
            XCTFail("the report's bytes are \(String(describing: message["bytes"]))"); return
        }
    }

    // MARK: - the page's round trip (real WKWebView, real deliver path)

    /// The ask is answered through `__cratarrDeliver` — the same path the `hello` reply uses.
    func testDownloadsAskIsAnsweredOnThePage() {
        guard let surface = fixedSurface(who: "@alice", dir: "ask") else { return }
        let html = """
        <!doctype html><html><body><script>
        window.__reply = null;
        CratarrApp.onmessage = function (m) {
          if (m.data.indexOf('"downloads"') !== -1) { window.__reply = m.data; }
        };
        CratarrApp.postMessage('{"type":"downloads"}');
        </script></body></html>
        """
        guard let rig = PageRig(page: html, downloads: surface) else {
            XCTFail("could not start the page rig"); return
        }
        defer { rig.tearDown() }
        guard rig.waitLoaded() else {
            XCTFail("the page never loaded"); return
        }
        guard let reply = rig.waitForReply(containing: "\"downloads\"") else {
            XCTFail("the page never received the downloads answer"); return
        }
        guard let data = reply.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              (object["type"] as? String) == "downloads",
              let tracks = object["tracks"] as? [[String: Any]],
              (object["who"] as? String) == "@alice" else {
            XCTFail("the answer is not the page's downloads shape: \(reply)"); return
        }
        guard tracks.isEmpty else {
            XCTFail("an empty manager must answer an empty list, got \(tracks)"); return
        }
    }

    /// `download-remove` with `all` is applied and the answer re-emitted, so the page's list
    /// moves without asking again.
    func testDownloadRemoveAllIsAppliedAndReported() {
        guard let surface = fixedSurface(who: "@alice", dir: "remove") else { return }
        guard surface.manager.enqueue(source: "cratarr", id: "t1", serverBase: surface.serverBase,
                                      account: "@alice") != nil else {
            XCTFail("could not seed the job"); return
        }
        let html = """
        <!doctype html><html><body><script>
        window.__reply = null;
        CratarrApp.onmessage = function (m) {
          if (m.data.indexOf('"downloads"') !== -1) { window.__reply = m.data; }
        };
        CratarrApp.postMessage('{"type":"download-remove","all":true}');
        </script></body></html>
        """
        guard let rig = PageRig(page: html, downloads: surface) else {
            XCTFail("could not start the page rig"); return
        }
        defer { rig.tearDown() }
        guard rig.waitLoaded() else {
            XCTFail("the page never loaded"); return
        }
        guard let reply = rig.waitForReply(containing: "\"downloads\"") else {
            XCTFail("no downloads report followed the remove"); return
        }
        guard surface.manager.snapshot().isEmpty else {
            XCTFail("the remove-all left \(surface.manager.snapshot().count) jobs"); return
        }
        guard let data = reply.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let tracks = object["tracks"] as? [[String: Any]], tracks.isEmpty else {
            XCTFail("the re-emitted report still carries tracks: \(reply)"); return
        }
    }

    // MARK: - the page rig (BridgeTests' LoopbackServer shape, local to this file)

    /// The message handler a rig registers when the test owns the surface: the downloads kinds
    /// are answered with the injected context, everything else is forwarded to the real bridge —
    /// the same dispatch `CratarrBridge` does, but no `DownloadsSurface.shared` is built or read.
    @MainActor
    private final class InjectedDownloads: NSObject, WKScriptMessageHandler {
        private let bridge: CratarrBridge
        private let downloads: DownloadsSurface

        init(bridge: CratarrBridge, downloads: DownloadsSurface) {
            self.bridge = bridge
            self.downloads = downloads
        }

        func userContentController(_ userContentController: WKUserContentController,
                                   didReceive message: WKScriptMessage) {
            guard let body = message.body as? String,
                  let data = body.data(using: .utf8),
                  let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
                  let kind = object["type"] as? String else { return }
            let context = BridgeContext(webView: message.webView, player: nil, downloads: downloads)
            switch kind {
            case DownloadsKind.kind: DownloadsKind().handle(body, in: context)
            case DownloadKind.kind: DownloadKind().handle(body, in: context)
            case DownloadRemoveKind.kind: DownloadRemoveKind().handle(body, in: context)
            case AccountDownloadsRemoveKind.kind: AccountDownloadsRemoveKind().handle(body, in: context)
            default: bridge.userContentController(userContentController, didReceive: message)
            }
        }
    }

    @MainActor
    private final class PageRig {
        let webView: WKWebView
        private let server: LoopbackServer
        private let bridge: CratarrBridge
        private let loaded = XCTestExpectation(description: "page loaded")
        private var didLoad = false

        init?(page html: String, downloads: DownloadsSurface? = nil) {
            guard let server = LoopbackServer.make(html: html) else { return nil }
            self.server = server
            server.start()
            var attempts = 0
            while server.port == 0 && attempts < 40 {
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
                attempts += 1
            }
            guard server.port != 0, let pageURL = URL(string: "http://127.0.0.1:\(server.port)/") else {
                server.stop(); return nil
            }
            bridge = CratarrBridge(server: pageURL)
            let configuration = WKWebViewConfiguration()
            configuration.userContentController.addUserScript(CratarrBridge.userScript(server: pageURL))
            // A surface the rig owns is injected the way the app would wire it: the downloads
            // kinds are dispatched with a context carrying it, so `.shared` (the machine's real
            // identity) is never touched by a test. Every other kind goes to the real bridge.
            if let downloads {
                configuration.userContentController.add(
                    InjectedDownloads(bridge: bridge, downloads: downloads),
                    name: CratarrBridge.handlerName)
            } else {
                configuration.userContentController.add(bridge, name: CratarrBridge.handlerName)
            }
            webView = WKWebView(frame: CGRect(x: 0, y: 0, width: 320, height: 480),
                                configuration: configuration)
            webView.load(URLRequest(url: pageURL))
        }

        func waitLoaded() -> Bool {
            for _ in 0..<60 {
                if read("document.readyState") == "complete" { didLoad = true; return true }
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
            }
            return false
        }

        func waitForReply(containing needle: String) -> String? {
            for _ in 0..<60 {
                if let reply = read("window.__reply"), reply.contains(needle) { return reply }
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
            }
            return read("window.__reply")
        }

        private func read(_ script: String) -> String? {
            var value: String?
            let done = XCTestExpectation(description: "read \(script)")
            webView.evaluateJavaScript(script) { result, _ in
                value = result as? String
                done.fulfill()
            }
            XCTWaiter().wait(for: [done], timeout: 2)
            return value
        }

        func tearDown() {
            webView.stopLoading()
            server.stop()
        }

        private final class LoopbackServer: @unchecked Sendable {
            private let listener: NWListener
            private let queue = DispatchQueue(label: "cratarr.tests.kinds.loopback")
            private(set) var port: UInt16 = 0

            private init(listener: NWListener) { self.listener = listener }

            static func make(html: String) -> LoopbackServer? {
                guard let listener = try? NWListener(using: NWParameters.tcp) else { return nil }
                let server = LoopbackServer(listener: listener)
                listener.newConnectionHandler = { connection in server.serve(connection: connection, html: html) }
                listener.stateUpdateHandler = { [weak server] state in
                    if case .ready = state { server?.port = listener.port?.rawValue ?? 0 }
                }
                return server
            }

            func start() { listener.start(queue: queue) }
            func stop() { listener.cancel() }

            private func serve(connection: NWConnection, html: String) {
                connection.start(queue: queue)
                connection.receive(minimumIncompleteLength: 1, maximumLength: 65536) { _, _, _, error in
                    if error == nil {
                        let body = Data(html.utf8)
                        let head = Data(("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n" +
                                         "Content-Length: \(body.count)\r\nConnection: close\r\n\r\n").utf8)
                        connection.send(content: head + body, completion: .contentProcessed { _ in
                            connection.cancel()
                        })
                    } else {
                        connection.cancel()
                    }
                }
            }
        }
    }
}
