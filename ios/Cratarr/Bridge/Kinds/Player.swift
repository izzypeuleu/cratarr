/// `player` — an op for the audio. Handed to the router on the ordered chain
/// (`PlayerDispatch`); the raw body string travels, and the router re-parses it on its own task.
///
/// Moved out of `CratarrBridge.userContentController` byte-for-byte: no router installed means
/// the message is dropped, exactly as before the router existed. The chain lives in the bridge's
/// dispatch, not here — sequencing is the bridge's job, not a kind's.
struct PlayerKind: AppKind {
    static let kind = "player"

    func handle(_ body: String, in context: BridgeContext) {
        context.player?.send(body)
    }
}
