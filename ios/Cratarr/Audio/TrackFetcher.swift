// P3.2 — fetching one track from the server over HTTP into the Store, with byte ranges and resume.
//
// The endpoint is `/api/file/<source>/<id>` under a configured server base URL. The destination
// path is Store's own (`tracks/<source>/<id>` below a root): the fetcher invents no layout of its
// own, so what it writes is exactly where the rest of the app looks.
//
// Two properties this class owes the plan (ios/SPIKE.md, "What this does to the plan"):
//
// - **Range first.** Every call that starts from a non-empty file asks for `bytes=<existing>-`.
//   A `206` means the server honoured the range and the body is appended; a `200` means it did
//   not, the whole body arrived, and the file is rewritten from zero — the answer still correct,
//   but `ranged == false` in the result so a caller can see it was served whole, not silently
//   treated as ranged.
// - **A cut-short stream is a short file, not a whole one.** The declared length (Content-Range's
//   total for `206`, Content-Length for `200`) is checked against what actually landed; a mismatch
//   throws instead of leaving a truncated file dressed up as complete. Resume then works the way
//   P5.2 will need it to: run the same call again over the partial file and it asks for the rest.
//
// Cancellation is a first-class outcome: cancelling the task around `fetch` stops the byte loop
// and leaves the partial file on disk — that partial file is the resume input, not litter.

import Foundation

/// What one fetch did, so a test or a caller asserts the facts rather than trusting the file.
public struct TrackFetchResult: Sendable {
    /// Where the file landed (`<root>/tracks/<source>/<id>`).
    public let fileURL: URL
    /// Bytes on disk after the call: `resumedFrom + bytesWrittenThisCall` when ranged.
    public let bytesOnDisk: Int64
    /// Bytes the server sent on this call.
    public let bytesWrittenThisCall: Int64
    /// The server answered `206` and the body was appended to what was already there.
    public let ranged: Bool
    /// This call started from a non-empty file and asked for the rest.
    public let resumed: Bool
    /// D5 — the total byte count the server declared for the whole file (`Content-Range`'s
    /// `/total` for a `206`, the `Content-Length` for a `200`, which follows a truncate-to-zero
    /// and is therefore the whole file). The completeness sidecar records this number.
    /// (`var` with a default so existing constructions keep compiling unchanged.)
    public var totalBytes: Int64? = nil
}

public enum TrackFetchError: Error, CustomStringConvertible {
    /// The source or id cannot name a path inside the Store (Store's own refusal).
    case cannotPlaceInStore(source: String, id: String)
    /// The server answered with a status this fetcher cannot act on.
    case badStatus(Int)
    /// The server refused the resume range (`416`): the partial file cannot be continued here.
    case cannotResume(Int)
    /// The stream ended before the declared length: the file is short and must not pass as whole.
    case truncated(expected: Int64, got: Int64)
    /// The server declared no length the fetcher can hold the stream to.
    case undeclaredLength
    /// The server's `206` Content-Range does not line up with the resume: appending would
    /// splice mismatched bytes into the file, so it is refused instead.
    case badContentRange(String)

    public var description: String {
        switch self {
        case .cannotPlaceInStore(let source, let id):
            return "source/id \"\(source)\"/\"\(id)\" cannot name a path inside the store"
        case .badStatus(let code): return "server answered \(code)"
        case .cannotResume(let code): return "server refused the resume range (\(code))"
        case .truncated(let expected, let got):
            return "stream cut short: expected \(expected) bytes, got \(got)"
        case .undeclaredLength:
            return "server declared no length the fetcher can hold the stream to"
        case .badContentRange(let range):
            return "server's Content-Range \"\(range)\" does not match the resume offset"
        }
    }
}

public final class TrackFetcher: @unchecked Sendable {
    private let session: URLSession
    /// The page's sign-in (P2.3). nil in a test that needs none, and in an app whose web view has not signed in yet —
    /// then the server answers `401` and the play reports that it did not start, which is the truth.
    private let cookies: CookieProviding?

