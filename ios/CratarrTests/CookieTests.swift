// P2.3 — the page's sign-in, on the app's own requests.
//
// The bug this holds shut was measured on the owner's server, not guessed at: the page signs in inside the
// `WKWebView`, and the app's own `/api/file` request arrived without the session cookie and was answered `401
// {"error":"Sign in to Cratarr."}` — the page said it was playing, and nothing was fetched, so nothing was heard.
//
// Two levels are proven here, because either alone is a lie:
//   - the rule (`CookieHeader`), against cookies a server could have set: host-only, dotted, path, expiry, Secure;
//   - the wire, against a loopback server that refuses every request without the cookie — exactly the answer the real
//     server gives — so a request that arrives with the header is the only one that gets bytes.
//
// House rules for this target (see BridgeTests.swift): never `throw` from a test body and never `XCTUnwrap` — a thrown
// error here hangs CoreSymbolication for 10+ minutes — so every failure path is `guard ... else { print; XCTFail;
// return }`, and `try` never appears outside `try?`.

import XCTest
import Network
import UIKit
import WebKit

@testable import Cratarr

final class CookieTests: XCTestCase {

    // MARK: - the sign-in, as the page holds it

    /// A stand-in for `WebViewCookies`: one header, always. What is under test in the wire tests is that the header
    /// reaches the request, not how WebKit keeps it.
    private final class FixedCookies: CookieProviding {
        private let header: String?
        private(set) var asked: [URL] = []
        private let lock = NSLock()

        init(_ header: String?) { self.header = header }

        func cookieHeader(for url: URL) async -> String? {
            lock.withLock { asked.append(url) }
            return header
        }

        var askedFor: [URL] { lock.withLock { asked } }
    }

    // MARK: - a server that says no without the cookie

    /// A minimal HTTP/1.1 server on 127.0.0.1 that refuses every path without `cratarr-session=<token>` — the shape
    /// of the real server's answer (`401`, `{"error":"Sign in to Cratarr."}`) — and records the `Cookie` header it was
    /// given per path, so a test asserts what went over the wire instead of what the client meant to send.
    private final class SignInServer: @unchecked Sendable {
        private let queue = DispatchQueue(label: "cookie.loopback")
        private let listener: NWListener
        private let ready = DispatchSemaphore(value: 0)
        private var connections: [NWConnection] = []
        private let token: String
        private let files: [String: Data]
        private let gain: Data

        private let lock = NSLock()
        private var recorded: [String: String?] = [:]

        private(set) var port: UInt16 = 0

        init(token: String, files: [String: Data], gain: Data) throws {
            self.token = token
            self.files = files
            self.gain = gain
            let params = NWParameters.tcp
            params.allowLocalEndpointReuse = true
            listener = try NWListener(using: params, on: .any)
        }

        var baseURL: URL { URL(string: "http://127.0.0.1:\(port)")! }

        func start() -> Bool {
            listener.newConnectionHandler = { [weak self] connection in self?.accept(connection) }
            listener.stateUpdateHandler = { [weak self] state in
                switch state {
                case .ready:
                    self?.port = self?.listener.port?.rawValue ?? 0
                    self?.ready.signal()
                case .failed, .cancelled:
                    self?.ready.signal()
                default:
                    break
                }
            }
            listener.start(queue: queue)
            return ready.wait(timeout: .now() + 5) == .success && port != 0
        }

        func stop() {
            listener.stateUpdateHandler = nil
            listener.newConnectionHandler = nil
            queue.async {
                self.connections.forEach { $0.cancel() }
                self.connections.removeAll()
            }
            listener.cancel()
        }

        /// What the request for `path` carried, or `nil` for a request that has not arrived yet. A one-element wrapper
        /// so "arrived with no cookie" and "has not arrived" are different answers.
        func cookie(for path: String) -> String?? {
            guard let seen = lock.withLock({ recorded[path] }) else { return nil }
            return .some(seen)
        }

