// ACC-1/2/3 — the page tells the app whose it is: `account`, `nobody`, and `sign-out`.
// The `signed-out` ANSWER (ACC-4) is an app→page message, sent from the `sign-out` handler;
// it has no kind row of its own.
//
// Mirror of Android's MainActivity.kt:531-553. The identity work itself lives on
// `SessionIdentity` (Downloads.swift); the kinds parse the raw body and call it through the
// surface. Every answer travels the way the `hello` reply does: `__cratarrDeliver` on the
// message's own web view, a JSON string escaped as a JS literal.

import Foundation

// MARK: - the surface's account bodies (an extension: the surface owns queue + identity)

extension DownloadsSurface {

    /// `account` — the page's authoritative word on the signed-in name (`me.svelte.ts:32,:46`:
    /// a BARE name, `''` when signed out or when `/api/me` answers 404). Stored as an
    /// authoritative answer — the same tier as a real `/api/me` 200, so it caches.
    func setAccount(body: String) async {
        guard let data = body.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            return
        }
        // The page sends a BARE name, `''` when signed out (me.svelte.ts:32,:46); a missing
        // field reads as `''`, the way Android's `optString(name, "")` does.
        let name = object["name"] as? String ?? ""
        await identity.setAccount(name: name)
    }

    /// `nobody` — the device learns nothing: identity becomes authoritative nobody. Android
    /// does ONLY `Who.set(context, null)` (MainActivity.kt:538) — no downloads are removed
    /// here, whoever they belonged to.
    func nobody() async {
        await identity.setNobody()
    }

    /// `sign-out` — Android's order (MainActivity.kt:541-553), mirrored: (1) mark signing-out
    /// FIRST, so a late `account` message or a late authoritative read cannot re-sign the
    /// identity; (2) read the CURRENT key BEFORE invalidating (remove needs the old key);
    /// (3) with `remove`, release that key's kept downloads (nobody's `-` jobs survive unless
    /// the key was `-`); (4) invalidate and set nobody; (5) answer `{type:'signed-out'}` on
    /// this web view. Local-only: no network, no read — the answer must land fast (the page
    /// waits `within(done, 20_000)`, signOut.svelte.ts:34). Android flushes plays/scrobblers
    /// before removing; iOS has neither yet (S7's tail).
    func signOut(body: String, in context: BridgeContext) async {
        let remove: Bool
        if let data = body.data(using: .utf8),
           let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] {
            remove = object["remove"] as? Bool == true
        } else {
            remove = false
        }
        identity.markSigningOut()
        let oldKey = await identity.whoKey()
        if remove {
            _ = manager.remove(account: oldKey)
        }
        identity.completeSignOut()
        guard let webView = context.webView else { return }
        let message: [String: Any] = ["type": "signed-out"] // bare — the contract lists no fields
        guard let data = try? JSONSerialization.data(withJSONObject: message),
              let json = String(data: data, encoding: .utf8) else { return }
        try? await webView.evaluateJavaScript(
            "window.__cratarrDeliver(\(CratarrBridge.jsStringLiteral(fromJSON: json)));")
    }
}

// MARK: - the three kinds

/// `account` — the page's answer about the signed-in name.
struct AccountKind: AppKind {
    static let kind = "account"

    init() {}

    func handle(_ body: String, in context: BridgeContext) {
        let surface = context.downloads ?? DownloadsSurface.shared
        Task { await surface.setAccount(body: body) }
    }
}

/// `nobody` — the page's word that no one is signed in.
struct NobodyKind: AppKind {
    static let kind = "nobody"

    init() {}

    func handle(_ body: String, in context: BridgeContext) {
        let surface = context.downloads ?? DownloadsSurface.shared
        Task { await surface.nobody() }
    }
}

/// `sign-out` — the page is ending the session; the app answers `signed-out` on the same web view.
struct SignOutKind: AppKind {
    static let kind = "sign-out"

    init() {}

    func handle(_ body: String, in context: BridgeContext) {
        let surface = context.downloads ?? DownloadsSurface.shared
        Task { await surface.signOut(body: body, in: context) }
    }
}
