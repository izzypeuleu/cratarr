import XCTest

@testable import Cratarr

/// P5.2 — the durable, background, ETag-guarded download queue.
///
/// The transport is injectable (`DownloadTransporting`): the default is a background URLSession
/// (that is what survives suspension), but the queue logic — If-Range on resume, restart-from-zero
/// on a 200, durable queue, partial files kept on failure — is proven here against a fake that
/// serves planned heads and body files and records every request it is handed. Deterministic, no
/// network, no server. What is NOT proven here: the real out-of-process handoff across a process
/// suspension (a background session being resumed by the system mid-download) — that needs the
/// device; see ios/ROADMAP.md P5.2's gate.
///
/// House rules for this target (see AudioFetchTests.swift): never `throw` from a test body and
/// never `XCTUnwrap`, so every failure path is `guard ... else { print; XCTFail; return }`; never
/// hand XCTest two large Datas to compare — a plain `==` with a boolean assert instead; never
/// block the main queue.
final class DownloadTests: XCTestCase {

    // MARK: - Fake transport

    /// One planned round-trip. `errorBeforeHead` models a connection lost / suspension mid-transfer
    /// (nothing is delivered); `body` is written to a temp file and handed over exactly as the
    /// background session's delegate would hand over its finished-download temp file.
    private struct Planned {
        let head: DownloadResponseHead
        let body: Data?
        let errorBeforeHead: Error?
        /// Nanoseconds the transport stalls before delivering the head — models a slow transfer
        /// so a test can interleave pause()/start() against a still-running attempt.
        let holdNanos: UInt64

        init(head: DownloadResponseHead, body: Data? = nil, errorBeforeHead: Error? = nil,
             holdNanos: UInt64 = 0) {
            self.head = head
            self.body = body
            self.errorBeforeHead = errorBeforeHead
            self.holdNanos = holdNanos
        }
    }

    /// Serves the plans in order; a run() past the last plan fails the attempt (and the test that
    /// reaches it, on its own assert about the recorded requests).
    private final class FakeTransport: DownloadTransporting, @unchecked Sendable {
        private let lock = NSLock()
        private var plans: [Planned]
        private var index = 0
        private var requests: [URLRequest] = []

        init(plans: [Planned]) {
            self.plans = plans
        }

        /// The requests so far, in order.
        func recordedRequests() -> [URLRequest] {
            takeLock()
            defer { lock.unlock() }
            return requests
        }

        // NSLock.lock() is unavailable from async contexts; routing through these synchronous
        // helpers keeps the same lock without the diagnostic.
        private func takeLock() { lock.lock() }

        private func nextPlan(_ request: URLRequest) -> (Planned?, URLRequest) {
            takeLock()
            defer { lock.unlock() }
            requests.append(request)
            let plan = index < plans.count ? plans[index] : nil
            index += 1
            return (plan, request)
        }

        func run(_ request: URLRequest,
                 onHead: @escaping @Sendable (DownloadResponseHead) throws -> Void,
                 onBodyFile: @escaping @Sendable (URL) throws -> Void) async throws {
            let (plan, recorded) = nextPlan(request)

            guard let plan else {
                throw URLError(.badServerResponse)
            }
            if let error = plan.errorBeforeHead {
                throw error
            }
            if plan.holdNanos > 0 {
                // A cancelled attempt dies HERE: Task.sleep throws CancellationError the moment
                // pause() cancels the runner, so the old round-trip delivers nothing — exactly
                // the suspension the runner loop must react to instead of checking `runner == nil`.
                try await Task.sleep(nanoseconds: plan.holdNanos)
            }
            try onHead(plan.head)
            if let body = plan.body {
                let url = FileManager.default.temporaryDirectory
                    .appendingPathComponent("app.cratarr.ios.tests.download.\(UUID().uuidString)")
                guard (try? body.write(to: url)) != nil else {
                    throw URLError(.cannotCreateFile)
                }
                // Same contract as the real transport: consume the temp file synchronously.
                try onBodyFile(url)
                try? FileManager.default.removeItem(at: url)
            }
            _ = recorded
        }
    }

    // MARK: - fixtures

    /// Deterministic pseudo-random bytes (an LCG, same generator as AudioFetchTests), so a
    /// byte-for-byte comparison is meaningful and a splice is visible.
    private func syntheticData(_ count: Int) -> Data {
        var bytes = [UInt8](repeating: 0, count: count)
        var state: UInt64 = 0x9E37_79B9_7F4A_7C15
        for i in 0..<count {
            state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
            bytes[i] = UInt8(truncatingIfNeeded: state >> 33)
        }
        return Data(bytes)
    }

