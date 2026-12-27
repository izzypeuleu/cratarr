import Network
import UIKit
import WebKit
import XCTest

@testable import Cratarr

/// DCK-1…DCK-5 and KPT-11/12 — the deck kinds and the export save: `snippet` riding the preview
/// stretch (and let go before the player is connected, exactly Android's comment at
/// MainActivity.kt:561), `target` answering the app's own output (decision 0062), `export-save`
/// validating token+name and handing the named file to the save seam (MainActivity.kt:773), and
/// the clip playhead the page hears as `at_ms`.
///
/// House rules (see KindsTests.swift): never `throw` and never `XCTUnwrap` — every failure path is
/// `guard … else { XCTFail; return }`; no force-unwraps; no network (the page rig serves its own
/// HTML over a loopback, and nothing else leaves the process).
@MainActor
final class DeckKindsTests: XCTestCase {

    // MARK: - rigs

    /// A `player` dispatch whose router records the raw bodies a kind handed it, in order.
    private final class RecordedRouter {
        var bodies: [String] = []
    }

    private func recordedDispatch() -> (PlayerDispatch, RecordedRouter) {
        let box = RecordedRouter()
        let dispatch = PlayerDispatch(router: { body in box.bodies.append(body) })
        return (dispatch, box)
    }

    /// Spins the runloop until `met` holds or `seconds` pass, so a Task the dispatch created has
    /// actually run before the test reads what it recorded.
    private func waitUntil(seconds: Double = 2, _ met: () -> Bool) -> Bool {
        let deadline = Date(timeIntervalSinceNow: seconds)
        while !met() && Date().compare(deadline) == .orderedAscending {
            RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02))
        }
        return met()
    }

    private func parse(_ json: String?) -> [String: Any]? {
        guard let json, let data = json.data(using: .utf8) else { return nil }
        return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    }

    /// The export save seam the test owns: it records what it was handed and answers at once, so
    /// the status the handler gives back is observable without any Files-app UI. Its fetch hands
    /// back the export's own bytes — here a marker the test knows — and it answers `done` the way
    /// the picker's delegate does.
    /// `@unchecked Sendable`: touched from the test's main actor only.
    private final class RecordingExportSave: ExportSaving, @unchecked Sendable {
        struct Call {
            let token: String
            let name: String
            let file: URL
        }
        /// Set to make the fetch fail, so the page hears Android's `failed` with its word.
        var fetchError: String?
        private(set) var calls: [Call] = []
        func fetch(token: String, pageURL: URL?) async throws -> Data {
            if let fetchError { throw ExportFetchError(message: fetchError) }
            return Data("CRATARR-EXPORT-MARKER-4f2a".utf8)
        }
        func save(token: String, name: String, file: URL, from presenting: UIViewController?,
                  completion: @escaping @Sendable (String, String?) -> Void) {
            calls.append(Call(token: token, name: name, file: file))
            completion("done", nil)
        }
    }

    // MARK: - DCK-1: the snippet ask rides the preview stretch the player ops hold

    func testASnippetPlayBecomesThePreviewStretchAndStopEndsIt() {
        let (dispatch, box) = recordedDispatch()
        let context = BridgeContext(webView: nil, player: dispatch)
        SnippetKind().handle(
            "{\"type\":\"snippet\",\"play\":{\"source\":\"cratarr\",\"id\":\"t1\",\"from\":\"mid\",\"from_ms\":4000,\"to_ms\":24000,\"fade_ms\":300,\"duck\":true}}",
            in: context)
        let playArrived = waitUntil { box.bodies.count == 1 }
        guard playArrived else {
            XCTFail("the snippet play handed the player no message at all"); return
        }
        guard let sent = parse(box.bodies[0]) else {
            XCTFail("the handed message is not JSON: \(box.bodies[0])"); return
        }
        guard (sent["type"] as? String) == "player", (sent["op"] as? String) == "preview" else {
            XCTFail("the snippet play did not become a player preview: \(sent)"); return
        }
        guard let track = sent["track"] as? [String: Any],
              (track["source"] as? String) == "cratarr", (track["id"] as? String) == "t1",
              (track["duration_secs"] as? Double) == 24.0 || (track["duration_secs"] as? Int) == 24 else {
            XCTFail("the stretch lost the track or its end: \(String(describing: sent["track"]))"); return
        }
        guard (sent["positionMs"] as? Double) == 4000.0 || (sent["positionMs"] as? Int) == 4000 else {
            XCTFail("the stretch does not start where from_ms named: \(sent)"); return
        }
        SnippetKind().handle("{\"type\":\"snippet\",\"stop\":true}", in: context)
        let stopArrived = waitUntil { box.bodies.count == 2 }
        guard stopArrived, let stop = parse(box.bodies[1]) else {
            XCTFail("the snippet stop handed the player no message"); return
        }
        guard (stop["type"] as? String) == "player", (stop["op"] as? String) == "preview-end" else {
            XCTFail("the snippet stop did not end the stretch: \(stop)"); return
        }
    }

    /// A snippet asked before the player is connected is LET GO — it would sound late, after its
    /// menu (Android's comment at MainActivity.kt:561). No message, no answer, no crash.
    func testASnippetAskedBeforeThePlayerIsConnectedIsLetGo() {
        let html = """
        <!doctype html><html><body><script>
        window.__reply = null;
        CratarrApp.onmessage = function (m) { window.__reply = m.data; };
        CratarrApp.postMessage('{"type":"snippet","play":{"source":"cratarr","id":"t1","from_ms":0,"to_ms":20000}}');
        </script></body></html>
        """
        guard let rig = TestRig.page(html: html) else {
            XCTFail("could not start the page rig"); return
        }
        defer { rig.tearDown() }
        guard rig.waitLoaded() else {
            XCTFail("the page never loaded"); return
        }
        // The ask is dropped: nothing the app emits carries the snippet's type back to the page.
        let waited = rig.waitForReply(containing: "\"snippet\"")
        guard waited == nil else {
            XCTFail("a snippet asked with no player connected was answered: \(waited ?? "")"); return
        }
    }

    // MARK: - DCK-3/4: the page points, the app answers its own choice

    func testTargetAnswersItsOwnOutputAndSaysWhy() {
        let html = """
        <!doctype html><html><body><script>
        window.__reply = null;
        CratarrApp.onmessage = function (m) { window.__reply = m.data; };
        CratarrApp.postMessage('{"type":"target","to":"player:Salon"}');
        </script></body></html>
        """
        guard let rig = TestRig.page(html: html) else {
            XCTFail("could not start the page rig"); return
        }
        defer { rig.tearDown() }
        guard rig.waitLoaded() else {
            XCTFail("the page never loaded"); return
        }
        guard let reply = rig.waitForReply(containing: "\"target\"") else {
            XCTFail("the page never received the target answer"); return
        }
        guard let answer = parse(reply) else {
            XCTFail("the target answer is not JSON: \(reply)"); return
        }
        guard (answer["type"] as? String) == "target" else {
            XCTFail("the answer's type is \(String(describing: answer["type"]))"); return
        }
        guard (answer["target"] as? String) == "self" else {
            XCTFail("the app's honest target is its own output, got \(String(describing: answer["target"]))"); return
        }
        guard let why = answer["why"] as? String, !why.isEmpty else {
            XCTFail("the answer carries no why: \(answer)"); return
        }
    }

    // MARK: - DCK-3/DCK-4: target

    /// The decision is pure and unconditional (Target.swift:18-20): whatever the page points at —
    /// nothing, the app itself, a device, another player, a word nobody knows — this app's only
    /// output is its own, so the answer is `self` with the page's own ask as the why.
    func testTheTargetAnswersSelfWithThePagesOwnAsk() {
        for to in [nil, "self", "device", "player:Kodi", "nonsense"] {
            let answer = TargetDecision.decide(to: to)
            guard answer.target == "self" else {
                XCTFail("to \(String(describing: to)) answered \(answer.target), not self"); return
            }
            guard answer.why == "the page asked" else {
                XCTFail("to \(String(describing: to)) answered why \(answer.why)"); return
            }
        }
    }

    /// The sender is plumbing, not a control, so the proof is the answer path: a body the page
    /// handed over, handled by the kind itself against a real web view whose page keeps a
    /// `window.__cratarrDeliver`, delivers the same three fields the page's ask names —
    /// decision 0062's shape, the words Android's pointAt answers with.
    func testATargetFromThePageIsAnsweredOnThePage() {
        let html = """
        <!doctype html><html><body><script>
        window.__reply = null;
        window.__cratarrDeliver = function (json) { window.__reply = json; };
        </script></body></html>
        """
        guard let rig = TestRig.page(html: html) else {
            XCTFail("could not start the page rig"); return
        }
        defer { rig.tearDown() }
        guard rig.waitLoaded() else {
            XCTFail("the page never loaded"); return
        }
        TargetKind().handle("{\"type\":\"target\",\"to\":\"player:Kodi\"}",
                            in: BridgeContext(webView: rig.webView, player: nil))
        guard let reply = rig.waitForReply(containing: "\"target\"") else {
            XCTFail("the kind never delivered the answer to the page"); return
        }
        guard let answer = parse(reply) else {
            XCTFail("the delivered answer is not JSON: \(reply)"); return
        }
        guard (answer["type"] as? String) == "target",
              (answer["target"] as? String) == "self",
              (answer["why"] as? String) == "the page asked" else {
            XCTFail("the answer lost a field of decision 0062's shape: \(answer)"); return
        }
    }

    // MARK: - KPT-11/12: the export save

    /// Token and name are both required; missing either, the answer is the failed one with
    /// Android's exact words (MainActivity.kt:773).
    func testAnExportSaveWithoutTokenOrNameAnswersFailed() {
        let html = """
        <!doctype html><html><body><script>
        window.__replies = [];
        CratarrApp.onmessage = function (m) { window.__replies.push(m.data); };
        CratarrApp.postMessage('{"type":"export-save","token":"tk1"}');
        CratarrApp.postMessage('{"type":"export-save","name":"Mix.zip"}');
        </script></body></html>
        """
        guard let rig = TestRig.page(html: html) else {
            XCTFail("could not start the page rig"); return
        }
        defer { rig.tearDown() }
        guard rig.waitLoaded() else {
            XCTFail("the page never loaded"); return
        }
        guard let replies = rig.waitForReplies(atLeast: 2) else {
            XCTFail("the page did not receive both failed answers"); return
        }
        guard replies.count == 2 else {
            XCTFail("expected two answers, got \(replies.count)"); return
        }
        for reply in replies {
            guard let answer = parse(reply), (answer["type"] as? String) == "export-save" else {
                XCTFail("the answer is not the export-save shape: \(reply)"); return
            }
            guard (answer["state"] as? String) == "failed",
                  (answer["error"] as? String) == "Nothing to save." else {
                XCTFail("the failed save did not say so in Android's words: \(answer)"); return
            }
        }
        guard let first = parse(replies[0]), (first["token"] as? String) == "tk1" else {
            XCTFail("the failed answer lost the token: \(replies[0])"); return
        }
    }

    /// With both present, the named file is handed to the save seam and the page hears the same
    /// kind's status (`token`, `state`, `error`). The picker's actual landing in Files is a device
    /// walk (`ios/QA.md`) — the suite proves the hand-off, not the Files UI.
    func testAnExportSaveHandsTheNamedFileToThePickerAndSaysSo() {
        let seam = RecordingExportSave()
        let html = """
        <!doctype html><html><body><script>
        window.__reply = null;
        CratarrApp.onmessage = function (m) { window.__reply = m.data; };
        CratarrApp.postMessage('{"type":"export-save","token":"tk2","name":"Mix.zip"}');
        </script></body></html>
        """
        guard let rig = TestRig.page(html: html, export: seam) else {
            XCTFail("could not start the page rig"); return
        }
        defer { rig.tearDown() }
        guard rig.waitLoaded() else {
            XCTFail("the page never loaded"); return
        }
        guard let reply = rig.waitForReply(containing: "\"export-save\"") else {
            XCTFail("the page never received the export-save status"); return
        }
        guard let answer = parse(reply),
              (answer["type"] as? String) == "export-save",
              (answer["token"] as? String) == "tk2",
              (answer["state"] as? String) == "done" else {
            XCTFail("the handed-off save did not report itself: \(reply)"); return
        }
        guard seam.calls.count == 1 else {
            XCTFail("the save seam was handed \(seam.calls.count) calls, expected one"); return
        }
        let call = seam.calls[0]
        guard call.name == "Mix.zip", call.token == "tk2" else {
            XCTFail("the seam lost the name or the token: \(call.name)/\(call.token)"); return
        }
        guard call.file.lastPathComponent == "Mix.zip",
              FileManager.default.fileExists(atPath: call.file.path) else {
            XCTFail("the file the picker receives does not carry the right name: \(call.file.lastPathComponent)"); return
        }
        // The file is the export itself, not a placeholder: the bytes the fetch seam got for the
        // token must be the bytes the picker is handed.
        let marker = Data("CRATARR-EXPORT-MARKER-4f2a".utf8)
        let handed: Data
        do {
            handed = try Data(contentsOf: call.file)
        } catch {
            XCTFail("the handed file could not be read: \(error)"); return
        }
        guard handed == marker else {
            XCTFail("the handed file carried \(handed.count) bytes, not the export's \(marker.count): \(String(decoding: handed, as: UTF8.self))"); return
        }
        // The seeded original is the system's to leave, but this test's copy is its own litter.
        try? FileManager.default.removeItem(at: call.file)
    }

    /// A name that does not stay one file name — `.`, `..`, nothing at all, all whitespace — is
    /// refused: the seeded file may never land outside the app's temporary directory.
    func testAnExportSaveRefusesNamesThatLeaveTheTempDirectory() {
        for name in [".", "..", "", "   "] {
            guard ExportSave.fileURL(for: name) == nil else {
                XCTFail("the name \"\(name)\" was not refused: \(String(describing: ExportSave.fileURL(for: name)))"); return
            }
        }
    }

    /// The picker's delegate carries the outcome the page hears: a place picked is Android's
    /// `done` (ExportSave.kt:137), backing out of the dialog is Android's `cancelled` — heard,
    /// not a silent nothing.
    func testTheExportSavePickerDelegateSaysDoneOrCancelled() {
        final class StateBox {
            var state: String?
        }
        let pickedBox = StateBox()
        let cancelledBox = StateBox()
        let picked = ExportSavePickerDelegate { state, _ in pickedBox.state = state }
        let cancelled = ExportSavePickerDelegate { state, _ in cancelledBox.state = state }
        let picker = UIDocumentPickerViewController(forExporting: [], asCopy: true)
        picked.documentPicker(picker, didPickDocumentsAt: [FileManager.default.temporaryDirectory])
        cancelled.documentPickerWasCancelled(picker)
        guard pickedBox.state == "done" else {
            XCTFail("a picked place did not say done: \(String(describing: pickedBox.state))"); return
        }
        guard cancelledBox.state == "cancelled" else {
            XCTFail("a backed-out dialog did not say cancelled: \(String(describing: cancelledBox.state))"); return
        }
    }

    /// Review round 2 — the registry's contract, the unit stand-in for a device-only path
    /// (No-Red: the rig injects a fake seam, so the real delegate's lifetime never runs in the
    /// suite): a registered delegate stays retained until its callback fires, and is removed —
    /// gone, the dialog's answer delivered — after it.
    func testTheExportSaveRegistryRetainsADelegateUntilItsAnswerAndDropsItAfter() {
        final class AnswerBox { var state: String? }
        final class HolderBox { var delegate: ExportSavePickerDelegate? }
        let answer = AnswerBox()
        let holder = HolderBox()
        holder.delegate = ExportSavePickerDelegate { state, _ in answer.state = state }
        weak var weakDelegate = holder.delegate
        let registry = ExportSaveDelegateRegistry()
        if let delegate = holder.delegate { registry.register(delegate) }
        guard registry.count == 1 else {
            XCTFail("the registry did not take the delegate: \(registry.count)"); return
        }
        let picker = UIDocumentPickerViewController(forExporting: [], asCopy: true)
        if let delegate = holder.delegate { delegate.documentPickerWasCancelled(picker) }
        guard answer.state == "cancelled" else {
            XCTFail("the retained delegate never answered: \(String(describing: answer.state))"); return
        }
        guard registry.count == 0 else {
            XCTFail("the delegate did not drop itself after its answer: \(registry.count) stand"); return
        }
        holder.delegate = nil   // the test's own strong reference goes; only the registry's could hold now
        guard weakDelegate == nil else {
            XCTFail("the registry kept the answered delegate alive"); return
        }
        // The real path's registry, the one `DocumentPickerExportSave` registers into, keeps the
        // same contract: take, answer, release.
        let before = ExportSaveDelegateRegistry.shared.count
        holder.delegate = ExportSavePickerDelegate { _, _ in }
        weak var weakShared = holder.delegate
        if let shared = holder.delegate {
            ExportSaveDelegateRegistry.shared.register(shared)
            guard ExportSaveDelegateRegistry.shared.count == before + 1 else {
                XCTFail("the shared registry did not take the delegate: \(ExportSaveDelegateRegistry.shared.count)"); return
            }
            shared.documentPicker(picker, didPickDocumentsAt: [])
        } else {
            XCTFail("the shared delegate did not build"); return
        }
        guard ExportSaveDelegateRegistry.shared.count == before else {
            XCTFail("the shared registry grew: \(ExportSaveDelegateRegistry.shared.count) stand"); return
        }
        holder.delegate = nil
        guard weakShared == nil else {
            XCTFail("the shared registry kept the answered delegate alive"); return
        }
    }

    /// Review round 2 — the download address leads from the SERVER root (`/api/export/…`, the
    /// page's own api.ts:1073, Android's `server + /api/export/…`), not from the page's path: from
    /// a nested page (`…/settings/export`) a relative address would ride the page's directory and
    /// 404. The token is percent-encoded the way the page encodes it, so a token with `/` and `?`
    /// stays one path segment.
    func testTheExportDownloadURLLeadsFromTheServerRootWhateverPageItIsOn() {
        guard let page = URL(string: "https://cratarr.example/settings/export") else {
            XCTFail("the nested page URL did not build"); return
        }
        guard let url = ExportSave.downloadURL(token: "tk/4?x=1", pageURL: page) else {
            XCTFail("the download URL did not build"); return
        }
        guard url.absoluteString == "https://cratarr.example/api/export/tk%2F4%3Fx%3D1" else {
            XCTFail("the download address did not lead from the server root: \(url.absoluteString)"); return
        }
    }

    /// A fetch that does not end in the export's bytes — the token expired, the session refused —
    /// is Android's `failed` with the server's word in `error`, and the picker never stands.
    func testAnExportSaveWhoseFetchFailsSaysFailedAndShowsNoPicker() {
        let seam = RecordingExportSave()
        seam.fetchError = "The server answered 404 for the export."
        let html = """
        <!doctype html><html><body><script>
        window.__reply = null;
        CratarrApp.onmessage = function (m) { window.__reply = m.data; };
        CratarrApp.postMessage('{"type":"export-save","token":"tk3","name":"Mix.zip"}');
        </script></body></html>
        """
        guard let rig = TestRig.page(html: html, export: seam) else {
            XCTFail("could not start the page rig"); return
        }
        defer { rig.tearDown() }
        guard rig.waitLoaded() else {
            XCTFail("the page never loaded"); return
        }
        guard let reply = rig.waitForReply(containing: "\"failed\"") else {
            XCTFail("the page never received the failed status"); return
        }
        guard let answer = parse(reply),
              (answer["type"] as? String) == "export-save",
              (answer["token"] as? String) == "tk3",
              (answer["state"] as? String) == "failed",
              (answer["error"] as? String) == "The server answered 404 for the export." else {
            XCTFail("the failed fetch did not say so in the server's words: \(reply)"); return
        }
        guard seam.calls.isEmpty else {
            XCTFail("a save whose fetch failed still stood a picker up: \(seam.calls.count) calls"); return
        }
    }
}
