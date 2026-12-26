// LOC-1/LOC-2 — the `location` kind: the page asks where this phone roughly is. A plain ask
// answers the place, or the message without numbers when the app may not or cannot say (the
// page reads any non-number as no place, momentHere.svelte.ts:39-42, and waits at most 10 s,
// so the answer comes at once from a cached fix); `op: "ask"` — the owner tapped the switch —
// asks for permission first. A plain ask with no permission yet prompts nobody: the place is
// asked for only when the owner tapped. CoreLocation sits behind the `PlaceFinding` seam so a
// test injects a fake and CoreLocation is never started in a test.

import CoreLocation
import Foundation
import WebKit

/// Where the place comes from. CoreLocation sits behind this seam so a test injects a fake and
/// CoreLocation is never started in a test.
@MainActor
protocol PlaceFinding: Sendable {
    /// The owner tapped the switch: ask for when-in-use permission.
    func askPermission() async
    /// The place, when there is one to give (a fix at most ~30 minutes old); nil when not.
    func place() async -> (lat: Double, lon: Double)?
}

/// The production finder over CoreLocation: when-in-use only, a fix at most 30 minutes old,
/// a few seconds at most to answer — the page waits at most 10 s for the whole answer.
@MainActor
final class CorePlaceFinder: NSObject, PlaceFinding {
    static let shared = CorePlaceFinder()

    /// A cached fix older than this is not good enough; a fresh one is asked for.
    private static let maxFixAgeMs: Double = 30 * 60 * 1000
    /// The most the finder waits for permission or a fix before answering without.
    private static let waitMs: UInt64 = 3_000_000_000

    private let manager = CLLocationManager()
    private var permissionWait: CheckedContinuation<Void, Never>?
    private var fixWait: CheckedContinuation<CLLocation?, Never>?

    private override init() {
        super.init()
        manager.delegate = self
    }

    func askPermission() async {
        guard manager.authorizationStatus == .notDetermined else { return }
        manager.requestWhenInUseAuthorization()
        await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
            permissionWait = continuation
            Task { @MainActor in
                try? await Task.sleep(nanoseconds: Self.waitMs)
                self.resumePermissionWait()
            }
        }
    }

    func place() async -> (lat: Double, lon: Double)? {
        let status = manager.authorizationStatus
        guard status == .authorizedWhenInUse || status == .authorizedAlways else { return nil }
        if let fix = freshFix() {
            return (fix.coordinate.latitude, fix.coordinate.longitude)
        }
        let fix = await withCheckedContinuation { (continuation: CheckedContinuation<CLLocation?, Never>) in
            fixWait = continuation
            manager.requestLocation()
            Task { @MainActor in
                try? await Task.sleep(nanoseconds: Self.waitMs)
                self.resumeFixWait(returning: nil)
            }
        }
        guard let fix else { return nil }
        return (fix.coordinate.latitude, fix.coordinate.longitude)
    }

    private func freshFix() -> CLLocation? {
        guard let fix = manager.location else { return nil }
        let ageMs = Date().timeIntervalSince(fix.timestamp) * 1000
        return ageMs <= Self.maxFixAgeMs && fix.coordinate.latitude.isFinite
            && fix.coordinate.longitude.isFinite ? fix : nil
    }

    /// Each continuation resumes at most once — the waiter that loses the race finds nil.
    private func resumePermissionWait() {
        guard let continuation = permissionWait else { return }
        permissionWait = nil
        continuation.resume()
    }

    private func resumeFixWait(returning fix: CLLocation?) {
        guard let continuation = fixWait else { return }
        fixWait = nil
        continuation.resume(returning: fix)
    }
}

extension CorePlaceFinder: CLLocationManagerDelegate {
    /// CLLocationManager calls its delegate on the thread the manager was made on — the main
    /// thread here — so the hop back into the actor is an assumption, not a wait.
    nonisolated func locationManagerDidChangeAuthorization(_ manager: CLLocationManager) {
        MainActor.assumeIsolated { self.resumePermissionWait() }
    }

    nonisolated func locationManager(_ manager: CLLocationManager, didUpdateLocations locations: [CLLocation]) {
        MainActor.assumeIsolated { self.resumeFixWait(returning: locations.last) }
    }

    nonisolated func locationManager(_ manager: CLLocationManager, didFailWithError error: Error) {
        MainActor.assumeIsolated { self.resumeFixWait(returning: nil) }
    }
}

/// The `location` surface: the finder, and where the answer goes. A test injects its own
/// deliver; the app's shared surface answers into the message's web view.
@MainActor
final class LocationSurface {
    private let finder: any PlaceFinding
    private let deliver: (@MainActor ([String: Any]) async -> Void)?
    /// Where the shared surface's answer goes — the message's own web view. Weak, like every
    /// surface's view: a dead view gets nothing.
    private weak var webView: WKWebView?

    init(finder: any PlaceFinding, deliver: (@MainActor ([String: Any]) async -> Void)? = nil) {
        self.finder = finder
        self.deliver = deliver
    }

    /// The app's own surface.
    static let shared = LocationSurface(finder: CorePlaceFinder.shared)

    /// The page's message, answered: `op: "ask"` asks the finder for permission first, then
    /// either way the answer carries `lat`/`lon` when there is a place and nothing else when
    /// there is not.
    func answer(body: String, in context: BridgeContext) async {
        if let view = context.webView { webView = view }
        if op(body) == "ask" {
            await finder.askPermission()
        }
        var report: [String: Any] = ["type": "location"]
        // The gate before JSONSerialization: a NaN or infinity aborts the process, and a
        // non-finite coordinate is no place at all.
        if let place = await finder.place(), place.lat.isFinite, place.lon.isFinite {
            report["lat"] = place.lat
            report["lon"] = place.lon
        }
        if let deliver {
            await deliver(report)
        } else {
            await deliverToWebView(report)
        }
    }

    private func op(_ body: String) -> String? {
        guard let data = body.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            return nil
        }
        return object["op"] as? String
    }

    private func deliverToWebView(_ report: [String: Any]) async {
        guard let webView else { return }
        guard let data = try? JSONSerialization.data(withJSONObject: report),
              let json = String(data: data, encoding: .utf8) else { return }
        try? await webView.evaluateJavaScript(
            "window.__cratarrDeliver(\(CratarrBridge.jsStringLiteral(fromJSON: json)));")
    }
}

/// LOC-1 — the kind.
struct LocationKind: AppKind {
    static let kind = "location"

    func handle(_ body: String, in context: BridgeContext) {
        let surface = context.location ?? LocationSurface.shared
        Task { @MainActor in
            await surface.answer(body: body, in: context)
        }
    }
}
