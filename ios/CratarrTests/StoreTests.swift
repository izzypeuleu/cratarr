import XCTest

@testable import Cratarr

/// P5.1 — the on-device store: an Application Support root excluded from backup, and
/// traversal-safe per-file paths below it.
///
/// House rules for this target (see BridgeTests.swift): never `throw` from a test body and never
/// `XCTUnwrap` — a thrown error here hangs CoreSymbolication for 10+ minutes — so every failure
/// path is `guard ... else { print; XCTFail; return }`.
final class StoreTests: XCTestCase {

    private var sandbox: URL!

    override func setUp() {
        super.setUp()
        // A throwaway root per test, injected through `fileURL(root:...)`, so tests cannot collide
        // and the pure path function is exercised against a root that is not the app's real store.
        sandbox = FileManager.default.temporaryDirectory
            .appendingPathComponent("app.cratarr.ios.tests.store." + UUID().uuidString, isDirectory: true)
    }

    override func tearDown() {
        if let sandbox {
            try? FileManager.default.removeItem(at: sandbox)
        }
        sandbox = nil
        super.tearDown()
    }

    private func fail(_ what: String) {
        print("StoreTests FAIL: \(what)")
        XCTFail(what)
    }

    // MARK: - a) the root lives under Application Support, not Caches

    func testRootIsUnderApplicationSupportAndNotUnderCaches() {
        guard let root = try? Store.rootURL() else {
            fail("rootURL() threw")
            return
        }
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first?.standardizedFileURL.path ?? ""
        let caches = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first?.standardizedFileURL.path ?? ""
        let path = root.standardizedFileURL.path
        guard path.hasPrefix(support + "/") else {
            fail("the root \(path) is not under Application Support (\(support))")
            return
        }
        guard !path.hasPrefix(caches + "/") else {
            fail("the root \(path) is under Caches (\(caches)), where the system may purge it")
            return
        }
    }

    // MARK: - b) creating twice is fine, and the exclusion flag is really set

    func testCreatingTwiceIsFineAndExclusionIsSetOnAFreshDirectory() {
        // A throwaway base, because the real Application Support/Cratarr may already be excluded by
        // an earlier run — and then a setter that never persists would still look correct here.
        guard let first = try? Store.rootURL(base: sandbox) else {
            fail("the first rootURL(base:) threw")
            return
        }
        guard let second = try? Store.rootURL(base: sandbox) else {
            fail("the second rootURL(base:) threw — creation is not idempotent")
            return
        }
        guard first.path == second.path else {
            fail("two creations produced different roots: \(first.path) vs \(second.path)")
            return
        }
        // Read the resource value back off a URL that was never told about the setter in this
        // process, so the answer comes from disk rather than from a cached value.
        var value: AnyObject?
        let fresh = URL(fileURLWithPath: second.path) as NSURL
        guard (try? fresh.getResourceValue(&value, forKey: URLResourceKey.isExcludedFromBackupKey)) != nil else {
            fail("could not read back isExcludedFromBackup on \(second.path)")
            return
        }
        guard let flag = value as? NSNumber, flag.boolValue else {
            fail("isExcludedFromBackup is not true after creation: \(String(describing: value))")
            return
        }
    }

    // MARK: - c) the path is inside the root; escaping components are refused

    func testNormalPathsStayInsideTheRoot() {
        guard let url = Store.fileURL(root: sandbox, source: "server1", id: "abc123") else {
            fail("a normal source/id was refused")
            return
        }
        let rootPath = sandbox.standardizedFileURL.path
        let filePath = url.standardizedFileURL.path
        guard filePath.hasPrefix(rootPath + "/") else {
            fail("\(filePath) is not inside \(rootPath)")
            return
        }
        // The shape: tracks/<source>/<id> below the root.
        guard filePath == rootPath + "/tracks/server1/abc123" else {
            fail("unexpected path shape: \(filePath)")
            return
        }
        guard let parts = Store.pathComponents(source: "s", id: "i"), parts == ["tracks", "s", "i"] else {
            fail("pathComponents is not [tracks, source, id]: \(String(describing: Store.pathComponents(source: "s", id: "i")))")
            return
        }
    }

