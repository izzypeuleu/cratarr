// DCK-1/DCK-2 — `snippet`: the page's ask for a track's stretch (Snippets.kt's shape:
// `play: {source, id, from, from_ms, to_ms, fade_ms, duck}` or `stop: true`), answered by riding
// the preview stretch the player ops already hold (S4, PB-22), and the playhead the page hears
// back as `{type:"snippet", at_ms}` while it plays.

import Foundation
import WebKit

/// Inert scaffolding (S4, red): the kind exists so the tests compile; the mapping and the
/// let-go land with the green commit.
struct SnippetKind: AppKind {
    static let kind = "snippet"

    func handle(_ body: String, in context: BridgeContext) {}
}
