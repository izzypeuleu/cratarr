// DCK-1/DCK-2 — `snippet`: the page's ask for a track's stretch (Snippets.kt's shape:
// `play: {source, id, from, from_ms, to_ms, fade_ms, duck}` or `stop: true`), answered by riding
// the preview stretch the player ops already hold (S4, PB-22), and the playhead the page hears
// back as `{type:"snippet", at_ms}` while it plays.
//
// One difference from Android, only in machinery now: Android plays the snippet on a small player
// of its own beside the music (Snippets.kt); this app sounds the stretch on a dedicated clip node
// of the standing engine (`AVAudioClipPlayer`, ClipPlayer.swift), driven by the preview hold
// (PB-22). The library name `from` and the fade/duck dressing ARE carried here: fade_ms ramps the
// clip's own level in, and duck is the MUSIC's level under the clip (`AudioController.startClip`
// asks `output.setLevel`). The hold's own let-go is PB-23's.
//
// A snippet asked before the player is connected is LET GO: it would sound late, after its menu
// (the comment at Android's MainActivity.kt:561). No answer exists to send — the kind simply does
// nothing, exactly as Android's `player?.snippet(message)` does with a null player.

import Foundation
import WebKit

/// The ask, mapped onto the player ops' preview (pure, so the tests read the mapping itself).
enum Snippet {
    /// A `snippet.play` as the `player`/`preview` op it becomes here. A play with no source and id
    /// maps to nothing (the page never sends one).
    static func previewMessage(from play: [String: Any]) -> [String: Any]? {
        guard let source = play["source"] as? String, let id = play["id"] as? String else { return nil }
        var track: [String: Any] = ["source": source, "id": id]
        // The stretch's end (`to_ms`) is the only length the page named; the preview op reads a
        // track's `duration_secs` for where the stretch stops (PlayerOps.previewOp).
        if let toMs = finite(play["to_ms"]) {
            track["duration_secs"] = max(0, toMs) / 1000.0
        }
        var message: [String: Any] = ["type": "player", "op": "preview", "track": track]
        message["positionMs"] = max(0, finite(play["from_ms"]) ?? 0)
        // The DCK-1 dressing rides the op (review round 1): the clip player fades the clip in over
        // `fade_ms` and the controller ducks the music by `duck` for the stretch.
        if let fade = finite(play["fade_ms"]) { message["fade_ms"] = fade }
        if let duck = finite(play["duck"]) { message["duck"] = duck }
        return message
    }

    /// A `snippet.stop` ends the standing stretch (`preview-end`, PB-23).
    nonisolated(unsafe) static let stopMessage: [String: Any] = ["type": "player", "op": "preview-end"]

    /// The playhead report (DCK-2): where the clip is, `at_ms`; null as it ends, exactly Android's
    /// Snippets.listener (PagePlayer.kt:92). A non-finite position is "not known" — the same rule
    /// the reporter applies, and what keeps JSONSerialization from aborting the process.
    static func progressMessage(atMs: Double?) -> [String: Any] {
        ["type": "snippet", "at_ms": atMs.flatMap { $0.isFinite ? $0 : nil } ?? NSNull()]
    }

    static func json(from object: [String: Any]) -> String? {
        BridgeJSON.string(from: object)
    }

    /// A JSON number that is not a boolean and is finite, as Double.
    private static func finite(_ value: Any?) -> Double? {
        guard let n = value as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID(),
              n.doubleValue.isFinite else { return nil }
        return n.doubleValue
    }
}

struct SnippetKind: AppKind {
    static let kind = "snippet"

    func handle(_ body: String, in context: BridgeContext) {
        // The let-go: no player connected, no message handed, no answer sent.
        guard let player = context.player else { return }
        guard let data = body.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else { return }
        let message: [String: Any]
        if (object["stop"] as? NSNumber)?.boolValue == true {
            message = Snippet.stopMessage
        } else if let play = object["play"] as? [String: Any] {
            guard let mapped = Snippet.previewMessage(from: play) else { return }
            message = mapped
        } else {
            return
        }
        guard let json = BridgeJSON.string(from: message) else { return }
        player.send(json)
    }
}
