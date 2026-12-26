import Network
import WebKit
import XCTest

@testable import Cratarr

/// KPT-2/3/4/5/10 — the kept surface: the `kept` answer carrying every field the page's
/// handler names, `kept-set` keeping and dropping with the session's identity, `kept-sync`
/// held back by its rules (Wi-Fi, charging, connection) and refused by its budget with a
/// reason the page can show, an unreadable list SAID rather than shown as `syncing`, and a
/// fresh report after every change.
///
/// House rules are `KindsTests.swift`'s: never `throw` and never `XCTUnwrap`; never
/// `await fulfillment(of:)` — the web-view round trip polls the parked reply on the main
/// queue with a runloop wait; no network (the queue's transport is a fake that serves
/// nothing, the identity is fixed, and the schedule's weather is injected).
@MainActor
final class KeptTests: XCTestCase {

    // MARK: - rigs

    /// A transport for tests that never start a transfer: any attempt fails loudly instead of
    /// touching a network.
    private final class NoTransport: DownloadTransporting, @unchecked Sendable {
        func run(_ request: URLRequest,
                 onHead: @escaping @Sendable (DownloadResponseHead) throws -> Void,
                 onBodyFile: @escaping @Sendable (URL) throws -> Void) async throws {
            throw URLError(.unsupportedURL)
        }
    }

    /// The weather, fixed. The schedule's rules are judged against exactly this.
    private func surface(who: String?, dir: String,
                         env: any KeptEnvironment = FixedKeptEnvironment()) -> (KeptSurface, URL, DownloadManager)? {
        guard let root = makeTempDir(dir), let base = URL(string: "http://127.0.0.1:1/") else {
            XCTFail("could not build the surface's fixtures"); return nil
        }
        let manager = DownloadManager(storeRoot: root, transport: NoTransport())
        let identity = SessionIdentity(fixedWho: who)
        let downloads = DownloadsSurface(manager: manager, serverBase: base, identity: identity)
        let kept = KeptSurface(store: KeptStore(storeRoot: root), manager: manager,
                               serverBase: base, identity: identity,
                               environment: env, downloads: downloads)
        return (kept, root, manager)
    }

