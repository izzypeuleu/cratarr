// DEV-4 — `network` (app→page only, Android NetState.kt:27-42): what the connection looks like
// right now, told to the page whenever it changes. The mapper is pure over a small description
// of an `NWPath` the monitor builds, because an `NWPath` cannot be constructed in a test.
//
// Two honesties said here rather than buried in code:
// - `validated` is `path.status == .satisfied`. Android's answer carries the captive-portal
//   check; iOS cannot see one, so this is the nearest true statement, not a copy of Android's.
// - iOS cannot see a VPN as its own interface: a tunnel arrives as `NWInterfaceType.other`.
//   Android would answer `vpn`; iOS answers `other` for the same wire.

import Foundation
import Network

/// What the app knows about one `NWPath`, in plain fields a test can build.
struct NetPathDescription: Equatable, Sendable {
    /// The `NWInterfaceType` names in use, as the mapper reads them: `wifi`, `cellular`,
    /// `wiredEthernet`, `other`.
    var interfaces: Set<String>
    var satisfied: Bool
    var expensive: Bool

    init(interfaces: Set<String>, satisfied: Bool, expensive: Bool = false) {
        self.interfaces = interfaces
        self.satisfied = satisfied
        self.expensive = expensive
    }
}

/// The `network` message from a path description. RED STUB: the shape is wrong on purpose —
/// the tests name the fields the page reads (keyboard.svelte.ts reads none; app.svelte.ts's
/// `network` handler reads kind, online, validated) and this answers none of them.
enum NetStateMapper {
    static func message(from description: NetPathDescription) -> [String: Any] {
        ["type": "network"]
    }
}
