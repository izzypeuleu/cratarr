// Review round 1 (minor) — the one JSON-text helper the answering kinds share. Target, Snippet and
// AudioController's page emissions use this; ExportSave keeps its own copy for the next brief.

import Foundation

enum BridgeJSON {
    /// A JSON object as its UTF-8 text, or nil when it cannot be serialized (a value JSONSerialization
    /// refuses, or the text is not UTF-8).
    static func string(from object: [String: Any]) -> String? {
        guard let data = try? JSONSerialization.data(withJSONObject: object),
              let json = String(data: data, encoding: .utf8) else { return nil }
        return json
    }
}
