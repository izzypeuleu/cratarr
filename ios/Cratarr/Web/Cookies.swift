// P2.3 — the page's sign-in, carried to the app's own requests.
//
// The page signs in inside the `WKWebView`, and WebKit keeps that session in the web view's own cookie store
// (`WKWebsiteDataStore`). The app's own requests — a track's bytes, a track's level, a cover's picture — travel on
// `URLSession`, which knows nothing about that store: an ephemeral session keeps a private, in-memory cookie jar of
// its own, so a fetch is anonymous and the server answers `401` ("Sign in to Cratarr.") even though the page is
// signed in on screen. That is the whole of this file's job: hand the page's cookies to those requests.
//
// Android has the same seam (`Net.cookie`, from `CookieManager`), and for the same reason.
//
// What is mirrored is one direction on purpose, and said out loud rather than left to look like a gap: the session is
// minted by the page's sign-in and only the page ever mints one. A request of ours that came back with a `Set-Cookie`
// the page did not have is not a thing this server does today — `/api/file`, `/api/track/.../gain` and
// `/api/cover/...` set none — so there is nothing yet to write back. When one of them does, the write goes into
// `WKWebsiteDataStore.default().httpCookieStore` beside `WebViewCookies`, and that is a change with its own test.

import Foundation
import WebKit

/// Where the app's own requests ask for the page's sign-in.
///
/// Asynchronous because the real answer comes from WebKit's own store, and asking it is how this file avoids keeping
/// a second copy of a session that can change under it (a sign-out, a second account, a re-sign-in in the page).
public protocol CookieProviding: AnyObject {
    /// The `Cookie` header for a request to `url`, or nil when this device has nothing to send.
    func cookieHeader(for url: URL) async -> String?
}

/// `HTTPCookie` → one request's `Cookie` header. Pure, so the rules it implements can be held to their own tests
/// without a web view, a server or a sign-in.
public enum CookieHeader {
    /// The cookies that may go to `url`, joined the way a request carries them: `name=value; name=value`.
    ///
    /// The rules are RFC 6265's, because a cookie WebKit accepted is a cookie the server meant to be sent only where
    /// it says: the domain (host-only without a leading dot, a suffix match with one), the path, `Secure` (https
    /// only), and its expiry. Nothing else is filtered — an `HttpOnly` cookie is exactly the one a non-browser client
    /// must send, and `__Host-`/`__Secure-` prefixes are about how the cookie was SET, not about who may send it.
    public static func value(of cookies: [HTTPCookie], for url: URL, now: Date = Date()) -> String? {
        guard let host = url.host?.lowercased(), !host.isEmpty else { return nil }
        let path = url.path.isEmpty ? "/" : url.path
        let secure = url.scheme?.lowercased() == "https"
        let usable = cookies.filter { cookie in
            domainMatches(cookie.domain.lowercased(), host: host)
                && pathMatches(cookie.path, requestPath: path)
                && (!cookie.isSecure || secure)
                && (cookie.expiresDate.map { $0 > now } ?? true)
        }
        guard !usable.isEmpty else { return nil }
        // RFC 6265 §5.4: the longer path first, so a cookie set for `/api` is offered before one set for `/` under the
        // same name — a server that takes the first match must get the more specific one. Equal paths keep the store's
        // order, which is the order they were set in.
        let ordered = usable.enumerated()
            .sorted { a, b in
                a.element.path.count == b.element.path.count
                    ? a.offset < b.offset
                    : a.element.path.count > b.element.path.count
            }
            .map(\.element)
        return ordered.map { "\($0.name)=\($0.value)" }.joined(separator: "; ")
    }

    /// A host-only cookie (`example.test`) is that host and no other; a dotted one (`.example.test`) is any host under
    /// it. A leading dot on a host-only cookie is not a wildcard and must not be read as one.
    static func domainMatches(_ domain: String, host: String) -> Bool {
        if domain.hasPrefix(".") {
            let bare = String(domain.dropFirst())
            return host == bare || host.hasSuffix(domain)
        }
        return host == domain
    }

    /// RFC 6265 §5.1.4: the request path is under the cookie's path either exactly, or on a `/` boundary — so a cookie
    /// for `/api` is not sent to `/apifile`.
    static func pathMatches(_ cookiePath: String, requestPath: String) -> Bool {
        let cookiePath = cookiePath.isEmpty ? "/" : cookiePath
        if cookiePath == "/" { return true }
        if requestPath == cookiePath { return true }
        guard requestPath.hasPrefix(cookiePath) else { return false }
        return cookiePath.hasSuffix("/") || requestPath.dropFirst(cookiePath.count).hasPrefix("/")
    }
}

/// The page's own cookie store, read on demand.
///
/// `WKWebsiteDataStore.default()` is the store `WebShell` gives its web view (`configuration.websiteDataStore =
/// .default()`), so this is literally the session on screen — persistent across launches, because that store is.
///
/// **Every read is on the main actor, store handed in or not.** `WKHTTPCookieStore.getAllCookies` is main-actor
/// isolated in the iOS 27 SDK, and an app that calls it from the cooperative pool — where the controller's turns run —
/// dies with `BUG IN CLIENT OF LIBDISPATCH: Assertion failed: Block was expected to execute on queue
/// [com.apple.main-thread]`. The compiler said so first and for free: `Call to main actor-isolated instance method
/// 'getAllCookies' in a synchronous nonisolated context`.
///
/// Not the whole story of that crash, and said here so nobody stops reading: the tile's artwork handler had the same
/// class of bug and was the one that still trapped afterwards (`NowPlayingArtwork`, in `NowPlaying/NowPlaying.swift`).
public final class WebViewCookies: CookieProviding, @unchecked Sendable {
    private let injected: WKHTTPCookieStore?

    public init(store: WKHTTPCookieStore? = nil) {
        self.injected = store
    }

    public func cookieHeader(for url: URL) async -> String? {
        let cookies = await allCookies()
        return CookieHeader.value(of: cookies, for: url)
    }

    /// The store's cookies, asked on the main actor — the only actor that may.
    private func allCookies() async -> [HTTPCookie] {
        await withCheckedContinuation { (continuation: CheckedContinuation<[HTTPCookie], Never>) in
            Task { @MainActor in
                let store = self.injected ?? WKWebsiteDataStore.default().httpCookieStore
                store.getAllCookies { continuation.resume(returning: $0) }
            }
        }
    }
}
