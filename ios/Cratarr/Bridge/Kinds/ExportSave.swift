// KPT-11/KPT-12 — `export-save`: the page asks to save an export to Files (`token`, `name`,
// app.svelte.ts:173; Android's handler at MainActivity.kt:773). Token and name are both required;
// missing either, the answer is the failed one with Android's exact words. Otherwise the named
// file is handed to the save seam — on iOS, `UIDocumentPickerViewController(forExporting:)`
// seeded with that name — and how the save stands travels back as the same kind's
// `{type:"export-save", token, state, error}`.
//
// State names: `failed` is Android's; `asked` is this app's word for the hand-off — the picker is
// standing and the outcome arrives through the Files UI, not through this bridge (Android's
// progress/done/failed ride its own export worker, which iOS does not have yet). The picker's
// actual landing in Files is a device walk (`ios/QA.md`) — the suite proves the validation, the
// statuses and the name handed over, not the Files app.

import Foundation
import WebKit
import UIKit

/// The seam the save dialog sits behind: a test injects what records, the app injects the system
/// document picker. `completion` carries the same kind's status (`state`, `error`) and is called
/// on the main thread; the handler delivers it to the page.
protocol ExportSaving: AnyObject {
    func save(token: String, name: String, file: URL, from presenting: UIViewController?,
              completion: @escaping (String, String?) -> Void)
}

/// The ask's fields and answers, pure (so the tests read the validation and the statuses).
enum ExportSave {
    /// The refusal, Android's words (MainActivity.kt:774): neither a token nor a name, nothing to
    /// save.
    static func failed(token: String) -> [String: Any] {
        ["type": "export-save", "token": token, "state": "failed", "error": "Nothing to save."]
    }

    /// A status of the standing save: the token it was asked under, how it stands, and the error
    /// where there is one (Android's ExportSave.message, ExportSave.kt:138 — `error` rides only
    /// a failure).
    static func status(token: String, state: String, error: String?) -> [String: Any] {
        var message: [String: Any] = ["type": "export-save", "token": token, "state": state]
        if let error { message["error"] = error }
        return message
    }

    /// The file the picker is seeded with: the page's own name, path separators flattened to one
    /// safe name (a name with a slash in it would otherwise plant the file in a folder), written
    /// empty in the app's temporary directory — `forExporting:` reads its suggested name from it.
    static func fileURL(for name: String) -> URL {
        let safe = name
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: ":", with: "_")
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent(safe)
        try? Data().write(to: url)
        return url
    }

    static func json(from object: [String: Any]) -> String? {
        guard let data = try? JSONSerialization.data(withJSONObject: object),
              let json = String(data: data, encoding: .utf8) else { return nil }
        return json
    }
}

/// The real seam: the system document picker, presented over the web view's topmost view
/// controller, seeded with the named file. The picker's own outcome (done, cancelled) lands in
/// the Files UI; wiring its delegate back to this bridge is the device walk's follow-up
/// (`ios/QA.md`), so the hand-off is reported `asked` and nothing is claimed beyond it.
final class DocumentPickerExportSave: NSObject, ExportSaving {
    func save(token: String, name: String, file: URL, from presenting: UIViewController?,
              completion: @escaping (String, String?) -> Void) {
        guard let presenting else {
            completion("failed", "No app on this device saves a file.")
            return
        }
        let picker = UIDocumentPickerViewController(forExporting: [file], asCopy: false)
        presenting.present(picker, animated: true)
        completion("asked", nil)
    }
}

struct ExportSaveKind: AppKind {
    static let kind = "export-save"

    func handle(_ body: String, in context: BridgeContext) {
        guard let data = body.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else { return }
        let token = object["token"] as? String ?? ""
        let name = object["name"] as? String ?? ""
        guard !token.isEmpty, !name.isEmpty else {
            deliver(ExportSave.failed(token: token), to: context.webView)
            return
        }
        let seam = context.export ?? DocumentPickerExportSave()
        let file = ExportSave.fileURL(for: name)
        seam.save(token: token, name: name, file: file, from: ShareSheet.topmost(from: context.webView)) { state, error in
            self.deliver(ExportSave.status(token: token, state: state, error: error), to: context.webView)
        }
    }

    /// The status, delivered the way the `hello` reply is: a JS string literal into
    /// `__cratarrDeliver` on this web view. No view, no answer — nothing to deliver to.
    private func deliver(_ message: [String: Any], to webView: WKWebView?) {
        guard let webView, let json = ExportSave.json(from: message) else { return }
        webView.evaluateJavaScript(
            "window.__cratarrDeliver(\(CratarrBridge.jsStringLiteral(fromJSON: json)));")
    }
}
