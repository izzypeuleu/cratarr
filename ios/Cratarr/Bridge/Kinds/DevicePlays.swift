// LOC-3/LOC-4 — the `device-plays` kind: the page asks what this device played here, the app
// answers `plays` — always the array, empty when nothing was played here — the account's own
// list from `PlayedHereStore` (Store/PlayedHere.swift), the who taken from the session
// identity. The store's writer is the parked local-mode lane (PARK-1): nothing records a play
// yet, so today the answer is an empty array — honest, and the shape the page expects.

import Foundation
import WebKit

/// The `device-plays` surface: the store, and where the answer goes. A test injects its own
/// deliver; the app's shared surface answers into the message's web view.
@MainActor
final class DevicePlaysSurface {
    let store: PlayedHereStore
    private let deliver: (@MainActor ([String: Any]) async -> Void)?
    /// Where the shared surface's answer goes — the message's own web view. Weak, like every
    /// surface's view: a dead view gets nothing.
    private weak var webView: WKWebView?

    init(store: PlayedHereStore, deliver: (@MainActor ([String: Any]) async -> Void)? = nil) {
        self.store = store
        self.deliver = deliver
    }

    /// The app's own surface, the who taken from the session identity.
    static let shared = DevicePlaysSurface(store: PlayedHereStore(
        storeRoot: ((try? Store.rootURL()) ?? FileManager.default.temporaryDirectory),
        who: { await DownloadsSurface.shared.identity.whoKey() }))

    /// The answer's shape, pure over the store: `type` and the plays (id, at, count), latest
    /// first — always the array, empty when none.
    func message() async -> [String: Any] {
        let list = await store.plays().map { entry -> [String: Any] in
            ["id": entry.id, "at": entry.at, "count": entry.count]
        }
        return ["type": "device-plays", "plays": list]
    }

    /// The page's message, answered.
    func answer(in context: BridgeContext) async {
        if let view = context.webView { webView = view }
        let report = await message()
        if let deliver {
            await deliver(report)
        } else {
            await deliverToWebView(report)
        }
    }

    private func deliverToWebView(_ report: [String: Any]) async {
        guard let webView else { return }
        guard let data = try? JSONSerialization.data(withJSONObject: report),
              let json = String(data: data, encoding: .utf8) else { return }
        try? await webView.evaluateJavaScript(
            "window.__cratarrDeliver(\(CratarrBridge.jsStringLiteral(fromJSON: json)));")
    }
}

/// LOC-3 — the kind.
struct DevicePlaysKind: AppKind {
    static let kind = "device-plays"

    func handle(_ body: String, in context: BridgeContext) {
        let surface = context.plays ?? DevicePlaysSurface.shared
        Task { @MainActor in
            await surface.answer(in: context)
        }
    }
}
