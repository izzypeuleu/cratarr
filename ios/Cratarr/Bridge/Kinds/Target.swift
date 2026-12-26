// DCK-3/DCK-4 — `target`: the page points (`to`), the app answers its own choice (`target`,
// `why`), decision 0062's shape as Android's pointAt answers it (PlayerService.kt:356).

import Foundation
import WebKit

/// Inert scaffolding (S4, red): the kind exists so the tests compile; the answer lands with the
/// green commit.
struct TargetKind: AppKind {
    static let kind = "target"

    func handle(_ body: String, in context: BridgeContext) {}
}
