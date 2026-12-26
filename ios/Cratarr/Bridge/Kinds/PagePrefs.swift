// DEV-3 — `page-prefs` (prefs.svelte.ts:860): the page's own preferences, so the next launch
// opens the way the owner left it. The body is `{prefs, mine, who}` — the device's settings as
// one JSON string, the signed-in person's own as another, and whose those own are.
//
// RED stub: registered with the real kind name and empty behaviour — nothing is persisted yet.
// The GREEN commit stores all three (Android's MainActivity.kt:669-676).

struct PagePrefsKind: AppKind {
    static let kind = "page-prefs"

    func handle(_ body: String, in context: BridgeContext) {}
}
