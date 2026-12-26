// DEV-1/2 — the `app` message, the one answer that carries every device fact the page's
// This device settings render from (web/src/lib/app.svelte.ts:209-272).
//
// Every field the page type-guards is carried, exactly as its guard names it — a missing one
// is a field the page reads as a default and shows as a fact about this device. What iOS does
// not have is said plainly rather than left off: no battery answer (`batteryAllowed: false`),
// no audio routes enumerated (`outputs: []`, `output: null` — Automatic), no mode switching
// (`mode: "cratarr"`), no device music permission asked yet (`deviceMusic: "unasked"`).

import UIKit

enum AppMessage {
    static func make(refused: String? = nil) -> [String: Any] {
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0"
        // `player` is the stored preference; only an unset one falls back to the device's name.
        var message: [String: Any] = [
            "type": "app",
            "version": version,
            "player": Prefs.playerName ?? UIDevice.current.name,
            "stayReady": Prefs.stayReady,
            "batteryAllowed": false,
            "outputs": [Any](),
            "output": NSNull(),
            "known": [Any](),
            "ordered": Prefs.outputOrdered,
            "downloadQuality": Prefs.downloadQuality,
            "mobileData": Prefs.mobileData,
            // Downloads over mobile are refused only when the page's control says `none`.
            "downloadOverMobile": Prefs.mobileData != "none",
            "syncBudgetGb": Prefs.syncBudgetGb,
            "syncOnlyCharging": Prefs.syncOnlyCharging,
            "levelling": Prefs.levelling,
            "levelUnknown": Prefs.levelUnknown,
            // The addresses. `server` is the legacy alias the page still reads as a fallback.
            "server": Prefs.publicAddress ?? NSNull(),
            "public": Prefs.publicAddress ?? NSNull(),
            "local": Prefs.localAddress ?? NSNull(),
            "localRefused": false,
            "preferLocal": Prefs.preferLocal,
            // The address actually in use; the page falls back to the public one when absent.
            "inUse": Prefs.preferredAddress() ?? NSNull(),
            "mode": "cratarr",
            "target": NSNull(),
            "deviceMusic": "unasked",
            "localMode": false,
            "turnsRound": false,
            "refused": refused ?? NSNull(),
        ]
        if let startStop = Prefs.startStopJSON,
           let data = startStop.data(using: .utf8),
           let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] {
            message["startStop"] = object
        } else {
            message["startStop"] = NSNull()
        }
        return message
    }
}
