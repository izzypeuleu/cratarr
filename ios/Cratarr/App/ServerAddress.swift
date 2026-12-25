import Foundation

/// One rule for "is this a server address": http(s), a non-empty host, trimmed, and never an
/// unexpanded build setting.
///
/// Shared on purpose. The address the app *checks*, the address it *stores* and the address it
/// *loads* have to be the same string — when those drift, a value can pass validation and then
/// fail to parse. `normalize` returns the value to store rather than a bare bool, so there is no
/// second place to forget the trim.
enum ServerAddress {
    /// The address as it should be stored, or nil when it is not one.
    static func normalize(_ raw: String?) -> String? {
        guard let raw else { return nil }
        let address = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        // An unset build setting survives as the literal "$(CRATARR_SERVER_URL)".
        guard !address.isEmpty, !address.hasPrefix("$(") else { return nil }
        guard let url = URL(string: address),
              let scheme = url.scheme?.lowercased(),
              scheme == "http" || scheme == "https",
              let host = url.host, !host.isEmpty else { return nil }
        return address
    }

    static func url(_ raw: String?) -> URL? {
        guard let address = normalize(raw) else { return nil }
        return URL(string: address)
    }
}
