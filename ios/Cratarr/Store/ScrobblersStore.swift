// LOC-5/LOC-6 — the store of this device's scrobbling sign-ins: per account (the who key,
// "@name" or "-", decision 0101) its own ListenBrainz and Last.fm sign-ins, its way and
// tracking, and its queue of plays still to go (decision 0091, device-side scrobbling: the
// app's player scrobbles itself, with sign-ins kept on the device and never sent to Cratarr's
// server).
//
// SECRETS: the ListenBrainz token, the Last.fm key, secret and session live in the iOS
// Keychain (kSecClassGenericPassword, service "app.cratarr.scrobblers", account
// "<who>.<field>") behind `SecretStoring` — never in a plain file. Names and a broken reason
// are not secrets; they live beside the secrets in `scrobblers.json` (the Store root, rewritten
// atomically, an unreadable document decodes to empty — an answer of nobody, never a crash).
//
// WAY/TRACKING: the account's choice, in a UserDefaults suite of its own (injectable, like
// Prefs.useDefaults; production uses the "app.cratarr.scrobblers" suite) — never in Prefs.swift.
//
// QUEUE: per account, one JSON document `{plays: [...], sent: {service: [play id...]}}`
// (QueueDocument), capped at 5000 plays (the oldest dropped), read and rewritten atomically
// after every change. `sent` is each service's record of the play ids it has already been
// given — the same shape web (scrobbleDevice.ts) and Android (Scrobblers.kt) keep — so a
// service with a bigger batch cap never re-sends a play the slower one has not caught up
// with. A file that still holds the old bare array of plays decodes as plays with nothing
// sent yet, and is written in the new shape from then on. The thing that POURS plays into
// the queue is the app's own player (PlaybackModel.swift) — another lane wires that; do not
// invent a caller.
//
// SENDING: `flush()` sends at most one batch per service per flush, and ONLY when tracking is
// on and the way is "device" — with the way "server", Cratarr's own tracks are Cratarr's to
// count, so nothing goes out for them. A refusal that names a signed-out condition (Last.fm
// error 4/9/10/14/26, ListenBrainz 401) marks that service's sign-in `broken` with the
// service's own message, which is what the page shows; any other failure leaves the plays
// queued for the next flush. A play leaves the queue only when EVERY service signed in to
// here (and not broken) has had it — so a service that failed never loses a play to one that
// went, and a service that answered signed-out counts as one that has NOT had its batch, so
// nothing it did not get is dropped. The queue file is re-read after the network awaits and
// the earned `sent` sets are merged into what it now says, so a play enqueued (or tracking
// turned off) while a request was in flight is never lost or resurrected.

import Foundation
import CryptoKit
import Security

// MARK: - the secret store

/// Where secrets are kept. The production store is the Keychain; a test injects an in-memory
/// one and nothing secret ever lands in a plain file.
public protocol SecretStoring: AnyObject, Sendable {
    func set(_ value: String, account: String)
    func get(_ account: String) -> String?
    func delete(_ account: String)
}

/// The Keychain: one generic password per secret, service "app.cratarr.scrobblers",
/// account "<who>.<field>".
public final class KeychainSecretStore: SecretStoring {
    static let service = "app.cratarr.scrobblers"

    public func set(_ value: String, account: String) {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecAttrAccount as String: account,
        ]
        SecItemDelete(query as CFDictionary)
        var attrs = query
        attrs[kSecValueData as String] = Data(value.utf8)
        SecItemAdd(attrs as CFDictionary, nil)
    }

    public func get(_ account: String) -> String? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var item: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &item) == errSecSuccess,
              let data = item as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }

    public func delete(_ account: String) {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecAttrAccount as String: account,
        ]
        SecItemDelete(query as CFDictionary)
    }
}

// MARK: - the transport

/// How requests go out to ListenBrainz or Last.fm. Injectable so a test records and no
/// network is touched.
public protocol ScrobbleTransport: AnyObject, Sendable {
    func send(_ request: URLRequest) async -> (status: Int, body: Data)
}

/// The real transport: one URLSession round trip, the status and the body back.
public final class URLSessionScrobbleTransport: ScrobbleTransport {
    public func send(_ request: URLRequest) async -> (status: Int, body: Data) {
        guard let (data, response) = try? await URLSession.shared.data(for: request),
              let http = response as? HTTPURLResponse else {
            return (status: 0, body: Data())
        }
        return (status: http.statusCode, body: data)
    }
}

