//! Reads of the music volume, counted where they are made (SCENARIOS-AN1 AN1.1, AN1.3, AN1.8). A background read (the library's tag
//! reads, the analysis pass, Soulseek's and the intake's checks) runs inside [`counted`] on its blocking thread: every byte a [`File`]
//! hands it is counted there, the byte budget's measure (`domain::pace`), never the catalogue's size column. And as each of its files
//! closes, the pages it read are let go (`posix_fadvise` `POSIX_FADV_DONTNEED`), so the music the background reads is not charged to the
//! container's memory, and does not push the NAS's other services out of the cache. A read outside [`counted`] (a play's decode, a
//! page's) is not counted and keeps its pages: that file is playing.

use std::cell::Cell;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

thread_local! {
    /// While a background read runs on this thread: the bytes it read so far.
    static COUNT: Cell<Option<u64>> = const { Cell::new(None) };
}

/// Runs `f` as a background read on this thread: what it reads through [`File`] counted, each file's pages let go as it closes. Its
/// result and the bytes it read. Inside another, its bytes count for that one too.
pub fn counted<R>(f: impl FnOnce() -> R) -> (R, u64) {
    /// What this thread counted before, put back as it ends, a panic's unwinding too (a pooled thread's next task is no background read).
    struct Outer(Option<u64>);
    impl Drop for Outer {
        fn drop(&mut self) {
            let n = COUNT.get().unwrap_or(0);
            COUNT.set(self.0.map(|o| o + n));
        }
    }
    let outer = Outer(COUNT.replace(Some(0)));
    let r = f();
    let n = COUNT.get().unwrap_or(0);
    drop(outer);
    (r, n)
}

/// Whether a background read runs on this thread now.
pub fn background() -> bool {
    COUNT.get().is_some()
}

/// `n` bytes read on this thread, counted where a background read runs.
fn add(n: usize) {
    if let Some(v) = COUNT.get() {
        COUNT.set(Some(v + n as u64));
    }
}

/// A music file opened for reading: its bytes counted where a background read runs (`counted`), its pages let go as it closes.
pub struct File {
    file: std::fs::File,
    background: bool,
}

impl File {
    pub fn open(path: &Path) -> std::io::Result<File> {
        Ok(File { file: std::fs::File::open(path)?, background: background() })
    }

    /// As `open`, for reading a few parts of it (its tags): where a background read runs, the kernel reads what is asked, not the
    /// next stretch after it (no read-ahead).
    pub fn open_for_parts(path: &Path) -> std::io::Result<File> {
        let f = File::open(path)?;
        if f.background {
            #[cfg(target_os = "linux")]
            advise(&f.file, libc::POSIX_FADV_RANDOM);
        }
        Ok(f)
    }

    pub fn metadata(&self) -> std::io::Result<std::fs::Metadata> {
        self.file.metadata()
    }
}

impl Read for File {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.file.read(buf)?;
        if self.background {
            add(n);
        }
        Ok(n)
    }
}

impl Seek for File {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.file.seek(pos)
    }
}

impl Drop for File {
    /// A background read's pages let go as its file closes (AN1.1); a play's kept.
    fn drop(&mut self) {
        if self.background {
            #[cfg(target_os = "linux")]
            advise(&self.file, libc::POSIX_FADV_DONTNEED);
        }
    }
}

/// Advice to the kernel on the whole of `file`; nothing comes of a refusal (the read went as asked either way).
#[cfg(target_os = "linux")]
fn advise(file: &std::fs::File, advice: libc::c_int) {
    use std::os::fd::AsRawFd;
    // SAFETY: advice on a file descriptor this `File` holds open; it reads and writes no memory of ours.
    unsafe {
        libc::posix_fadvise(file.as_raw_fd(), 0, 0, advice);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 30-second tone of the test's own, as a WAV (5 MB).
    fn tone(name: &str) -> std::path::PathBuf {
        crate::analysis::tests::wav(name, 30.0, |t| 0.2 * (t * 440.0 * std::f64::consts::TAU).sin() as f32)
    }

    /// AN1.3: a background read's bytes are counted at its reader: a decode of the whole file counts about the file, whatever the
    /// catalogue says of its size; outside one, nothing counts.
    #[test]
    fn a_background_read_counts_its_bytes() {
        let wav = tone("reads-count");
        let len = std::fs::metadata(&wav).unwrap().len();
        let (walked, bytes) = counted(|| crate::analysis::walk(&wav, |_, _, _| {}));
        walked.unwrap();
        assert!(bytes >= len * 9 / 10 && bytes <= len + 256 * 1024, "the decode read {bytes} of the file's {len}");
        assert!(!background(), "outside a background read again");
        let ((), none) = counted(|| ());
        assert_eq!(none, 0, "nothing read, nothing counted");
        std::fs::remove_file(&wav).ok();
    }

    /// The pages of `path` in the page cache now (`mincore` over a map of it).
    #[cfg(target_os = "linux")]
    fn resident_pages(path: &Path) -> usize {
        use std::os::fd::AsRawFd;
        let f = std::fs::File::open(path).unwrap();
        let len = f.metadata().unwrap().len() as usize;
        // SAFETY: a read-only shared map of a file the test owns, unmapped before it returns; `mincore` writes one byte a page into a
        // vector of that many.
        unsafe {
            let page = libc::sysconf(libc::_SC_PAGESIZE) as usize;
            let at = libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ, libc::MAP_SHARED, f.as_raw_fd(), 0);
            assert_ne!(at, libc::MAP_FAILED, "mapped");
            let mut pages = vec![0u8; len.div_ceil(page)];
            assert_eq!(libc::mincore(at, len, pages.as_mut_ptr()), 0, "mincore");
            libc::munmap(at, len);
            pages.iter().filter(|p| **p & 1 == 1).count()
        }
    }

    /// AN1.1 (Linux): the pass's reads leave no file pages behind: after a background decode of a file `mincore` finds none of its pages
    /// resident; a play's decode keeps them, as that file is playing.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_background_read_lets_its_pages_go() {
        use std::os::fd::AsRawFd;
        let wav = tone("reads-pages");
        let f = std::fs::File::open(&wav).unwrap();
        f.sync_all().unwrap();
        // SAFETY: advice on a file descriptor the test holds open.
        unsafe { libc::posix_fadvise(f.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED) };
        drop(f);
        assert_eq!(resident_pages(&wav), 0, "the test starts with none of its pages in the cache");
        let (walked, _) = counted(|| crate::analysis::walk(&wav, |_, _, _| {}));
        walked.unwrap();
        assert_eq!(resident_pages(&wav), 0, "a background read lets its pages go");
        crate::analysis::walk(&wav, |_, _, _| {}).unwrap();
        assert!(resident_pages(&wav) > 0, "a play's read keeps its pages");
        std::fs::remove_file(&wav).ok();
    }
}