    /// An ephemeral, non-caching session by default: a download is body bytes to a file, and a
    /// cached answer would defeat both the range negotiation and the length check.
    public init(session: URLSession? = nil, cookies: CookieProviding? = nil) {
        if let session {
            self.session = session
        } else {
            let config = URLSessionConfiguration.ephemeral
            config.requestCachePolicy = .reloadIgnoringLocalCacheData
            self.session = URLSession(configuration: config)
        }
        self.cookies = cookies
    }

    /// P0 — cancellation is a first-class outcome for this fetcher (see the file's own note), and it
    /// does not always arrive as `CancellationError`: a cancelled URLSession task answers
    /// `URLError(.cancelled)` when the response's HEADERS are still on their way — exactly where a
    /// tap that interrupts a download lands. `AudioController.prefetch` keys "the track stays
    /// offered" off `CancellationError`, so the two are made one here, at the source, and both
    /// fetches inherit it. (Review round 1 on #115: without this, an interrupted prefetch put the
    /// track in `givenUp` for the rest of the launch.)
    private func headers(of request: URLRequest) async throws -> (URLResponse, AsyncThrowingStream<Data, Error>, BodyChunksHandle) {
        do {
            // A one-off delegate session per fetch, copied from this fetcher's own configuration
            // (`URLSession.configuration` hands back a copy already; the init signature is untouched).
            return try await BodyChunks.open(request: request, configuration: session.configuration)
        } catch let error as URLError where error.code == .cancelled {
            throw CancellationError()
        }
    }

    /// The fetch's own line in the unified log (owner, 2026-12-27 16:22). Before this, a truncated
    /// or cancelled download left nothing in the log at all — `log show` over the owner's test
    /// window held not one line about fetches, lengths or truncation — so a file that ended early
    /// had to be found by reading sizes by hand. Every outcome now names the bytes on disk against
    /// the server's declared total: the only two numbers that tell a partial file from a whole one.
    private func note(_ text: String) {
        NSLog("[Cratarr fetch] %@", text)
    }

    /// How many times a transfer that ends early is resumed before the fetch gives up. Each attempt
    /// is a fresh `bytes=<onDisk>-` request, so a server (or a path) that cuts every answer short
    /// still finishes the file; a run with no progress stops at the second attempt regardless.
    private let truncatedRetries = 6

