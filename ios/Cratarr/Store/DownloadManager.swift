// P5.2 — a durable download queue over the Store layout, executed through a background
// URLSession, with ETag-guarded resume.
//
// Why ETag: P3.2's ranged fetcher resumes from whatever bytes are on disk. When the file the
// server resolves `/api/file/<source>/<id>` to has changed between the original request and the
// resume, a plain `Range: bytes=<n>-` still gets a helpful `206` — and appending splices the tail
// of one recording onto the head of another. The server guards against this when asked
// (`server/crates/served/src/serve/files.rs`: `range_stands` checks the validator, the `ETag`,
// and answers the whole body with `200` when it no longer matches), but only if the client sends
// the validator back as `If-Range`. So the manager persists the ETag of every response with the
// job, sends `If-Range` on every resume, and treats a `200` answer as "start from zero": the
// incoming body replaces the partial file entirely. A splice therefore cannot happen by
// construction: either the server says the bytes continue the same file (`206`), or they are
// replaced wholesale (`200`).
//
// Durability: the queue is one JSON document next to the tracks in the Store root
// (`<root>/downloads.json`), rewritten atomically after every state change and reloaded on init.
// A relaunch — or the system killing the suspended process — finds the pending jobs with their
// ETags and byte counts and continues them.
//
// Transport: downloads run through `URLSessionConfiguration.background`, which is what survives
// suspension. The seam between that and the queue logic is `DownloadTransporting`: the real
// transport hands the manager the response head (status, ETag, Content-Range) and then the
// delegate's finished-download temp file, which the manager moves or appends into the path
// `Store.fileURL` builds — never an invented path. The temp file a background download delegate
// receives is deleted the moment `didFinishDownloadingTo` returns, so the transport contract is
// that the handler consumes it synchronously on the delegate queue. Tests inject a fake transport
// and drive the same logic deterministically; the real handoff across a process suspension is
// device-only (see ios/ROADMAP.md P5.2's gate).

import Foundation

/// The head of one download response: everything the queue logic decides from.
public struct DownloadResponseHead: Sendable {
    public let statusCode: Int
    /// The server's validator (`ETag`), persisted with the job and sent back as `If-Range`.
    public let etag: String?
    /// Raw `Content-Range` of a `206`, e.g. `bytes 40000-99999/100000`.
    public let contentRange: String?
    /// `Content-Length` of this response's body.
    public let contentLength: Int64?

    public init(statusCode: Int, etag: String? = nil, contentRange: String? = nil, contentLength: Int64? = nil) {
        self.statusCode = statusCode
        self.etag = etag
        self.contentRange = contentRange
        self.contentLength = contentLength
    }
}

/// One HTTP round-trip of a download. `onHead` runs when the response head arrives and may throw
/// to abort before the body is consumed; `onBodyFile` receives the body as a file that must be
/// consumed synchronously before returning (the background session deletes it afterwards).
public protocol DownloadTransporting: AnyObject, Sendable {
    func run(_ request: URLRequest,
             onHead: @escaping @Sendable (DownloadResponseHead) throws -> Void,
             onBodyFile: @escaping @Sendable (URL) throws -> Void) async throws
}

/// What one transport round-trip handed back, written from inside the transport's Sendable
/// closures and read afterwards. `appended`/`replaced` are set by the body-file handler, which
/// consumes the temp file synchronously (the background session deletes it on return).
private final class Received: @unchecked Sendable {
    var head: DownloadResponseHead?
    var appended: Int64?
    var replaced: Int64?
}

public enum DownloadManagerError: Error, CustomStringConvertible {
    /// The source or id cannot name a path inside the Store (Store's own refusal).
    case cannotPlaceInStore(source: String, id: String)
    /// A `206` whose Content-Range does not start exactly at the resume offset: appending would
    /// splice mismatched bytes in, so the attempt is refused and the partial file left untouched.
    case badContentRange(String)
    /// A status the manager cannot act on.
    case serverStatus(Int)
    /// The body delivered fewer bytes than its headers declared.
    case shortBody(expected: Int64, got: Int64)

