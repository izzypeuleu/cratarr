/// `hello` — the page announces itself and the app answers with the `app` message.
///
/// Moved out of `CratarrBridge.userContentController` byte-for-byte: evaluate
/// `window.__cratarrDeliver(...)` with `CratarrBridge.appMessage()` as a JS string literal, and
/// drop the message when there is no web view to deliver to.
struct HelloKind: AppKind {
    static let kind = "hello"

    func handle(_ body: String, in context: BridgeContext) {
        guard let webView = context.webView else { return }
        webView.evaluateJavaScript("window.__cratarrDeliver(\(CratarrBridge.jsStringLiteral(from: CratarrBridge.appMessage())));")
    }
}
