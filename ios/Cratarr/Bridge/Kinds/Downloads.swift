// KPT-1/6/7/8/9 — the page's Downloads surface: the `downloads` ask answered (tracks, bytes,
// `who`), `download` enqueued, `download-remove` (ids or all), `account-downloads-remove`.
//
// Every answer travels the way the `hello` reply does: `__cratarrDeliver` on the message's own
// web view, a JSON string escaped as a JS literal. The `downloads` ask is answered on arrival,
// and each of this surface's own operations (an enqueue, a removal, an account's removal)
// re-emits the report, so the page's list moves without asking again. The `kept` re-emits are
// another surface's (`kept` is not answered here).
//
// Whose: the app's session identity. The one sign-in this app has is the page's, in the web
// view's cookie store (#61), so the identity is read the way the app's own requests carry it —
// `/api/me` asked with those cookies against the configured server — and never from a string the
// caller supplies. Each job is attributed at enqueue with the SAME identity the answer will
// name, as the key `@name` (or `-` for nobody's), the shape Android's `Who.keyOf` uses.

import Foundation
import WebKit

/// Where the signed-in account's name comes from. The cookie header is already taken (on the
/// main actor, where WebKit's store answers); the fetch itself needs nothing but strings, so a
/// test can answer without a server. nil = nobody, AUTHORITATIVELY (no session, or a server
/// with sign-in off — `/api/me` answering 404). A read that could not be made (offline,
/// timeout, a 5xx — anything that is not the server's own answer) THROWS: it is not an
/// answer about who is signed in, and nothing may be cached from it.
enum MeReadError: Error { case unavailable }

protocol MeFetching: Sendable {
    func name(cookieHeader: String?, serverBase: URL) async throws -> String?
}

/// The real read: Cratarr's `/api/me`, the same read the page makes (web/src/lib/me.svelte.ts).
struct HTTPMeFetcher: MeFetching {
    init() {}

    func name(cookieHeader: String?, serverBase: URL) async throws -> String? {
        guard let url = URL(string: "api/me", relativeTo: serverBase) else {
            throw MeReadError.unavailable
        }
        var request = URLRequest(url: url)
        if let cookieHeader {
            request.setValue(cookieHeader, forHTTPHeaderField: "Cookie")
        }
        let data: Data
        let response: URLResponse
        do {
            (data, response) = try await URLSession.shared.data(for: request)
        } catch {
            throw MeReadError.unavailable
        }
        guard let http = response as? HTTPURLResponse else { throw MeReadError.unavailable }
        if http.statusCode == 404 { return nil } // sign-in off: the server's own nobody
        guard http.statusCode == 200,
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            throw MeReadError.unavailable
        }
        return object["name"] as? String
    }
}

/// The app's session identity, read once and cached until asked for again. Who a download is
/// attributed to at enqueue and who the `downloads` answer names come from this one place.
@MainActor
final class SessionIdentity {
    /// Fixed, for a test or a caller that already knows: the key is used as it is, no read.
    private let fixedWho: String?
    /// Sendable-constrained on purpose: the jar crosses an await to read `/api/me`, and
    /// `CookieProviding` alone promises nothing about that (`WebViewCookies` is @unchecked
    /// Sendable, so the real jar fits).
    private let cookies: (any CookieProviding & Sendable)?
    private let serverBase: URL
    private let fetcher: MeFetching
    /// nil = nothing read yet; `String?` = the read's answer (nil inside = nobody).
    private var cachedName: String??
    /// The sign-out gate: raised before anything of the session is taken apart, so a late
    /// `account` message or a late authoritative read cannot sign the identity back in
    /// (Android's `Sessions.signingOut`, Sessions.kt:99). It stays latched: iOS has no
    /// page-load session-following flow yet that would clear it (Android's afterLoad does).
    private var signingOut = false

    init(cookies: (any CookieProviding & Sendable)? = nil,
                fetcher: MeFetching = HTTPMeFetcher(), serverBase: URL) {
        self.fixedWho = nil
        self.cookies = cookies
        self.serverBase = serverBase
        self.fetcher = fetcher
    }

    /// The test fixture: the key stands in for a session, no read is made.
    init(fixedWho: String?) {
        self.fixedWho = fixedWho
        self.cookies = nil
        self.serverBase = URL(string: "http://127.0.0.1:1/")!
        self.fetcher = HTTPMeFetcher()
        self.cachedName = .some(nil)
    }

    /// Whose the device's things are now: `@name`, or `-` for nobody's — the key Android's
    /// `Who.keyOf` uses, which is what a job's `account` is stored as.
    func whoKey() async -> String {
        if let fixedWho { return fixedWho }
        if cachedName == nil {
            if signingOut {
                // The gate: a read landing after sign-out began is a late answer, not an
                // authoritative one — nothing may re-sign the identity (Sessions.signingOut,
                // MainActivity.kt:534-535). Nobody's stands without asking the server.
                cachedName = .some(nil)
            } else {
                // The header is read here, on the main actor, where WebKit's cookie store answers;
                // the fetch itself carries only strings, so no cookie jar crosses an await.
                let meURL = URL(string: "api/me", relativeTo: serverBase) ?? serverBase
                let header = await cookies?.cookieHeader(for: meURL)
                do {
                    let name = try await fetcher.name(cookieHeader: header, serverBase: serverBase)
                    // Only an authoritative answer is kept: a read that could not be made says
                    // nothing about who is signed in, and holding it would pin a transient
                    // failure onto every later attribution and report.
                    cachedName = .some(name)
                } catch {
                    // Not an answer. The cache stays empty, so the next ask asks again.
                }
            }
        }
        guard let name = cachedName ?? nil, !name.isEmpty else { return "-" }
        return "@\(name)"
    }

