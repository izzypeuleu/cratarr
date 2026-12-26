// DEV-8 — `keyboard` (app→page only): the on-screen keyboard's height in CSS px — points on
// iOS — so the page's bottom glass stands above it (keyboard.svelte.ts:29, `set(Number(m.height)||0)`).
//
// The pure half is the frame→height arithmetic over window coordinates; the observer (below the
// shell's wiring) only converts `UIKeyboardWillChangeFrameNotification`'s end frame and delivers
// when the number changes. A dismissal arrives as the keyboard's frame at (or past) the window's
// bottom edge: the gap is 0.

import Foundation
import UIKit
import WebKit

/// The page's `keyboard.height` from a keyboard end frame in the window's coordinates: the gap
/// between the frame's top edge and the window's bottom — what the page's bottom glass stands
/// above. A dismissal arrives as the keyboard's frame at (or past) the window's bottom edge:
/// the gap is 0, and a frame taller than the window clamps to the window's height.
enum KeyboardHeight {
    static func height(keyboardFrameInWindow: CGRect, windowHeight: CGFloat) -> Int {
        guard keyboardFrameInWindow.minY < windowHeight else { return 0 }
        return Int((windowHeight - keyboardFrameInWindow.minY).rounded())
    }

    /// The notification's end frame is in SCREEN coordinates, not the window's — a window that
    /// sits away from the screen's origin would measure the gap from the wrong edge. Screen and
    /// window coordinates are both points, so the conversion is the frame shifted by the
    /// window's own position on the screen; the window gap is taken as above.
    static func height(keyboardFrameOnScreen: CGRect, windowFrame: CGRect) -> Int {
        let inWindow = keyboardFrameOnScreen.offsetBy(dx: -windowFrame.minX, dy: -windowFrame.minY)
        return height(keyboardFrameInWindow: inWindow, windowHeight: windowFrame.height)
    }
}

/// The observer half: `UIKeyboardWillChangeFrameNotification` in the shell, the end frame
/// converted into the window's coordinates, the height delivered when the number changes.
/// Started with the page by the shell, stopped at dismantle.
final class KeyboardObserver {
    private weak var webView: WKWebView?
    private var token: NSObjectProtocol?
    private var lastDelivered: Int?

    func start(webView: WKWebView) {
        self.webView = webView
        token = NotificationCenter.default.addObserver(
            forName: UIResponder.keyboardWillChangeFrameNotification, object: nil, queue: .main
        ) { [weak self] note in
            guard let self, let window = self.webView?.window,
                  let frame = (note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? NSValue)?.cgRectValue
            else { return }
            let height = KeyboardHeight.height(keyboardFrameOnScreen: frame,
                                               windowFrame: window.frame)
            guard height != self.lastDelivered, let webView = self.webView else { return }
            self.lastDelivered = height
            webView.evaluateJavaScript(
                "window.__cratarrDeliver(\(CratarrBridge.jsStringLiteral(from: ["type": "keyboard", "height": height])));")
        }
    }

    func stop() {
        if let token { NotificationCenter.default.removeObserver(token) }
        token = nil
        webView = nil
    }
}
