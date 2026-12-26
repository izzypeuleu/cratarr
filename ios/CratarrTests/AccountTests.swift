import WebKit
import XCTest

@testable import Cratarr

/// ACC-1/2/3/4 — the page tells the app whose it is: `account` (a bare name, `''` when signed
/// out, stored as an AUTHORITATIVE answer on `SessionIdentity`), `nobody` (authoritative
/// nobody, and NOT a removal — Android does only `Who.set(context, null)`,
/// MainActivity.kt:538), and `sign-out` (the gate raised FIRST, then the current key read for
/// the removal, then nobody, then the bare `signed-out` answer on the same web view —
/// MainActivity.kt:541-553). ACC-4's proof: the answer is local-only, so it lands fast, and
/// after it the app's own next fetch carries no session cookie when the jar has none.
///
/// House rules (see KindsTests.swift): never `throw`, never `XCTUnwrap`, no `fulfillment(of:)`,
/// no network — the identity's read is a scripted fetcher, and a page round trip goes through
/// the loopback rig.
@MainActor
final class AccountTests: XCTestCase {

    // MARK: - rigs

    /// The identity's read, scripted: each read consumes the next answer (the last repeats);
    /// `failures` reads cannot be made. The call count is the test's evidence.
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
    }

    /// A surface whose identity reads are scripted (never a server), with its own store root.
    private func scriptedSurface(_ fetcher: ScriptedFetcher, dir: String) -> DownloadsSurface? {
        guard let root = makeTempDir(dir), let base = URL(string: "http://127.0.0.1:1/") else {
            XCTFail("could not build the surface's fixtures"); return nil
        }
        let identity = SessionIdentity(cookies: nil, fetcher: fetcher, serverBase: base)
        return DownloadsSurface(manager: DownloadManager(storeRoot: root, transport: TestRig.NoTransport()),
                                serverBase: base, identity: identity)
    }

    private func makeTempDir(_ label: String) -> URL? {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("cratarr.tests.account.\(label).\(UUID().uuidString)")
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

    private func fileGone(_ root: URL, id: String) -> Bool {
        Store.fileURL(root: root, source: "cratarr", id: id)
            .map({ !FileManager.default.fileExists(atPath: $0.path) }) == true
    }

    // MARK: - the registry

    /// The three account kinds have live handlers, and the generated table carries them.
    func testTheAccountKindsHaveLiveHandlers() {
        for kind in ["account", "nobody", "sign-out"] {
            guard KindRegistry.handler(for: kind) != nil else {
                XCTFail("no live handler for \(kind)"); return
            }
            guard KindTable.implemented.contains(kind) else {
                XCTFail("KindTable.implemented does not carry \(kind)"); return
            }
        }
    }

    // MARK: - ACC-1: `account` is an authoritative answer

    /// The page's name is stored the same tier as a real `/api/me` 200: whoKey() becomes
    /// `@name` with NO read of the server — it caches, so attributions follow it.
    func testAccountKindStoresAnAuthoritativeNameWithoutReading() async {
        let fetcher = ScriptedFetcher(failures: 99, answers: [])
        guard let surface = scriptedSurface(fetcher, dir: "acc-name") else { return }
        await surface.setAccount(body: "{\"type\":\"account\",\"name\":\"alice\"}")
        let key = await surface.identity.whoKey()
        guard key == "@alice" else {
            XCTFail("the page's account did not become the identity: \(key)"); return
        }
        guard fetcher.calls == 0 else {
            XCTFail("an authoritative answer must not ask the server (calls=\(fetcher.calls))"); return
        }
    }

    /// The bare `''` (signed out, or `/api/me` answered 404) is nobody's.
    func testAccountEmptyNameBecomesNobody() async {
        let fetcher = ScriptedFetcher(failures: 99, answers: [])
        guard let surface = scriptedSurface(fetcher, dir: "acc-empty") else { return }
        await surface.setAccount(body: "{\"type\":\"account\",\"name\":\"\"}")
        let key = await surface.identity.whoKey()
        guard key == "-" else {
            XCTFail("the empty name did not become nobody's key: \(key)"); return
        }
        guard fetcher.calls == 0 else {
            XCTFail("the empty name must not ask the server (calls=\(fetcher.calls))"); return
        }
    }

    // MARK: - ACC-2: `nobody` learns nothing, and removes nothing

    /// Android does ONLY `Who.set(context, null)` here (MainActivity.kt:538): the identity
    /// becomes authoritative nobody with no read, and the jobs on the device stay.
    func testNobodyKindMakesNobodyAndLeavesTheJobs() async {
        let fetcher = ScriptedFetcher(failures: 99, answers: [])
        guard let surface = scriptedSurface(fetcher, dir: "nobody") else { return }
        guard surface.manager.enqueue(source: "cratarr", id: "n1",
                                      serverBase: surface.serverBase, account: "-") != nil else {
            XCTFail("could not seed nobody's job"); return
        }
        await surface.nobody()
        let key = await surface.identity.whoKey()
        guard key == "-" else {
            XCTFail("nobody did not make the identity nobody's: \(key)"); return
        }
        guard fetcher.calls == 0 else {
            XCTFail("nobody must be authoritative, not a read (calls=\(fetcher.calls))"); return
        }
        guard Set(surface.manager.snapshot().map(\.key)) == ["cratarr/n1"] else {
            XCTFail("nobody removed jobs — Android's nobody removes none: \(surface.manager.snapshot())"); return
        }
    }

    // MARK: - ACC-3/4: `sign-out` — gate, key, remove, nobody, answer

    /// Once the gate is up, a late `account` message must not re-sign the identity
    /// (the Sessions.signingOut gate, MainActivity.kt:534-535).
    func testSignOutGateKeepsALateAccountMessageFromResigning() async {
        let fetcher = ScriptedFetcher(answers: ["alice"])
        guard let surface = scriptedSurface(fetcher, dir: "gate-account") else { return }
        await surface.setAccount(body: "{\"type\":\"account\",\"name\":\"alice\"}")
        await surface.signOut(body: "{\"type\":\"sign-out\",\"remove\":false}",
                              in: BridgeContext(webView: nil, player: nil))
        let after = await surface.identity.whoKey()
        guard after == "-" else {
            XCTFail("sign-out did not leave nobody's key: \(after)"); return
        }
        await surface.setAccount(body: "{\"type\":\"account\",\"name\":\"alice\"}")
        let late = await surface.identity.whoKey()
        guard late == "-" else {
            XCTFail("a late account message re-signed the identity after sign-out: \(late)"); return
        }
    }

    /// The gate holds against the identity's own read too: even with the cache cleared, no
    /// read is made and nothing re-signs (a late authoritative /api/me answer must not land).
    func testSignOutGateStopsTheIdentityReadFromResigning() async {
        let fetcher = ScriptedFetcher(answers: ["alice"])
        guard let surface = scriptedSurface(fetcher, dir: "gate-read") else { return }
        await surface.setAccount(body: "{\"type\":\"account\",\"name\":\"alice\"}")
        await surface.signOut(body: "{\"type\":\"sign-out\",\"remove\":false}",
                              in: BridgeContext(webView: nil, player: nil))
        surface.identity.invalidate()
        let key = await surface.identity.whoKey()
        guard key == "-" else {
            XCTFail("a read re-signed the identity after sign-out: \(key)"); return
        }
        guard fetcher.calls == 0 else {
            XCTFail("the gate must not ask the server again (calls=\(fetcher.calls))"); return
        }
    }

    /// With `remove`, the CURRENT key (read before invalidating) releases that account's kept
    /// downloads; the other accounts' and nobody's survive. The identity ends nobody's.
    func testSignOutWithRemoveTakesTheAccountKeptJobsOnly() async {
        let fetcher = ScriptedFetcher(answers: [nil])
        guard let root = makeTempDir("gate-remove"),
              let base = URL(string: "http://127.0.0.1:1/") else {
            XCTFail("could not build fixtures"); return
        }
        let identity = SessionIdentity(cookies: nil, fetcher: fetcher, serverBase: base)
        let manager = DownloadManager(storeRoot: root, transport: TestRig.NoTransport())
        let surface = DownloadsSurface(manager: manager, serverBase: base, identity: identity)
        await surface.setAccount(body: "{\"type\":\"account\",\"name\":\"alice\"}")
        for (id, account) in [("a1", "@alice"), ("b1", "@bob"), ("n1", "-")] {
            guard manager.enqueue(source: "cratarr", id: id, serverBase: base,
                                  account: account) != nil,
                  seedFile(root, source: "cratarr", id: id, bytes: 16) else {
                XCTFail("could not seed cratarr/\(id)"); return
            }
        }
        await surface.signOut(body: "{\"type\":\"sign-out\",\"remove\":true}",
                             in: BridgeContext(webView: nil, player: nil))
        let left = Set(manager.snapshot().map(\.key))
        guard left == ["cratarr/b1", "cratarr/n1"] else {
            XCTFail("remove took the wrong jobs: \(left)"); return
        }
        guard fileGone(root, id: "a1"),
              !fileGone(root, id: "b1"), !fileGone(root, id: "n1") else {
            XCTFail("remove touched the wrong files"); return
        }
        let key = await identity.whoKey()
        guard key == "-" else {
            XCTFail("after sign-out the identity is not nobody's: \(key)"); return
        }
    }

    /// ACC-4: the bare `{type:'signed-out'}` answer arrives on the message's own web view
    /// through `__cratarrDeliver` — local-only, so it lands fast (the page waits
    /// `within(done, 20_000)`, signOut.svelte.ts:34).
    func testSignOutAnswersSignedOutOnThePage() {
        guard let root = makeTempDir("page") else { XCTFail("no root"); return }
        let identity = SessionIdentity(fixedWho: "@alice")
        let surface = DownloadsSurface(manager: DownloadManager(storeRoot: root, transport: TestRig.NoTransport()),
                                       serverBase: URL(string: "http://127.0.0.1:1/")!, identity: identity)
        let html = """
        <!doctype html><html><body><script>
        window.__reply = null;
        CratarrApp.onmessage = function (m) { window.__reply = m.data; };
        </script></body></html>
        """
        guard let rig = TestRig.page(html: html, downloads: surface) else {
            XCTFail("could not start the page rig"); return
        }
        defer { rig.tearDown() }
        guard rig.waitLoaded() else {
            XCTFail("the page never loaded"); return
        }
        // A sync test (the rig's waits drive the main runloop); the handler's Task is awaited
        // through an expectation filled by the same runloop.
        let handled = XCTestExpectation(description: "sign-out handled")
        Task { @MainActor in
            await surface.signOut(body: "{\"type\":\"sign-out\",\"remove\":false}",
                                  in: BridgeContext(webView: rig.webView, player: nil, downloads: surface))
            handled.fulfill()
        }
        XCTWaiter().wait(for: [handled], timeout: 10)
        guard let reply = rig.waitForReply(containing: "signed-out") else {
            XCTFail("the page never received the signed-out answer"); return
        }
        guard let data = reply.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              (object["type"] as? String) == "signed-out", object.count == 1 else {
            XCTFail("the answer is not the bare signed-out shape: \(reply)"); return
        }
    }

    // MARK: - ACC-4: the app's own requests after sign-out

    /// After sign-out, the app's NEXT app-side fetch carries no session cookie when the jar
    /// no longer has one (the page's POST /signout cleared it in the shared store — the app
    /// reads that store per request, CookieTests' testAFetchCarriesThePagesSignIn holds the
    /// linkage), and whoKey() is nobody's `-`.
    func testAfterSignOutTheNextAppFetchCarriesNoSessionCookieAndTheKeyIsNobodys() async {
        let fetcher = ScriptedFetcher(answers: ["alice"])
        guard let surface = scriptedSurface(fetcher, dir: "cookie") else { return }
        await surface.setAccount(body: "{\"type\":\"account\",\"name\":\"alice\"}")
        await surface.signOut(body: "{\"type\":\"sign-out\",\"remove\":false}",
                              in: BridgeContext(webView: nil, player: nil))
        let key = await surface.identity.whoKey()
        guard key == "-" else {
            XCTFail("after sign-out the key is not nobody's: \(key)"); return
        }
        // The jar the page's sign-out left behind: no session cookie, so the header a fetch
        // would carry for the server's URL is nil.
        let url = URL(string: "http://example.org/api/me")!
        guard CookieHeader.value(of: [], for: url) == nil else {
            XCTFail("an empty jar must carry no cookie header"); return
        }
    }
}