    public var description: String {
        switch self {
        case .cannotPlaceInStore(let source, let id):
            return "source/id \"\(source)\"/\"\(id)\" cannot name a path inside the store"
        case .badContentRange(let range):
            return "server's Content-Range \"\(range)\" does not match the resume offset"
        case .serverStatus(let code): return "server answered \(code)"
        case .shortBody(let expected, let got):
            return "download cut short: expected \(expected) bytes, got \(got)"
        }
    }
}

/// One entry of the durable queue. Everything here survives a relaunch: the ETag is what makes
/// the next attempt splice-safe, the byte count is where the resume asks to start.
public struct DownloadJob: Codable, Equatable, Sendable {
    public enum State: String, Codable, Sendable {
        case pending, running, done, failed
    }

    public let source: String
    public let id: String
    /// The base the endpoint `/api/file/<source>/<id>` hangs off.
    public let serverBase: URL
    /// The account whose download this is, as the app's session identity named it at enqueue
    /// (`@name`, or `-` for nobody's) — the same string the `downloads` answer carries as `who`.
    /// nil only for a queue document an older app wrote.
    public let account: String?
    /// The track as the page described it at `download`; carried back verbatim in the
    /// `downloads` answer (DownloadedTrack). nil for a legacy queue document.
    public let name: String?
    public let artist: String?
    public let album: String?
    public let albumId: String?
    /// The last response's `ETag`, sent back as `If-Range` on resume.
    public var etag: String?
    /// Bytes of this file already in the Store.
    public var bytesOnDisk: Int64
    /// The total the last response named for this file (a `206`'s Content-Range, a `200`'s
    /// Content-Length): nil when no response ever named one, and then the download has no
    /// percent — none is invented.
    public var totalBytes: Int64?
    public var state: State
    /// Why the last attempt did not finish, if it did not.
    public var lastError: String?

    public var key: String { "\(source)/\(id)" }

    public init(source: String, id: String, serverBase: URL, account: String? = nil,
                name: String? = nil, artist: String? = nil, album: String? = nil,
                albumId: String? = nil, etag: String? = nil, bytesOnDisk: Int64 = 0,
                totalBytes: Int64? = nil, state: State, lastError: String? = nil) {
        self.source = source
        self.id = id
        self.serverBase = serverBase
        self.account = account
        self.name = name
        self.artist = artist
        self.album = album
        self.albumId = albumId
        self.etag = etag
        self.bytesOnDisk = bytesOnDisk
        self.totalBytes = totalBytes
        self.state = state
        self.lastError = lastError
    }
    /// The job re-described: the identity and the track facts of the newest enqueue. `lets` copy,
    /// the transfer state (`etag`, `bytesOnDisk`, `totalBytes`, `lastError`) is carried as it is.
    func withTrackFacts(account: String?, name: String?, artist: String?,
                        album: String?, albumId: String?) -> DownloadJob {
        DownloadJob(source: source, id: id, serverBase: serverBase, account: account,
                    name: name, artist: artist, album: album, albumId: albumId,
                    etag: etag, bytesOnDisk: bytesOnDisk, totalBytes: totalBytes,
                    state: state, lastError: lastError)
    }
}

public final class DownloadManager: @unchecked Sendable {
    private let root: URL
    private let transport: DownloadTransporting
    private let queueURL: URL
    private let lock = NSLock()
    private var jobs: [String: DownloadJob] = [:]
    private var runner: Task<Void, Never>?
    /// Which `start()` the current runner belongs to. `pause()` cancels the old task, but the
    /// cancellation is only observed at its next suspension point — an immediate `start()` must
    /// not let the old loop keep picking jobs (two transfers on one file) or clear the NEW runner
    /// on exit. Every `start()` bumps this, so the old loop's generation check fails at once.
    private var runnerID = 0

