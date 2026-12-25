import Foundation

/// P2.6 — where the app's two server addresses live, and which one to use.
///
/// The user's server is reachable at a public address (https, via a reverse proxy) and often also
/// at a local one (plain http on the LAN). This store keeps both and answers the one question
/// `WebShell` will eventually ask: which address should be used?
///
/// **The local address is not trusted by a flag.** Loading plain http into the web view is a
/// security posture decision, and Android's `Reach.kt` does not take it on a preference: it waits
/// until that address proves it is the same Cratarr (the same `instance`, and a fresh challenge
/// signed with the key learned at the public address), because on another Wi-Fi the same address
/// may be anyone's. Two consequences, both encoded here:
///
/// - the trust is kept **in memory**, as `Reach.kt` keeps `localTrusted`: a relaunch on another
///   network must not inherit what a previous session proved;
/// - the trust is bound to the **exact pair it was proven for** — write either address and the
///   comparison no longer matches, so a trust can never vouch for a server it never saw.
///
/// Nothing in this change earns that trust: `markLocalTrusted()` is what the proof will call, and
/// until it does, `preferredAddress` returns the public address.
enum Prefs {
    /// Error returned when an address is not one.
    struct InvalidAddressError: Error, CustomStringConvertible {
        let raw: String
        var description: String { "invalid address (must be http/https with a non-empty host): \(raw)" }
    }

    // The exact keys, so anything reading the defaults agrees on the spelling.
    static let publicAddressKey = "publicAddress"
    static let localAddressKey = "localAddress"
    static let preferLocalKey = "preferLocal"
    static let playerNameKey = "playerName"

    /// The defaults suite to use; overridable for tests.
    private nonisolated(unsafe) static var defaults: UserDefaults = .standard

    /// The pair the local address was proven to be the same Cratarr at, as `public\nlocal`.
    /// In memory on purpose — see the type documentation.
    private nonisolated(unsafe) static var trustedPair: String?

    /// Point the store at a named suite (tests use this; production never calls it). The trust is
    /// dropped with it: it belongs to a session and to one pair of addresses.
    static func useDefaults(_ d: UserDefaults) {
        defaults = d
        trustedPair = nil
    }

    // MARK: - Addresses

    static var publicAddress: String? {
        defaults.string(forKey: publicAddressKey)
    }

    static var localAddress: String? {
        defaults.string(forKey: localAddressKey)
    }

    /// Stores the address as `ServerAddress.normalize` returns it, so what was validated is what is
    /// kept; nil clears it. An invalid value throws and leaves the previous one untouched.
    static func setPublicAddress(_ raw: String?) throws {
        try store(raw, at: publicAddressKey)
    }

    static func setLocalAddress(_ raw: String?) throws {
        try store(raw, at: localAddressKey)
    }

    private static func store(_ raw: String?, at key: String) throws {
        // Every write invalidates the trust, before the early return: it was recorded for one exact
        // pair, and this is a different one — or, when clearing, none at all. Doing it here rather
        // than after validation is what stops the resurrection: clear the local address, write the
        // same one back, and a stale pair must not match again and silently restore the proof.
        trustedPair = nil
        guard let raw else {
            defaults.removeObject(forKey: key)
            return
        }
        guard let address = ServerAddress.normalize(raw) else {
            throw InvalidAddressError(raw: raw)
        }
        defaults.set(address, forKey: key)
    }

    // MARK: - The rest of the preferences

    static var preferLocal: Bool {
        get { defaults.bool(forKey: preferLocalKey) }
        set { defaults.set(newValue, forKey: preferLocalKey) }
    }

    /// nil, the empty string and whitespace all clear it: a player with no name is not a player
    /// called "". The getter trims the same characters the setter does, so a name that survived a
    /// write is a name that reads back.
    static var playerName: String? {
        get {
            guard let name = defaults.string(forKey: playerNameKey)?
                .trimmingCharacters(in: .whitespacesAndNewlines), !name.isEmpty else { return nil }
            return name
        }
        set {
            let name = newValue?.trimmingCharacters(in: .whitespacesAndNewlines)
            if let name, !name.isEmpty {
                defaults.set(name, forKey: playerNameKey)
            } else {
                defaults.removeObject(forKey: playerNameKey)
            }
        }
    }

    // MARK: - Trust

    /// What the proof calls once the local address has proved it is the same Cratarr. Nothing in
    /// this change calls it.
    static func markLocalTrusted() {
        trustedPair = currentPair
    }

    /// True only for the exact pair that was proven, in this process.
    static var localVerified: Bool {
        guard let trusted = trustedPair, let pair = currentPair else { return false }
        return trusted == pair
    }

    private static var currentPair: String? {
        guard let publicAddress, let localAddress else { return nil }
        return "\(publicAddress)\n\(localAddress)"
    }

    // MARK: - The answer

    /// Which address to use. The local one only when it is preferred, present, and trusted for the
    /// pair in front of us; the public one otherwise.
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
