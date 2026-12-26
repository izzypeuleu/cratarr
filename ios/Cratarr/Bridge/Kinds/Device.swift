// DEV-1/2 — `device` (the page asks for the device's facts again) and `device-set` (the page
// changes one of them; the app applies it and answers the full `app` message, as Android's
// MainActivity.kt:677-789 does).
//
// RED stubs: registered in the registry with the real kind names and empty behaviour — a
// `device` ask is not answered and a `device-set` change is not applied yet. The GREEN commit
// fills both.

struct DeviceKind: AppKind {
    static let kind = "device"

    func handle(_ body: String, in context: BridgeContext) {}
}

struct DeviceSetKind: AppKind {
    static let kind = "device-set"

    func handle(_ body: String, in context: BridgeContext) {}
}