    /// The queue lives next to the tracks, inside the Store root, so it is covered by the same
    /// backup exclusion and a test can point a manager at a throwaway root.
    public init(storeRoot: URL, transport: DownloadTransporting? = nil) {
        self.root = storeRoot
        self.transport = transport ?? BackgroundURLSessionTransport()
        self.queueURL = storeRoot.appendingPathComponent("downloads.json", isDirectory: false)
        loadQueue()
    }

    // MARK: - queue

    /// Adds a job (or re-arms a pending/failed one). Done jobs stay done: enqueueing a finished
    /// download again is a no-op. The account and the track facts are whatever the page described
    /// and the session identity named at THIS enqueue — a re-armed job takes the newest telling.
    /// Returns the job as queued, or nil when Store refuses the source/id — a page-supplied id
    /// that could escape the store never becomes a job.
    @discardableResult
    public func enqueue(source: String, id: String, serverBase: URL, account: String? = nil,
                        name: String? = nil, artist: String? = nil, album: String? = nil,
                        albumId: String? = nil) -> DownloadJob? {
        guard Store.pathComponents(source: source, id: id) != nil else { return nil }
        lock.lock()
        defer { lock.unlock() }
        let key = "\(source)/\(id)"
        if var existing = jobs[key] {
            if existing.state == .done { return existing }
            existing.state = .pending
            existing = existing.withTrackFacts(account: account, name: name, artist: artist,
                                               album: album, albumId: albumId)
            jobs[key] = existing
            persistLocked()
            return existing
        }
        let job = DownloadJob(source: source, id: id, serverBase: serverBase, account: account,
                              name: name, artist: artist, album: album, albumId: albumId,
                              etag: nil, bytesOnDisk: 0, totalBytes: nil, state: .pending,
                              lastError: nil)
        jobs[key] = job
        persistLocked()
        return job
    }

    /// Starts (or resumes) the runner: pending jobs are attempted serially until none are left.
    public func start() {
        lock.lock()
        defer { lock.unlock() }
        guard runner == nil else { return }
        runnerID &+= 1
        let myID = runnerID
        runner = Task { [weak self] in
            await self?.runQueue(generation: myID)
        }
    }

    /// Stops attempting. A job mid-transfer is put back to pending; its partial file is the
    /// resume input for the next `start()`.
    public func pause() {
        let task: Task<Void, Never>? = withLock {
            let t = runner
            runner = nil
            if let key = jobs.first(where: { $0.value.state == .running })?.key {
                jobs[key]?.state = .pending
                persistLocked()
            }
            return t
        }
        task?.cancel()
    }

    public func waitUntilIdle() async {
        let task = withLock { runner }
        if let task { _ = await task.value }
    }

    /// A sorted snapshot, for the page and for tests: ETags and byte counts included.
    public func snapshot() -> [DownloadJob] {
        withLock { Array(jobs.values).sorted { $0.key < $1.key } }
    }

    /// `download-remove`: ids are `"<source>/<id>"` strings from the page. Each resolves through
    /// `Store.fileURL` — the same builder that placed the file — so an id that could escape the
    /// store (`..`, separators, null bytes) is refused before anything is deleted, and only the
    /// file inside the root is touched. The queue entry goes with the file.
    @discardableResult
    public func remove(ids: [String]) -> [String] {
        withLock {
            var removed: [String] = []
            for raw in ids {
                guard let sep = raw.firstIndex(of: "/") else { continue }
                let source = String(raw[..<sep])
                let id = String(raw[raw.index(after: sep)...])
                guard let url = Store.fileURL(root: root, source: source, id: id) else { continue }
                try? FileManager.default.removeItem(at: url)
                Store.forgetComplete(root: root, source: source, id: id)
                jobs.removeValue(forKey: raw)
                removed.append(raw)
            }
            persistLocked()
            return removed
        }
    }