// MARK: - the plays

/// One play waiting in the queue: what the page describes its track with, at epoch seconds.
public struct ScrobblePlay: Codable, Equatable, Sendable {
    public var id: String
    public var at: Int64
    public var artist: String
    public var title: String
    public var album: String
    public var duration_secs: Int64

    public init(id: String, at: Int64, artist: String, title: String, album: String, duration_secs: Int64) {
        self.id = id
        self.at = at
        self.artist = artist
        self.title = title
        self.album = album
        self.duration_secs = duration_secs
    }
}

// MARK: - the store

/// The non-secret half of one account's sign-ins, as it is persisted: each service's shown
/// name and, when a refusal named a signed-out condition, why it stopped.
private struct ServiceBits: Codable, Equatable, Sendable {
    var name: String
    var broken: String?
}

private struct ScrobblersDocument: Codable, Equatable, Sendable {
    var byWho: [String: [String: ServiceBits]] = [:]
}

/// The queue file's shape: the plays waiting and, per service, the ids it has already been
/// given (so a bigger batch cap never re-sends what the slower service has not caught up
/// with). The old shape — a bare array of plays — decodes into `plays` with nothing sent.
private struct QueueDocument: Codable, Equatable, Sendable {
    var plays: [ScrobblePlay] = []
    var sent: [String: Set<String>] = [:]
}

public final class ScrobblersStore: @unchecked Sendable {
    /// The queue's cap: Android keeps the same number waiting (Scrobblers.kt, 5000).
    public static let cap = 5000

    private let root: URL
    private let defaults: UserDefaults
    private let secrets: any SecretStoring
    private let transport: any ScrobbleTransport
    /// Whose the sign-ins are, at the moment of a read or a write — the session identity's key
    /// in production; a test injects its own.
    private let who: @Sendable () async -> String
    private let lock = NSLock()
    private var doc = ScrobblersDocument()

    public init(storeRoot: URL, defaults: UserDefaults, secrets: any SecretStoring,
                who: @escaping @Sendable () async -> String, transport: any ScrobbleTransport) {
        self.root = storeRoot
        self.defaults = defaults
        self.secrets = secrets
        self.who = who
        self.transport = transport
        load()
    }

    /// The who for this change: the key given (a sync half, the who already known) or the
    /// closure's — never `?? await`, an autoclosure that cannot suspend.
    private func whoOf(_ key: String?) async -> String {
        if let key { return key }
        return await who()
    }

    // MARK: sign-ins

    /// `keep` (service listenbrainz): the token sealed, the name beside it, a broken reason
    /// cleared — the sign-in works again.
    public func keepListenBrainz(token: String, name: String, who key: String? = nil) async {
        let theWho = await whoOf(key)
        secrets.set(token, account: "\(theWho).listenbrainz.token")
        bitsLocked(theWho, "listenbrainz", ServiceBits(name: name, broken: nil))
    }

    /// `forget`: the sign-in and its secrets gone; the report says null again. Each service's
    /// fields named in one place — prefix matching misses `lastfm_pending.*` (an underscore,
    /// not a dot) and leaked the pending key and secret.
    private static let fieldsPerService: [String: [String]] = [
        "listenbrainz": ["listenbrainz.token"],
        "lastfm": ["lastfm.key", "lastfm.secret", "lastfm.session",
                   "lastfm_pending.key", "lastfm_pending.secret"],
    ]

    public func forget(service: String, who key: String? = nil) async {
        let theWho = await whoOf(key)
        for field in Self.fieldsPerService[service] ?? [] {
            secrets.delete("\(theWho).\(field)")
        }
        dropBits(theWho, service)
    }

    /// The locked half of `forget` — a synchronous function, so no lock call sits in an async body.
    private func dropBits(_ key: String, _ service: String) {
        lock.lock()
        defer { lock.unlock() }
        doc.byWho[key]?[service] = nil
        persistLocked()
    }

    /// `lastfm`: the key and secret kept for the session to come (both secrets).
    public func lastFmPending(key: String, secret: String, who theWho: String? = nil) async {
        let who2 = await whoOf(theWho)
        secrets.set(key, account: "\(who2).lastfm_pending.key")
        secrets.set(secret, account: "\(who2).lastfm_pending.secret")
    }