    func testEscapingComponentsAreRefused() {
        let bad = [
            "..", "../x", "a/b", "", "/abs", "leading/slash/", "a\\b", ".",
            "a/b/c", "..\\..\\x", "/../escape", "ok\0/../x", "\0",
        ]
        for source in bad {
            guard Store.fileURL(root: sandbox, source: source, id: "ok") == nil else {
                fail("source \"\(source)\" was accepted")
                return
            }
        }
        for id in bad {
            guard Store.fileURL(root: sandbox, source: "ok", id: id) == nil else {
                fail("id \"\(id)\" was accepted")
                return
            }
        }
        // And the pure function agrees.
        guard Store.pathComponents(source: "..", id: "ok") == nil,
              Store.pathComponents(source: "ok", id: "a/b") == nil,
              Store.pathComponents(source: "", id: "") == nil else {
            fail("pathComponents accepted an escaping component")
            return
        }
    }

    // MARK: - d) a written file is there when the same path is resolved again

    func testAWriteThroughTheStoreIsReadBackByAResolvedPath() {
        guard let url = Store.fileURL(root: sandbox, source: "srv", id: "track-42") else {
            fail("a normal source/id was refused")
            return
        }
        guard (try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)) != nil else {
            fail("could not create the containing directory")
            return
        }
        let bytes = Data("cratarr.example fixture".utf8)
        guard (try? bytes.write(to: url)) != nil else {
            fail("could not write the file")
            return
        }
        // A fresh instance resolving the same root must see the same file.
        let again = Store.fileURL(root: sandbox, source: "srv", id: "track-42")
        guard let again, FileManager.default.fileExists(atPath: again.path) else {
            fail("the file did not survive a fresh resolution: \(String(describing: again?.path))")
            return
        }
        guard (try? Data(contentsOf: again)) == bytes else {
            fail("the file read back differently than it was written")
            return
        }
    }

    // MARK: - D5: the completeness sidecar

    /// A file with no recorded total is not complete: `usableFile` answers nil. The file itself is
    /// kept, because it is also the resume input, and the fetcher settles it either way — a
    /// resume continues those bytes, and a file that is already whole is confirmed by the server's
    /// own `416` (`bytes */<total>`, with the total equal to the size) without downloading again.
    func testAFileWithNoRecordedTotalIsNotComplete() {
        guard let url = Store.fileURL(root: sandbox, source: "srv", id: "d5-no-total") else {
            fail("a normal source/id was refused"); return
        }
        guard (try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(),
                                                        withIntermediateDirectories: true)) != nil,
              FileManager.default.createFile(atPath: url.path, contents: Data(repeating: 7, count: 500)) else {
            fail("could not seed the file"); return
        }
        guard Store.isComplete(root: sandbox, source: "srv", id: "d5-no-total") == false else {
            fail("a file with no sidecar must not be complete"); return
        }
        guard Store.usableFile(root: sandbox, source: "srv", id: "d5-no-total") == nil else {
            fail("usableFile handed out a file with no recorded total"); return
        }
        guard FileManager.default.fileExists(atPath: url.path) else {
            fail("the unknown file was deleted: its bytes are the resume input"); return
        }
    }

    /// A file SHORTER than its recorded total is not complete — and it is NOT deleted: it is the
    /// resume input the next fetch continues from (D3's cancellation leaves exactly this), so
    /// `usableFile` answers nil and leaves both the file and its sidecar in place.
    func testAShortFileIsKeptAsTheResumeInput() {
        guard (try? Store.recordComplete(root: sandbox, source: "srv", id: "d5-short", total: 1000)) != nil else {
            fail("recordComplete threw"); return
        }
        guard let url = Store.fileURL(root: sandbox, source: "srv", id: "d5-short") else {
            fail("a normal source/id was refused"); return
        }
        guard (try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(),
                                                        withIntermediateDirectories: true)) != nil,
              FileManager.default.createFile(atPath: url.path, contents: Data(repeating: 9, count: 500)) else {
            fail("could not seed the short file"); return
        }
        guard Store.isComplete(root: sandbox, source: "srv", id: "d5-short") == false else {
            fail("a 500-byte file against a 1000-byte total must not be complete"); return
        }
        guard Store.usableFile(root: sandbox, source: "srv", id: "d5-short") == nil else {
            fail("usableFile handed out a short file"); return
        }
        guard FileManager.default.fileExists(atPath: url.path) else {
            fail("the short file was deleted: the bytes on disk are the resume input"); return
        }
        let size = (try? FileManager.default.attributesOfItem(atPath: url.path)[.size] as? Int64) ?? 0
        guard size == 500 else { fail("the short file lost bytes: \(size) on disk, want 500"); return }
    }

    /// A file LONGER than its recorded total cannot be resumed — the server's range would start
    /// past the end — so the pair is a cache miss that is thrown away and fetched from zero.
    func testAFileLongerThanItsRecordedTotalIsDeleted() {
        guard (try? Store.recordComplete(root: sandbox, source: "srv", id: "d5-long", total: 500)) != nil else {
            fail("recordComplete threw"); return
        }
        guard let url = Store.fileURL(root: sandbox, source: "srv", id: "d5-long") else {
            fail("a normal source/id was refused"); return
        }
        guard (try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(),
                                                        withIntermediateDirectories: true)) != nil,
              FileManager.default.createFile(atPath: url.path, contents: Data(repeating: 9, count: 1000)) else {
            fail("could not seed the long file"); return
        }
        guard Store.usableFile(root: sandbox, source: "srv", id: "d5-long") == nil else {
            fail("usableFile handed out a file longer than the server declared"); return
        }
        guard !FileManager.default.fileExists(atPath: url.path) else {
            fail("the over-long file was left behind: no range can repair it"); return
        }
        guard let sidecar = Store.totalURL(root: sandbox, source: "srv", id: "d5-long"),
              !FileManager.default.fileExists(atPath: sidecar.path) else {
            fail("the sidecar was not deleted beside the over-long file"); return
        }
    }

    /// A sidecar records one id's total, and a rewrite of the SAME id replaces it: the read-back
    /// answers the last recorded number, never the first.
    func testRecordedTotalSurvivesARewriteOfTheSameId() {
        guard (try? Store.recordComplete(root: sandbox, source: "srv", id: "d5-rewrite", total: 100)) != nil else {
            fail("the first recordComplete threw"); return
        }
        guard Store.recordedTotal(root: sandbox, source: "srv", id: "d5-rewrite") == 100 else {
            fail("the first total did not read back: \(String(describing: Store.recordedTotal(root: sandbox, source: "srv", id: "d5-rewrite")))"); return
        }
        guard (try? Store.recordComplete(root: sandbox, source: "srv", id: "d5-rewrite", total: 200)) != nil else {
            fail("the rewrite recordComplete threw"); return
        }
        guard Store.recordedTotal(root: sandbox, source: "srv", id: "d5-rewrite") == 200 else {
            fail("after the rewrite the total is \(String(describing: Store.recordedTotal(root: sandbox, source: "srv", id: "d5-rewrite"))), want 200"); return
        }
        // And the sidecar lives at its own reserved first component, not beside or under tracks.
        guard let sidecar = Store.totalURL(root: sandbox, source: "srv", id: "d5-rewrite"),
              sidecar.standardizedFileURL.path == sandbox.standardizedFileURL.path + "/totals/srv/d5-rewrite" else {
            fail("the sidecar path is not totals/<source>/<id>: \(String(describing: Store.totalURL(root: sandbox, source: "srv", id: "d5-rewrite")))"); return
        }
    }
}