    /// `account-downloads-remove`: takes the jobs (and their files) whose stored account equals
    /// `key` — the same `@name`/`-` string the jobs were attributed with at enqueue. A job
    /// enqueued signed-out (nil) is NOT taken here: only its own ids or `removeAll` take it.
    @discardableResult
    public func remove(account key: String) -> [String] {
        withLock {
            var removed: [String] = []
            for (jobKey, job) in jobs where job.account == key {
                if let url = Store.fileURL(root: root, source: job.source, id: job.id) {
                    try? FileManager.default.removeItem(at: url)
                }
                Store.forgetComplete(root: root, source: job.source, id: job.id)
                jobs.removeValue(forKey: jobKey)
                removed.append(jobKey)
            }
            persistLocked()
            return removed
        }
    }

    /// `download-remove` with `all`: every job and its file goes, whoever holds it.
    @discardableResult
    public func removeAll() -> [String] {
        withLock {
            var removed: [String] = []
            for job in jobs.values {
                if let url = Store.fileURL(root: root, source: job.source, id: job.id) {
                    try? FileManager.default.removeItem(at: url)
                }
                Store.forgetComplete(root: root, source: job.source, id: job.id)
                removed.append(job.key)
            }
            jobs.removeAll()
            persistLocked()
            return removed
        }
    }

    /// Marks a job done, as a finished transfer would. Test seam (and the 416-completion path's
    /// shape): the byte count and the named total are recorded together. Returns false for a key
    /// that is not a live job.
    @discardableResult
    public func markDone(key jobKey: String, bytes: Int64, total: Int64?) -> Bool {
        withLock {
            guard var job = jobs[jobKey] else { return false }
            job.state = .done
            job.bytesOnDisk = bytes
            if let total { job.totalBytes = total }
            job.lastError = nil
            jobs[jobKey] = job
            persistLocked()
            return true
        }
    }

    // MARK: - persistence

    private func loadQueue() {
        guard let data = try? Data(contentsOf: queueURL) else { return }
        guard let decoded = try? JSONDecoder().decode([DownloadJob].self, from: data) else {
            print("DOWNLOAD queue at \(queueURL.path) is unreadable; starting with an empty queue")
            return
        }
        withLock {
            // `runQueue` persists `.running` before the transfer starts, so a process killed
            // mid-download leaves `.running` on disk — and no one is going to run it. Nothing was
            // running when the manager was constructed: every stranded `.running` job goes back to
            // `.pending`, with its ETag and byte count intact, and the normalised queue is written
            // back so a crash during the next attempt does not re-read the stale state.
            var normalized: [DownloadJob] = []
            for var job in decoded {
                if job.state == .running { job.state = .pending }
                normalized.append(job)
            }
            jobs = Dictionary(normalized.map { ($0.key, $0) }, uniquingKeysWith: { a, _ in a })
            persistLocked()
        }
    }

    /// Must be called with `lock` held.
    private func persistLocked() {
        let jobs = Array(jobs.values).sorted { $0.key < $1.key }
        guard let data = try? JSONEncoder().encode(jobs) else { return }
        try? data.write(to: queueURL, options: .atomic)
    }

    // MARK: - execution

    private func runQueue(generation myID: Int) async {
        // A pass keeps attempting a job only while it is making progress: a partial transfer that
        // grew the file is retried immediately (the connection dropped, the rest is still there),
        // but an attempt that gained no bytes has hit a persistent condition (server down,
        // network gone) and would otherwise spin forever — it stays pending for the next start().
        var stalled = Set<String>()
        while !Task.isCancelled {
            let picked: DownloadJob? = withLock {
                // This generation was superseded (a pause() + start() came through while we were
                // mid-transfer): the new runner owns the queue now, we touch nothing further.
                guard runnerID == myID,
                      let job = jobs.values.first(where: { $0.state == .pending && !stalled.contains($0.key) }) else {
                    return nil
                }
                jobs[job.key]?.state = .running
                persistLocked()
                return jobs[job.key]
            }
            guard let pickedAt = picked?.bytesOnDisk, let job = picked else { break }
            await runJob(job, generation: myID)
            // This runner's generation is over (paused, or a newer start() took over): stop
            // without touching anything else — in particular without clearing the NEW runner.
            if !withLock({ runnerID == myID }) || Task.isCancelled { break }
            withLock {
                if let now = jobs[job.key], now.state == .pending, now.bytesOnDisk == pickedAt {
                    stalled.insert(job.key)
                }
            }
        }
        withLock {
            if runnerID == myID, runner != nil { runner = nil }
        }
    }

