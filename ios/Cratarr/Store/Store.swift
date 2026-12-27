import Foundation

/// P5.1 — where downloaded audio and other app files live.
///
/// The root sits under **Application Support**, not Caches: the system may purge Caches under
/// storage pressure, and a downloaded album must survive that. It is created on demand and marked
/// excluded from backup — a library the app can re-download has no business in an iCloud backup.
///
/// The exclusion is **read back after it is set**, not assumed: `setResourceValue` returning without
/// throwing is not the same as the flag being stored, and a store that quietly failed to exclude
/// itself would follow the owner into every iCloud backup unnoticed.
///
/// Below the root, every file is addressed as `tracks/<source>/<id>`. The path construction is a
/// **pure function** (`pathComponents(source:id:)`, `fileURL(root:source:id:)`) so the shape can be
/// asserted without touching disk, and it is traversal-safe: a source or id arriving from the page
/// must never be able to write outside the store, so `..`, path separators, null bytes and empty
/// components are refused.
///
/// D5 — a finished download records the server's total byte count in a **sidecar** at
/// `totals/<source>/<id>` (decimal ASCII). `totals` is a reserved first component: every track
/// path is `tracks/<source>/<id>`, so no track file can collide with a sidecar, and no sidecar can
/// be mistaken for a track. Completeness is the pair agreeing — the file's size on disk equals the
/// recorded total. A file that is shorter, or has no sidecar at all (one downloaded before this
/// change), is a cache miss the store will not hand out, but its bytes are kept: the next fetch
/// resumes from them, and a file that is already whole completes itself on the server's `416`
/// without downloading again. Only a file longer than its recorded total is deleted, because no
/// range can repair it.
enum Store {
    /// The path below the root for one file of a source, as pure components: `tracks/<source>/<id>`.
    static func pathComponents(source: String, id: String) -> [String]? {
        guard let s = safeComponent(source), let i = safeComponent(id) else { return nil }
        return ["tracks", s, i]
    }

    /// The full URL for one file of a source — `root/tracks/<source>/<id>`. nil when either
    /// component could escape the store.
    static func fileURL(root: URL, source: String, id: String) -> URL? {
        guard let parts = pathComponents(source: source, id: id) else { return nil }
        return parts.reduce(root) { $0.appendingPathComponent($1) }
    }

    // MARK: - D5: the completeness sidecar

    /// The sidecar's URL — `root/totals/<source>/<id>`, same safe components as the track file.
    /// `totals` is reserved (see the header), so a sidecar never collides with a track path.
    static func totalURL(root: URL, source: String, id: String) -> URL? {
        guard let s = safeComponent(source), let i = safeComponent(id) else { return nil }
        return ["totals", s, i].reduce(root) { $0.appendingPathComponent($1) }
    }

