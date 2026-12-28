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
import WebKit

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

    init(path: NWPath) {
        var kinds = Set<String>()
        if path.usesInterfaceType(.wifi) { kinds.insert("wifi") }
        if path.usesInterfaceType(.cellular) { kinds.insert("cellular") }
        if path.usesInterfaceType(.wiredEthernet) { kinds.insert("wiredEthernet") }
        if path.usesInterfaceType(.other) { kinds.insert("other") }
        self.init(interfaces: kinds, satisfied: path.status == .satisfied, expensive: path.isExpensive)
    }
}

/// The `network` message from a path description: the kind the page reads, plus `online` and
/// `validated` — both honestly `path.status == .satisfied`, see the header.
enum NetStateMapper {
    static func kind(of description: NetPathDescription) -> String {
        guard description.satisfied, !description.interfaces.isEmpty else { return "none" }
        if description.interfaces.contains("wifi") { return "wifi" }
        if description.interfaces.contains("cellular") { return "cellular" }
        if description.interfaces.contains("wiredEthernet") { return "ethernet" }
        // A tunnel (or anything else iOS cannot name): Android would say `vpn`; iOS says other.
        return "other"
    }

    static func message(from description: NetPathDescription) -> [String: Any] {
        ["type": "network",
         "kind": kind(of: description),
         "online": description.satisfied,
         "validated": description.satisfied]
    }
}

/// The monitor: one `NWPathMonitor` feeding the mapper, the answer delivered to the page the
/// way kinds answer (`window.__cratarrDeliver` + a JS string literal), and only when the
/// description actually changes. Started with the page by the shell, stopped at dismantle —
/// both on the main actor, like every touch of the web view and the delivered description; the
/// monitor's own queue hops into a `@MainActor` task before delivering.
@MainActor
final class NetStateMonitor: Sendable {
    private let monitor = NWPathMonitor()
    private weak var webView: WKWebView?
    private var lastDelivered: NetPathDescription?
    /// The app→page queue (the shell hands it in at `start`): a report made before the page's
    /// shim exists is held there, not thrown away — which is what kept the page from ever
    /// learning the first network state, the latch below notwithstanding.
    private var deliveries: PageDeliveries?

    func start(webView: WKWebView, deliveries: PageDeliveries?) {
        self.webView = webView
        self.deliveries = deliveries
        monitor.pathUpdateHandler = { [weak self] path in
            guard let self else { return }
            let description = NetPathDescription(path: path)
            Task { @MainActor in
                self.deliverIfChanged(description)
            }
        }
        monitor.start(queue: DispatchQueue(label: "cratarr.netstate"))
    }

    func stop() {
        monitor.cancel()
        webView = nil
        deliveries = nil
    }

    private func deliverIfChanged(_ description: NetPathDescription) {
        guard description != lastDelivered, webView != nil else { return }
        lastDelivered = description
        guard let data = try? JSONSerialization.data(withJSONObject: NetStateMapper.message(from: description)),
              let json = String(data: data, encoding: .utf8) else { return }
        deliveries?.deliver(json)
    }
}