    private func runJob(_ job: DownloadJob, generation myID: Int) async {
        let key = job.key
        /// How this response's ETag may update the job's validator. `.merge` keeps-or-replaces
        /// (the original semantics: a validator the response actually carried sticks, an absent
        /// one leaves the standing one — right for a 206, whose bytes ARE the ones the standing
        /// validator covered, or a failure, which carried no new validator at all). `.set`
        /// replaces UNCONDITIONALLY, nil included: a `200` put a whole different file on disk, so
        /// whatever validator the previous file had must not survive attached to these bytes.
        enum ValidatorUpdate { case merge(String?), set(String?) }
        let finish: (DownloadJob.State, ValidatorUpdate, String?, Int64?, Int64?) -> Void = { [weak self] state, etagUpdate, error, bytes, total in
            guard let self else { return }
            self.lock.lock()
            defer { self.lock.unlock() }
            // This attempt's generation is over (superseded by a newer start()): the new runner
            // owns the job now — a stale finish from a cancelled attempt must not overwrite what
            // the new runner recorded.
            guard self.runnerID == myID else { return }
            if var existing = self.jobs[key] {
                existing.state = state
                switch etagUpdate {
                case .merge(let etag): existing.etag = etag ?? existing.etag
                case .set(let etag): existing.etag = etag
                }
                existing.lastError = error
                if let bytes { existing.bytesOnDisk = bytes }
                // Only a response that NAMED a total records one — none is invented. The last
                // naming stands: a later response without a total (an error, a failed attempt)
                // does not unlearn what the server said the file's size is.
                if let total { existing.totalBytes = total }
                // D5 — a finished download is a fact the store records too, or the play path would
                // treat an offline file as unknown and ask the network for bytes it already has
                // (and, offline, fail to play a file that is on the disk). The number is the total
                // THIS response named, else what this response landed, never an older guess.
                if state == .done {
                    let recordTotal = total ?? bytes ?? existing.bytesOnDisk
                    if recordTotal > 0 {
                        try? Store.recordComplete(root: self.root, source: existing.source,
                                                  id: existing.id, total: recordTotal)
                    }
                }
                self.jobs[key] = existing
                self.persistLocked()
            }
        }

        guard let fileURL = Store.fileURL(root: root, source: job.source, id: job.id) else {
            finish(.failed, .merge(nil), String(describing: DownloadManagerError.cannotPlaceInStore(source: job.source, id: job.id)), nil, nil)
            return
        }
        try? FileManager.default.createDirectory(at: fileURL.deletingLastPathComponent(),
                                                 withIntermediateDirectories: true)
        let offset = Self.fileSize(fileURL)

        var request = URLRequest(url: job.serverBase
            .appendingPathComponent("api")
            .appendingPathComponent("file")
            .appendingPathComponent(job.source)
            .appendingPathComponent(job.id))
        // A Range always goes out: `bytes=0-` fresh, `bytes=<existing>-` on a partial file.
        request.setValue("bytes=\(offset)-", forHTTPHeaderField: "Range")
        // The splice guard: only when resuming, only with the validator the server itself gave
        // for these bytes. A fresh download has nothing to defend against.
        if offset > 0, let etag = job.etag, !etag.isEmpty {
            request.setValue(etag, forHTTPHeaderField: "If-Range")
        }

        // The transport hands over the head and then the body file; the body file is consumed
        // INSIDE `onBodyFile` — the background session deletes the temp file the moment the
        // delegate call returns, so recording it for later would read a deleted file. Everything
        // that touches the body happens in there; everything that touches the queue happens after
        // the round-trip, from `outcome`.
        let received = Received()
        do {
            try await transport.run(request, onHead: { h in
                received.head = h
                // Fail CLOSED on a 206: the body is about to be appended to what is on disk, so
                // the server must prove the range continues exactly at the resume offset. A
                // missing, unparseable, or shifted Content-Range is refused — appending bytes
                // whose provenance is unverified would corrupt the file silently.
                if h.statusCode == 206 {
                    guard let range = h.contentRange,
                          let parsed = Self.parseContentRange(range),
                          parsed.start == offset else {
                        throw DownloadManagerError.badContentRange(h.contentRange ?? "<missing>")
                    }
                }
            }, onBodyFile: { url in
                guard let head = received.head else {
                    throw DownloadManagerError.serverStatus(-1)
                }
                switch head.statusCode {
                case 206:
                    // The server asserts (via If-Range) that the body continues the very bytes on
                    // disk: append.
                    received.appended = try Self.appendFile(at: url, to: fileURL)
                    try? FileManager.default.removeItem(at: url)
                case 200:
                    // The If-Range validator did not match (or the server ignores ranges): the
                    // file the server resolves this source/id to has changed, and the body is the
                    // WHOLE new file. Replace from zero — never append — so two recordings cannot
                    // be spliced together. D5's old total goes first: it describes the bytes being
                    // discarded, and a crash mid-replace must not leave it beside the new file.
                    Store.forgetComplete(root: self.root, source: job.source, id: job.id)
                    received.replaced = try Self.replaceFile(at: url, with: fileURL)
                default:
                    break
                }
            })
        } catch {
            // Nothing was written that survives as valid state the queue doesn't know about: the
            // partial file from before the attempt is intact, which is the resume input. No
            // response arrived, so no validator update either.
            finish(.pending, .merge(nil), String(describing: error), nil, nil)
            return
        }
        guard let head = received.head else {
            finish(.pending, .merge(nil), "transport delivered no response head", nil, nil)
            return
        }

        switch head.statusCode {
        case 206:
            guard let written = received.appended else {
                finish(.pending, .merge(nil), "a 206 answered without a body file", nil, nil)
                return
            }
            let onDisk = offset + written
            if let range = head.contentRange, let parsed = Self.parseContentRange(range),
               parsed.total > onDisk {
                // The connection closed before the declared total: keep the bytes, keep the ETag,
                // stay pending — the next attempt asks for the rest under the same validator.
                finish(.pending, .merge(head.etag),
                       "connection closed early: \(onDisk) of \(parsed.total) bytes", onDisk, parsed.total)
                return
            }
            finish(.done, .merge(head.etag), nil, onDisk,
                   head.contentRange.flatMap(Self.parseContentRange)?.total)
        case 200:
            guard let onDisk = received.replaced else {
                finish(.pending, .merge(nil), "a 200 answered without a body file", nil, nil)
                return
            }
            if let expected = head.contentLength, onDisk != expected {
                // Even a short 200 replaced the file from zero, so the OLD validator is now a lie
                // about these bytes: record whatever THIS response carried, nil included.
                finish(.pending, .set(head.etag),
                       String(describing: DownloadManagerError.shortBody(expected: expected, got: onDisk)),
                       onDisk, head.contentLength)
                return
            }
            // The whole NEW file is on disk: its validator replaces the old one unconditionally —
            // a proxy stripping the ETag must not leave the previous file's validator attached.
            finish(.done, .set(head.etag), nil, onDisk, head.contentLength)
        case 416:
            // A crash after the last byte was written but before `.done` persisted leaves a
            // COMPLETE file asking `bytes=<total>-`; the server answers 416 with
            // `Content-Range: bytes */<total>` (serve/files.rs). That is completion, not failure:
            // mark done. Anything else on 416 keeps the ordinary failure path.
            if let total = head.contentRange.flatMap(Self.parseUnsatisfiableRange), offset == total {
                finish(.done, .merge(nil), nil, offset, head.contentRange.flatMap(Self.parseUnsatisfiableRange))
            } else {
                finish(.pending, .merge(nil),
                       String(describing: DownloadManagerError.serverStatus(416)), nil, nil)
            }
        case let code:
            finish(.pending, .merge(nil), String(describing: DownloadManagerError.serverStatus(code)), nil, nil)
        }
    }