    /// Downloads `source`/`id` from `<serverBase>/api/file/<source>/<id>` into `storeRoot`,
    /// resuming from whatever is already on disk for that (source, id) — and picking up again when
    /// a transfer ends before the server's declared total.
    ///
    /// The owner's measurement of 2026-12-27 (eight files written 16:17–16:21, every one of them
    /// short and at sizes that are not flush-buffer multiples) says a cut-short transfer is the
    /// common case, not the rare one: a single attempt that throws would turn "a track that broke
    /// mid-song" into "a track that will not start", which is not the trade this app wants. So a
    /// `truncated` answer is retried from what landed, up to `truncatedRetries` times and never
    /// twice without progress. Every attempt after the first is a plain resume: the bytes are on
    /// disk, the file's Range header asks for the rest.
    @discardableResult
    public func fetch(source: String, id: String, serverBase: URL, storeRoot: URL) async throws -> TrackFetchResult {
        var attempts = 0
        var lastOnDisk: Int64 = -1
        /// What the store holds right now, for a line about a fetch that is ending.
        func onDiskNow() -> Int64 {
            guard let url = Store.fileURL(root: storeRoot, source: source, id: id),
                  let attrs = try? FileManager.default.attributesOfItem(atPath: url.path),
                  let size = attrs[.size] as? Int64 else { return 0 }
            return size
        }
        while true {
            attempts += 1
            do {
                return try await fetchOnce(source: source, id: id, serverBase: serverBase,
                                           storeRoot: storeRoot)
            } catch let error as TrackFetchError {
                guard case .truncated(let expected, let got) = error else {
                    // A refusal (bad status, a 416 whose total does not match, a bad Content-Range,
                    // an undeclared length, a path the store will not take) ends the fetch too, and
                    // the owner's 16:22 note was that the log was silent about ALL of this.
                    note("\(source)/\(id) refused onDisk=\(onDiskNow()) error=\(error)")
                    throw error
                }
                let onDisk = max(onDiskNow(), got)
                if onDisk <= lastOnDisk || attempts > truncatedRetries {
                    // `expected` is what the LAST attempt promised: the whole file's total for the
                    // `onDisk < total` check, the remaining range for a short stream — so this line
                    // says `expected`, and `fetchOnce` has already named which check it was.
                    note("\(source)/\(id) giving up after \(attempts) attempt(s): onDisk=\(onDisk) expected=\(expected)")
                    throw error
                }
                lastOnDisk = onDisk
                note("\(source)/\(id) resuming after attempt \(attempts): onDisk=\(onDisk) expected=\(expected)")
            } catch is CancellationError {
                // Already logged where it happened (`fetchOnce` names a cancel, including one that
                // lands before the headers): a second line here would be the same fact twice.
                throw CancellationError()
            } catch {
                // Not a `TrackFetchError` at all: a timeout, no route to the server, a refusal the
                // transport itself produced. It ends the fetch, and it is logged exactly here.
                note("\(source)/\(id) refused onDisk=\(onDiskNow()) error=\(error)")
                throw error
            }
        }
    }

