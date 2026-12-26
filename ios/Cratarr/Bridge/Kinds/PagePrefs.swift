// DEV-3 — `page-prefs` (prefs.svelte.ts:860): the page's own preferences, so the next launch
// opens the way the owner left it. The body is `{prefs, mine, who}` — the device's settings as
// one JSON string, the signed-in person's own as another, and whose those own are. All three
// persist (Android's MainActivity.kt:669-676), and the restore script is re-installed so the
// next document start writes them into `localStorage` before the page's own script runs
// (Android's keepPagePrefs, MainActivity.kt:981-995).

import Foundation

struct PagePrefsKind: AppKind {
    static let kind = "page-prefs"

    func handle(_ body: String, in context: BridgeContext) {
        guard let data = body.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let prefs = object["prefs"] as? String else { return }
        let who = object["who"] as? String ?? "nobody"
        Prefs.pagePrefs = prefs
        Prefs.pagePrefsWho = who
        if let mine = object["mine"] as? String {
            Prefs.keepPagePrefsOf(who, mine)
        }
        guard let webView = context.webView else { return }
        webView.evaluateJavaScript(PagePrefsRestore.script(prefs: Prefs.pagePrefs,
                                                           who: Prefs.pagePrefsWho,
                                                           mine: Prefs.pagePrefsOf(who)))
    }
}

/// The restore half of DEV-3, pure so the script's content is held to its own test: the stored
/// page prefs written into `localStorage` before the page's own script runs, mirrored from
/// Android's keepPagePrefs (MainActivity.kt:981-995). The WebShell installs it at document
/// start; `PagePrefsKind` re-installs it after every page-prefs change.
enum PagePrefsRestore {
    static func script(prefs: String?, who: String?, mine: String?) -> String {
        // A JSON array of one string is the cheapest JS string literal that survives every
        // quote, backslash and line ending the page's JSON may carry.
        func quoted(_ raw: String) -> String {
            guard let data = try? JSONSerialization.data(withJSONObject: [raw]),
                  let json = String(data: data, encoding: .utf8),
                  json.hasPrefix("["), json.hasSuffix("]") else { return "\"\"" }
            return String(json.dropFirst().dropLast())
        }
        let whoValue = who ?? "nobody"
        var sets = ""
        if let prefs {
            sets += "localStorage.setItem('cratarr-prefs', \(quoted(prefs)));"
        }
        if let mine {
            sets += "localStorage.setItem(\(quoted("cratarr-prefs" + whoValue)), \(quoted(mine)));"
        }
        return "try { localStorage.setItem('cratarr-who', \(quoted(whoValue))); \(sets) } catch (e) {}"
    }
}