    // MARK: - file plumbing

    private static func fileSize(_ url: URL) -> Int64 {
        (try? FileManager.default.attributesOfItem(atPath: url.path)[.size] as? Int64) ?? 0
    }

    /// Parses `bytes <start>-<end>/<total>`, FAILING CLOSED: the token must be exactly
    /// `bytes ` (a real unit boundary — `bytesx`, `BYTES`, `bytes=` are refused), the halves are
    /// trimmed before parsing, and the bounds must be sane (`start >= 0`, `end >= start`,
    /// `total > end`). Anything a 206 might answer with that we cannot fully verify returns nil,
    /// and the caller refuses to append.
    static func parseContentRange(_ raw: String) -> (start: Int64, end: Int64, total: Int64)? {
        let parts = raw.split(separator: "/", maxSplits: 1, omittingEmptySubsequences: false)
        guard parts.count == 2,
              let total = Int64(parts[1].trimmingCharacters(in: .whitespaces)),
              total > 0 else { return nil }
        let spec = parts[0].trimmingCharacters(in: .whitespaces)
        guard spec.hasPrefix("bytes ") else { return nil }
        let halves = spec.dropFirst("bytes ".count)
            .trimmingCharacters(in: .whitespaces)
            .split(separator: "-", maxSplits: 1, omittingEmptySubsequences: false)
        guard halves.count == 2,
              let start = Int64(halves[0].trimmingCharacters(in: .whitespaces)),
              let end = Int64(halves[1].trimmingCharacters(in: .whitespaces)),
              start >= 0, end >= start, total > end else { return nil }
        return (start, end, total)
    }