        /// Waits for a request to `path`, so an asynchronous caller (the tile's artwork) can be asserted on.
        @discardableResult
        func waitForCookie(for path: String, timeout: TimeInterval = 5) -> String?? {
            let deadline = Date().addingTimeInterval(timeout)
            while Date() < deadline {
                if let seen = cookie(for: path) { return seen }
                Thread.sleep(forTimeInterval: 0.02)
            }
            return nil
        }

        private func accept(_ connection: NWConnection) {
            connections.append(connection)
            connection.start(queue: queue)
            receive(connection, accumulated: Data())
        }

        private func receive(_ connection: NWConnection, accumulated: Data) {
            connection.receive(minimumIncompleteLength: 1, maximumLength: 64 * 1024) { [weak self] data, _, done, error in
                guard let self else { return }
                var buffer = accumulated
                if let data { buffer.append(data) }
                if let headerEnd = buffer.range(of: Data("\r\n\r\n".utf8)) {
                    self.respond(connection, header: buffer.prefix(headerEnd.upperBound))
                    return
                }
                if done || error != nil {
                    connection.cancel()
                    return
                }
                self.receive(connection, accumulated: buffer)
            }
        }

        private func respond(_ connection: NWConnection, header: Data) {
            let text = String(decoding: header, as: UTF8.self)
            let lines = text.components(separatedBy: "\r\n")
            guard let requestLine = lines.first?.split(separator: " "), requestLine.count >= 2 else {
                send(connection, status: "400 Bad Request", body: Data())
                return
            }
            let path = requestLine[1].split(separator: "?").first.map(String.init) ?? String(requestLine[1])
            var cookie: String?
            for line in lines.dropFirst() {
                let parts = line.split(separator: ":", maxSplits: 1)
                guard parts.count == 2, parts[0].lowercased() == "cookie" else { continue }
                cookie = parts[1].trimmingCharacters(in: .whitespaces)
            }
            lock.withLock { recorded[path] = cookie }

            guard cookie?.contains("cratarr-session=\(token)") == true else {
                send(connection, status: "401 Unauthorized",
                     body: Data(#"{"error":"Sign in to Cratarr.","signin":"/signin"}"#.utf8))
                return
            }
            if let body = files[path] {
                send(connection, status: "200 OK", body: body, type: "application/octet-stream")
                return
            }
            if path.hasSuffix("/gain") {
                send(connection, status: "200 OK", body: gain, type: "application/json")
                return
            }
            // The cover: any bytes will do; the test reads the request, not the picture.
            if path.hasPrefix("/api/cover/") {
                send(connection, status: "200 OK", body: Data([0x89, 0x50, 0x4E, 0x47]), type: "image/png")
                return
            }
            send(connection, status: "404 Not Found", body: Data())
        }

        private func send(_ connection: NWConnection, status: String, body: Data, type: String = "application/json") {
            let head = "HTTP/1.1 \(status)\r\n"
                + "Content-Type: \(type)\r\n"
                + "Content-Length: \(body.count)\r\n"
                + "Connection: close\r\n\r\n"
            send(connection, head: Data(head.utf8), body: body)
        }

        private func send(_ connection: NWConnection, head: Data, body: Data) {
            connection.send(content: head + body, completion: .contentProcessed { _ in connection.cancel() })
        }
    }

    // MARK: - fixtures

    private static let token = "t0ken"
    private static let bytes = Data((0..<4096).map { UInt8($0 % 251) })

    private func server() -> SignInServer? {
        let gain = Data(#"{"trackDown":-7.5,"albumDown":-3.25}"#.utf8)
        guard let server = try? SignInServer(token: Self.token,
                                             files: ["/api/file/fetchtest/a1": Self.bytes],
                                             gain: gain),
              server.start() else {
            XCTFail("the loopback server did not start")
            return nil
        }
        return server
    }

    private func storeRoot() -> URL {
        FileManager.default.temporaryDirectory
            .appendingPathComponent("cratarr-cookie-tests-\(UUID().uuidString)", isDirectory: true)
    }

    // MARK: - the wire: a track's bytes

    /// The claim this PR exists for: with the page's sign-in, the fetch gets its bytes; the server sees the header.
    func testAFetchCarriesThePagesSignIn() async {
        guard let server = server() else { return }
        defer { server.stop() }
        let root = storeRoot()
        defer { try? FileManager.default.removeItem(at: root) }
        let cookies = FixedCookies("cratarr-session=\(Self.token)")

        let fetcher = TrackFetcher(cookies: cookies)
        guard let result = try? await fetcher.fetch(source: "fetchtest", id: "a1",
                                                   serverBase: server.baseURL, storeRoot: root) else {
            XCTFail("the fetch threw although the sign-in was offered")
            return
        }
        XCTAssertEqual(result.bytesOnDisk, Int64(Self.bytes.count), "the bytes the server sent landed")
        XCTAssertEqual(server.cookie(for: "/api/file/fetchtest/a1") ?? nil, "cratarr-session=\(Self.token)",
                       "the request carried the page's sign-in")
        // The sign-in was asked for the very URL it went to — not the server's root, not another track's.
        XCTAssertEqual(cookies.askedFor.map(\.path), ["/api/file/fetchtest/a1"])
    }

    /// The state the app was in before this PR: no sign-in, no bytes, and the server says why. This is the answer the
    /// owner heard as "no audio" — so it is written down as a test rather than as a memory.
    func testWithoutTheSignInTheServerRefusesTheFetch() async {
        guard let server = server() else { return }
        defer { server.stop() }
        let root = storeRoot()
        defer { try? FileManager.default.removeItem(at: root) }

        let fetcher = TrackFetcher()
        let thrown = await fetchError(fetcher, server: server, root: root)
        guard let error = thrown as? TrackFetchError, case .badStatus(401) = error else {
            XCTFail("expected the server's 401 to surface as badStatus(401), got \(String(describing: thrown))")
            return
        }
        XCTAssertEqual(server.cookie(for: "/api/file/fetchtest/a1") ?? nil, nil, "nothing was offered, nothing was sent")
    }

    private func fetchError(_ fetcher: TrackFetcher, server: SignInServer, root: URL) async -> (any Error)? {
        do {
            _ = try await fetcher.fetch(source: "fetchtest", id: "a1",
                                        serverBase: server.baseURL, storeRoot: root)
            return nil
        } catch {
            return error
        }
    }

    // MARK: - the wire: a track's level

    /// A level is Cratarr's answer too, behind the same sign-in: without it the track plays at full scale.
    func testAGainAsksWithTheSignIn() async {
        guard let server = server() else { return }
        defer { server.stop() }

        let withSignIn = HTTPGainSource(cookies: FixedCookies("cratarr-session=\(Self.token)"))
        let answered = await withSignIn.downs(source: "cratarr", id: "tr-1", serverBase: server.baseURL)
        XCTAssertEqual(answered, Downs(track: -7.5, album: -3.25), "the level Cratarr gave")
        XCTAssertEqual(server.cookie(for: "/api/track/cratarr/tr-1/gain") ?? nil,
                       "cratarr-session=\(Self.token)", "the gain ask carried the page's sign-in")

        let anonymous = HTTPGainSource()
        let refused = await anonymous.downs(source: "cratarr", id: "tr-2", serverBase: server.baseURL)
        XCTAssertNil(refused, "a refused ask is 'not known', never a level")
        XCTAssertEqual(server.cookie(for: "/api/track/cratarr/tr-2/gain") ?? nil, nil, "and it sent nothing")
    }

    // MARK: - the wire: the tile's picture

    /// The third of the app's own requests. The artwork is fetched after the tile is published, so this waits for it.
    func testACoverAsksWithTheSignIn() async {
        guard let server = server() else { return }
        defer { server.stop() }
        let playing = NowPlayingItem(title: "A track", artist: nil, album: nil,
                                     coverSource: "cratarr", coverID: "tr-1",
                                     durationMs: 1000, positionMs: 0, isPaused: false,
                                     playingKey: "cratarr/tr-1")
        let tile = DeviceNowPlaying(base: server.baseURL,
                                    session: URLSession(configuration: .ephemeral),
                                    cookies: FixedCookies("cratarr-session=\(Self.token)"))
        tile.show(playing)
        _ = server.waitForCookie(for: "/api/cover/cratarr/tr-1")
        XCTAssertEqual(server.cookie(for: "/api/cover/cratarr/tr-1") ?? nil,
                       "cratarr-session=\(Self.token)", "the cover request carried the page's sign-in")
    }

    /// The reviewer's blocker, as a test: the sign-in is read asynchronously, so the track can change between the
    /// question and the request. The double below makes that window deterministic — it skips the tile while it is
    /// answering — and the claim is that the skipped track then asks the server for nothing at all: not a wasted
    /// request, and not a stale `coverTask` for the newer track's cancel to hit.
    func testATrackSkippedWhileTheSignInIsReadNeverAsksForItsCover() async {
        guard let server = server() else { return }
        defer { server.stop() }

        /// Holds the tile only to change it, from inside the lookup it is answering.
        final class SkippingCookies: CookieProviding {
            let header: String
            var skipOnPath: String?
            var tile: DeviceNowPlaying?
            init(_ header: String) { self.header = header }
            func cookieHeader(for url: URL) async -> String? {
                if let path = skipOnPath, url.path.contains(path), let tile {
                    skipOnPath = nil
                    await MainActor.run {
                        tile.show(NowPlayingItem(title: "tr-2", artist: nil, album: nil,
                                                 coverSource: "cratarr", coverID: "tr-2",
                                                 durationMs: 1000, positionMs: 0, isPaused: false,
                                                 playingKey: "cratarr/tr-2"))
                    }
                }
                return header
            }
        }

        let cookies = SkippingCookies("cratarr-session=\(Self.token)")
        let tile = DeviceNowPlaying(base: server.baseURL,
                                    session: URLSession(configuration: .ephemeral),
                                    cookies: cookies)
        cookies.tile = tile
        cookies.skipOnPath = "tr-1"

        tile.show(NowPlayingItem(title: "tr-1", artist: nil, album: nil,
                                 coverSource: "cratarr", coverID: "tr-1",
                                 durationMs: 1000, positionMs: 0, isPaused: false,
                                 playingKey: "cratarr/tr-1"))
        _ = server.waitForCookie(for: "/api/cover/cratarr/tr-2")
        XCTAssertEqual(server.cookie(for: "/api/cover/cratarr/tr-2") ?? nil,
                       "cratarr-session=\(Self.token)", "the track that plays asks for its picture")
        // Long enough for the skipped track's lookup to have finished, had it gone on to ask.
        try? await Task.sleep(nanoseconds: 300_000_000)
        XCTAssertNil(server.cookie(for: "/api/cover/cratarr/tr-1") ?? nil,
                     "the track skipped during the lookup asked for nothing")
    }

    /// The crash this PR fixes, as a test. `WKHTTPCookieStore.getAllCookies` is main-actor isolated on the iOS 27 SDK;
    /// asking it from the cooperative pool kills the app with `BUG IN CLIENT OF LIBDISPATCH: Block was expected to
    /// execute on queue [com.apple.main-thread]` — which is what a play did, 0.6 s after the bytes arrived, once
    /// P2.3 let them arrive at all. The provider has to hop to the main actor whatever store it was handed.
    func testReadingAStoresCookiesOffTheMainThreadDoesNotCrash() async {
        let store = await MainActor.run { WKWebsiteDataStore.nonPersistent().httpCookieStore }
        let cookies = WebViewCookies(store: store)
        let url = URL(string: "http://example.test/api/file/x")!
        // Detached on purpose: the cooperative pool is where the controller's turns run, and where the app died.
        let header = await Task.detached { await cookies.cookieHeader(for: url) }.value
        XCTAssertNil(header, "an empty store answers no header")
    }

    // MARK: - the rule: which cookies a request may carry

    private func cookie(_ name: String, _ value: String, domain: String, path: String = "/",
                        secure: Bool = false, expires: Date? = nil) -> HTTPCookie? {
        var properties: [HTTPCookiePropertyKey: Any] = [
            .name: name, .value: value, .domain: domain, .path: path,
        ]
        if secure { properties[.secure] = "TRUE" }
        if let expires { properties[.expires] = expires }
        return HTTPCookie(properties: properties)
    }

    /// Host-only, dotted, expired, Secure-over-http, and the `/api` vs `/apifile` boundary — the five ways a cookie
    /// that looks like the session's must NOT be sent.
    func testOnlyTheCookiesForTheServersOwnAddressGo() {
        guard let hostOnly = cookie("cratarr-session", "own", domain: "example.test"),
              let dotted = cookie("cratarr-session", "parent", domain: ".example.test"),
              let other = cookie("cratarr-session", "other", domain: "elsewhere.test"),
              let expired = cookie("cratarr-session", "old", domain: "example.test",
                                   expires: Date().addingTimeInterval(-60)),
              let secure = cookie("cratarr-session", "tls", domain: "example.test", secure: true),
              let apiOnly = cookie("scope", "api", domain: "example.test", path: "/api") else {
            XCTFail("the test's own cookies did not build")
            return
        }
        let all = [hostOnly, dotted, other, expired, secure, apiOnly]

        let plain = CookieHeader.value(of: all, for: URL(string: "http://example.test/library")!)
        XCTAssertEqual(plain, "cratarr-session=own; cratarr-session=parent",
                       "host-only and dotted go, the other host, the expired one and the Secure one do not")

        // RFC 6265 §5.4: the longer path first, so a server taking the first match gets the more specific cookie.
        let underAPI = CookieHeader.value(of: all, for: URL(string: "http://example.test/api/file/x")!)
        XCTAssertEqual(underAPI, "scope=api; cratarr-session=own; cratarr-session=parent",
                       "a cookie for /api is sent under /api, and before the ones for /")

        XCTAssertEqual(CookieHeader.value(of: all, for: URL(string: "http://example.test/apifile/x")!),
                       "cratarr-session=own; cratarr-session=parent",
                       "a cookie for /api is NOT sent to /apifile — the boundary is the slash, not the prefix")

        let tls = CookieHeader.value(of: all, for: URL(string: "https://example.test/library")!)
        XCTAssertEqual(tls, "cratarr-session=own; cratarr-session=parent; cratarr-session=tls",
                       "Secure goes where the connection is https")
    }

    func testASubdomainIsMatchedByADottedCookieAndNotByAHostOnlyOne() {
        guard let hostOnly = cookie("s", "own", domain: "example.test"),
              let dotted = cookie("t", "parent", domain: ".example.test") else {
            XCTFail("the test's own cookies did not build")
            return
        }
        XCTAssertEqual(CookieHeader.value(of: [hostOnly, dotted], for: URL(string: "http://music.example.test/")!),
                       "t=parent", "one host's own cookie is not another host's")
    }

    func testNothingToSendIsNoHeaderRatherThanAnEmptyOne() {
        XCTAssertNil(CookieHeader.value(of: [], for: URL(string: "http://example.test/")!))
        XCTAssertNil(CookieHeader.value(of: [], for: URL(string: "http://")!),
                     "a URL with no host has nothing to send to")
    }
}
