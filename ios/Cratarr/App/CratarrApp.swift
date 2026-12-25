import SwiftUI

@main
struct CratarrApp: App {
    /// The launch decision, computed once in `init` so it cannot change under a re-render.
    @State private var resolution: AppAddress.Resolution

    init() {
        // Deliberately NOT seeding: copying the build setting into `Prefs` would pin the first
        // `CRATARR_SERVER_URL` a build ever had — a rebuild with a different one would keep opening
        // the old address, because stored wins and there is no screen yet to change it. The build
        // setting stays a read-only fallback until the owner can edit the stored value.
        _resolution = State(initialValue: AppAddress.resolve(
            stored: Prefs.preferredAddress(),
            buildSetting: CratarrConfig.serverURL?.absoluteString))
    }

    var body: some Scene {
        WindowGroup {
            switch resolution {
            case .use(let address):
                if let url = ServerAddress.url(address) {
                    WebShell(server: url, playback: PlaybackModel.shared)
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
