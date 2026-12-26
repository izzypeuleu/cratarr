// DEV-9 — `share` (share.ts:10): the page hands `title` and `text` — the text already carries
// the URL after a newline — and the app shows the system share sheet. Android sends ACTION_SEND
// text/plain with EXTRA_SUBJECT/EXTRA_TEXT (MainActivity.kt:809-817); iOS presents
// `UIActivityViewController` with the text as the shared string and the title as its subject —
// the closest iOS has to EXTRA_SUBJECT, and what the sheet's own header shows. No reply exists
// in the protocol; there is nothing to answer.
//
// The presenter is a seam: a test injects what records, the app injects the system sheet. The
// no-window/nil-scene guard lives in the real presenter — with nothing to present from, it
// does nothing, exactly as a share request off-screen should.

import Foundation
import UIKit

/// The seam the sheet is presented through.
protocol SharePresenting: AnyObject {
    /// `presenting` nil = there is no window/scene to present from; nothing happens.
    func present(title: String?, text: String, from presenting: UIViewController?)
}

/// The real presenter: `UIActivityViewController`, text as the item, title as the subject.
final class SystemSharePresenter: SharePresenting {
    func present(title: String?, text: String, from presenting: UIViewController?) {
        guard let presenting else { return }
        let controller = UIActivityViewController(activityItems: [text], applicationActivities: nil)
        controller.title = title
        // iPhone only (this target): no popover source view is needed.
        presenting.present(controller, animated: true)
    }
}

/// The view controller a share sheet presents from: the topmost over the web view's window.
enum ShareSheet {
    static func topmost(from view: UIView?) -> UIViewController? {
        guard let window = view?.window, let root = window.rootViewController else { return nil }
        var top = root
        while let presented = top.presentedViewController { top = presented }
        return top
    }
}

/// DEV-9 — the kind: the title and text handed to the presenter — the system sheet in the app,
/// a recording presenter in a test — from the topmost view controller over the web view.
struct ShareKind: AppKind {
    static let kind = "share"

    func handle(_ body: String, in context: BridgeContext) {
        guard let data = body.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let text = object["text"] as? String else { return }
        let title = object["title"] as? String
        guard let webView = context.webView else { return }
        let presenter = context.share ?? SystemSharePresenter()
        presenter.present(title: title, text: text, from: ShareSheet.topmost(from: webView))
    }
}
