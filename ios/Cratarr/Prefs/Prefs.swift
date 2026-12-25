import Foundation

/// P2.6 — where the app's two server addresses live, and which one to use.
///
/// The user's server is reachable at a public address (https, via a reverse proxy) and often
/// also at a local one (plain http on the LAN). This store keeps both, validates them with the
/// same rule `CratarrConfig` uses (scheme http or https, host non-empty), and answers the one
/// question WebShell will eventually ask: which address should be used?
///
/// `localVerified` deserves its own paragraph. Choosing the local address means loading plain
/// http into the web view — a security posture decision. It may only happen once the local
/// address has actually been proven to be the same server as the public one (a trust proof:
/// e.g. the server answering over both addresses with matching credentials). That proof is a
/// separate change and is NOT part of this commit. The flag exists so the address chooser
/// cannot be built unsafely by accident: it defaults to false and nothing in this commit ever
/// sets it to true, so until the proof lands, `preferredAddress` always returns the public
/// address.
enum Prefs {
    /// Error returned when an address fails `CratarrConfig`'s validation rule.
    struct InvalidAddressError: Error, CustomStringConvertible {
        let raw: String
        var description: String { "invalid address (must be http/https with a non-empty host): \(raw)" }
    }

    // The exact keys, so anything reading the defaults agrees on the spelling.
    static let publicAddressKey = "publicAddress"
    static let localAddressKey = "localAddress"
    static let preferLocalKey = "preferLocal"
    static let playerNameKey = "playerName"
    static let localVerifiedKey = "localVerified"

    /// The defaults suite to use; overridable for tests.
    private nonisolated(unsafe) static var defaults: UserDefaults = .standard

    /// Point the store at a named suite (tests use this; production never calls it).
    static func useDefaults(_ d: UserDefaults) {
        defaults = d
    }

    /// The validation rule from `CratarrConfig`, factored out so both agree.
    static func isValidAddress(_ raw: String) -> Bool {
        let address = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !address.isEmpty, !address.hasPrefix("$(") else { return false }
        guard let url = URL(string: address),
              let scheme = url.scheme?.lowercased(),
              scheme == "http" || scheme == "https",
              let host = url.host, !host.isEmpty else { return false }
        return true
    }

    static var publicAddress: String? {
        get { defaults.string(forKey: publicAddressKey) }
        set { try? setAddress(newValue, key: publicAddressKey) }
    }

    static var localAddress: String? {
        get { defaults.string(forKey: localAddressKey) }
        set { try? setAddress(newValue, key: localAddressKey) }
    }

    /// Setting either address to nil clears it; a non-nil value must pass validation or it is
    /// refused (the previous value survives untouched). The throwing form is the real API; the
    /// property setters swallow the error for convenience, callers that need to know use
    /// `setAddress` directly.
    static func setAddress(_ raw: String?, key: String) throws {
        guard let raw else {
            defaults.removeObject(forKey: key)
            return
        }
        guard isValidAddress(raw) else {
            throw InvalidAddressError(raw: raw)
        }
        defaults.set(raw, forKey: key)
    }

    static var preferLocal: Bool {
        get { defaults.bool(forKey: preferLocalKey) }
        set { defaults.set(newValue, forKey: preferLocalKey) }
    }

    static var playerName: String? {
        get { defaults.string(forKey: playerNameKey) }
        set {
            if let newValue {
                defaults.set(newValue, forKey: playerNameKey)
            } else {
                defaults.removeObject(forKey: playerNameKey)
            }
        }
    }

    /// Whether the local address has been proven to be the same server as the public one.
    /// Nothing in this commit sets this to true — see the type documentation.
    static var localVerified: Bool {
        get { defaults.bool(forKey: localVerifiedKey) }
        set { defaults.set(newValue, forKey: localVerifiedKey) }
    }

    /// Which address to use. Safe by construction: the local address is only ever returned when
    /// `preferLocal` is true AND a local address is stored AND `localVerified` is true. Until the
    /// trust proof exists, that last condition is never met and the public address wins.
    /// `preferLocal` defaults to the stored preference, so a caller cannot quietly bypass what the
    /// owner chose; the parameter exists for the tests to state both cases explicitly.
    static func preferredAddress(preferLocal: Bool? = nil) -> String? {
        let wantsLocal = preferLocal ?? Self.preferLocal
        if wantsLocal, localVerified, let local = localAddress {
            return local
        }
        return publicAddress
    }
}
