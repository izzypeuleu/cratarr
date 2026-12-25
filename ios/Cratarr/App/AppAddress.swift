import Foundation

/// P2.6 — the launch-time decision: which address does the app open, or must the user enter one?
///
/// The order is the ownership order. What the user stored wins; the build setting is a fallback so
/// an existing developer build keeps working without being re-entered; nothing at all asks the
/// user on the entry screen. Both inputs arrive as parameters on purpose: this type is pure, so the
/// tests exercise every path without `UserDefaults` or a bundle.
enum AppAddress {
    /// What launching with this address does.
    enum Resolution: Equatable {
        /// Open the web shell at this address.
        case use(String)
        /// Nothing usable anywhere: show the entry screen.
        case askUser
    }

    /// Decides the launch address. Both values are validated with the same `ServerAddress` rule the
    /// store uses, so a whitespace-only stored value falls through exactly like an absent one.
    static func resolve(stored: String?, buildSetting: String?) -> Resolution {
        if let stored = ServerAddress.normalize(stored) {
            return .use(stored)
        }
        if let configured = ServerAddress.normalize(buildSetting) {
            return .use(configured)
        }
        return .askUser
    }
}
