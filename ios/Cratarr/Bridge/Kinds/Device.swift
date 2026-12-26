// DEV-1/2 — `device` (the page asks for the device's facts again) and `device-set` (the page
// changes one of them; the app applies it and answers the full `app` message, as Android's
// MainActivity.kt:677-789 does).
//
// `device` answers exactly as `hello` does. `device-set` stores every recognised field — the
// scalar preferences in `Prefs`, the download rules in the kept store — and echoes the full
// `app` message back. There is no route enumeration on iOS: only the output-family scalars
// are stored, nothing else about audio.

import Foundation

struct DeviceKind: AppKind {
    static let kind = "device"

    func handle(_ body: String, in context: BridgeContext) {
        guard let webView = context.webView else { return }
        webView.evaluateJavaScript("window.__cratarrDeliver(\(CratarrBridge.jsStringLiteral(from: AppMessage.make())));")
    }
}

struct DeviceSetKind: AppKind {
    static let kind = "device-set"

    func handle(_ body: String, in context: BridgeContext) {
        guard let data = body.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else { return }
        var refused: String?

        if let player = object["player"] as? String { Prefs.playerName = player }
        if let quality = object["downloadQuality"] as? String { Prefs.downloadQuality = quality }
        if let mobileData = object["mobileData"] as? String { applyMobileData(mobileData, in: context) }
        // The budget is bytes in the kept store; `0` GB is no limit at all. The page's own
        // number is stored with it, so the `app` answer echoes what the page set.
        // A JSON boolean or a negative number is IGNORED, not refused: the budget is a number
        // preference, not an address (Android MainActivity.kt:771-774 refuses the same shapes).
        if let number = object["syncBudgetGb"] as? NSNumber,
           CFGetTypeID(number) != CFBooleanGetTypeID(), number.int64Value >= 0 {
            let gb = number.int64Value
            Prefs.syncBudgetGb = gb
            keptStore(in: context).setBudget(gb == 0 ? nil : gb * 1_000_000_000)
        }
        if let charging = object["syncOnlyCharging"] as? Bool {
            Prefs.syncOnlyCharging = charging
            keptStore(in: context).setRequireCharging(charging)
        }
        if let levelling = object["levelling"] as? Bool { Prefs.levelling = levelling }
        if let levelUnknown = object["levelUnknown"] as? String { Prefs.levelUnknown = levelUnknown }
        if let stayReady = object["stayReady"] as? Bool { Prefs.stayReady = stayReady }
        // `public` is the field the page sends (app.svelte.ts:144-146); `server` is its legacy
        // alias (Android MainActivity.kt:717-718 prefers `public`). An invalid one is refused
        // and named back, never swallowed.
        let rawPublic = (object["public"] as? String) ?? (object["server"] as? String)
        if let rawPublic {
            do { try Prefs.setPublicAddress(rawPublic) }
            catch { refused = rawPublic }
        }
        if let local = object["local"] as? String {
            do { try Prefs.setLocalAddress(local.isEmpty ? nil : local) }
            catch { refused = local }
        }
        if let preferLocal = object["preferLocal"] as? Bool { Prefs.preferLocal = preferLocal }
        // Start and stop is kept as the raw JSON object the page sent, echoed back in `app`.
        if let startStop = object["startStop"] as? [String: Any],
           let data = try? JSONSerialization.data(withJSONObject: startStop),
           let json = String(data: data, encoding: .utf8) {
            Prefs.startStopJSON = json
        }
        // The output-family scalars, and nothing else about audio (no route enumeration —
        // `forget` is intentionally deferred with it: no route list, nothing to forget).
        if let output = object["output"] as? String {
            Prefs.output = output
        } else if object["output"] is NSNull {
            // JSON `null` is the page's Automatic: it must clear the choice, not be ignored.
            Prefs.output = nil
        }
        if let ordered = object["ordered"] as? Bool { Prefs.outputOrdered = ordered }
        if let order = object["outputOrder"] as? [String] { Prefs.outputOrder = order }

        guard let webView = context.webView else { return }
        webView.evaluateJavaScript(
            "window.__cratarrDeliver(\(CratarrBridge.jsStringLiteral(from: AppMessage.make(refused: refused))));")
    }

    /// The D5 control, applied to the kept rules: `none` refuses downloads on an expensive
    /// interface entirely, `notDownloads` holds them off Wi-Fi, `all` holds nothing.
    private func applyMobileData(_ value: String, in context: BridgeContext) {
        let store = keptStore(in: context)
        switch value {
        case "all":
            store.setWifiOnly(false)
            store.setNoExpensive(false)
            Prefs.mobileData = value
        case "none":
            store.setWifiOnly(true)
            store.setNoExpensive(true)
            Prefs.mobileData = value
        case "notDownloads":
            store.setWifiOnly(true)
            store.setNoExpensive(false)
            Prefs.mobileData = value
        default:
            break
        }
    }

    /// The kept surface the change applies to: the context's own, else the app's shared one.
    private func keptStore(in context: BridgeContext) -> KeptStore {
        context.kept?.store ?? KeptSurface.shared.store
    }
}