    /// Back from Last.fm's sign-in with its token: traded for a session (`auth.getSession`,
    /// the api signature), the session and name stored, the pending key and secret gone.
    /// False when the trade did not go — the pending half stays, to try again.
    @discardableResult
    public func lastFmBack(token: String, who key: String? = nil) async -> Bool {
        let theWho = await whoOf(key)
        guard let pKey = secrets.get("\(theWho).lastfm_pending.key"),
              let pSecret = secrets.get("\(theWho).lastfm_pending.secret") else { return false }
        let params = ["method": "auth.getSession", "api_key": pKey, "token": token]
        let request = Self.lastFmRequest(params: params, secret: pSecret)
        let (status, body) = await transport.send(request)
        if let object = try? JSONSerialization.jsonObject(with: body) as? [String: Any],
           let session = object["session"] as? [String: Any],
           let sk = session["key"] as? String, let name = session["name"] as? String {
            secrets.set(pKey, account: "\(theWho).lastfm.key")
            secrets.set(pSecret, account: "\(theWho).lastfm.secret")
            secrets.set(sk, account: "\(theWho).lastfm.session")
            secrets.delete("\(theWho).lastfm_pending.key")
            secrets.delete("\(theWho).lastfm_pending.secret")
            bitsLocked(theWho, "lastfm", ServiceBits(name: name, broken: nil))
            return true
        }
        // A refusal at sign-in: Last.fm's own message, shown beside the pending half.
        if let message = Self.lastFmRefusal(status: status, body: body) {
            setBroken(service: "lastfm", reason: message, who: theWho)
        }
        return false
    }

    /// The way and tracking accessors, for the report's tests and the page's own state.
    public func way(who key: String? = nil) async -> String {
        let theWho = await whoOf(key)
        return defaults.string(forKey: "scrobble_way.\(theWho)") ?? "device"
    }

    public func tracking(who key: String? = nil) async -> Bool {
        let theWho = await whoOf(key)
        return defaults.object(forKey: "scrobble_tracking.\(theWho)") as? Bool ?? true
    }

    /// `way`: both stored; tracking OFF drops the queue (decision 0091: what was queued then is
    /// never sent later).
    public func setWay(_ way: String, tracking: Bool, who key: String? = nil) async {
        let theWho = await whoOf(key)
        defaults.set(way == "device" ? "device" : "server", forKey: "scrobble_way.\(theWho)")
        defaults.set(tracking, forKey: "scrobble_tracking.\(theWho)")
        if !tracking {
            writeQueueDoc(QueueDocument(), who: theWho)
        }
    }

    // MARK: the queue

    /// A play (or plays) this device's player counted, appended per account, capped at 5000 —
    /// the oldest dropped, an id already queued never queued twice. PARK note: the player's
    /// half of this is another lane's wiring; no caller is invented here.
    public func enqueue(_ plays: [ScrobblePlay]) async {
        guard !plays.isEmpty else { return }
        let key = await who()
        var doc = readQueueDoc(key)
        var queued = Set(doc.plays.map { $0.id })
        for p in plays where !queued.contains(p.id) {
            doc.plays.append(p)
            queued.insert(p.id)
        }
        if doc.plays.count > Self.cap {
            doc.plays = Array(doc.plays.suffix(Self.cap))
        }
        writeQueueDoc(doc, who: key)
    }

    /// How many plays wait in this account's queue.
    public func queueCount(who key: String? = nil) async -> Int {
        let theWho = await whoOf(key)
        return readQueueDoc(theWho).plays.count
    }

    private func queueURL(_ key: String) -> URL {
        root.appendingPathComponent("scrobble-queue-\(key).json", isDirectory: false)
    }

    private func readQueueDoc(_ key: String) -> QueueDocument {
        guard let data = try? Data(contentsOf: queueURL(key)) else {
            // No queue yet: nothing waits, never a crash.
            return QueueDocument()
        }
        if let doc = try? JSONDecoder().decode(QueueDocument.self, from: data) { return doc }
        // The old shape — a bare array of plays — still counts; the new shape is written
        // from the next write on.
        if let plays = try? JSONDecoder().decode([ScrobblePlay].self, from: data) {
            return QueueDocument(plays: plays)
        }
        return QueueDocument()
    }

    private func writeQueueDoc(_ doc: QueueDocument, who key: String) {
        guard let data = try? JSONEncoder().encode(doc) else { return }
        try? data.write(to: queueURL(key), options: .atomic)
    }