    /// Records that the file for `source`/`id` is complete, holding `total` bytes: the number is
    /// written to a temp path and then moved into place, so a half-written sidecar can never be
    /// read as a total.
    static func recordComplete(root: URL, source: String, id: String, total: Int64) throws {
        guard let url = totalURL(root: root, source: source, id: id) else {
            throw StoreError.cannotPlaceInStore(source: source, id: id)
        }
        try FileManager.default.createDirectory(
            at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        let temp = url.deletingLastPathComponent()
            .appendingPathComponent("." + id + ".total." + UUID().uuidString)
        guard FileManager.default.createFile(atPath: temp.path,
                                             contents: Data(String(total).utf8)) else {
            throw StoreError.cannotWriteTotal(temp.path)
        }
        // moveItem refuses an existing destination; the old total (if any) is a superseded fact.
        if FileManager.default.fileExists(atPath: url.path) {
            try FileManager.default.removeItem(at: url)
        }
        try FileManager.default.moveItem(at: temp, to: url)
    }

    /// The total the sidecar holds, or nil when it is absent or unparseable.
    static func recordedTotal(root: URL, source: String, id: String) -> Int64? {
        guard let url = totalURL(root: root, source: source, id: id),
              let raw = try? String(contentsOf: url, encoding: .utf8) else { return nil }
        return Int64(raw.trimmingCharacters(in: .whitespacesAndNewlines))
    }

    /// Whether the file exists AND its size on disk equals the recorded total.
    static func isComplete(root: URL, source: String, id: String) -> Bool {
        guard let file = fileURL(root: root, source: source, id: id),
              let attrs = try? FileManager.default.attributesOfItem(atPath: file.path),
              let size = attrs[.size] as? Int64 else { return false }
        guard let total = recordedTotal(root: root, source: source, id: id) else { return false }
        return size == total
    }

    /// The file's URL only when the pair is complete. When the file is **longer** than its recorded
    /// total it cannot be resumed (the server's range would start past the end), so both are
    /// deleted and nil is answered. A file that is SHORTER is kept and nil is answered: it is the
    /// resume input the next fetch continues from. A file with NO sidecar — one downloaded before
    /// D5, or written by a writer that has not learned the fact — is kept too, and it completes
    /// itself without downloading a byte again: the fetcher asks `bytes=<size>-`, the server
    /// answers `416` with the real total, and when that total equals the size the fetch succeeds
    /// and records the sidecar. A mismatch is a **cache miss, never a manual cleanup**.
    static func usableFile(root: URL, source: String, id: String) -> URL? {
        guard let file = fileURL(root: root, source: source, id: id),
              let attrs = try? FileManager.default.attributesOfItem(atPath: file.path),
              let size = attrs[.size] as? Int64 else { return nil }
        guard let total = recordedTotal(root: root, source: source, id: id) else {
            // Unknown: kept, so the fetch's own `416` (or a resume) settles it.
            return nil
        }
        if size == total { return file }
        if size > total {
            // Longer than the file the server declared: no range can repair it.
            forgetComplete(root: root, source: source, id: id)
            try? FileManager.default.removeItem(at: file)
        }
        return nil
    }

    /// Deletes the sidecar — used when a `200` rewrites the file from zero, so a crash mid-write
    /// cannot leave a stale total beside a fresh file.
    static func forgetComplete(root: URL, source: String, id: String) {
        guard let sidecar = totalURL(root: root, source: source, id: id) else { return }
        try? FileManager.default.removeItem(at: sidecar)
    }

    /// The app's root directory: created (idempotently) on demand, and excluded from backup.
    static func rootURL() throws -> URL {
        guard let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first else {
            throw StoreError.cannotLocateApplicationSupport
        }
        return try rootURL(base: base)
    }

    /// The same, from a given base directory. Tests pass a throwaway base: resolving the real
    /// `Application Support/Cratarr` would find a directory an earlier run already excluded, and a
    /// setter that never persists would still look correct.
    static func rootURL(base: URL) throws -> URL {
        let root = base.appendingPathComponent("Cratarr", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        if try isExcludedFromBackup(root) != true {
            try setExcludedFromBackup(root)
            // Reading it back is the whole claim, so this is what gets checked.
            guard try isExcludedFromBackup(root) == true else {
                throw StoreError.backupExclusionNotPersisted(root.path)
            }
        }
        return root
    }

    /// The flag as it is stored, not as this process last set it.
    private static func isExcludedFromBackup(_ root: URL) throws -> Bool? {
        let url = root as NSURL
        // A cached value would answer with what was written in this process rather than on disk.
        url.removeCachedResourceValue(forKey: URLResourceKey.isExcludedFromBackupKey)
        var value: AnyObject?
        do {
            try url.getResourceValue(&value, forKey: URLResourceKey.isExcludedFromBackupKey)
        } catch {
            throw StoreError.cannotReadBackupExclusion(root.path, error)
        }
        return (value as? NSNumber)?.boolValue
    }

    private static func setExcludedFromBackup(_ root: URL) throws {
        let url = root as NSURL
        url.removeCachedResourceValue(forKey: URLResourceKey.isExcludedFromBackupKey)
        do {
            try url.setResourceValue(true, forKey: URLResourceKey.isExcludedFromBackupKey)
        } catch {
            throw StoreError.cannotExcludeFromBackup(root.path, error)
        }
    }

    /// One component of a path inside the store. Only plain single segments pass: no separators, no
    /// `.`/`..`, no null bytes, no empty. A null byte matters twice over: Swift keeps it, while the
    /// POSIX call underneath stops at it, so the string checked and the path used would differ.
    private static func safeComponent(_ raw: String) -> String? {
        guard !raw.isEmpty else { return nil }
        guard raw != "." && raw != ".." else { return nil }
        guard !raw.contains("/") && !raw.contains("\\") else { return nil }
        guard !raw.contains("\0") else { return nil }
        return raw
    }

    enum StoreError: Error, CustomStringConvertible {
        case cannotLocateApplicationSupport
        case cannotReadBackupExclusion(String, Error)
        case cannotExcludeFromBackup(String, Error)
        case backupExclusionNotPersisted(String)
        /// D5 — the totals sidecar could not be written (D5's own refusal for an escaping
        /// source/id, or a failed temp-file create).
        case cannotPlaceInStore(source: String, id: String)
        case cannotWriteTotal(String)
        var description: String {
            switch self {
            case .cannotLocateApplicationSupport:
                return "could not locate Application Support"
            case .cannotReadBackupExclusion(let path, let error):
                return "could not read the backup-exclusion flag of \(path): \(error)"
            case .cannotExcludeFromBackup(let path, let error):
                return "could not exclude \(path) from backup: \(error)"
            case .backupExclusionNotPersisted(let path):
                return "the backup-exclusion flag of \(path) did not stick after it was set"
            case .cannotPlaceInStore(let source, let id):
                return "source/id \"\(source)\"/\"\(id)\" cannot name a totals path inside the store"
            case .cannotWriteTotal(let path):
                return "could not write the totals sidecar at \(path)"
            }
        }
    }
}
