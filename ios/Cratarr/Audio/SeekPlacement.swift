// P3.6 — where a seek inside a track starts its segment (the PR #15 lesson, native side).
//
// The bug it exists for is the web player's, `ffe3f9d7`/`66a31634`: a seek asked for a place inside
// an MP3, the stream began a frame or two BELOW that place (the encoder's silence and the frame
// before it), and iOS's media stack holds nothing at an offset below what it was asked to place —
// 22 of 25 seeks never played and 7 passed the track over. The native analogue is exactly the frame
// a scheduled segment starts from:
//
//  - `floor()` of the milliseconds puts the start below the place asked. The clock in the report
//    then runs ahead of the sound, which is the web bug's shape: audio before the ask plays and the
//    ask itself is late.
//  - a frame that reaches the file's end schedules no segment of the item at all, while the rest of
//    the queue still gets scheduled — the track is passed over, silently. An MP3 whose length is an
//    estimate makes this reachable at a position the page believes is inside the track.
//
// So the rule is one line: never below the place asked, never at or past the end, never negative.
// The one-frame (0.023 ms at 44.1 kHz) lateness a ceiling costs is inaudible; the asked audio is
// never skipped. Nothing here decodes or fetches: a seek re-schedules the item already open
// (`GaplessQueuePlayer.seek`), which is what "does not re-fetch or restart it" means.

import AVFoundation

public enum SeekPlacement {
    /// The frame a seek to `ms` starts the item's segment from, for an item `length` frames long at
    /// `rate` frames per second.
    ///
    /// `ms` that is not finite, negative, or names an item of no length starts at frame 0 — a seek
    /// nowhere is the top, not a guess.
    public static func frame(forMs ms: Double,
                             length: AVAudioFramePosition,
                             rate: Double) -> AVAudioFramePosition {
        guard ms.isFinite, ms > 0, length > 0, rate > 0, rate.isFinite else { return 0 }
        let asked = ms / 1000.0 * rate
        // `isFinite` on `ms` is not enough: `1e20 ms` at 44 100 Hz is a finite `asked` far past
        // `Int64.max`, and `AVAudioFramePosition(1e20)` traps — the same refusal this file's callers
        // promise for NaN. So the clamp happens in `Double`, where nothing can trap, and the
        // conversion below only ever sees a value inside the item.
        let limit = Double(length - 1)
        guard asked.isFinite, asked < limit else { return length - 1 }
        // An integral ask is taken as it is: a ceiling on an exact frame would skip the very frame
        // asked for. Anything between two frames goes to the later one — never earlier.
        let nearest = asked.rounded()
        let placed = abs(asked - nearest) < 1e-6 ? nearest : asked.rounded(.up)
        let frame = AVAudioFramePosition(placed)
        return min(max(0, frame), length - 1)
    }
}
