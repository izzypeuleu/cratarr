// DCK-3/DCK-4 — `target`: the page points (`to`), the app answers its own choice (`target`,
// `why`) — decision 0062's shape, the same field names Android's pointAt answers with
// (PlayerService.kt:356, asked from MainActivity.kt:564).
//
// The honest answer: this app's own audio output. Android answers `player:<name>` only when the
// name is another player it can follow; there is no second player here, and the parked local mode
// never grants (PARK-1, decision 0052), so every `to` — including `player:<name>` and `device` —
// lands on `self`. The `app` message carries `target` too (MainActivity.kt ~160); this answer is
// the page's ask acknowledged in the same words.

import Foundation
import WebKit

/// The decision, pure: what this app points at, and why it says so.
enum TargetDecision {
    /// Always `self` here: its own output is the only one that exists. `why` is the page's own
    /// ask, Android's COMMAND_TARGET answer (PlayerService.kt:907).
    static func decide(to: String?) -> (target: String, why: String) {
        ("self", "the page asked")
    }
}

struct TargetKind: AppKind {
    static let kind = "target"

    func handle(_ body: String, in context: BridgeContext) {
        // No page to answer: nothing to deliver to (the same rule every answering kind keeps).
        guard let webView = context.webView else { return }
        let to = parse(body)?["to"] as? String
        let answer = TargetDecision.decide(to: to)
        let message: [String: Any] = ["type": "target",
                                      "target": answer.target,
                                      "why": answer.why]
        guard let json = BridgeJSON.string(from: message) else { return }
        webView.evaluateJavaScript(
            "window.__cratarrDeliver(\(CratarrBridge.jsStringLiteral(fromJSON: json)));")
    }

    private func parse(_ body: String) -> [String: Any]? {
        guard let data = body.data(using: .utf8) else { return nil }
        return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    }
}
