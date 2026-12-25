import Foundation

/// The spike's only configuration: where this Cratarr lives.
///
/// The address arrives as a build setting (`CRATARR_SERVER_URL`) that Xcode substitutes into the bundle's
/// `Info.plist`, so no machine's LAN address is committed and anyone can build the same layout against their own
/// server, and it is now only a **fallback**: the address the owner enters is stored in `Prefs` and wins, so a
/// build without the setting is a build that asks for the address on first run instead of showing a blank screen.
enum CratarrConfig {
    /// The rule lives in `ServerAddress` so the address this reads, the one `Prefs` stores and the
    /// one `WebShell` loads are validated the same way: "foo" must land on the entry screen
    /// rather than load an invalid page.
    static let serverURL: URL? = {
        ServerAddress.url(Bundle.main.object(forInfoDictionaryKey: "CratarrServerURL") as? String)
    }()
}