    private func makeTempDir(_ label: String) -> URL? {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("cratarr.tests.kept.\(label).\(UUID().uuidString)")
        guard (try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)) != nil else {
            return nil
        }
        return dir
    }

    // MARK: - the registry

    /// All four kept kinds have live handlers, and the generated table carries them.
    func testTheKeptKindsHaveLiveHandlers() {
        for kind in ["kept", "kept-set", "kept-sync", "kept-start-again"] {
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

    // MARK: - KPT-2: the answer carries every field the page reads

    /// The page's handler names every field of the answer (kept.svelte.ts:125-134); one
    /// missing is a field the page reads as a default and shows as a fact.
    func testKeptAnswerCarriesAllEightFields() {
        guard let (surface, root, manager) = surface(who: "@alice", dir: "fields") else { return }
        guard surface.store.set(kind: "album", source: "cratarr", id: "al-1",
                                name: "The Album", on: true, account: "@alice") else {
            XCTFail("the store refused a well-formed keep"); return
        }
        // Alice's job, another account's job, and a job enqueued signed-out: the shares are
        // the page's words — the bare name, `here` marking the session's own, and nobody's
        // job holding no share at all (Android Kept.kt:606-607).
        guard manager.enqueue(source: "cratarr", id: "al-1", serverBase: surface.serverBase,
                              account: "@alice", name: "The Album") != nil,
              manager.markDone(key: "cratarr/al-1", bytes: 4096, total: 4096),
              manager.enqueue(source: "cratarr", id: "al-2", serverBase: surface.serverBase,
                              account: "@bob") != nil,
              manager.markDone(key: "cratarr/al-2", bytes: 2048, total: 2048),
              manager.enqueue(source: "cratarr", id: "al-3", serverBase: surface.serverBase,
                              account: "-") != nil,
              manager.markDone(key: "cratarr/al-3", bytes: 512, total: 512) else {
            XCTFail("could not seed the items' jobs"); return
        }
        let message = KeptReport.message(store: surface.store, jobs: manager.snapshot(),
                                         who: "@alice", running: false, current: nil,
                                         waiting: nil)
        guard let data = try? JSONSerialization.data(withJSONObject: message) else {
            XCTFail("the report is not valid JSON: \(message)"); return
        }
        guard let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            XCTFail("the report is not an object"); return
        }
        for field in ["items", "used", "budget", "accounts", "waiting", "current", "running", "unreadable"] {
            guard object.keys.contains(field) else {
                XCTFail("the answer is missing \(field): the page reads it as a default"); return
            }
        }
        guard let items = object["items"] as? [[String: Any]], items.count == 1 else {
            XCTFail("the answer carries \((object["items"] as? [[String: Any]])?.count ?? -1) items, expected 1"); return
        }
        let item = items[0]
        for field in ["key", "kind", "source", "id", "name", "since", "total", "done",
                      "failed", "over_budget", "bytes", "state", "error"] {
            guard item.keys.contains(field) else {
                XCTFail("the kept item is missing \(field): \(item)"); return
            }
        }
        guard (item["key"] as? String) == "album:cratarr/al-1",
              (item["kind"] as? String) == "album",
              (item["source"] as? String) == "cratarr",
              (item["id"] as? String) == "al-1",
              (item["name"] as? String) == "The Album",
              (item["state"] as? String) == "done",
              (item["done"] as? Int) == 1,
              (item["total"] as? Int) == 1 else {
            XCTFail("the kept item lost its identity or its counts: \(item)"); return
        }
        guard (object["used"] as? Int) == 6656 || (object["used"] as? Int64) == 6656,
              (object["budget"] as? NSNull) != nil,
              (object["running"] as? Bool) == false,
              (object["unreadable"] as? Bool) == false else {
            XCTFail("the answer's scalar fields are wrong: \(object)"); return
        }
        // The page's words: the bare name (SyncPart.svelte:49 shows the string raw), `here`
        // marking the session's own share, and no `-` entry (Android Kept.kt:606-607).
        guard let accounts = object["accounts"] as? [[String: Any]], accounts.count == 2,
              (accounts[0]["account"] as? String) == "alice",
              (accounts[0]["here"] as? Bool) == true,
              (accounts[0]["bytes"] as? Int) == 4096 || (accounts[0]["bytes"] as? Int64) == 4096,
              (accounts[1]["account"] as? String) == "bob",
              (accounts[1]["here"] as? Bool) == false,
              (accounts[1]["bytes"] as? Int) == 2048 || (accounts[1]["bytes"] as? Int64) == 2048 else {
            XCTFail("the answer's account shares are wrong: \(String(describing: object["accounts"]))"); return
        }
        guard (object["waiting"] as? NSNull) != nil, (object["current"] as? NSNull) != nil else {
            XCTFail("nothing held and nothing syncing: waiting and current must be null"); return
        }
    }

    /// Signed out, the answer carries NO account shares at all — Android skips the whole
    /// array when the page's who is NONE (Kept.kt:605), and the web shows nothing to strip.
    func testNobodyPageCarriesNoAccountShares() {
        guard let (surface, _, manager) = surface(who: "-", dir: "nobody") else { return }
        guard manager.enqueue(source: "cratarr", id: "al-4", serverBase: surface.serverBase,
                              account: "-") != nil,
              manager.markDone(key: "cratarr/al-4", bytes: 512, total: 512) else {
            XCTFail("could not seed the nobody job"); return
        }
        let message = KeptReport.message(store: surface.store, jobs: manager.snapshot(),
                                         who: "-", running: false, current: nil, waiting: nil)
        guard let accounts = message["accounts"] as? [[String: Any]], accounts.isEmpty else {
            XCTFail("a nobody page must carry no account shares: \(String(describing: message["accounts"]))"); return
        }
    }

    // MARK: - KPT-3: keep and drop, attributed with the session identity

    func testKeptSetKeepsAndDropsAttributedToTheSessionIdentity() async {
        guard let (surface, _, manager) = surface(who: "@alice", dir: "set") else { return }
        // The page's message, as setKept sends it.
        let on = "{\"type\":\"kept-set\",\"kind\":\"playlist\",\"source\":\"cratarr\",\"id\":\"pl-7\",\"name\":\"The List\",\"on\":true}"
        await surface.set(body: on, in: BridgeContext(webView: nil, player: nil))
        guard let entry = surface.store.entries().first, entry.key == "playlist:cratarr/pl-7" else {
            XCTFail("the keep did not land in the store: \(surface.store.entries())"); return
        }
        guard entry.account == "@alice", entry.name == "The List" else {
            XCTFail("the entry lost the identity or the name: \(entry)"); return
        }
        guard let job = manager.snapshot().first(where: { $0.key == "cratarr/pl-7" }),
              job.account == "@alice", job.name == "The List" else {
            XCTFail("the keep did not enqueue the item's job with the identity"); return
        }
        // Dropping it takes the entry and its job.
        let off = "{\"type\":\"kept-set\",\"kind\":\"playlist\",\"source\":\"cratarr\",\"id\":\"pl-7\",\"name\":\"The List\",\"on\":false}"
        await surface.set(body: off, in: BridgeContext(webView: nil, player: nil))
        guard surface.store.entries().isEmpty else {
            XCTFail("the drop left the entry in the store"); return
        }
        guard manager.snapshot().isEmpty else {
            XCTFail("the drop left the job in the queue"); return
        }
    }

    /// The store refuses a keep whose source/id could escape the Store.
    func testKeptSetRefusesAnIdThatCouldEscapeTheStore() {
        guard let (surface, _, _) = surface(who: "@alice", dir: "escape") else { return }
        guard !surface.store.set(kind: "album", source: "../..", id: "x",
                                 name: "Escaped", on: true, account: "@alice") else {
            XCTFail("the store accepted a traversal source"); return
        }
        guard surface.store.entries().isEmpty else {
            XCTFail("a refused keep must leave no entry"); return
        }
    }

    // MARK: - KPT-4: the schedule's rules hold the work, and say what holds it

    func testKeptSyncWaitsOnTheRulesAndRunsWhenTheyAllow() {
        let permissive = FixedKeptEnvironment()
        let noNetwork = FixedKeptEnvironment(hasNetwork: false)
        let onCellular = FixedKeptEnvironment(isWifi: false, isExpensive: true)
        let unplugged = FixedKeptEnvironment(isCharging: false)

        // No rules in the document: nothing holds the work.
        guard KeptReport.waitingReason(wifiOnly: nil, requireCharging: nil, in: permissive) == nil,
              KeptReport.waitingReason(wifiOnly: nil, requireCharging: nil, in: onCellular) == nil,
              KeptReport.waitingReason(wifiOnly: nil, requireCharging: nil, in: unplugged) == nil else {
            XCTFail("nil rules must hold nothing back"); return
        }
        // No connection holds the work first, whatever the other rules say.
        guard KeptReport.waitingReason(wifiOnly: nil, requireCharging: nil, in: noNetwork) == "network",
              KeptReport.waitingReason(wifiOnly: true, requireCharging: true, in: noNetwork) == "network" else {
            XCTFail("no network must answer waiting network"); return
        }
        // Wi-Fi only, off Wi-Fi: held for Wi-Fi; on Wi-Fi: nothing holds it.
        guard KeptReport.waitingReason(wifiOnly: true, requireCharging: nil, in: onCellular) == "wifi",
              KeptReport.waitingReason(wifiOnly: true, requireCharging: nil, in: permissive) == nil else {
            XCTFail("wifiOnly must hold the work off Wi-Fi and only there"); return
        }
        // Charge only, unplugged: held for the charger; charging: nothing holds it.
        guard KeptReport.waitingReason(wifiOnly: nil, requireCharging: true, in: unplugged) == "charging",
              KeptReport.waitingReason(wifiOnly: nil, requireCharging: true, in: permissive) == nil else {
            XCTFail("requireCharging must hold the work off the charger and only there"); return
        }
        // The answer carries the reason the page words its toast from.
        guard let (surface, _, manager) = surface(who: "@alice", dir: "held",
                                                  env: FixedKeptEnvironment(hasNetwork: false)) else { return }
        guard surface.store.set(kind: "album", source: "cratarr", id: "al-2",
                                name: "Held", on: true, account: "@alice") else {
            XCTFail("the store refused the keep"); return
        }
        let message = KeptReport.message(store: surface.store, jobs: manager.snapshot(),
                                         who: "@alice", running: false, current: nil,
                                         waiting: KeptReport.waitingReason(
                                            wifiOnly: nil, requireCharging: nil,
                                            in: FixedKeptEnvironment(hasNetwork: false)))
        guard (message["waiting"] as? String) == "network",
              (message["running"] as? Bool) == false else {
            XCTFail("a held sync must say what holds it and run nothing: \(message)"); return
        }
    }

    // MARK: - KPT-5: an unreadable list says so; start again reads it again

    func testAnUnreadableListSaysSoAndStartAgainReadsItAgain() async {
        guard let (surface, root, manager) = surface(who: "@alice", dir: "unreadable") else { return }
        // A document that cannot decode — the queue doc's silent-empty trap, refused here.
        let corruptData = Data("[]{ not json".utf8)
        guard (try? corruptData.write(to: root.appendingPathComponent("kept.json"))) != nil else {
            XCTFail("could not write a corrupt document"); return
        }
        let fresh = KeptStore(storeRoot: root)
        guard fresh.unreadable else {
            XCTFail("a corrupt document must set unreadable, not decode to an empty list"); return
        }
        guard fresh.entries().isEmpty else {
            XCTFail("an unreadable list has nothing to keep in step with"); return
        }
        // The report says the list cannot be read, and running stays false: the page must not
        // show `syncing` while nothing runs.
        let message = KeptReport.message(store: fresh, jobs: manager.snapshot(), who: "@alice",
                                         running: false, current: nil, waiting: nil)
        guard (message["unreadable"] as? Bool) == true,
              (message["running"] as? Bool) == false else {
            XCTFail("the report must say unreadable and must not say running: \(message)"); return
        }
        // A sync asked while unreadable runs nothing, and says so.
        surface.store.startAgain() // the surface's own store is readable; re-point the test
        let corrupt = KeptStore(storeRoot: root)
        guard corrupt.unreadable else {
            XCTFail("precondition lost: the document on disk is corrupt"); return
        }
        // While unreadable, the store refuses a keep — nothing is written into a document
        // that cannot be read.
        guard !corrupt.set(kind: "album", source: "cratarr", id: "al-3",
                           name: "Blocked", on: true, account: "@alice") else {
            XCTFail("a keep was written into an unreadable list"); return
        }
        // A fresh report follows the start-again, and it clears the mark.
        let repaired = "{\"items\": [], \"budgetBytes\": 1024}"
        let repairedData = Data(repaired.utf8)
        guard (try? repairedData.write(to: root.appendingPathComponent("kept.json"))) != nil else {
            XCTFail("could not write a readable document"); return
        }
        guard corrupt.startAgain(), !corrupt.unreadable else {
            XCTFail("start-again did not read the repaired document"); return
        }
        guard (corrupt.document().budgetBytes ?? 0) == 1024 else {
            XCTFail("the re-read document lost its budget"); return
        }
        let after = KeptReport.message(store: corrupt, jobs: manager.snapshot(), who: "@alice",
                                       running: false, current: nil, waiting: nil)
        guard (after["unreadable"] as? Bool) == false else {
            XCTFail("the report still says unreadable after start-again"); return
        }
    }

    // MARK: - the gate: a budget refusal carries a reason the page can show

    func testABudgetRefusalCarriesAReasonThePageCanShow() async {
        guard let (surface, root, manager) = surface(who: "@alice", dir: "budget",
                                                     env: FixedKeptEnvironment()) else { return }
        surface.store.setBudget(100)
        // 150 bytes already on the device, and an item whose file would push past the 100.
        guard manager.enqueue(source: "cratarr", id: "full", serverBase: surface.serverBase,
                              account: "@alice") != nil,
              manager.markDone(key: "cratarr/full", bytes: 150, total: 150),
              surface.store.set(kind: "album", source: "cratarr", id: "over",
                                name: "Over", on: true, account: "@alice") else {
            XCTFail("could not seed the budget fixtures"); return
        }
        await surface.sync(in: BridgeContext(webView: nil, player: nil))
        let message = KeptReport.message(store: surface.store, jobs: manager.snapshot(),
                                         who: "@alice", running: false, current: nil,
                                         waiting: nil)
        guard (message["budget"] as? Int) == 100 || (message["budget"] as? Int64) == 100 else {
            XCTFail("the answer lost the budget: \(message)"); return
        }
        guard let items = message["items"] as? [[String: Any]],
              let refused = items.first(where: { ($0["id"] as? String) == "over" }) else {
            XCTFail("the refused item is missing from the answer: \(message)"); return
        }
        guard (refused["over_budget"] as? Int) == 1,
              (refused["state"] as? String) == "error",
              let reason = refused["error"] as? String,
              reason.contains("budget") else {
            XCTFail("a refusal must count over_budget and carry a reason: \(refused)"); return
        }
        // And the refusal did not enqueue the item's job.
        guard manager.snapshot().first(where: { $0.key == "cratarr/over" }) == nil else {
            XCTFail("a refused item must not be enqueued"); return
        }
        // The control: the budget off, nothing is refused and the item is enqueued.
        guard let freeRoot = makeTempDir("budget-free") else {
            XCTFail("could not build the control's store root"); return
        }
        let free = KeptStore(storeRoot: freeRoot)
        free.setBudget(nil)
        free.set(kind: "album", source: "cratarr", id: "fits", name: "Fits", on: true, account: "@alice")
        guard free.entries().count == 1 else {
            XCTFail("the control's keep did not land"); return
        }
        let noBudget = KeptSurface(store: free, manager: manager, serverBase: surface.serverBase,
                                   identity: SessionIdentity(fixedWho: "@alice"),
                                   environment: FixedKeptEnvironment(), downloads: surface.downloads)
        await noBudget.sync(in: BridgeContext(webView: nil, player: nil))
        let freeMessage = KeptReport.message(store: free, jobs: manager.snapshot(), who: "@alice",
                                             running: false, current: nil, waiting: nil)
        guard let freeItems = freeMessage["items"] as? [[String: Any]],
              let fits = freeItems.first(where: { ($0["id"] as? String) == "fits" }) else {
            XCTFail("nil budget must refuse nothing: \(freeMessage)"); return
        }
        guard (fits["over_budget"] as? Int) == 0,
              (fits["state"] as? String) == "waiting",
              (fits["error"] as? NSNull) != nil else {
            XCTFail("nil budget must refuse nothing: \(String(describing: fits))"); return
        }
        guard manager.snapshot().first(where: { $0.key == "cratarr/fits" }) != nil else {
            XCTFail("with no budget the item's job must be enqueued at the sync"); return
        }
    }

    // MARK: - KPT-10: a fresh report follows every change (real WKWebView, real deliver path)

    /// `kept-set` on, `kept-set` off, `kept-sync`: each answers with a `kept` report the page
    /// did not ask for; a keep also moves the downloads list, so a `downloads` report follows.
    func testAKeptReportFollowsEveryChange() {
        guard let (surface, _, manager) = surface(who: "@alice", dir: "report") else { return }
        let html = """
        <!doctype html><html><body><script>
        window.__kept = [];
        window.__downloads = 0;
        CratarrApp.onmessage = function (m) {
          if (m.data.indexOf('"kept"') !== -1) { window.__kept.push(m.data); }
          if (m.data.indexOf('"downloads"') !== -1) { window.__downloads++; }
        };
        CratarrApp.postMessage('{"type":"kept-set","kind":"album","source":"cratarr","id":"al-9","name":"The Album","on":true}');
        </script></body></html>
        """
        guard let rig = PageRig(page: html, surface: surface) else {
            XCTFail("could not start the page rig"); return
        }
        defer { rig.tearDown() }
        guard rig.waitLoaded() else {
            XCTFail("the page never loaded"); return
        }
        // The keep: a kept report and, because it enqueued, a downloads report.
        guard rig.waitForKeptReports(atLeast: 1) else {
            XCTFail("no kept report followed the keep"); return
        }
        guard rig.read("String(window.__downloads)") == "1" || rig.read("String(window.__downloads)") == "2" else {
            XCTFail("no downloads report followed the keep that enqueued"); return
        }
        guard !manager.snapshot().isEmpty else {
            XCTFail("the keep did not enqueue the item's job"); return
        }
        // The drop: another kept report.
        rig.send("{\"type\":\"kept-set\",\"kind\":\"album\",\"source\":\"cratarr\",\"id\":\"al-9\",\"name\":\"The Album\",\"on\":false}")
        guard rig.waitForKeptReports(atLeast: 2) else {
            XCTFail("no kept report followed the drop"); return
        }
        guard manager.snapshot().isEmpty else {
            XCTFail("the drop left the job in the queue"); return
        }
        // A sync asked by hand: its reports arrive too (its start and its end).
        rig.send("{\"type\":\"kept-sync\"}")
        guard rig.waitForKeptReports(atLeast: 3) else {
            XCTFail("no kept report followed the sync"); return
        }
        // Every delivered report is the page's kept shape, with the eight fields.
        for reply in rig.keptReplies() {
            guard let data = reply.data(using: .utf8),
                  let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
                  (object["type"] as? String) == "kept" else {
                XCTFail("a delivered report is not a kept answer: \(reply)"); return
            }
            for field in ["items", "used", "budget", "accounts", "waiting", "current", "running", "unreadable"] {
                guard object.keys.contains(field) else {
                    XCTFail("the re-emitted report is missing \(field): \(reply)"); return
                }
            }
        }
    }

    // MARK: - the gap the review found: a held sync, driven through the handler

    /// `kept-sync` asked while the schedule holds the work: NOTHING is enqueued and the
    /// report says what holds it (`waiting`), through the real handler on the real deliver
    /// path. A gap-fill the review round 1 asked for; it pins the behaviour, it is not a red.
    func testAHeldSyncEnqueuesNothingAndTheReportSaysWhatHoldsIt() {
        guard let (surface, _, manager) = surface(who: "@alice", dir: "held-sync",
                                                  env: FixedKeptEnvironment(hasNetwork: false)) else { return }
        guard surface.store.set(kind: "album", source: "cratarr", id: "al-5",
                                name: "Held", on: true, account: "@alice") else {
            XCTFail("the store refused the keep"); return
        }
        let html = """
        <!doctype html><html><body><script>
        window.__kept = [];
        CratarrApp.onmessage = function (m) {
          if (m.data.indexOf('"kept"') !== -1) { window.__kept.push(m.data); }
        };
        CratarrApp.postMessage('{"type":"kept-sync"}');
        </script></body></html>
        """
        guard let rig = PageRig(page: html, surface: surface) else {
            XCTFail("could not start the page rig"); return
        }
        defer { rig.tearDown() }
        guard rig.waitLoaded() else {
            XCTFail("the page never loaded"); return
        }
        guard rig.waitForKeptReports(atLeast: 1) else {
            XCTFail("no kept report followed the held sync"); return
        }
        guard manager.snapshot().isEmpty else {
            XCTFail("a held sync enqueued \(manager.snapshot().count) jobs"); return
        }
        let replies = rig.keptReplies()
        guard let reply = replies.last,
              let data = reply.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              (object["waiting"] as? String) == "network",
              (object["running"] as? Bool) == false else {
            XCTFail("the held sync's report does not say what holds it: \(replies)"); return
        }
    }

    // MARK: - the page rig (KindsTests' LoopbackServer shape, local to this file)

    /// The message handler a rig registers when the test owns the surface: the kept kinds are
    /// answered with the injected context, everything else is forwarded to the real bridge —
    /// the same dispatch `CratarrBridge` does, but no `.shared` surface is built or read.
    @MainActor
    private final class InjectedKept: NSObject, WKScriptMessageHandler {
        private let bridge: CratarrBridge
        private let surface: KeptSurface

        init(bridge: CratarrBridge, surface: KeptSurface) {
            self.bridge = bridge
            self.surface = surface
        }

        func userContentController(_ userContentController: WKUserContentController,
                                   didReceive message: WKScriptMessage) {
            guard let body = message.body as? String,
                  let data = body.data(using: .utf8),
                  let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
                  let kind = object["type"] as? String else { return }
            let context = BridgeContext(webView: message.webView, player: nil,
                                        kept: surface)
            switch kind {
            case KeptKind.kind: KeptKind().handle(body, in: context)
            case KeptSetKind.kind: KeptSetKind().handle(body, in: context)
            case KeptSyncKind.kind: KeptSyncKind().handle(body, in: context)
            case KeptStartAgainKind.kind: KeptStartAgainKind().handle(body, in: context)
            default: bridge.userContentController(userContentController, didReceive: message)
            }
        }
    }

    @MainActor
    private final class PageRig {
        let webView: WKWebView
        private let server: LoopbackServer
        private let bridge: CratarrBridge
        private let surface: KeptSurface

        init?(page html: String, surface: KeptSurface) {
            guard let server = LoopbackServer.make(html: html) else { return nil }
            self.server = server
            self.surface = surface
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
            configuration.userContentController.add(
                InjectedKept(bridge: bridge, surface: surface),
                name: CratarrBridge.handlerName)
            webView = WKWebView(frame: CGRect(x: 0, y: 0, width: 320, height: 480),
                                configuration: configuration)
            webView.load(URLRequest(url: pageURL))
        }

        func waitLoaded() -> Bool {
            for _ in 0..<60 {
                if read("document.readyState") == "complete" { return true }
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
            }
            return false
        }

        func send(_ body: String) {
            _ = read("CratarrApp.postMessage(\(Self.jsLiteral(body)))")
        }

        func waitForKeptReports(atLeast minimum: Int) -> Bool {
            for _ in 0..<120 {
                if keptReplies().count >= minimum { return true }
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.05))
            }
            return keptReplies().count >= minimum
        }

        func keptReplies() -> [String] {
            guard let raw = read("JSON.stringify(window.__kept || [])"),
                  let data = raw.data(using: .utf8),
                  let replies = (try? JSONSerialization.jsonObject(with: data)) as? [String] else {
                return []
            }
            return replies
        }

        func read(_ script: String) -> String? {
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

        private static func jsLiteral(_ raw: String) -> String {
            let escaped = raw
                .replacingOccurrences(of: "\\", with: "\\\\")
                .replacingOccurrences(of: "'", with: "\\'")
            return "'\(escaped)'"
        }

        private final class LoopbackServer: @unchecked Sendable {
            private let listener: NWListener
            private let queue = DispatchQueue(label: "cratarr.tests.kept.loopback")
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
