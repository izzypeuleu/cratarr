import Foundation

/// P5.1 — where downloaded audio and other app files live.
///
/// The root sits under **Application Support**, not Caches: the system may purge Caches under
/// storage pressure, and a downloaded album must survive that. It is created on demand and marked
/// excluded from backup — a library the app can re-download has no business in an iCloud backup.
/// The exclusion is not assumed: if the flag cannot be set, `rootURL()` says so with an error
/// rather than swallowing it.
///
/// Below the root, every file is addressed as `tracks/<source>/<id>`. The path construction is a
/// **pure function** (`filePath(forSource:id:)`) so the shape can be asserted without touching
/// disk, and it is traversal-safe: a source or id arriving from the page must never be able to
/// write outside the store, so `..`, path separators and empty components are refused.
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

    /// The root directory: created (idempotently) on demand, and excluded from backup. If creating
    /// it or setting the flag fails, the error comes back — a silent half-excluded store would end
    /// up in someone's iCloud backup unnoticed.
    static func rootURL() throws -> URL {
        guard let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first else {
            throw StoreError.cannotLocateApplicationSupport
        }
        let root = base.appendingPathComponent("Cratarr", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let rootNSURL = root as NSURL
        var stale: AnyObject?
        guard (try? rootNSURL.getResourceValue(&stale, forKey: URLResourceKey.isExcludedFromBackupKey)) != nil else {
            throw StoreError.cannotReadBackupExclusion(root.path)
        }
        guard let current = stale as? NSNumber else {
            throw StoreError.cannotReadBackupExclusion(root.path)
        }
        if !current.boolValue {
            do {
                try rootNSURL.setResourceValue(true, forKey: URLResourceKey.isExcludedFromBackupKey)
            } catch {
                throw StoreError.cannotExcludeFromBackup(root.path, error)
            }
        }
        return root
    }

    /// One component of a path inside the store. Only plain single segments pass: no separators,
    /// no `.`/`..`, no empty — anything else could resolve outside the root.
    private static func safeComponent(_ raw: String) -> String? {
        guard !raw.isEmpty else { return nil }
        guard raw != "." && raw != ".." else { return nil }
        guard !raw.contains("/") && !raw.contains("\\") else { return nil }
        return raw
    }

    enum StoreError: Error, CustomStringConvertible {
        case cannotLocateApplicationSupport
        case cannotReadBackupExclusion(String)
        case cannotExcludeFromBackup(String, Error)
        var description: String {
            switch self {
            case .cannotLocateApplicationSupport:
                return "could not locate Application Support"
            case .cannotReadBackupExclusion(let path):
                return "could not read the backup-exclusion flag of \(path)"
            case .cannotExcludeFromBackup(let path, let error):
                return "could not exclude \(path) from backup: \(error)"
            }
        }
    }
}