    /// Parses `bytes */<total>` — the `Content-Range` a server sends with `416 Range Not
    /// Satisfiable`, naming the size of the representation the unsatisfiable range was asked for.
    static func parseUnsatisfiableRange(_ raw: String) -> Int64? {
        let parts = raw.split(separator: "/", maxSplits: 1, omittingEmptySubsequences: false)
        guard parts.count == 2,
              parts[0].trimmingCharacters(in: .whitespaces) == "bytes *",
              let total = Int64(parts[1].trimmingCharacters(in: .whitespaces)),
              total >= 0 else { return nil }
        return total
    }

    /// Appends the whole of `src` to the end of `dest`, in chunks, returning bytes written.
    static func appendFile(at src: URL, to dest: URL) throws -> Int64 {
        let reader = try FileHandle(forReadingFrom: src)
        defer { try? reader.close() }
        if !FileManager.default.fileExists(atPath: dest.path) {
            FileManager.default.createFile(atPath: dest.path, contents: nil)
        }
        let writer = try FileHandle(forWritingTo: dest)
        defer { try? writer.close() }
        try writer.seekToEnd()
        var written: Int64 = 0
        while let chunk = try reader.read(upToCount: 256 * 1024), !chunk.isEmpty {
            try writer.write(contentsOf: chunk)
            written += Int64(chunk.count)
        }
        return written
    }

    /// Puts `src` in `dest`'s place, discarding whatever was there: the 200 restart-from-zero path.
    static func replaceFile(at src: URL, with dest: URL) throws -> Int64 {
        let fm = FileManager.default
        if fm.fileExists(atPath: dest.path) {
            if let replaced = try? fm.replaceItemAt(dest, withItemAt: src) {
                _ = replaced
            } else {
                // `replaceItemAt` needs matching metadata in some sandboxes; the plain dance is
                // the fallback. Remove-then-move is not atomic, but the queue's byte count and
                // the next attempt's resume make any interrupted move recoverable.
                try fm.removeItem(at: dest)
                try fm.moveItem(at: src, to: dest)
            }
        } else {
            try fm.moveItem(at: src, to: dest)
        }
        return fileSize(dest)
    }

