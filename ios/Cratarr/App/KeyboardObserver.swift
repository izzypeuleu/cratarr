// DEV-8 — `keyboard` (app→page only): the on-screen keyboard's height in CSS px — points on
// iOS — so the page's bottom glass stands above it (keyboard.svelte.ts:29, `set(Number(m.height)||0)`).
//
// The pure half is the frame→height arithmetic over window coordinates; the observer (below the
// shell's wiring) only converts `UIKeyboardWillChangeFrameNotification`'s end frame and delivers
// when the number changes. A dismissal arrives as the keyboard's frame at (or past) the window's
// bottom edge: the gap is 0.

import Foundation
import UIKit

/// The page's `keyboard.height` from a keyboard end frame in the window's coordinates.
/// RED STUB: answers 0 for everything, so the height test fails and the dismissal test passes
/// for the wrong reason until the real arithmetic lands.
enum KeyboardHeight {
    static func height(keyboardFrameInWindow: CGRect, windowHeight: CGFloat) -> Int {
        0
    }
}