    /// Forgets the cached read, so the next ask reads the server again — an account switch
    /// made elsewhere is visible at the next attribution or report. A fixed who is never
    /// read, so there is nothing to forget.
    func invalidate() {
        guard fixedWho == nil else { return }
        cachedName = nil
    }

    // MARK: - the page's account messages (ACC-1/2/3)

    /// `account` — the page's authoritative answer about the signed-in name (`me.svelte.ts:32`:
    /// a bare name; `''` when signed out or when `/api/me` answers 404). Stored the same tier
    /// as a real `/api/me` 200: it caches, so attributions follow it without another read.
    /// Refused while the sign-out gate is up.
    func setAccount(name: String) {
        guard fixedWho == nil, !signingOut else { return }
        cachedName = .some(name.isEmpty ? nil : name)
    }

    /// `nobody` — authoritative nobody, ungated (Android MainActivity.kt:538 does only
    /// `Who.set(context, null)` here): no downloads are removed by this message.
    func setNobody() {
        guard fixedWho == nil else { return }
        cachedName = .some(nil)
    }

    /// `sign-out` step 1 — raise the gate FIRST, so an answer landing while the account's
    /// things are being taken apart cannot re-sign the identity (MainActivity.kt:541-543).
    func markSigningOut() {
        guard fixedWho == nil else { return }
        signingOut = true
    }

    /// `sign-out` step 4 — the identity becomes nobody's; the gate stays up (iOS has no
    /// page-load flow that would clear it yet; that is the session-following lane's).
    func completeSignOut() {
        guard fixedWho == nil else { return }
        cachedName = .some(nil)
    }
}

/// The `downloads` message the page reads (DownloadedTrack, web/src/lib/app.svelte.ts:83-93):
/// the tracks kept, their bytes, whose they are. Pure, so the shape is held to its own test.
enum DownloadsReport {
    /// One job as the page's DownloadedTrack. A track that is on this device is one the owner
    /// chose (`manual`), and a job with no total from any response carries no percent — none is
    /// invented.
    static func track(_ job: DownloadJob) -> [String: Any] {
        var download: [String: Any] = [
            "id": job.key,
            "state": state(of: job),
            "bytes": job.bytesOnDisk,
        ]
        if let total = job.totalBytes, total > 0 {
            download["percent"] = Double(job.bytesOnDisk) * 100.0 / Double(total)
        }
        var track: [String: Any] = [
            "source": job.source,
            "id": job.id,
            "manual": true,
            "download": download,
        ]
        track["name"] = job.name ?? NSNull()
        track["artist"] = job.artist ?? NSNull()
        track["album"] = job.album ?? NSNull()
        track["album_id"] = job.albumId ?? NSNull()
        return track
    }

    /// The queue's state in the page's own words: `waiting` is a job the queue has not picked up
    /// (or put back), `downloading` one mid-transfer.
    private static func state(of job: DownloadJob) -> String {
        switch job.state {
        case .pending: return "waiting"
        case .running: return "downloading"
        case .done: return "done"
        case .failed: return "failed"
        }
    }

    /// The whole message: the jobs whose stored account is `who` (an account sees only what it
    /// holds, decision 0101), their bytes summed, and `who` itself back as it was named.
    static func message(jobs: [DownloadJob], who: String) -> [String: Any] {
        let theirs = jobs.filter { $0.account == who }.sorted { $0.key < $1.key }
        let tracks = theirs.map(track)
        let bytes = theirs.reduce(Int64(0)) { $0 + $1.bytesOnDisk }
        return [
            "type": "downloads",
            "tracks": tracks,
            "bytes": bytes,
            "who": who,
        ]
    }
}

/// One downloads surface for one app: the queue, the identity, and the answering.
///
/// The bridge knows nothing of downloads — it hands every handler its `BridgeContext`, and a
/// context without a surface falls back to the app's own instance, built the way
/// `PlaybackModel.shared` is (the resolved address, the Store root, the web view's cookie jar).
/// That fallback is the production wiring; a test injects its own through the context.
@MainActor
final class DownloadsSurface {
    let manager: DownloadManager
    let serverBase: URL
    let identity: SessionIdentity

    init(manager: DownloadManager, serverBase: URL, identity: SessionIdentity) {
        self.manager = manager
        self.serverBase = serverBase
        self.identity = identity
    }

