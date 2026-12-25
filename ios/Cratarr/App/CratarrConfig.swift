import Foundation

/// The spike's only configuration: where this Cratarr lives.
///
/// The address arrives as a build setting (`CRATARR_SERVER_URL`) that Xcode substitutes into the bundle's
/// `Info.plist`, so no machine's LAN address is committed and anyone can build the same layout against their own
/// server. P2.6 replaces this with a value the user enters on first run; until then a build without the setting is
/// a build that has not been told where to look, and it says so instead of showing a blank screen.
enum CratarrConfig {
    /// The rule lives in `ServerAddress` so the address this reads, the one `Prefs` stores and the
    /// one `WebShell` loads are validated the same way: "foo" must land in `MissingAddressView`
    /// rather than load an invalid page.
    static let serverURL: URL? = {
        ServerAddress.url(Bundle.main.object(forInfoDictionaryKey: "CratarrServerURL") as? String)
    }()
}
