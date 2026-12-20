//! A file the data folder keeps whole (a queue's list): written through a temporary file beside it, on the disk before it takes
//! the name (`write_whole`), so a power cut leaves the old file or the new, never one cut off. One that cannot be read is set
//! aside whole under its time (`<file>.unreadable-<time>`) and never written over, said on Health while it lies there:
//! Soulseek's queue (P7), the bulk queue 0.18's step moves (DM4), the conversion queue (the audit of 2026-12-10, server
//! outside 7). Blocking.

use std::path::{Path, PathBuf};

/// `bytes` written whole to `path`: into `<file>.tmp` beside it, synced to the disk, then renamed over it. On an error the
/// temporary file goes and `path` is as it was.
pub fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = path.file_name().and_then(|n| n.to_str()).ok_or_else(|| std::io::Error::other(format!("{} names no file", path.display())))?;
    let tmp = path.with_file_name(format!("{name}.tmp"));
    let written = (|| {
        let mut file = std::fs::File::create(&tmp)?;
        std::io::Write::write_all(&mut file, bytes)?;
        file.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if written.is_err() {
        std::fs::remove_file(&tmp).ok();
    }
    written
}

/// The name of `file`'s copy set aside, before its time.
pub fn prefix(file: &str) -> String {
    format!("{file}.unreadable-")
}

/// `path` set aside at `now`: renamed beside itself, under its time. Its new path.
pub fn set_aside(path: &Path, now: i64) -> std::io::Result<PathBuf> {
    let name = path.file_name().and_then(|n| n.to_str()).ok_or_else(|| std::io::Error::other(format!("{} names no file", path.display())))?;
    let aside = path.with_file_name(format!("{}{now}", prefix(name)));
    std::fs::rename(path, &aside)?;
    Ok(aside)
}

/// The copies of `file` set aside in the folder `dir`, as it holds them now: each one's name and when it was set aside (the time in
/// its name; none where that was changed), the latest first.
pub fn set_aside_in(dir: &Path, file: &str) -> Vec<(String, Option<i64>)> {
    let prefix = prefix(file);
    let mut out: Vec<(String, Option<i64>)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_string();
            let at = name.strip_prefix(&prefix)?.parse().ok();
            Some((name, at))
        })
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `write_whole` puts the new bytes in the file's place and leaves no temporary file; where the rename cannot be made (here a
    /// folder in the file's place) the old stays and the temporary file goes.
    #[test]
    fn a_file_is_written_whole_or_not_at_all() {
        let d = std::env::temp_dir().join(format!("cratarr-data-file-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("queue.json");
        std::fs::write(&file, b"old").unwrap();
        write_whole(&file, b"new").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"new");
        assert!(!d.join("queue.json.tmp").exists(), "no temporary file left");
        let taken = d.join("taken.json");
        std::fs::create_dir_all(taken.join("inside")).unwrap();
        assert!(write_whole(&taken, b"new").is_err(), "a folder in its place");
        assert!(taken.join("inside").is_dir() && !d.join("taken.json.tmp").exists(), "the old as it was, no temporary file left");
        std::fs::remove_dir_all(&d).ok();
    }
}