    // MARK: the report

    /// The report the page's Settings draws from: each service signed in to here (whose, why it
    /// stopped), and how many plays still wait for the services signed in here — 0 when none
    /// is signed in.
    public func report(who key: String? = nil) async -> [String: Any] {
        let theWho = await whoOf(key)
        var here: [String: Any] = [:]
        var signedIn = false
        for service in ["listenbrainz", "lastfm"] {
            if let bits = bitsOf(theWho, service) {
                var shown: [String: Any] = ["name": bits.name]
                if let broken = bits.broken { shown["broken"] = broken } else { shown["broken"] = NSNull() }
                here[service] = shown
                // A service here at all — even a broken one (a 401 must not make the page say
                // nothing waits) — means the queue count is the real one.
                signedIn = true
            } else {
                here[service] = NSNull()
            }
        }
        let queued = signedIn ? readQueueDoc(theWho).plays.count : 0
        return ["type": "scrobblers", "here": here, "queued": queued]
    }

    // MARK: sending

    /// What waits, sent: at most one batch per service per flush, only when tracking is on and
    /// the way is "device", and never a play that service's `sent` record already holds. A
    /// signed-out refusal marks the sign-in broken and counts as one that has NOT had its
    /// batch; any other failure stops all dropping this round. A play leaves only when every
    /// service signed in to here (and not broken) has had it. The queue is re-read after the
    /// awaits and the earned `sent` sets merged in, so nothing enqueued (or tracking turned
    /// off) during a request is lost or resurrected.
    public func flush(who key: String? = nil) async {
        let theWho = await whoOf(key)
        guard await tracking(who: theWho), await way(who: theWho) == "device" else { return }
        let queue = readQueueDoc(theWho)
        guard !queue.plays.isEmpty else { return }
        let lbToken = secrets.get("\(theWho).listenbrainz.token")
        let lfKey = secrets.get("\(theWho).lastfm.key")
        let lfSecret = secrets.get("\(theWho).lastfm.secret")
        let lfSession = secrets.get("\(theWho).lastfm.session")
        let bits = allBits(theWho)
        let now = Int64(Date().timeIntervalSince1970)
        let freshWindow = Int64(14 * 86_400)

        // What a service has not had yet: queued plays its `sent` record does not hold.
        func notYetSent(_ service: String) -> [ScrobblePlay] {
            let had = queue.sent[service] ?? []
            return queue.plays.filter { !had.contains($0.id) }
        }

        var earned: [String: Set<String>] = [:]
        /// Plays a service that answered signed-out never received: they stay, for it.
        var blocked = Set<String>()

        if let token = lbToken, bits["listenbrainz"]?.broken == nil {
            let batch = Array(notYetSent("listenbrainz").prefix(1000))
            if !batch.isEmpty {
                let outcome = await listenBrainzSubmit(token: token, plays: batch)
                switch outcome {
                case .sent:
                    earned["listenbrainz"] = Set(batch.map { $0.id })
                case .signedOut(let message):
                    setBroken(service: "listenbrainz", reason: message, who: theWho)
                    blocked.formUnion(batch.map { $0.id })
                case .failed:
                    // Nothing is dropped for this service this round: it never earned a `sent`
                    // record, so the plays it did not confirm stay queued for it.
                    break
                }
                // The world may have moved under the request: tracking off drops the queue
                // already, so nothing is written back.
                guard await tracking(who: theWho), await way(who: theWho) == "device" else { return }
            }
        }
        if let key2 = lfKey, let secret = lfSecret, let session = lfSession,
           bits["lastfm"]?.broken == nil {
            // Last.fm keeps no scrobble older than its two weeks: those are un-sendable for
            // it and never enter its batch or its `sent` record.
            let sendable = notYetSent("lastfm").filter { now - $0.at <= freshWindow }
            let batch = Array(sendable.prefix(50))
            if !batch.isEmpty {
                let outcome = await lastFmScrobble(key: key2, secret: secret, session: session, plays: batch)
                switch outcome {
                case .sent:
                    earned["lastfm"] = Set(batch.map { $0.id })
                case .signedOut(let message):
                    setBroken(service: "lastfm", reason: message, who: theWho)
                    blocked.formUnion(batch.map { $0.id })
                case .failed:
                    // Nothing is dropped for this service this round: it never earned a `sent`
                    // record, so the plays it did not confirm stay queued for it.
                    break
                }
                guard await tracking(who: theWho), await way(who: theWho) == "device" else { return }
            }
        }

        // The queue as it stands NOW — not the stale snapshot from before the awaits. What one
        // service earned is kept even when another failed: a failure never un-remembers a
        // success, or the next flush would send those plays a second time.
        var fresh = readQueueDoc(theWho)
        for (service, ids) in earned {
            fresh.sent[service] = (fresh.sent[service] ?? []).union(ids)
        }
        // The services that, right now, have a secret and are not broken: a play leaves only
        // when every one of them has it, and never when there is none.
        let bitsNow = allBits(theWho)
        var active: [String] = []
        if lbToken != nil, bitsNow["listenbrainz"]?.broken == nil { active.append("listenbrainz") }
        if lfKey != nil, lfSecret != nil, lfSession != nil, bitsNow["lastfm"]?.broken == nil {
            active.append("lastfm")
        }
        if !active.isEmpty {
            var kept: [ScrobblePlay] = []
            var dropped = false
            let nowAfter = Int64(Date().timeIntervalSince1970)
            for p in fresh.plays {
                // A play a service can never take (Last.fm keeps nothing older than its two
                // weeks) does not hold the queue: it is done with, not stuck in it. The same
                // window that chooses the batch decides the drop — one rule, both places.
                let had = active.allSatisfy { service -> Bool in
                    if service == "lastfm", nowAfter - p.at > freshWindow { return true }
                    return (fresh.sent[service] ?? []).contains(p.id)
                }
                if had, !blocked.contains(p.id) {
                    dropped = true
                } else {
                    kept.append(p)
                }
            }
            if dropped {
                // Keep `sent` bounded: only the ids of plays still queued matter now.
                let stillQueued = Set(kept.map { $0.id })
                for (service, ids) in fresh.sent {
                    fresh.sent[service] = ids.intersection(stillQueued)
                }
                fresh.plays = kept
            }
        }
        if fresh != queue {
            writeQueueDoc(fresh, who: theWho)
        }
    }

