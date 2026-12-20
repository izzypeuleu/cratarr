//! The folders mounted into Cratarr's container, offered in Settings as music folders (decision 0009): read from
//! /proc/self/mountinfo, keeping data mounts and leaving out the system ones (/, /proc, /sys, /dev, /etc/hosts…)
//! and Cratarr's own data folder. Mount points only, not what is inside them.

/// File systems that never hold music.
const SYSTEM_FS: [&str; 16] = [
    "proc", "sysfs", "tmpfs", "devpts", "mqueue", "cgroup", "cgroup2", "overlay", "devtmpfs", "securityfs", "debugfs",
    "tracefs", "nsfs", "autofs", "binfmt_misc", "pstore",
];
const SYSTEM_DIRS: [&str; 6] = ["/proc", "/sys", "/dev", "/etc", "/run", "/tmp"];

/// Mount points from a mountinfo text, sorted, without system mounts or `exclude` (the data folder).
pub fn parse(mountinfo: &str, exclude: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = mountinfo
        .lines()
        .filter_map(|line| {
            let (left, right) = line.split_once(" - ")?;
            let point = unescape(left.split_whitespace().nth(4)?);
            let fstype = right.split_whitespace().next()?;
            let system = point == "/"
                || SYSTEM_FS.contains(&fstype)
                || SYSTEM_DIRS.iter().any(|d| point == *d || point.starts_with(&format!("{d}/")))
                || exclude.iter().any(|e| point == e.trim_end_matches('/'));
            (!system).then_some(point)
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// mountinfo escapes space, tab, newline and backslash as octal (\040 …).
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() && b[i + 1..i + 4].iter().all(|c| (b'0'..=b'7').contains(c)) {
            out.push((b[i + 1] - b'0') * 64 + (b[i + 2] - b'0') * 8 + (b[i + 3] - b'0'));
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The folders mounted into this process's container, as `parse` describes; empty when the table cannot be read.
pub fn list(exclude: &[&str]) -> Vec<String> {
    mountinfo().map(|t| parse(&t, exclude)).unwrap_or_default()
}

/// This process's mount table, where it can be read.
fn mountinfo() -> Option<String> {
    std::fs::read_to_string("/proc/self/mountinfo").ok()
}

/// Whether the mount holding `path` is read-only, by a mountinfo text (WR12): the longest mount point it lies under, its own options.
pub fn read_only_in(mountinfo: &str, path: &std::path::Path) -> bool {
    mountinfo
        .lines()
        .filter_map(|line| {
            let (left, _) = line.split_once(" - ")?;
            let mut fields = left.split_whitespace();
            let point = unescape(fields.nth(4)?);
            let options = fields.next()?;
            let under = point == "/" || path == std::path::Path::new(&point) || path.starts_with(&point);
            under.then(|| (point.len(), options.split(',').any(|o| o == "ro")))
        })
        .max_by_key(|(len, _)| *len)
        .is_some_and(|(_, ro)| ro)
}

/// The start of every probe file's name (WR4's, and 0.19.8's that a crash may have left: WR5).
const PROBE_PREFIX: &str = ".cratarr-write-test-";

/// How old a probe file is before it is a leftover (WR5): no probe lives a second, so an hour old is a crash's.
const LEFTOVER_AFTER: std::time::Duration = std::time::Duration::from_secs(3600);

/// A folder's rights (SCENARIOS-WR, `writability::rights`): a folder that is gone or on a read-only mount tried not at all (WR12,
/// WR13); else a probe file of its own made and removed (WR4), leftovers of probes over an hour old removed first (WR5). Blocking.
pub(crate) fn probe(dir: &std::path::Path) -> cratarr_domain::writability::Rights {
    use cratarr_domain::writability::{Probe, rights};
    if !dir.is_dir() {
        return rights(&Probe::Gone);
    }
    if mountinfo().is_some_and(|t| read_only_in(&t, dir)) {
        return rights(&Probe::ReadOnlyMount);
    }
    let now = std::time::SystemTime::now();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = entry.metadata().ok().and_then(|m| m.modified().ok()).is_some_and(|at| now.duration_since(at).is_ok_and(|age| age >= LEFTOVER_AFTER));
        if old && entry.file_name().to_string_lossy().starts_with(PROBE_PREFIX) {
            remove(&entry.path()).ok();
        }
    }
    let file = probe_file(dir);
    let created = std::fs::OpenOptions::new().write(true).create_new(true).open(&file).map(drop).map_err(|e| e.to_string());
    let removed = created.is_ok().then(|| remove(&file).map_err(|e| e.to_string()));
    if let Some(Err(e)) = &removed {
        // WR6: left where it was made; its owner keeps the folder's remove a no until a fresh test passes, so none piles up.
        tracing::warn!(target: "library", file = %file.display(), "a write test's file could not be removed: {e}");
    }
    rights(&Probe::Tried { created, removed })
}

/// A probe file's path in `dir`, a name of its own (WR4): the process's id, the probe's number in it, and the time it began to the
/// nanosecond, so two probes at once (or one left by a crash, whose process id repeats in a container) never meet.
fn probe_file(dir: &std::path::Path) -> std::path::PathBuf {
    static PROBES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = PROBES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    dir.join(format!("{PROBE_PREFIX}{}-{n}-{nanos}", std::process::id()))
}

/// A probe file removed: the probe's own, or a leftover (WR5). Never a library file: only names `PROBE_PREFIX` begins.
fn remove(file: &std::path::Path) -> std::io::Result<()> {
    std::fs::remove_file(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A probe's answer as a yes or no: both rights yes.
    fn writable(dir: &std::path::Path) -> bool {
        let r = probe(dir);
        r.create.is_yes() && r.remove.is_yes()
    }

    #[test]
    fn writable_folder_is_seen_as_writable() {
        let d = std::env::temp_dir().join(format!("cratarr-writable-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert!(writable(&d));
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0, "the test file is removed");
        assert!(!writable(&d.join("missing")));
        std::fs::remove_dir_all(&d).ok();
    }

    /// Probes of one folder at the same moment never fail each other (0.19.9: three moves refused on production, 2026-12-20,
    /// "Cratarr cannot write in both libraries", every folder writable). Red first: every probe took one name,
    /// `.cratarr-write-test-{pid}`, so a second probe found the first's file, or lost it before removing it.
    #[test]
    fn probes_at_once_never_fail_each_other() {
        let d = std::env::temp_dir().join(format!("cratarr-writable-at-once-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let failed = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..16 {
                s.spawn(|| {
                    for _ in 0..200 {
                        if !writable(&d) {
                            failed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                });
            }
        });
        assert_eq!(failed.into_inner(), 0, "a writable folder is writable to every probe");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0, "no probe is left behind");
        std::fs::remove_dir_all(&d).ok();
    }

    /// WR12: a read-only mount says so by its own options, the longest mount point the path lies under deciding; a folder under a
    /// writable mount is not read-only, nor is a path whose name only begins like a read-only mount's.
    #[test]
    fn a_read_only_mount_is_read_from_mountinfo() {
        let p = std::path::Path::new;
        assert!(read_only_in(INFO, p("/incoming")));
        assert!(read_only_in(INFO, p("/incoming/Artist/Album")));
        assert!(!read_only_in(INFO, p("/music/Artist")));
        assert!(read_only_in(INFO, p("/old stuff/x")));
        assert!(!read_only_in(INFO, p("/incoming2")), "a name that only begins alike");
        assert!(!read_only_in(INFO, p("/data")));
    }

    /// WR5, WR13: a probe left by an old crash makes no difference and is cleared once over an hour old (one younger stays: a probe
    /// in flight is never another's); a folder that is gone says so.
    #[test]
    fn a_probe_clears_old_leftovers_and_says_a_folder_gone() {
        use cratarr_domain::writability::{Answer, NOT_FOUND, Rights};
        let d = std::env::temp_dir().join(format!("cratarr-probe-leftovers-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (old, young) = (d.join(".cratarr-write-test-1"), d.join(".cratarr-write-test-1-0-5"));
        for f in [&old, &young] {
            std::fs::write(f, b"").unwrap();
        }
        let hours_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 3600);
        std::fs::File::options().write(true).open(&old).unwrap().set_modified(hours_ago).unwrap();
        assert_eq!(probe(&d), Rights::both(Answer::Yes));
        let left: Vec<String> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left, [".cratarr-write-test-1-0-5"], "the old one cleared, the young one kept, the probe's own removed");
        assert_eq!(probe(&d.join("gone")), Rights::both(Answer::No(NOT_FOUND.into())));
        std::fs::remove_dir_all(&d).ok();
    }

    // Shaped like the reference install's cratarr container (docker on TOS).
    const INFO: &str = "\
1201 1100 0:84 / / rw,relatime master:443 - overlay overlay rw,lowerdir=/x
1202 1201 0:87 / /proc rw,nosuid - proc proc rw
1203 1201 0:88 / /dev rw,nosuid - tmpfs tmpfs rw
1206 1201 0:91 / /sys ro - sysfs sysfs ro
1210 1201 8:3 /Volume1/media/Music /music rw,relatime - btrfs /dev/md2 rw
1211 1201 8:3 /Volume1/docker/cratarr/data /data rw,relatime - btrfs /dev/md2 rw
1212 1201 8:3 /Volume1/media/lidarr-music /incoming ro,relatime - btrfs /dev/md2 rw
1213 1201 8:3 /Volume1/docker/etc/resolv.conf /etc/resolv.conf rw - btrfs /dev/md2 rw
1214 1201 8:3 /Volume1/media/Old\\040Stuff /old\\040stuff ro - btrfs /dev/md2 rw
";

    #[test]
    fn data_mounts_only() {
        assert_eq!(parse(INFO, &["/data"]), vec!["/incoming", "/music", "/old stuff"]);
        assert_eq!(parse(INFO, &[]), vec!["/data", "/incoming", "/music", "/old stuff"]);
    }

    #[test]
    fn junk_lines_are_ignored() {
        assert!(parse("nonsense\n\n1 2 3\n", &[]).is_empty());
    }
}
