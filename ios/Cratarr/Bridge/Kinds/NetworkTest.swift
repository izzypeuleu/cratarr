// DEV-5/6 — `network-test` (app.svelte.ts:139 asks; the answer is read at :273-280): the page
// asks the app to reach each address it knows, and the app answers once about both — `local`
// and `public` are booleans, or JSON null where no address is set (the page maps any
// non-boolean to null itself), and `signedOut` says the public probe answered HTTP 401 —
// the app's own session statement, not a guess (Android MainActivity.kt:655-668).
//
// The probes go through the app's own fetch seam (`CookieProviding`, Web/Cookies.swift): the
// request carries the page's sign-in the same way TrackFetcher's do, so 401 means this
// device's stored session is really refused.

import Foundation

/// What one probe of one address came back with.
enum ProbeOutcome: Equatable, Sendable {
    case reachable
    case unreachable
    /// HTTP 401: the server answered, but refused this session.
    case unauthorized
}

/// The seam the handler probes through; the real prober is URLSession + the page's cookies,
/// a test injects its own answers.
protocol AddressProbing: Sendable {
    func probe(_ address: String) async -> ProbeOutcome
}

/// The answer dict from injected probe results. nil = the address is unset → JSON null.
/// RED STUB: the shape is wrong on purpose — the tests name `local`, `public`, `signedOut`
/// and this answers none of them.
enum NetworkTestAnswer {
    static func make(local: ProbeOutcome?, public publicProbe: ProbeOutcome?) -> [String: Any] {
        ["type": "network-test"]
    }
}

/// DEV-5/6 — the kind. RED STUB: registered, answers nothing, so the round-trip test fails
/// with no reply until the prober wiring lands.
struct NetworkTestKind: AppKind {
    static let kind = "network-test"

    func handle(_ body: String, in context: BridgeContext) {}
}