    /// One attempt: ask, write what arrives, and answer whether the whole file is on disk.
    @discardableResult
    private func fetchOnce(source: String, id: String, serverBase: URL, storeRoot: URL) async throws -> TrackFetchResult {
        guard let fileURL = Store.fileURL(root: storeRoot, source: source, id: id) else {
            throw TrackFetchError.cannotPlaceInStore(source: source, id: id)
        }
        try FileManager.default.createDirectory(
            at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)

        let resumedFrom: Int64 = (try? FileManager.default.attributesOfItem(atPath: fileURL.path)[.size] as? Int64) ?? 0
        let resumed = resumedFrom > 0

        // TODO(P5.2): carry the previous response's ETag in an `If-Range` header so a resume
        // cannot splice two different recordings when `/api/file/<source>/<id>` has come to
        // resolve to a different file. Deliberately not this PR.
        let url = serverBase
            .appendingPathComponent("api")
            .appendingPathComponent("file")
            .appendingPathComponent(source)
            .appendingPathComponent(id)
        var request = URLRequest(url: url)
        // P2.3: the sign-in the page holds, or the server refuses this as an anonymous request (401) — which on this
        // server is what "no audio" looked like, with every other piece in place.
        if let cookies, let header = await cookies.cookieHeader(for: url) {
            request.setValue(header, forHTTPHeaderField: "Cookie")
        }
        // A Range header always goes out — `bytes=0-` on a fresh file, `bytes=<existing>-` on a
        // partial one — so a range-capable server is asked on every call, not only on resumes.
        request.setValue("bytes=\(resumedFrom)-", forHTTPHeaderField: "Range")
        // D5's line, and the owner's: a tap that interrupts a download usually lands while the
        // response headers are still on their way, which is BEFORE the file loop below — and that
        // was the one cancellation the log could still have missed.
        let response: URLResponse
        let stream: AsyncThrowingStream<Data, Error>
        let body: BodyChunksHandle
        do {
            (response, stream, body) = try await headers(of: request)
        } catch is CancellationError {
            note("\(source)/\(id) cancelled before its headers arrived, onDisk=\(resumedFrom)")
            throw CancellationError()
        }
        // Every path out of this function tears the delegate session down: the success path is a
        // no-op (the session is invalidated and the stream finished by then), and the throws below
        // (a non-HTTP answer, a bad status, a 416, a bad Content-Range, an undeclared length) would
        // otherwise leave the data task and its session alive behind a thrown error.
        defer { body.cancel() }
        guard let http = response as? HTTPURLResponse else {
            throw TrackFetchError.badStatus(-1)
        }
        var ranged = false
        // D5 — the whole file's declared byte count, from whichever header the status gives.
        // Recorded beside the file on every success path, so the store can tell a finished
        // download from a well-formed prefix of one.
        var declaredTotal: Int64?
        switch http.statusCode {
        case 206:
            ranged = true
            if let range = http.value(forHTTPHeaderField: "Content-Range") {
                // The token is trimmed, as `DownloadManager.parseContentRange` does: a proxy that
                // writes `bytes 0-9 / 5000` must not turn the total into nil (an unknown file).
                declaredTotal = range.split(separator: "/").last.flatMap {
                    Int64($0.trimmingCharacters(in: .whitespaces))
                }
            }
        case 200:
            // The whole body over an existing file rewrites it from zero. The old total goes
            // BEFORE any byte is written: a crash mid-write must not leave a stale total beside
            // a fresh file. The file is truncated to zero below, so the Content-Length IS the
            // whole file.
            Store.forgetComplete(root: storeRoot, source: source, id: id)
            if let length = http.value(forHTTPHeaderField: "Content-Length") {
                declaredTotal = Int64(length)
            }
        case 416:
            // `bytes=<existing>-` past the end means the server considers the file complete
            // (`Content-Range: bytes */<total>`). When the on-disk size equals that declared
            // total, the re-fetch of a finished file is a success with nothing to write — and
            // D5's sidecar is (re-)recorded, so the idempotent refetch keeps the file usable.
            let size = (try? FileManager.default.attributesOfItem(atPath: fileURL.path)[.size] as? Int64) ?? 0
            if let range = http.value(forHTTPHeaderField: "Content-Range"),
               let declared = range.split(separator: "/").last,
               let total = Int64(declared.trimmingCharacters(in: .whitespaces)),
               size == total {
                note("\(source)/\(id) already whole (416) onDisk=\(size) total=\(total)")
                try? Store.recordComplete(root: storeRoot, source: source, id: id, total: total)
                return TrackFetchResult(
                    fileURL: fileURL,
                    bytesOnDisk: size,
                    bytesWrittenThisCall: 0,
                    ranged: true,
                    resumed: true,
                    totalBytes: total)
            }
            throw TrackFetchError.cannotResume(416)
        case let code:
            throw TrackFetchError.badStatus(code)
        }

        // The declared length of the *rest of the stream*, from whichever header the status gives.
        let expectedStreamBytes: Int64 = {
            if ranged, let range = http.value(forHTTPHeaderField: "Content-Range") {
                // "bytes <start>-<end>/<total>": validated below — a shifted `<start>` means the
                // body does not continue the file, and appending it would corrupt it silently.
                let parts = range.split(separator: "/")
                if let spec = parts.first, let total = parts.last.flatMap({ Int64($0) }) {
                    let bounds = spec.trimmingCharacters(in: .whitespaces)
                        .hasPrefix("bytes ") ? spec.dropFirst("bytes ".count) : spec[...]
                    let halves = bounds.split(separator: "-")
                    if halves.count == 2, let start = Int64(halves[0]), let end = Int64(halves[1]) {
                        if start != resumedFrom || end < start || total < resumedFrom {
                            return -2  // invalid: signalled, not guessed
                        }
                        // The body runs from `start` (= resumedFrom) through `end`.
                        return end - start + 1
                    }
                }
            }
            if let length = http.value(forHTTPHeaderField: "Content-Length"), let n = Int64(length) {
                return n
            }
            return -1
        }()
        if expectedStreamBytes == -2, let range = http.value(forHTTPHeaderField: "Content-Range") {
            throw TrackFetchError.badContentRange(range)
        }
        guard expectedStreamBytes >= 0 else { throw TrackFetchError.undeclaredLength }

        // Only create when absent: createFile truncates, and the bytes already on disk are the
        // whole point of a resume.
        if !FileManager.default.fileExists(atPath: fileURL.path) {
            FileManager.default.createFile(atPath: fileURL.path, contents: nil)
        }
        let handle = try FileHandle(forWritingTo: fileURL)
        if ranged {
            try handle.seekToEnd()
        } else {
            // Whole-body answer over a partial file: start over, and say so in the result.
            try handle.truncate(atOffset: 0)
        }

        var written: Int64 = 0
        var pending = Data()
        let flushAt = 256 * 1024
        func flush() throws {
            guard !pending.isEmpty else { return }
            try handle.write(contentsOf: pending)
            written += Int64(pending.count)
            pending.removeAll(keepingCapacity: true)
        }
        do {
            // The body arrives as the chunks the session already produced (BodyChunks.swift);
            // the old `for try await byte in stream` paid one async suspension per byte. The
            // stream does not observe Task cancellation on its own, so the loop is wrapped in a
            // cancellation handler that cancels the data task — a cancelled fetch wakes here.
            try await withTaskCancellationHandler {
                for try await chunk in stream {
                    pending.append(contentsOf: chunk)
                    if pending.count >= flushAt { try flush() }
                }
                try flush()
            } onCancel: {
                body.cancel()
            }
        } catch is CancellationError {
            try? flush()
            try? handle.close()
            note("\(source)/\(id) cancelled onDisk=\(resumedFrom + written) declared=\(declaredTotal.map { String($0) } ?? "-") resumedFrom=\(resumedFrom)")
            throw CancellationError()
        } catch let error as URLError where error.code == .cancelled {
            // Both are needed: the structured-concurrency contract names CancellationError, but a
            // cancelled URLSession task in practice surfaces as URLError(.cancelled).
            // Catching only one would skip the final flush above and silently discard up to the
            // 256 KB still sitting in `pending` — bytes the resume on the next call needs.
            try? flush()
            try? handle.close()
            note("\(source)/\(id) cancelled onDisk=\(resumedFrom + written) declared=\(declaredTotal.map { String($0) } ?? "-") resumedFrom=\(resumedFrom)")
            throw CancellationError()
        } catch {
            // One owner per line: this error is logged once, by `fetch`'s own catch (as `refused`),
            // not here — `fetchOnce` is one attempt and does not know whether a retry follows.
            try? handle.close()
            throw error
        }
        try handle.close()

        // Ranged: the append sits on top of what was there. Whole-body: the file was truncated.
        let onDisk = ranged ? resumedFrom + written : written
        if written < expectedStreamBytes {
            note("\(source)/\(id) short stream got=\(written) promised=\(expectedStreamBytes) onDisk=\(onDisk) resumedFrom=\(resumedFrom)")
            throw TrackFetchError.truncated(expected: expectedStreamBytes, got: written)
        }
        // D5 — the second half of the length check: a WELL-FORMED but SHORT `206`
        // (`Content-Range: bytes 0-999/5000` with 1000 bytes sent) satisfies the stream check
        // above, yet what landed is not the whole file. The declared total is the truth; what
        // landed is compared against it, and a short answer throws. The partial file stays on
        // disk (it is the resume input) and gets NO completeness sidecar — the store's
        // `usableFile` will not hand it out, so the next ask refetches it.
        //
        // There is no retry IN HERE: this is one attempt, and `fetch` is the loop that retries a
        // `truncated` answer from what landed (D6, which reversed D5's dropped judgement on the
        // owner's measurement that a cut-short transfer is the common case).
        if let total = declaredTotal, onDisk < total {
            note("\(source)/\(id) TRUNCATED onDisk=\(onDisk) total=\(total) resumedFrom=\(resumedFrom)")
            throw TrackFetchError.truncated(expected: total, got: onDisk)
        }
        note("\(source)/\(id) whole onDisk=\(onDisk) total=\(declaredTotal.map { String($0) } ?? "-") resumedFrom=\(resumedFrom) ranged=\(ranged)")
        // The file is whole: record the total beside it. The write is best-effort — a sidecar
        // that failed to land leaves a file the store calls unknown (kept, and settled by the next
        // fetch's own `416`), never one it trusts without the fact, so a failed record must not
        // fail a fetch whose bytes are whole.
        if let total = declaredTotal {
            try? Store.recordComplete(root: storeRoot, source: source, id: id, total: total)
        }
        return TrackFetchResult(
            fileURL: fileURL,
            bytesOnDisk: onDisk,
            bytesWrittenThisCall: written,
            ranged: ranged,
            resumed: resumed,
            totalBytes: declaredTotal)
    }

