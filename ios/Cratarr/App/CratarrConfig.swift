import Foundation

/// The spike's only configuration: where this Cratarr lives.
///
/// The address arrives as a build setting (`CRATARR_SERVER_URL`) that Xcode substitutes into the bundle's
/// `Info.plist`, so no machine's LAN address is committed and anyone can build the same layout against their own
/// server. P2.6 replaces this with a value the user enters on first run; until then a build without the setting is
/// a build that has not been told where to look, and it says so instead of showing a blank screen.
enum CratarrConfig {
    static let serverURL: URL? = {
        guard let raw = Bundle.main.object(forInfoDictionaryKey: "CratarrServerURL") as? String else {
            return nil
        }
        let address = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        // An unset build setting survives as the literal "$(CRATARR_SERVER_URL)".
        guard !address.isEmpty, !address.hasPrefix("$(") else { return nil }
        // Only a real http(s) URL may get through: "foo" would load an invalid page in WebShell
        // instead of landing in `MissingAddressView`.
        guard let url = URL(string: address),
              let scheme = url.scheme?.lowercased(),
              scheme == "http" || scheme == "https",
              url.host != nil else { return nil }
        return url
    }()
}
