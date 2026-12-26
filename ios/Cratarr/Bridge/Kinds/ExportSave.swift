// KPT-11/KPT-12 — `export-save`: the page asks to save an export to Files (`token`, `name`,
// app.svelte.ts:173; Android's handler at MainActivity.kt:773). Token and name are both required;
// missing either, or a name that is not one file name, the answer is the failed one with Android's
// exact words. Otherwise the export's bytes are fetched for the token — the same address Android
// downloads, `{server}/api/export/{token}` (Android's ExportSave.kt:87 `ExportPaths.url`; the
// page's own `web/src/lib/api.ts:1073`) with the page's sign-in — written under the page's name,
// and that file is handed to the save seam, `UIDocumentPickerViewController(forExporting:)` with
// `asCopy: true`. How the save stands travels back as the same kind's
// `{type:"export-save", token, state, error}` in Android's own vocabulary (ExportSave.kt:137):
// `done` when the user picked a place, `cancelled` when the user backed out of the picker,
// `failed` with `error` when the export could not be fetched or the dialog could not stand.
// (Android's `progress` rides its streaming worker, which iOS does not have yet — iOS fetches
// whole before the dialog, because `forExporting:` needs the file on disk up front.)

import Foundation
import WebKit
import UIKit

/// The seam the save sits behind: the export's fetch and the save dialog, so a test injects one
/// object that does both. `completion` carries the same kind's status (`state`, `error`) and is
/// called on the main thread; the handler delivers it to the page.
/// Sendable: the seam crosses into the handler's fetch task (the fetch is async work of its
/// own); every conformer runs its answers on the main thread.
protocol ExportSaving: AnyObject, Sendable {
    /// The export's bytes for `token`, read from `{server}/api/export/{token}` under the page the
    /// user is on (`pageURL`); throws when the server does not hand the export over.
    func fetch(token: String, pageURL: URL?) async throws -> Data
    func save(token: String, name: String, file: URL, from presenting: UIViewController?,
              completion: @escaping @Sendable (String, String?) -> Void)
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

    /// The page's name as one safe file name: trimmed, path separators flattened, and a name that
    /// is not a name at all — empty, or `.`/`..`, which would resolve the seeded file to the
    /// temporary directory itself or its parent — refused.
    static func sanitized(_ name: String) -> String? {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, trimmed != ".", trimmed != ".." else { return nil }
        return trimmed
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: ":", with: "_")
    }

    /// The file the picker is seeded with: the sanitized page name, written in the app's
    /// temporary directory — the fetch's bytes are written there first, and `asCopy: true` on
    /// the picker leaves this original in place, so nothing owns a clean-up but the system.
    /// nil = the name is not one file name (`sanitized` refused it).
    static func fileURL(for name: String) -> URL? {
        guard let safe = sanitized(name) else { return nil }
        return FileManager.default.temporaryDirectory
            .appendingPathComponent(safe)
    }

    /// The export's download address: `{server}/api/export/{token}`, the token percent-encoded
    /// exactly as the page encodes it (`web/src/lib/api.ts:1073`, `encodeURIComponent`; Android's
    /// ExportSave.kt:87). The server is the one the page itself was served from, so the address
    /// LEADS with `/` (review round 2): relative to the current page's path it would ride the
    /// page's directory (`…/settings/api/export/…` — a 404 from any nested page).
    static func downloadURL(token: String, pageURL: URL?) -> URL? {
        let encoded = token.addingPercentEncoding(
            withAllowedCharacters: CharacterSet(charactersIn:
                "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_.!~*'()"))
            ?? token
        return URL(string: "/api/export/\(encoded)", relativeTo: pageURL)?.absoluteURL
    }

    static func json(from object: [String: Any]) -> String? {
        BridgeJSON.string(from: object)
    }
}

/// A fetch that did not end in the export's bytes; its `message` is what the page is told.
struct ExportFetchError: Error {
    let message: String
}

/// The real fetch of the export's bytes: one GET to `{server}/api/export/{token}` with the page's
/// sign-in (the same seam every app-side fetch uses, `CookieProviding`), the answer's body as the
/// bytes. A non-2xx — the token's few minutes expired, the session refused — is an error, not an
/// empty file.
enum ExportDownload {
    static func bytes(token: String, pageURL: URL?) async throws -> Data {
        guard let url = ExportSave.downloadURL(token: token, pageURL: pageURL) else {
            throw ExportFetchError(message: "The export's address could not be built.")
        }
        var request = URLRequest(url: url)
        let cookies = WebViewCookies()
        if let header = await cookies.cookieHeader(for: url) {
            request.setValue(header, forHTTPHeaderField: "Cookie")
        }
        let data: Data
        let response: URLResponse
        do {
            (data, response) = try await URLSession.shared.data(for: request)
        } catch {
            throw ExportFetchError(message: "The export could not be fetched: \(error.localizedDescription)")
        }
        guard let http = response as? HTTPURLResponse, (200..<300).contains(http.statusCode) else {
            let code = (response as? HTTPURLResponse)?.statusCode ?? -1
            throw ExportFetchError(message: "The server answered \(code) for the export.")
        }
        return data
    }
}