    /// S11 — a wind stream: a FULL URL fetched to a file over the SAME cookie seam the track
    /// fetch uses, written as the bytes arrive. A hold's wind has no declared end (the server
    /// keeps the stream open until the finger lifts), so there is no length to hold the stream
    /// to and no resume: the caller cancels the task around it. Review round 3 — the file is
    /// created only AFTER the ask's cancellation check and the 2xx guard (a create-then-fail
    /// used to leave an empty orphan), the flush buffer is 32 KB (~0.18 s of 44.1 kHz stereo
    /// 16-bit PCM, not ~1.45 s the 256 KB held in RAM before a byte reached the wind player),
    /// and a non-2xx answer or a cancellation removes the destination, so no orphan remains —
    /// the wind's teardown deletes its own temp file anyway.
    @discardableResult
    public func fetchWind(url: URL, destination: URL) async throws -> URL {
        try Task.checkCancellation()
        try FileManager.default.createDirectory(
            at: destination.deletingLastPathComponent(), withIntermediateDirectories: true)
        var request = URLRequest(url: url)
        // P2.3: the page's sign-in, exactly as the track fetch carries it — the wind stream is
        // the server's answer to a signed-in ask, never an anonymous one.
        if let cookies, let header = await cookies.cookieHeader(for: url) {
            request.setValue(header, forHTTPHeaderField: "Cookie")
        }
        let (response, stream, body) = try await headers(of: request)
        // Exactly as the track fetch: a throw after this line must not leave the data task and its
        // delegate session alive (a non-HTTP answer or a non-2xx status throws below).
        defer { body.cancel() }
        guard let http = response as? HTTPURLResponse else {
            throw TrackFetchError.badStatus(-1)
        }
        guard (200...299).contains(http.statusCode) else {
            throw TrackFetchError.badStatus(http.statusCode)
        }
        try Task.checkCancellation()
        if !FileManager.default.createFile(atPath: destination.path, contents: nil) {
            throw TrackFetchError.badStatus(-1)
        }
        let handle = try FileHandle(forWritingTo: destination)
        var pending = Data()
        let flushAt = 32 * 1024
        func flush() throws {
            guard !pending.isEmpty else { return }
            try handle.write(contentsOf: pending)
            pending.removeAll(keepingCapacity: true)
        }
        do {
            // Chunked, exactly as the track fetch: the chunks the session produced, not one
            // suspension per byte, with the cancellation handler waking the loop on cancel.
            try await withTaskCancellationHandler {
                for try await chunk in stream {
                    pending.append(contentsOf: chunk)
                    if pending.count >= flushAt { try flush() }
                }
                try flush()
            } onCancel: {
                body.cancel()
            }
        } catch is CancellationError {
            try? flush()
            try? handle.close()
            try? FileManager.default.removeItem(at: destination)
            throw CancellationError()
        } catch let error as URLError where error.code == .cancelled {
            try? flush()
            try? handle.close()
            try? FileManager.default.removeItem(at: destination)
            throw CancellationError()
        } catch {
            try? handle.close()
            throw error
        }
        try handle.close()
        return destination
    }
}