    private static func formEncoded(_ text: String) -> String {
        text.addingPercentEncoding(withAllowedCharacters: Self.unreserved) ?? text
    }

    private enum SendOutcome {
        case sent
        case signedOut(String)
        case failed
    }

    /// ListenBrainz's submit: `single` for one play, `import` for more, the token header on it.
    private func listenBrainzSubmit(token: String, plays: [ScrobblePlay]) async -> SendOutcome {
        guard let url = URL(string: "https://api.listenbrainz.org/1/submit-listens") else { return .failed }
        let payload = plays.map { p -> [String: Any] in
            var meta: [String: Any] = [
                "artist_name": p.artist,
                "track_name": p.title,
                "additional_info": ["submission_client": "Cratarr", "duration_ms": p.duration_secs * 1000],
            ]
            if !p.album.isEmpty { meta["release_name"] = p.album }
            return ["listened_at": p.at, "track_metadata": meta]
        }
        let body: [String: Any] = ["listen_type": plays.count == 1 ? "single" : "import", "payload": payload]
        guard let data = try? JSONSerialization.data(withJSONObject: body) else { return .failed }
        var request = URLRequest(url: url)
        request.httpMethod = "POST"
        request.setValue("Token \(token)", forHTTPHeaderField: "Authorization")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = data
        let (status, body2) = await transport.send(request)
        if (200..<300).contains(status) { return .sent }
        if status == 401 {
            let message = (try? JSONSerialization.jsonObject(with: body2) as? [String: Any])?["error"] as? String
                ?? "ListenBrainz refused it (401)"
            return .signedOut(message)
        }
        return .failed
    }

    /// Last.fm's scrobble: form-encoded, the api signature on it, batched (50 at most, its own
    /// cap) — one batch per flush.
    private func lastFmScrobble(key: String, secret: String, session: String,
                                plays: [ScrobblePlay]) async -> SendOutcome {
        var params: [String: String] = [
            "method": "track.scrobble",
            "api_key": key,
            "sk": session,
        ]
        for (i, p) in plays.enumerated() {
            params["artist[\(i)]"] = p.artist
            params["track[\(i)]"] = p.title
            params["timestamp[\(i)]"] = String(p.at)
            if !p.album.isEmpty { params["album[\(i)]"] = p.album }
            if p.duration_secs > 0 { params["duration[\(i)]"] = String(p.duration_secs) }
        }
        let (status, body) = await transport.send(Self.lastFmRequest(params: params, secret: secret))
        if (200..<300).contains(status),
           (try? JSONSerialization.jsonObject(with: body) as? [String: Any])?["error"] == nil {
            return .sent
        }
        if let message = Self.lastFmRefusal(status: status, body: body) { return .signedOut(message) }
        return .failed
    }

