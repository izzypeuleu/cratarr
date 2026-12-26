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

    /// The export save seam a test owns: it records what it was handed and answers at once, so the
    /// status the handler gives back is observable without any Files-app UI.
    private final class RecordingExportSave: ExportSaving {
        struct Call {
            let token: String
            let name: String
            let file: URL
        }
        private(set) var calls: [Call] = []
        func save(token: String, name: String, file: URL, from presenting: UIViewController?,
                  completion: @escaping (String, String?) -> Void) {
            calls.append(Call(token: token, name: name, file: file))
            completion("asked", nil)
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
              (answer["state"] as? String) == "asked" else {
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
    }
}