    /// The app's own surface. One per process, like `PlaybackModel.shared`.
    static let shared: DownloadsSurface = {
        let resolution = AppAddress.resolve(
            stored: Prefs.preferredAddress(),
            buildSetting: CratarrConfig.serverURL?.absoluteString)
        let base: URL
        switch resolution {
        case .use(let address):
            base = ServerAddress.url(address) ?? CratarrConfig.serverURL ?? Bundle.main.bundleURL
        case .askUser:
            base = CratarrConfig.serverURL ?? Bundle.main.bundleURL
        }
        let root = (try? Store.rootURL()) ?? FileManager.default.temporaryDirectory
        return DownloadsSurface(
            manager: DownloadManager(storeRoot: root),
            serverBase: base,
            identity: SessionIdentity(cookies: WebViewCookies(), fetcher: HTTPMeFetcher(),
                                      serverBase: base))
    }()

    /// The page's message, delivered the way `hello`'s reply is: a JS string literal into
    /// `__cratarrDeliver` on this web view. No view, no answer — nothing to deliver to.
    func emit(in context: BridgeContext) async {
        guard let webView = context.webView else { return }
        let who = await identity.whoKey()
        let message = DownloadsReport.message(jobs: manager.snapshot(), who: who)
        guard let data = try? JSONSerialization.data(withJSONObject: message),
              let json = String(data: data, encoding: .utf8) else { return }
        try? await webView.evaluateJavaScript(
            "window.__cratarrDeliver(\(CratarrBridge.jsStringLiteral(fromJSON: json)));")
    }

    // MARK: - the kinds' bodies, re-parsed here (AppKind hands the RAW JSON STRING)

    /// `downloads` — the ask, answered.
    func answer(in context: BridgeContext) async {
        await emit(in: context)
    }

    /// `download` — enqueue each track the page described, attributed to the session identity.
    func download(body: String, in context: BridgeContext) async {
        guard let data = body.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let tracks = object["tracks"] as? [[String: Any]] else { return }
        let who = await identity.whoKey()
        for track in tracks {
            guard let source = track["source"] as? String,
                  let id = track["id"] as? String else { continue }
            let name = track["name"] as? String
            let artist = track["artist"] as? String
            let album = track["album"] as? String
            let albumId = track["album_id"] as? String
            manager.enqueue(source: source, id: id, serverBase: serverBase, account: who,
                            name: name, artist: artist, album: album, albumId: albumId)
        }
        manager.start()
        await emit(in: context)
    }

    /// `download-remove` — these ids (their files with them), or everything with `all: true`.
    func remove(body: String, in context: BridgeContext) async {
        guard let data = body.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else { return }
        if object["all"] as? Bool == true {
            manager.removeAll()
        } else if let ids = object["ids"] as? [String] {
            manager.remove(ids: ids)
        } else {
            return
        }
        await emit(in: context)
    }

    /// `account-downloads-remove` — one account's downloads go (decision 0101), the jobs whose
    /// stored account is the message's. The page sends the BARE name it displayed
    /// (SyncPart.svelte:49 shows the string raw and :90 sends it back); the queue's jobs are
    /// keyed the way Android's `Who.keyOf` keys them — `@name`, or `-` for nobody's — so the
    /// name is normalized here (MainActivity.kt:556), and an already-keyed one passes through.
    func accountRemove(body: String, in context: BridgeContext) async {
        guard let data = body.data(using: .utf8),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let account = object["account"] as? String else { return }
        let key: String
        if account.isEmpty {
            key = "-" // nobody's jobs: attributed `-` at enqueue
        } else if account.hasPrefix("@") {
            key = account
        } else {
            key = "@\(account)"
        }
        manager.remove(account: key)
        await emit(in: context)
    }
}

// MARK: - the four kinds

/// `downloads` — the page asks for what this device keeps; it is answered on arrival and again
/// after each of this surface's own changes.
struct DownloadsKind: AppKind {
    static let kind = "downloads"

    init() {}

    func handle(_ body: String, in context: BridgeContext) {
        let surface = context.downloads ?? DownloadsSurface.shared
        Task { await surface.answer(in: context) }
    }
}

/// `download` — keep these tracks on this device, in the quality the settings say (the queue's
/// own fetch asks the configured server; a quality choice arrives with the settings surface).
struct DownloadKind: AppKind {
    static let kind = "download"

    init() {}

    func handle(_ body: String, in context: BridgeContext) {
        let surface = context.downloads ?? DownloadsSurface.shared
        Task { await surface.download(body: body, in: context) }
    }
}

/// `download-remove` — take downloads off the device: these (by their download id), or all.
struct DownloadRemoveKind: AppKind {
    static let kind = "download-remove"

    init() {}

    func handle(_ body: String, in context: BridgeContext) {
        let surface = context.downloads ?? DownloadsSurface.shared
        Task { await surface.remove(body: body, in: context) }
    }
}

/// `account-downloads-remove` — one account's downloads go; asked at the account's sign-out from
/// the settings page (SyncPart), not at sign-out itself.
struct AccountDownloadsRemoveKind: AppKind {
    static let kind = "account-downloads-remove"

    init() {}

    func handle(_ body: String, in context: BridgeContext) {
        let surface = context.downloads ?? DownloadsSurface.shared
        Task { await surface.accountRemove(body: body, in: context) }
    }
}
