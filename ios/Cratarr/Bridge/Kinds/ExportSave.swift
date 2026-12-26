// KPT-11/KPT-12 — `export-save`: the page asks to save an export to Files (`token`, `name`,
// MainActivity.kt:773); both are required, and how the save stands travels back as the same
// kind's `{token, state, error}`.

import Foundation
import UIKit

/// The seam the save dialog sits behind: a test injects what records, the app injects the system
/// document picker.
protocol ExportSaving: AnyObject {
    /// `completion` carries the same kind's status (`state`, `error`) and is called on the main
    /// thread; the handler delivers it to the page.
    func save(token: String, name: String, file: URL, from presenting: UIViewController?,
              completion: @escaping (String, String?) -> Void)
}

/// Inert scaffolding (S4, red): the kind exists so the tests compile; the validation and the
/// hand-off land with the green commit.
struct ExportSaveKind: AppKind {
    static let kind = "export-save"

    func handle(_ body: String, in context: BridgeContext) {}
}