    /// One signed Last.fm request: the params, the signature, `format` and `api_sig` added,
    /// form-encoded, POSTed to ws.audioscrobbler.com.
    /// Form encoding, RFC 3986 unreserved — a name like `auth.getSession` stays itself.
    private static let unreserved = CharacterSet(
        charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-._~")

    private static func lastFmRequest(params: [String: String], secret: String) -> URLRequest {
        var request = URLRequest(url: URL(string: "https://ws.audioscrobbler.com/2.0/")!)
        request.httpMethod = "POST"
        request.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        let sig = signature(params: params, secret: secret)
        var all = params
        all["api_sig"] = sig
        all["format"] = "json"
        let form = all.sorted { $0.key < $1.key }
            .map { "\(Self.formEncoded($0.key))=\(Self.formEncoded($0.value))" }
            .joined(separator: "&")
        request.httpBody = Data(form.utf8)
        return request
    }

    /// Last.fm's own words for a signed-out refusal, from a status and a body. Error 4/9/10/14/26
    /// (authentication, key, session) names a sign-out; anything else is not one.
    static func lastFmRefusal(status: Int, body: Data) -> String? {
        guard let object = try? JSONSerialization.jsonObject(with: body) as? [String: Any],
              let code = object["error"] as? Int else { return nil }
        let message = object["message"] as? String ?? "Last.fm refused it"
        return [4, 9, 10, 14, 26].contains(code) ? message : nil
    }

    /// The signature, PURE and exactly Last.fm's documented rule: every parameter but `format`
    /// and `callback`, sorted by name, each name then value concatenated, the shared secret
    /// appended, MD5 hex.
    public static func signature(params: [String: String], secret: String) -> String {
        let text = params
            .filter { $0.key != "format" && $0.key != "callback" }
            .sorted { $0.key < $1.key }
            .reduce(into: "") { $0 += $1.key + $1.value }
            + secret
        let digest = Insecure.MD5.hash(data: Data(text.utf8))
        return digest.map { String(format: "%02x", $0) }.joined()
    }

    // MARK: - the doc's bits (names, broken reasons — not secrets)

    private func bitsOf(_ key: String, _ service: String) -> ServiceBits? {
        lock.lock()
        defer { lock.unlock() }
        return doc.byWho[key]?[service]
    }

    private func allBits(_ key: String) -> [String: ServiceBits] {
        lock.lock()
        defer { lock.unlock() }
        return doc.byWho[key] ?? [:]
    }

    private func bitsLocked(_ key: String, _ service: String, _ bits: ServiceBits) {
        lock.lock()
        defer { lock.unlock() }
        var perWho = doc.byWho[key] ?? [:]
        perWho[service] = bits
        doc.byWho[key] = perWho
        persistLocked()
    }

    private func setBroken(service: String, reason: String, who key: String) {
        if var bits = bitsOf(key, service) {
            bits.broken = reason
            bitsLocked(key, service, bits)
        } else {
            // A first-time sign-in refusing before any bits existed: the page shows
            // `lastfm: {name: "", broken: "..."}` instead of a bare null.
            bitsLocked(key, service, ServiceBits(name: "", broken: reason))
        }
    }

    private func load() {
        lock.lock()
        defer { lock.unlock() }
        let url = root.appendingPathComponent("scrobblers.json", isDirectory: false)
        guard let data = try? Data(contentsOf: url),
              let decoded = try? JSONDecoder().decode(ScrobblersDocument.self, from: data) else {
            // No document yet, or an unreadable one: nobody's — never a crash.
            doc = ScrobblersDocument()
            return
        }
        doc = decoded
    }

    /// Must be called with `lock` held.
    private func persistLocked() {
        guard let data = try? JSONEncoder().encode(doc) else { return }
        try? data.write(to: root.appendingPathComponent("scrobblers.json", isDirectory: false),
                        options: .atomic)
    }
}