    /// Must be called with `lock` held when it reaches `persistLocked`. The closure runs on the
    /// instance itself so `persistLocked` always serialises the state it just changed.
    private func withLock<T>(_ body: () -> T) -> T {
        lock.lock()
        defer { lock.unlock() }
        return body()
    }
}

/// The real transport: a background `URLSession` (an out-of-process session is what survives
/// suspension) running one `downloadTask` per request. The delegate hands the manager the response
/// head and the finished-download temp file; the temp file is consumed synchronously — moved into
/// the Store path by the manager — because the system deletes it when the delegate call returns.
public final class BackgroundURLSessionTransport: NSObject, DownloadTransporting, @unchecked Sendable {
    private let identifier: String
    private let delegate: SessionDelegate
    private lazy var session: URLSession = {
        let config = URLSessionConfiguration.background(withIdentifier: identifier)
        config.isDiscretionary = false
        config.sessionSendsLaunchEvents = true
        return URLSession(configuration: config, delegate: delegate, delegateQueue: nil)
    }()

    public init(identifier: String = "app.cratarr.ios.downloads") {
        self.identifier = identifier
        self.delegate = SessionDelegate()
        super.init()
    }

    public func run(_ request: URLRequest,
                    onHead: @escaping @Sendable (DownloadResponseHead) throws -> Void,
                    onBodyFile: @escaping @Sendable (URL) throws -> Void) async throws {
        let task = session.downloadTask(with: request)
        delegate.bind(task, onHead: onHead, onBodyFile: onBodyFile)
        try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
            delegate.setContinuation(continuation, for: task)
            task.resume()
        }
    }
}

private final class SessionDelegate: NSObject, URLSessionDownloadDelegate {
    struct Handler {
        let onHead: @Sendable (DownloadResponseHead) throws -> Void
        let onBodyFile: @Sendable (URL) throws -> Void
        var continuation: CheckedContinuation<Void, Error>?
        var failure: Error?
    }

    private let lock = NSLock()
    private var handlers: [ObjectIdentifier: Handler] = [:]

    func bind(_ task: URLSessionDownloadTask,
              onHead: @escaping @Sendable (DownloadResponseHead) throws -> Void,
              onBodyFile: @escaping @Sendable (URL) throws -> Void) {
        lock.lock()
        defer { lock.unlock() }
        handlers[ObjectIdentifier(task)] = Handler(onHead: onHead, onBodyFile: onBodyFile)
    }

    func setContinuation(_ continuation: CheckedContinuation<Void, Error>, for task: URLSessionDownloadTask) {
        lock.lock()
        defer { lock.unlock() }
        handlers[ObjectIdentifier(task)]?.continuation = continuation
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask,
                    didFinishDownloadingTo location: URL) {
        lock.lock()
        guard var handler = handlers[ObjectIdentifier(downloadTask)] else {
            lock.unlock()
            return
        }
        lock.unlock()
        do {
            let response = downloadTask.response as? HTTPURLResponse
            let head = DownloadResponseHead(
                statusCode: response?.statusCode ?? -1,
                etag: response?.value(forHTTPHeaderField: "ETag"),
                contentRange: response?.value(forHTTPHeaderField: "Content-Range"),
                contentLength: (response?.value(forHTTPHeaderField: "Content-Length")).flatMap(Int64.init))
            try handler.onHead(head)
            // The system deletes this temp file when this delegate call returns, so the manager
            // must move or append from it right here.
            try handler.onBodyFile(location)
        } catch {
            handler.failure = error
            lock.lock()
            handlers[ObjectIdentifier(downloadTask)] = handler
            lock.unlock()
        }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        let oid = ObjectIdentifier(task)
        lock.lock()
        guard var handler = handlers[oid] else {
            lock.unlock()
            return
        }
        handlers.removeValue(forKey: oid)
        let continuation = handler.continuation
        handler.continuation = nil
        lock.unlock()
        if let failure = handler.failure {
            continuation?.resume(throwing: failure)
        } else if let error {
            continuation?.resume(throwing: error)
        } else {
            continuation?.resume()
        }
    }
}
