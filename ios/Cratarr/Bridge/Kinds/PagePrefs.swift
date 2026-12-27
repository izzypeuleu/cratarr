// DEV-3 — `page-prefs` (prefs.svelte.ts:860): the page's own preferences, so the next launch
// opens the way the owner left it. The body is `{prefs, mine, who}` — the device's settings as
// one JSON string, the signed-in person's own as another, and whose those own are. All three
// persist (Android's MainActivity.kt:669-676), and the restore script is re-installed so the
// next document start writes them into `localStorage` before the page's own script runs
// (Android's keepPagePrefs, MainActivity.kt:981-995).

import Foundation
import WebKit

struct PagePrefsKind: AppKind {
    static let kind = "page-prefs"

    func handle(_ body: String, in context: BridgeContext) {
        guard let data = body.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let prefs = object["prefs"] as? String else { return }
        let who = object["who"] as? String ?? "-"
        Prefs.pagePrefs = prefs
        Prefs.pagePrefsWho = who
        if let mine = object["mine"] as? String {
            Prefs.keepPagePrefsOf(who, mine)
        }
        guard let webView = context.webView else { return }
        let script = PagePrefsRestore.script(prefs: Prefs.pagePrefs,
                                             who: Prefs.pagePrefsWho,
                                             mine: Prefs.pagePrefsOf(who))
        // The live document gets the fresh script at once; future navigations get it re-installed
        // as a `WKUserScript` (below), so a navigation before the relaunch never runs a stale one.
        webView.evaluateJavaScript(script)
        PagePrefsRestore.reinstall(script, in: webView)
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
        let whoValue = who ?? "-"
        var sets = ""
        // The deck is out of the app by the owner's order of 2026-12-27 (a bonus feature with
        // nothing to do with base functionality), so the restored settings always say the tape
        // is off, whatever the page stored (the page's own default is `effects`).
        sets += "localStorage.setItem('cratarr-prefs', \(quoted(PagePrefsRestore.withTapeOff(prefs))));"
        if let mine {
            sets += "localStorage.setItem(\(quoted("cratarr-prefs" + whoValue)), \(quoted(mine)));"
        }
        // `cratarr-who` is JSON.parsed by the page's account.ts, so it must hold a JSON string
        // of the BARE name (`"ann"`, `""`) — or JSON `null` for nobody. Storing the page's
        // `@ann` raw would parse as a user literally named @ann (Android's Who.forPage).
        let whoEntry = whoValue == "-"
            ? quoted("null")
            : quoted(quoted(String(whoValue.dropFirst())))
        return "try { localStorage.setItem('cratarr-who', \(whoEntry)); \(sets) } catch (e) {}"
    }

    /// The restored device settings with the tape deck forced off — the owner's order of
    /// 2026-12-27 (a bonus feature with nothing to do with base functionality, out of the app
    /// until much later). NOT because the knob is refused: the knob follows the wind stream
    /// (`PlayerOps.canWind`, AudioController.swift:405 and :1081) and is live on main (PB-19).
    /// Anything that does not parse as a JSON object restores as just the tape off.
    static func withTapeOff(_ prefs: String?) -> String {
        var object: [String: Any] = [:]
        if let prefs,
           let parsed = try? JSONSerialization.jsonObject(with: Data(prefs.utf8)),
           let dict = parsed as? [String: Any] {
            object = dict
        }
        object["tapeDeck"] = "off"
        guard let data = try? JSONSerialization.data(withJSONObject: object, options: [.sortedKeys]),
              let json = String(data: data, encoding: .utf8) else {
            return "{\"tapeDeck\":\"off\"}"
        }
        return json
    }

    /// The re-install: the fresh restore script back as a document-start, main-frame-only
    /// `WKUserScript`, exactly the way the WebShell installs it. `WKUserContentController` can
    /// only remove its user scripts all at once, so the bridge's port script goes back in with
    /// it, built for the origin the page is running at — the one the bridge already trusts.
    static func reinstall(_ source: String, in webView: WKWebView) {
        let controller = webView.configuration.userContentController
        controller.removeAllUserScripts()
        if let url = webView.url, let server = serverOrigin(of: url) {
            controller.addUserScript(CratarrBridge.userScript(server: server))
        }
        controller.addUserScript(
            WKUserScript(source: source, injectionTime: .atDocumentStart, forMainFrameOnly: true))
        // A reinstall must not lose the page-console script: it is a document-start script too,
        // and removeAllUserScripts() would silently drop it.
        controller.addUserScript(
            WKUserScript(source: PageConsole.userScript(),
                         injectionTime: .atDocumentStart, forMainFrameOnly: true))
    }

    /// The origin a page URL runs at: `scheme://host`, plus the port only when it is not the
    /// scheme's default — the same shape `location.origin` and the bridge's gate speak.
    private static func serverOrigin(of page: URL) -> URL? {
        guard let scheme = page.scheme, let host = page.host else { return nil }
        var components = URLComponents()
        components.scheme = scheme
        components.host = host
        components.port = page.port
        return components.url
    }
}
