// DEV-7 — `battery` (app.svelte.ts:181, "Allow background listening"; Android MainActivity.kt:799
// opens its battery-optimisation dialog or the settings app). iOS has no equivalent — there is
// no battery-optimisation exemption to ask for — and the protocol has no `battery` reply the
// page could read: the one fact the page needs, `batteryAllowed: false`, already rides the
// `app` message (AppMessage.swift, Lane A). So this handler answers nothing, on purpose.

import Foundation

/// DEV-7 — the kind: registered so the message is not an unknown drop, and silent because no
/// answer exists.
struct BatteryKind: AppKind {
    static let kind = "battery"

    func handle(_ body: String, in context: BridgeContext) {}
}
