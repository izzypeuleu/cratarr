import WebKit

/// One message kind the page can send, handled in its own file (`Bridge/Kinds/`).
///
/// The body stays the RAW JSON STRING, never a parsed dictionary: `String` is Sendable, a
/// `[String: Any]` parsed on the WKScriptMessageHandler thread is not, and it must not cross into
/// the router's task — the handler that needs the fields re-parses where it runs (the player's
/// `handle` does). Sequencing is also not a kind's job: the bridge owns the ordered
/// `pendingPlayerMessage` chain, and a kind only says where its message goes.
///
/// Adding a kind means adding a file here, one row in `KindTable.swift` (which is generated —
/// `scripts/gen-ios-kinds.py --check` holds it to `protocol/app.json`), and one registration in
/// `KindRegistry` below. No edit to `CratarrBridge.swift`.
///
/// Handlers are `@MainActor` because WebKit calls the bridge on the main thread and the reply
/// reads `UIDevice` — a kind never runs anywhere else, so say so.
@MainActor protocol AppKind: Sendable {
    /// The `type` value in the page's message, exactly as `protocol/app.json` lists it.
    static var kind: String { get }
    /// The message: the raw body string, plus what the bridge lends the handler.
    func handle(_ body: String, in context: BridgeContext)
}

/// What the bridge lends a kind handler: the web view to reply through, and the player's
/// dispatch when a router is installed. Both are optional because a kind may not need them and
/// because the app may have no audio behind the bridge at all (then a player message is dropped,
/// exactly as before the router existed).
struct BridgeContext {
    let webView: WKWebView?
    /// nil = no audio behind this bridge; a player message is dropped.
    let player: PlayerDispatch?
    /// nil = the handler falls back to the app's own `DownloadsSurface` (see
    /// `Kinds/Downloads.swift`); a test injects one through the context instead.
    let downloads: DownloadsSurface?
    /// nil = the handler falls back to the app's own `KeptSurface` (see
    /// `Kinds/Kept.swift`); a test injects one through the context instead.
    let kept: KeptSurface?
    /// nil = the handler falls back to the app's own prober (`Kinds/NetworkTest.swift`);
    /// a test injects canned answers through the context instead.
    let prober: (any AddressProbing)?
    /// nil = the handler falls back to the system share sheet (`Kinds/Share.swift`);
    /// a test injects a recording presenter through the context instead.
    let share: (any SharePresenting)?
    /// nil = the handler falls back to the system document picker (`Kinds/ExportSave.swift`);
    /// a test injects a recording seam through the context instead.
    let export: (any ExportSaving)?
    /// nil = the handler falls back to the app's own `IndexSurface` (`Kinds/Index.swift`);
    /// a test injects one through the context instead.
    let index: IndexSurface?
    /// nil = the handler falls back to the app's own `LocationSurface` (`Kinds/Location.swift`);
    /// a test injects one through the context instead.
    let location: LocationSurface?
    /// nil = the handler falls back to the app's own `DevicePlaysSurface`
    /// (`Kinds/DevicePlays.swift`); a test injects one through the context instead.
    let plays: DevicePlaysSurface?
    /// nil = the handler falls back to the app's own `ScrobblersSurface`
    /// (`Kinds/Scrobblers.swift`); a test injects one through the context instead.
    let scrobblers: ScrobblersSurface?

    init(webView: WKWebView?, player: PlayerDispatch?, downloads: DownloadsSurface? = nil,
         kept: KeptSurface? = nil, prober: (any AddressProbing)? = nil,
         share: (any SharePresenting)? = nil, export: (any ExportSaving)? = nil,
         index: IndexSurface? = nil, location: LocationSurface? = nil,
         plays: DevicePlaysSurface? = nil, scrobblers: ScrobblersSurface? = nil) {
        self.webView = webView
        self.player = player
        self.downloads = downloads
        self.kept = kept
        self.prober = prober
        self.share = share
        self.export = export
        self.index = index
        self.location = location
        self.plays = plays
        self.scrobblers = scrobblers
    }
}

/// The kinds with a live handler, by name. Hand-written on purpose: it is one line per implemented
/// kind, and `web/tests/ios-kinds.test.ts` holds every claim here to `protocol/app.json` — a kind
/// kind the contract does not list, or one kind claimed by two handlers, fails there — and so does a
/// handler file whose one `handlers` line is missing: the test reads this registry and the
/// `Bridge/Kinds/` files 1:1, so a file with no row fails before its messages could drop silently.
@MainActor
enum KindRegistry {
    private static let handlers: [String: any AppKind] = [
        AccountDownloadsRemoveKind.kind: AccountDownloadsRemoveKind(),
        AccountKind.kind: AccountKind(),
        BatteryKind.kind: BatteryKind(),
        DownloadKind.kind: DownloadKind(),
        DownloadRemoveKind.kind: DownloadRemoveKind(),
        DeviceKind.kind: DeviceKind(),
        DeviceSetKind.kind: DeviceSetKind(),
        DevicePlaysKind.kind: DevicePlaysKind(),
        DownloadsKind.kind: DownloadsKind(),
        HelloKind.kind: HelloKind(),
        IndexAgainKind.kind: IndexAgainKind(),
        IndexLookKind.kind: IndexLookKind(),
        KeptKind.kind: KeptKind(),
        KeptSetKind.kind: KeptSetKind(),
        KeptStartAgainKind.kind: KeptStartAgainKind(),
        KeptSyncKind.kind: KeptSyncKind(),
        LocationKind.kind: LocationKind(),
        NetworkTestKind.kind: NetworkTestKind(),
        NobodyKind.kind: NobodyKind(),
        PagePrefsKind.kind: PagePrefsKind(),
        PlayerKind.kind: PlayerKind(),
        ExportSaveKind.kind: ExportSaveKind(),
        ShareKind.kind: ShareKind(),
        ScrobblersKind.kind: ScrobblersKind(),
        SignOutKind.kind: SignOutKind(),
        SnippetKind.kind: SnippetKind(),
        TargetKind.kind: TargetKind(),
    ]

    /// The handler for a kind, or nil for an unimplemented or unknown kind — both drop silently,
    /// as every kind but `hello` did before the seam.
    static func handler(for kind: String) -> (any AppKind)? {
        handlers[kind]
    }
}

/// Player messages' onward path, moved out of `CratarrBridge` unchanged: the last message handed
/// to the router is awaited by the next one, so the page's messages take their turn in the order
/// it sent them. WebKit calls the bridge on the main thread, in order, so this state is confined
/// to it and the chain starts in the order the messages arrived. (Note: a reassignment of the
/// router builds a fresh `PlayerDispatch`, so the ordered chain does not carry across.)
@MainActor
final class PlayerDispatch {
    private var pendingPlayerMessage: Task<Void, Never>?
    private let router: (String) async -> Void

    init(router: @escaping (String) async -> Void) {
        self.router = router
    }

    func send(_ body: String) {
        let previous = pendingPlayerMessage
        pendingPlayerMessage = Task {
            await previous?.value
            await router(body)
        }
    }
}
