import SwiftUI

@main
struct CratarrApp: App {
    /// The launch decision, computed once in `init` so the app does not re-seed on every re-render.
    @State private var resolution: AppAddress.Resolution

    init() {
        // SEEDING, once: if nothing is stored yet but the build setting carries an address, copy it
        // into `Prefs` so the owner can edit it in the entry screen later instead of being stuck
        // with a compile-time value. From then on the stored value wins, per `AppAddress`'s order.
        // This only ever fires on the first launch of a build-with-setting; the entry screen path
        // (no setting at all) has nothing to seed.
        if Prefs.publicAddress == nil, let configured = CratarrConfig.serverURL {
            try? Prefs.setPublicAddress(configured.absoluteString)
        }
        _resolution = State(initialValue: AppAddress.resolve(
            stored: Prefs.preferredAddress(),
            buildSetting: CratarrConfig.serverURL?.absoluteString))
    }

    var body: some Scene {
        WindowGroup {
            switch resolution {
            case .use(let address):
                if let url = ServerAddress.url(address) {
                    WebShell(server: url)
                } else {
                    // Unreachable while the resolver only returns normalized addresses; kept so
                    // the shell never builds from an unvalidated string.
                    Text("Invalid server address")
                }
            case .askUser:
                ServerAddressEntryView { address in
                    // The screen already validated with the same rule, but `Prefs` is the owner of
                    // the format, so it does the storing (and throws on anything invalid).
                    guard (try? Prefs.setPublicAddress(address)) != nil else { return }
                    resolution = .use(address)
                }
            }
        }
    }
}