    private func makeTempDir(_ name: String) -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("app.cratarr.ios.tests.download." + name + "." + UUID().uuidString, isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    private func fileSize(_ url: URL) -> Int64 {
        (try? FileManager.default.attributesOfItem(atPath: url.path)[.size] as? Int64) ?? 0
    }

    private func head(_ status: Int, etag: String?, contentRange: String? = nil,
                      contentLength: Int64? = nil) -> DownloadResponseHead {
        DownloadResponseHead(statusCode: status, etag: etag, contentRange: contentRange,
                             contentLength: contentLength)
    }

    // MARK: - a: paused mid-download, resumed under the same ETag, appends byte for byte

    func testPausedJobResumesWithIfRangeAndAppendsByteForByte() async {
        let dir = makeTempDir("resume")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(100_000)
        let prefix = full[0..<40_000]
        let remainder = full[40_000...]
        let base = URL(string: "http://127.0.0.1:1")!  // never contacted: the transport is fake

        let transport = FakeTransport(plans: [
            // The first attempt is paused mid-download: a 206 delivered a prefix, the total says
            // there is more, and the connection went away with the ETag on record.
            Planned(head: head(206, etag: "etag-one", contentRange: "bytes 0-39999/100000",
                               contentLength: 40_000),
                    body: Data(prefix)),
            // The "two-hour pause": this attempt dies before any response (the suspended process
            // is resumed and the connection is long gone).
            Planned(head: head(0, etag: nil),
                    errorBeforeHead: URLError(.networkConnectionLost)),
            // The resume: the same validator still stands, the server answers the remainder.
            Planned(head: head(206, etag: "etag-one", contentRange: "bytes 40000-99999/100000",
                               contentLength: 60_000),
                    body: Data(remainder)),
        ])
        let queue = DownloadManager(storeRoot: dir, transport: transport)
        guard queue.enqueue(source: "dl", id: "a1", serverBase: base) != nil else {
            XCTFail("enqueue refused a valid source/id"); return
        }
        queue.start()
        await queue.waitUntilIdle()
        // The second attempt gained no bytes (the "suspension"), so the pass stopped; a new start
        // — what the app does when it comes back to the foreground — resumes under the validator.
        queue.start()
        await queue.waitUntilIdle()

        let requests = transport.recordedRequests()
        guard requests.count == 3 else {
            XCTFail("expected 3 attempts, got \(requests.count)"); return
        }
        let fresh = requests[0]
        let resumed = requests[2]
        print("DOWNLOAD resume fresh range=\(fresh.value(forHTTPHeaderField: "Range") ?? "-") " +
              "ifRange=\(fresh.value(forHTTPHeaderField: "If-Range") ?? "-")")
        print("DOWNLOAD resume resumed range=\(resumed.value(forHTTPHeaderField: "Range") ?? "-") " +
              "ifRange=\(resumed.value(forHTTPHeaderField: "If-Range") ?? "-")")
        XCTAssertEqual(fresh.value(forHTTPHeaderField: "Range"), "bytes=0-")
        XCTAssertNil(fresh.value(forHTTPHeaderField: "If-Range"),
                     "a fresh download has no validator to send")
        XCTAssertEqual(resumed.value(forHTTPHeaderField: "Range"), "bytes=40000-",
                       "the resume must ask from the persisted byte count")
        XCTAssertEqual(resumed.value(forHTTPHeaderField: "If-Range"), "etag-one",
                       "the resume must carry the persisted ETag as If-Range")

        guard let fileURL = Store.fileURL(root: dir, source: "dl", id: "a1") else {
            XCTFail("store refused source/id"); return
        }
        guard let landed = try? Data(contentsOf: fileURL) else {
            XCTFail("downloaded file unreadable"); return
        }
        print("DOWNLOAD resume landed=\(landed.count) equal=\(landed == full)")
        XCTAssertTrue(landed == full, "the resumed file is not byte for byte (splice or gap)")
        let jobs = queue.snapshot()
        guard jobs.count == 1 else { XCTFail("expected 1 job, got \(jobs.count)"); return }
        XCTAssertEqual(jobs[0].state, .done)
        XCTAssertEqual(jobs[0].etag, "etag-one")
        XCTAssertEqual(jobs[0].bytesOnDisk, Int64(full.count))
    }

    // MARK: - b: the file changed server-side; the 200 restarts from zero, no splice

    func testChangedFileAnswers200AndRestartsFromZeroNotSplice() async {
        let dir = makeTempDir("restart")
        defer { try? FileManager.default.removeItem(at: dir) }
        // The OLD recording (what the first bytes on disk belong to) and a DIFFERENT, SHORTER new
        // one: a splice of old prefix + new tail would be 100_000 bytes; the new file is 60_000.
        let old = syntheticData(100_000)
        let newBody = Data("new!".utf8) + syntheticData(60_000)
        let base = URL(string: "http://127.0.0.1:1")!

        let transport = FakeTransport(plans: [
            // Attempt 1 lands a prefix of the old recording (etag-old on record).
            Planned(head: head(206, etag: "etag-old", contentRange: "bytes 0-39999/100000",
                               contentLength: 40_000),
                    body: Data(old[0..<40_000])),
            // Attempt 2 resumes with If-Range: etag-old, but the server now resolves this source
            // to a different file — its validator no longer matches, so it answers the WHOLE new
            // body with 200 (files.rs: range_stands → 200). Restart from zero is the only
            // non-splicing response.
            Planned(head: head(200, etag: "etag-new", contentLength: Int64(newBody.count)),
                    body: newBody),
        ])
        let queue = DownloadManager(storeRoot: dir, transport: transport)
        guard queue.enqueue(source: "dl", id: "b1", serverBase: base) != nil else {
            XCTFail("enqueue refused a valid source/id"); return
        }
        queue.start()
        await queue.waitUntilIdle()

        let requests = transport.recordedRequests()
        guard requests.count == 2 else {
            XCTFail("expected 2 attempts, got \(requests.count)"); return
        }
        print("DOWNLOAD restart resumed range=\(requests[1].value(forHTTPHeaderField: "Range") ?? "-") " +
              "ifRange=\(requests[1].value(forHTTPHeaderField: "If-Range") ?? "-")")
        XCTAssertEqual(requests[1].value(forHTTPHeaderField: "If-Range"), "etag-old",
                       "the resume must have sent the old validator — that is what the 200 answers")

        guard let fileURL = Store.fileURL(root: dir, source: "dl", id: "b1") else {
            XCTFail("store refused source/id"); return
        }
        guard let landed = try? Data(contentsOf: fileURL) else {
            XCTFail("downloaded file unreadable"); return
        }
        print("DOWNLOAD restart landed=\(landed.count) expected=\(newBody.count) " +
              "equalNew=\(landed == newBody) equalOldPrefix=\(landed.startsWith(old[0..<40_000]))")
        XCTAssertTrue(landed == newBody,
                      "the result is not the new file whole: a splice or a stale prefix survived")
        XCTAssertEqual(fileSize(fileURL), Int64(newBody.count),
                       "old prefix + new tail would be 100_000 bytes; the file must be only the new file")
        let jobs = queue.snapshot()
        guard jobs.count == 1 else { XCTFail("expected 1 job, got \(jobs.count)"); return }
        XCTAssertEqual(jobs[0].state, .done)
        XCTAssertEqual(jobs[0].etag, "etag-new", "the new validator must be what the queue keeps")
        XCTAssertEqual(jobs[0].bytesOnDisk, Int64(newBody.count))
    }

    // MARK: - c: the queue survives a relaunch, ETag and byte count included

    func testQueueSurvivesRelaunchWithEtagAndByteCount() async {
        let dir = makeTempDir("relaunch")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(80_000)
        let base = URL(string: "http://127.0.0.1:1")!

        let transport = FakeTransport(plans: [
            Planned(head: head(206, etag: "etag-keep", contentRange: "bytes 0-29999/80000",
                               contentLength: 30_000),
                    body: Data(full[0..<30_000])),
            // The relaunch happens here; the old manager never gets another plan.
            Planned(head: head(0, etag: nil), errorBeforeHead: URLError(.networkConnectionLost)),
        ])
        let first = DownloadManager(storeRoot: dir, transport: transport)
        guard first.enqueue(source: "dl", id: "c1", serverBase: base) != nil else {
            XCTFail("enqueue refused a valid source/id"); return
        }
        first.start()
        await first.waitUntilIdle()

        // RELAUNCH: a brand-new manager over the same root, no shared memory — the queue document
        // on disk is all it has.
        let second = DownloadManager(storeRoot: dir, transport: FakeTransport(plans: []))
        let jobs = second.snapshot()
        for job in jobs {
            print("DOWNLOAD relaunch job key=\(job.key) state=\(job.state.rawValue) " +
                  "etag=\(job.etag ?? "-") bytes=\(job.bytesOnDisk)")
        }
        guard jobs.count == 1 else {
            XCTFail("the relaunched manager found \(jobs.count) jobs, expected the pending one")
            return
        }
        XCTAssertEqual(jobs[0].source, "dl")
        XCTAssertEqual(jobs[0].id, "c1")
        XCTAssertEqual(jobs[0].state, .pending)
        XCTAssertEqual(jobs[0].etag, "etag-keep", "the ETag must survive the relaunch")
        XCTAssertEqual(jobs[0].bytesOnDisk, 30_000, "the byte count must survive the relaunch")

        // And it resumes splicing-safely: the third manager continues under the same validator.
        let transport3 = FakeTransport(plans: [
            Planned(head: head(206, etag: "etag-keep", contentRange: "bytes 30000-79999/80000",
                               contentLength: 50_000),
                    body: Data(full[30_000...])),
        ])
        let third = DownloadManager(storeRoot: dir, transport: transport3)
        third.start()
        await third.waitUntilIdle()
        let resumed = transport3.recordedRequests()
        guard resumed.count == 1 else {
            XCTFail("the relaunched manager attempted \(resumed.count) requests, expected 1"); return
        }
        XCTAssertEqual(resumed[0].value(forHTTPHeaderField: "If-Range"), "etag-keep",
                       "the relaunched resume must send the persisted ETag")
        XCTAssertEqual(resumed[0].value(forHTTPHeaderField: "Range"), "bytes=30000-")
        guard let fileURL = Store.fileURL(root: dir, source: "dl", id: "c1"),
              let landed = try? Data(contentsOf: fileURL) else {
            XCTFail("resumed file unreadable"); return
        }
        print("DOWNLOAD relaunch landed=\(landed.count) equal=\(landed == full)")
        XCTAssertTrue(landed == full, "the resumed-after-relaunch file is not byte for byte")
    }

    // MARK: - d: a failed attempt leaves the partial file and the job intact

    func testFailedDownloadLeavesPartialFileAndJobIntact() async {
        let dir = makeTempDir("failure")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(80_000)
        let base = URL(string: "http://127.0.0.1:1")!

        let transport = FakeTransport(plans: [
            Planned(head: head(206, etag: "etag-f", contentRange: "bytes 0-19999/80000",
                               contentLength: 20_000),
                    body: Data(full[0..<20_000])),
            Planned(head: head(0, etag: nil), errorBeforeHead: URLError(.timedOut)),
            // The next attempt must be able to finish from what survived.
            Planned(head: head(206, etag: "etag-f", contentRange: "bytes 20000-79999/80000",
                               contentLength: 60_000),
                    body: Data(full[20_000...])),
        ])
        let queue = DownloadManager(storeRoot: dir, transport: transport)
        guard queue.enqueue(source: "dl", id: "d1", serverBase: base) != nil else {
            XCTFail("enqueue refused a valid source/id"); return
        }
        queue.start()
        await queue.waitUntilIdle()

        let midRequests = transport.recordedRequests()
        guard midRequests.count == 2 else {
            XCTFail("expected 2 attempts after the failure, got \(midRequests.count)"); return
        }
        guard let fileURL = Store.fileURL(root: dir, source: "dl", id: "d1") else {
            XCTFail("store refused source/id"); return
        }
        print("DOWNLOAD failure partial=\(fileSize(fileURL)) of \(full.count)")
        XCTAssertEqual(fileSize(fileURL), 20_000,
                       "the failed attempt must leave the partial file exactly as it was")
        var jobs = queue.snapshot()
        guard jobs.count == 1 else { XCTFail("expected 1 job, got \(jobs.count)"); return }
        print("DOWNLOAD failure job state=\(jobs[0].state.rawValue) etag=\(jobs[0].etag ?? "-") " +
              "bytes=\(jobs[0].bytesOnDisk) error=\(jobs[0].lastError ?? "-")")
        XCTAssertEqual(jobs[0].state, .pending, "a failed attempt must stay queued for the next one")
        XCTAssertEqual(jobs[0].etag, "etag-f", "the validator from the partial bytes must be kept")
        XCTAssertEqual(jobs[0].bytesOnDisk, 20_000)

        // The next attempt (same manager, new start) completes the file.
        queue.enqueue(source: "dl", id: "d1", serverBase: base)
        queue.start()
        await queue.waitUntilIdle()
        guard let landed = try? Data(contentsOf: fileURL) else {
            XCTFail("completed file unreadable"); return
        }
        print("DOWNLOAD failure completed=\(landed.count) equal=\(landed == full)")
        XCTAssertTrue(landed == full, "the completion after a failed attempt is not byte for byte")
        jobs = queue.snapshot()
        guard jobs.count == 1 else { XCTFail("expected 1 job, got \(jobs.count)"); return }
        XCTAssertEqual(jobs[0].state, .done)
    }

    // MARK: - e: download-remove deletes through the Store path and refuses escape

    func testRemoveDeletesThroughStorePathAndRefusesEscape() async {
        let dir = makeTempDir("remove")
        defer { try? FileManager.default.removeItem(at: dir) }
        let base = URL(string: "http://127.0.0.1:1")!
        let queue = DownloadManager(storeRoot: dir, transport: FakeTransport(plans: []))

        guard queue.enqueue(source: "remtest", id: "x1", serverBase: base) != nil,
              queue.enqueue(source: "remtest", id: "keep", serverBase: base) != nil else {
            XCTFail("enqueue refused a valid source/id"); return
        }
        // The file a removal is meant to take with it, at the Store's own path.
        guard let victim = Store.fileURL(root: dir, source: "remtest", id: "x1") else {
            XCTFail("store refused source/id"); return
        }
        guard (try? FileManager.default.createDirectory(
            at: victim.deletingLastPathComponent(), withIntermediateDirectories: true)) != nil,
              (try? Data("victim".utf8).write(to: victim)) != nil else {
            XCTFail("could not seed the victim file"); return
        }

        // A traversal id: Store's builder refuses it, so nothing may be deleted and no path
        // outside the root touched.
        let removed = queue.remove(ids: ["remtest/x1", "remtest/../escape", "no-separator"])
        print("DOWNLOAD remove removed=\(removed)")
        XCTAssertEqual(removed, ["remtest/x1"],
                       "only the id Store can place inside the root may be removed")
        XCTAssertEqual(fileSize(victim), 0, "the victim file must be gone")
        let jobs = queue.snapshot()
        print("DOWNLOAD remove remaining=\(jobs.map { $0.key })")
        XCTAssertEqual(jobs.map { $0.key }, ["remtest/keep"],
                       "the removal must take the queue entry with the file and leave the rest")
        // The escape target, had it existed, sits OUTSIDE the store root's tracks: assert the
        // manager created and deleted nothing there by checking nothing appeared next to the root.
        let siblings = (try? FileManager.default.contentsOfDirectory(atPath: dir.path)) ?? []
        print("DOWNLOAD remove rootContents=\(siblings)")
        XCTAssertTrue(siblings.contains("tracks"), "the store root must keep its tracks")
        XCTAssertFalse(siblings.contains("escape"), "nothing may land beside the store root")
    }

    // MARK: - persistence: the queue document is where the relaunch looks

    func testQueueDocumentIsWrittenNextToTheTracks() async {
        let dir = makeTempDir("document")
        defer { try? FileManager.default.removeItem(at: dir) }
        let queue = DownloadManager(storeRoot: dir, transport: FakeTransport(plans: []))
        guard queue.enqueue(source: "doc", id: "q1", serverBase: URL(string: "http://127.0.0.1:1")!) != nil else {
            XCTFail("enqueue refused a valid source/id"); return
        }
        let doc = dir.appendingPathComponent("downloads.json")
        guard let raw = try? Data(contentsOf: doc), let text = String(data: raw, encoding: .utf8) else {
            XCTFail("the queue document is missing or unreadable at \(doc.path)"); return
        }
        print("DOWNLOAD document=\(text)")
        XCTAssertTrue(text.contains("\"source\"") && text.contains("\"state\""),
                      "the queue document must carry the job's encoded fields")
        // And a manager reading it back sees the job.
        let reloaded = DownloadManager(storeRoot: dir, transport: FakeTransport(plans: []))
        XCTAssertEqual(reloaded.snapshot().first?.key, "doc/q1")
    }

    // MARK: - f: a 200 that carries no ETag must clear the stale validator, not keep it

    func test200WithoutEtagClearsTheStaleValidator() async {
        let dir = makeTempDir("staleetag")
        defer { try? FileManager.default.removeItem(at: dir) }
        let old = syntheticData(100_000)
        let newBody = syntheticData(60_000)
        let newTail = syntheticData(30_000)
        let base = URL(string: "http://127.0.0.1:1")!

        let transport = FakeTransport(plans: [
            // Attempt 1 lands a prefix of the OLD recording (etag-old on record).
            Planned(head: head(206, etag: "etag-old", contentRange: "bytes 0-39999/100000",
                               contentLength: 40_000),
                    body: Data(old[0..<40_000])),
            // Attempt 2 resumes; the validator no longer matches, and the 200 that answers the
            // whole new file arrives WITHOUT an ETag (a proxy stripped it). The file on disk is
            // now new bytes — the old validator is a lie about them and must be dropped, not kept.
            // Short of its declared length, so the job stays pending with the new bytes on disk.
            Planned(head: head(200, etag: nil, contentLength: Int64(newBody.count + newTail.count)),
                    body: newBody),
            // Attempt 3 resumes from 60_000 with NO If-Range: there is no validator to send.
            Planned(head: head(206, etag: "etag-new", contentRange: "bytes 60000-89999/90000",
                               contentLength: 30_000),
                    body: newTail),
        ])
        let queue = DownloadManager(storeRoot: dir, transport: transport)
        guard queue.enqueue(source: "dl", id: "f1", serverBase: base) != nil else {
            XCTFail("enqueue refused a valid source/id"); return
        }
        queue.start()
        await queue.waitUntilIdle()
        // The short 200 gained bytes, so the pass moved on; the next attempt is the resume.
        queue.start()
        await queue.waitUntilIdle()

        let requests = transport.recordedRequests()
        guard requests.count == 3 else {
            XCTFail("expected 3 attempts, got \(requests.count)"); return
        }
        print("DOWNLOAD staleetag resume2 range=\(requests[2].value(forHTTPHeaderField: "Range") ?? "-") " +
              "ifRange=\(requests[2].value(forHTTPHeaderField: "If-Range") ?? "-")")
        XCTAssertNil(requests[2].value(forHTTPHeaderField: "If-Range"),
                     "the 200 carried no ETag, so the old validator must be gone — nothing to send")
        XCTAssertEqual(requests[2].value(forHTTPHeaderField: "Range"), "bytes=60000-")
        guard let fileURL = Store.fileURL(root: dir, source: "dl", id: "f1"),
              let landed = try? Data(contentsOf: fileURL) else {
            XCTFail("downloaded file unreadable"); return
        }
        let whole = newBody + newTail
        print("DOWNLOAD staleetag landed=\(landed.count) equal=\(landed == whole)")
        XCTAssertTrue(landed == whole, "the resumed file is not byte for byte (splice or gap)")
        let jobs = queue.snapshot()
        guard jobs.count == 1 else { XCTFail("expected 1 job, got \(jobs.count)"); return }
        XCTAssertEqual(jobs[0].state, .done)
        XCTAssertEqual(jobs[0].etag, "etag-new", "the new validator replaces the old one")
        XCTAssertEqual(jobs[0].bytesOnDisk, 90_000)
    }

    // MARK: - g: a job persisted as .running by a crash resumes on relaunch

    func testRelaunchResumesAJobLeftRunningByACrash() async {
        let dir = makeTempDir("crashrunning")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(80_000)
        let base = URL(string: "http://127.0.0.1:1")!

        // A crash mid-download left exactly this on disk: a .running job with its validator and
        // byte count, and the partial file those bytes describe.
        let crashed = DownloadJob(source: "dl", id: "g1", serverBase: base, etag: "etag-g",
                                  bytesOnDisk: 30_000, state: .running, lastError: nil)
        guard let encoded = try? JSONEncoder().encode([crashed]) else {
            XCTFail("could not encode the crashed queue document"); return
        }
        guard (try? encoded.write(to: dir.appendingPathComponent("downloads.json"))) != nil else {
            XCTFail("could not write the crashed queue document"); return
        }
        guard let fileURL = Store.fileURL(root: dir, source: "dl", id: "g1"),
              (try? FileManager.default.createDirectory(
                  at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)) != nil,
              (try? Data(full[0..<30_000]).write(to: fileURL)) != nil else {
            XCTFail("could not seed the partial file"); return
        }

        // RELAUNCH: a new manager over the same root. The stranded .running job must come back
        // as .pending — nothing is running, and the old runner is never coming back.
        let relaunched = DownloadManager(storeRoot: dir, transport: FakeTransport(plans: []))
        let jobs = relaunched.snapshot()
        guard jobs.count == 1 else {
            XCTFail("the relaunched manager found \(jobs.count) jobs, expected 1"); return
        }
        XCTAssertEqual(jobs[0].state, .pending, "a .running job on disk must be reset to .pending")
        XCTAssertEqual(jobs[0].etag, "etag-g")
        XCTAssertEqual(jobs[0].bytesOnDisk, 30_000)

        // And it resumes: persisted ETag as If-Range, persisted byte count as the Range base.
        let transport = FakeTransport(plans: [
            Planned(head: head(206, etag: "etag-g", contentRange: "bytes 30000-79999/80000",
                               contentLength: 50_000),
                    body: Data(full[30_000...])),
        ])
        let runner = DownloadManager(storeRoot: dir, transport: transport)
        runner.start()
        await runner.waitUntilIdle()
        let requests = transport.recordedRequests()
        guard requests.count == 1 else {
            XCTFail("expected 1 attempt, got \(requests.count)"); return
        }
        print("DOWNLOAD crashrunning range=\(requests[0].value(forHTTPHeaderField: "Range") ?? "-") " +
              "ifRange=\(requests[0].value(forHTTPHeaderField: "If-Range") ?? "-")")
        XCTAssertEqual(requests[0].value(forHTTPHeaderField: "Range"), "bytes=30000-")
        XCTAssertEqual(requests[0].value(forHTTPHeaderField: "If-Range"), "etag-g")
        guard let landed = try? Data(contentsOf: fileURL) else {
            XCTFail("resumed file unreadable"); return
        }
        print("DOWNLOAD crashrunning landed=\(landed.count) equal=\(landed == full)")
        XCTAssertTrue(landed == full, "the resumed file is not byte for byte")
        let done = runner.snapshot()
        guard done.count == 1 else { XCTFail("expected 1 job, got \(done.count)"); return }
        XCTAssertEqual(done[0].state, .done)
    }

    // MARK: - h: a 206 without a verifiable Content-Range is refused, never appended

    /// One refused attempt: a partial file of 10_000 bytes on disk, a 206 answering a body whose
    /// Content-Range (`contentRange`, possibly nil) cannot prove it starts at 10_000. Nothing may
    /// be appended, the partial file must survive untouched, and the job stays queued.
    private func assert206IsRefused(_ contentRange: String?, name: String) async {
        let dir = makeTempDir(name)
        defer { try? FileManager.default.removeItem(at: dir) }
        let partial = syntheticData(10_000)
        let base = URL(string: "http://127.0.0.1:1")!

        let transport = FakeTransport(plans: [
            Planned(head: head(206, etag: "etag-h", contentRange: contentRange,
                               contentLength: 5_000),
                    body: syntheticData(5_000)),
        ])
        let queue = DownloadManager(storeRoot: dir, transport: transport)
        guard queue.enqueue(source: "dl", id: name, serverBase: base) != nil else {
            XCTFail("enqueue refused a valid source/id"); return
        }
        guard let fileURL = Store.fileURL(root: dir, source: "dl", id: name),
              (try? FileManager.default.createDirectory(
                  at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)) != nil,
              (try? partial.write(to: fileURL)) != nil else {
            XCTFail("could not seed the partial file"); return
        }
        queue.start()
        await queue.waitUntilIdle()

        let requests = transport.recordedRequests()
        guard requests.count == 1 else {
            XCTFail("[\(name)] expected 1 attempt, got \(requests.count)"); return
        }
        XCTAssertEqual(fileSize(fileURL), 10_000,
                       "[\(name)] nothing may be appended when the 206 cannot prove its range")
        let jobs = queue.snapshot()
        guard jobs.count == 1 else { XCTFail("[\(name)] expected 1 job, got \(jobs.count)"); return }
        print("DOWNLOAD refuse206 \(name) state=\(jobs[0].state.rawValue) " +
              "error=\(jobs[0].lastError ?? "-") onDisk=\(fileSize(fileURL))")
        XCTAssertEqual(jobs[0].state, .pending,
                       "[\(name)] a refused 206 stays queued for a proper attempt")
        guard let message = jobs[0].lastError else {
            XCTFail("[\(name)] the refusal must be recorded as the job's error"); return
        }
        XCTAssertTrue(message.contains("Content-Range"),
                      "[\(name)] the error must name the refused Content-Range, got: \(message)")
    }

    func test206WithMissingContentRangeIsRefused() async {
        await assert206IsRefused(nil, name: "h-missing")
    }

    func test206WithMalformedContentRangeIsRefused() async {
        // `bytesx` is not the `bytes ` unit token; the parser must not accept it.
        await assert206IsRefused("bytesx 10000-14999/20000", name: "h-malformed")
    }

    func test206WithInvertedOrOutOfBoundsContentRangeIsRefused() async {
        // end < start is inverted...
        await assert206IsRefused("bytes 14999-10000/20000", name: "h-inverted")
        // ...and total <= end cannot describe a real range.
        await assert206IsRefused("bytes 10000-14999/14999", name: "h-oob")
    }

    // MARK: - i: a 416 on an already-complete file means done, not a retry loop

    func test416OnCompleteFileMarksTheJobDone() async {
        let dir = makeTempDir("foursixteen")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(100_000)
        let base = URL(string: "http://127.0.0.1:1")!

        // A crash after the last byte was written but before .done persisted: the file is whole
        // on disk, the job still says pending. The resume asks bytes=100000- and the server
        // answers 416 with bytes */100000 (serve/files.rs) — that is completion.
        let transport = FakeTransport(plans: [
            Planned(head: head(416, etag: nil, contentRange: "bytes */100000")),
        ])
        let queue = DownloadManager(storeRoot: dir, transport: transport)
        guard queue.enqueue(source: "dl", id: "i1", serverBase: base) != nil else {
            XCTFail("enqueue refused a valid source/id"); return
        }
        guard let fileURL = Store.fileURL(root: dir, source: "dl", id: "i1"),
              (try? FileManager.default.createDirectory(
                  at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)) != nil,
              (try? full.write(to: fileURL)) != nil else {
            XCTFail("could not seed the complete file"); return
        }
        queue.start()
        await queue.waitUntilIdle()

        let requests = transport.recordedRequests()
        guard requests.count == 1 else {
            XCTFail("expected 1 attempt, got \(requests.count) — a 416 loop would retry forever")
            return
        }
        print("DOWNLOAD 416 range=\(requests[0].value(forHTTPHeaderField: "Range") ?? "-")")
        XCTAssertEqual(requests[0].value(forHTTPHeaderField: "Range"), "bytes=100000-")
        let jobs = queue.snapshot()
        guard jobs.count == 1 else { XCTFail("expected 1 job, got \(jobs.count)"); return }
        XCTAssertEqual(jobs[0].state, .done, "a 416 naming our exact total means the file is whole")
        XCTAssertEqual(jobs[0].bytesOnDisk, Int64(full.count))
        guard let landed = try? Data(contentsOf: fileURL) else {
            XCTFail("completed file unreadable"); return
        }
        print("DOWNLOAD 416 landed=\(landed.count) equal=\(landed == full)")
        XCTAssertTrue(landed == full, "the 416 path must leave the complete file untouched")

        // A 416 that does NOT name our total is still a failure: the job stays pending.
        let dir2 = makeTempDir("foursixteen-bad")
        defer { try? FileManager.default.removeItem(at: dir2) }
        let transport2 = FakeTransport(plans: [
            Planned(head: head(416, etag: nil, contentRange: "bytes */99999")),
        ])
        let queue2 = DownloadManager(storeRoot: dir2, transport: transport2)
        guard queue2.enqueue(source: "dl", id: "i2", serverBase: base) != nil,
              let fileURL2 = Store.fileURL(root: dir2, source: "dl", id: "i2"),
              (try? FileManager.default.createDirectory(
                  at: fileURL2.deletingLastPathComponent(), withIntermediateDirectories: true)) != nil,
              (try? full.write(to: fileURL2)) != nil else {
            XCTFail("could not seed the second scenario"); return
        }
        queue2.start()
        await queue2.waitUntilIdle()
        let jobs2 = queue2.snapshot()
        guard jobs2.count == 1 else { XCTFail("expected 1 job, got \(jobs2.count)"); return }
        print("DOWNLOAD 416bad state=\(jobs2[0].state.rawValue) error=\(jobs2[0].lastError ?? "-")")
        XCTAssertEqual(jobs2[0].state, .pending,
                       "a 416 whose total does not match the bytes on disk is a real failure")
    }

    /// D5 — a download the queue finishes is a file the PLAY path may use: the writer records the
    /// same completeness fact `TrackFetcher` does. Without it an offline download would look
    /// unknown the first time it is played, and offline it could never be played at all.
    func testAFinishedDownloadRecordsTheStoresTotal() async {
        let dir = makeTempDir("d5done")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(100_000)
        let base = URL(string: "http://127.0.0.1:1")!
        let transport = FakeTransport(plans: [
            Planned(head: head(206, etag: "etag-d5", contentRange: "bytes 0-99999/100000",
                               contentLength: 100_000),
                    body: full),
        ])
        let queue = DownloadManager(storeRoot: dir, transport: transport)
        guard queue.enqueue(source: "dl", id: "k1", serverBase: base) != nil else {
            XCTFail("enqueue refused a valid source/id"); return
        }
        guard Store.isComplete(root: dir, source: "dl", id: "k1") == false else {
            XCTFail("nothing is complete before the download runs"); return
        }
        queue.start()
        await queue.waitUntilIdle()

        let jobs = queue.snapshot()
        guard jobs.count == 1, jobs[0].state == .done else {
            XCTFail("the download did not finish: \(jobs.map(\.state.rawValue))"); return
        }
        let recorded = Store.recordedTotal(root: dir, source: "dl", id: "k1")
        print("DOWNLOAD d5 recorded=\(String(describing: recorded)) size=\(full.count)")
        guard recorded == Int64(full.count) else {
            XCTFail("the finished download did not record its total"); return
        }
        guard Store.isComplete(root: dir, source: "dl", id: "k1") else {
            XCTFail("a finished download is not complete in the store"); return
        }
        // And removing the download takes the fact with it: a sidecar without a file would
        // outlive the thing it describes.
        _ = queue.remove(ids: ["dl/k1"])
        guard Store.recordedTotal(root: dir, source: "dl", id: "k1") == nil else {
            XCTFail("the sidecar outlived the download it describes"); return
        }
    }

    // MARK: - j: pause() then an immediate start() leaves exactly one runner

    func testPauseThenImmediateStartKeepsOneRunnerAndOneTransfer() async {
        let dir = makeTempDir("pausestart")
        defer { try? FileManager.default.removeItem(at: dir) }
        let full = syntheticData(100_000)
        let base = URL(string: "http://127.0.0.1:1")!

        let transport = FakeTransport(plans: [
            // Attempt 1 is mid-transfer (250ms from head to delivery) when pause() lands.
            Planned(head: head(206, etag: "etag-j", contentRange: "bytes 0-39999/100000",
                               contentLength: 40_000),
                    body: Data(full[0..<40_000]),
                    holdNanos: 250_000_000),
            // The new runner takes over; whatever the offset ended up being, a 200 restarts from
            // zero and lands the whole file — the only answer that is correct from any offset.
            Planned(head: head(200, etag: "etag-j2", contentLength: Int64(full.count)),
                    body: full),
        ])
        let queue = DownloadManager(storeRoot: dir, transport: transport)
        guard queue.enqueue(source: "dl", id: "j1", serverBase: base) != nil else {
            XCTFail("enqueue refused a valid source/id"); return
        }
        queue.start()
        // pause() the moment a transfer is in flight, then start() again immediately: the old
        // loop is still unwinding. It must neither keep picking jobs (a second transfer on the
        // same file) nor clear the NEW runner on its way out.
        queue.pause()
        queue.start()
        await queue.waitUntilIdle()
        await queue.waitUntilIdle()

        let requests = transport.recordedRequests()
        print("DOWNLOAD pausestart attempts=\(requests.count)")
        guard requests.count == 2 else {
            XCTFail("expected exactly 2 attempts (one cancelled, one by the new runner), " +
                    "got \(requests.count) — two runners would have consumed a third")
            return
        }
        let jobs = queue.snapshot()
        guard jobs.count == 1 else { XCTFail("expected 1 job, got \(jobs.count)"); return }
        print("DOWNLOAD pausestart state=\(jobs[0].state.rawValue) etag=\(jobs[0].etag ?? "-")")
        XCTAssertEqual(jobs[0].state, .done, "the new runner must have carried the job to done")
        XCTAssertEqual(jobs[0].etag, "etag-j2")
        guard let fileURL = Store.fileURL(root: dir, source: "dl", id: "j1"),
              let landed = try? Data(contentsOf: fileURL) else {
            XCTFail("downloaded file unreadable"); return
        }
        print("DOWNLOAD pausestart landed=\(landed.count) equal=\(landed == full)")
        XCTAssertTrue(landed == full,
                      "the file is not byte for byte — two transfers ran on it, or none finished")
    }
}

private extension Data {
    /// True when `self` begins exactly with `prefix` (a splice check without handing XCTest
    /// two large Datas).
    func startsWith(_ prefix: Data) -> Bool {
        guard count >= prefix.count else { return false }
        return self[startIndex..<(startIndex + prefix.count)] == prefix
    }
}
