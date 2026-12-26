// DEV-1/2 — the `app` message, the one answer that carries every device fact the page's
// This device settings render from (web/src/lib/app.svelte.ts:209-272).
//
// RED stub: still the old four fields exactly as `CratarrBridge.appMessage()` held them.
// The GREEN commit widens this to the full field list.

import UIKit

enum AppMessage {
    static func make(refused: String? = nil) -> [String: Any] {
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0"
        return [
            "type": "app",
            "version": version,
            "player": UIDevice.current.name,
            "stayReady": false,
        ]
    }
}