/// The picker's outcome, wired to the bridge at last: a place picked is Android's `done`, backing
/// out is Android's `cancelled` (ExportSave.kt:137) — a cancellation the page hears, not a silent
/// nothing. The registry, not this delegate's creator, keeps it alive; each answer removes the
/// delegate from the registry, its own last act.
final class ExportSavePickerDelegate: NSObject, UIDocumentPickerDelegate {
    private let completion: @Sendable (String, String?) -> Void
    /// The registry that retains this delegate, set by `register`. Weak: the registry owns the
    /// delegate, never the other way round.
    weak var registry: ExportSaveDelegateRegistry?

    init(completion: @escaping @Sendable (String, String?) -> Void) {
        self.completion = completion
    }

    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        registry?.remove(self)
        completion("done", nil)
    }

    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
        registry?.remove(self)
        completion("cancelled", nil)
    }
}

/// Review round 2 — why the registry exists: UIKit holds `UIDocumentPickerViewController.delegate`
/// WEAKLY, and the seam is made fresh inside the request's Task, so the seam — and the delegate —
/// died the moment the Task moved on: on a real phone neither `done` nor `cancelled` ever reached
/// the page. The registry retains every standing dialog's delegate; each delegate removes itself
/// in its own callback (a dialog answers once), so nothing grows without bound. Shared on purpose:
/// the registry, not the request, is what lives as long as the dialog does.
final class ExportSaveDelegateRegistry: @unchecked Sendable {
    static let shared = ExportSaveDelegateRegistry()

    private var delegates: [ObjectIdentifier: ExportSavePickerDelegate] = [:]
    private let lock = NSLock()

    /// How many delegates stand — the test reads the contract through this.
    var count: Int {
        lock.lock(); defer { lock.unlock() }
        return delegates.count
    }

    func register(_ delegate: ExportSavePickerDelegate) {
        lock.lock()
        delegates[ObjectIdentifier(delegate)] = delegate
        delegate.registry = self
        lock.unlock()
    }

    func remove(_ delegate: ExportSavePickerDelegate) {
        lock.lock()
        delegates.removeValue(forKey: ObjectIdentifier(delegate))
        lock.unlock()
    }
}

/// The real seam: the export fetched over HTTP, then the system document picker presented over
/// the web view's topmost view controller, seeded with the fetched file. `asCopy: true` — Files
/// copies the file to where the user picks, and the temporary original stays for the system to
/// sweep; no temp clean-up of this seam's own is owed.
/// `@unchecked Sendable`: the registry it touches locks its own map.
final class DocumentPickerExportSave: NSObject, ExportSaving, @unchecked Sendable {
    func fetch(token: String, pageURL: URL?) async throws -> Data {
        try await ExportDownload.bytes(token: token, pageURL: pageURL)
    }

    func save(token: String, name: String, file: URL, from presenting: UIViewController?,
              completion: @escaping @Sendable (String, String?) -> Void) {
        guard let presenting else {
            completion("failed", "No app on this device saves a file.")
            return
        }
        let picker = UIDocumentPickerViewController(forExporting: [file], asCopy: true)
        let delegate = ExportSavePickerDelegate(completion: completion)
        picker.delegate = delegate
        // The registry retains the delegate across the dialog's life, whatever happens to this
        // seam; the delegate drops itself when the dialog answers.
        ExportSaveDelegateRegistry.shared.register(delegate)
        presenting.present(picker, animated: true)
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
        guard let file = ExportSave.fileURL(for: name) else {
            deliver(ExportSave.status(token: token, state: "failed", error: "Nothing to save."), to: context.webView)
            return
        }
        let seam = context.export ?? DocumentPickerExportSave()
        // The fetch runs off the context (Sendable pieces only: the seam, the strings, the file),
        // and every delivery hops back to the main actor where the handler lives.
        let pageURL = context.webView?.url
        let presenting = ShareSheet.topmost(from: context.webView)
        let webView = context.webView
        // Android fetches after the dialog (its worker writes into the document the user made);
        // iOS fetches first, because `forExporting:` needs the file on disk before the dialog
        // stands. A fetch that fails is Android's `failed` with the server's word in `error`.
        Task { @MainActor in
            do {
                let data = try await seam.fetch(token: token, pageURL: pageURL)
                try data.write(to: file, options: .atomic)
            } catch {
                let message = (error as? ExportFetchError)?.message ?? "The export could not be fetched."
                self.deliver(ExportSave.status(token: token, state: "failed", error: message), to: webView)
                return
            }
            seam.save(token: token, name: name, file: file, from: presenting) { [weak webView] state, error in
                Task { @MainActor in
                    self.deliver(ExportSave.status(token: token, state: state, error: error), to: webView)
                }
            }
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
