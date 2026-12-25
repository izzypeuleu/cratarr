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
            }
        }
    }
}
