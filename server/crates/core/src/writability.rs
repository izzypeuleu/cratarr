//! The one owner of what Cratarr may do in each library folder (SCENARIOS-WR WR1): every surface asks it (Settings' badge, the
//! folders browser, Incoming's offers and actions through the gate's `Files::can_write`), none probes on its own. Each folder's
//! rights kept with when they were found, used or probed afresh by `writability::kept_for`; one probe of a folder at a time, askers
//! sharing it (N26); a write that failed a no at once (WR9); a change of answer said once in the log (WR2).

use cratarr_domain::writability::{Rights, Use};

/// The owner: each folder's kept rights, and the probe that finds them.
pub struct Owner {
    probe: Box<dyn Fn(&std::path::Path) -> Rights + Send + Sync>,
    folders: std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, std::sync::Arc<Folder>>>,
}

impl Owner {
    /// An owner over `probe` (the process's: `mounts::probe`; a test's own).
    pub fn new(probe: impl Fn(&std::path::Path) -> Rights + Send + Sync + 'static) -> Owner {
        Owner { probe: Box::new(probe), folders: std::sync::Mutex::new(std::collections::HashMap::new()) }
    }

    /// `dir`'s rights for `use_`: kept, or probed afresh while other askers of the folder wait to share the answer. Blocking.
    pub fn rights(&self, dir: &std::path::Path, use_: Use) -> Rights {
        let folder = self.folder(dir);
        // Its probes counted: one that answers while this asker waits for the folder's lock is shared, not repeated (N26).
        let probed = folder.probes.load(std::sync::atomic::Ordering::Acquire);
        // The folder's lock held through its probe: one in flight, the askers behind it waiting for its answer.
        let mut kept = folder.kept.lock().unwrap_or_else(|p| p.into_inner());
        let shared = folder.probes.load(std::sync::atomic::Ordering::Acquire) != probed;
        if let Some(rights) = cratarr_domain::writability::kept_for(kept.as_ref(), shared, now(), use_) {
            return rights;
        }
        let rights = (self.probe)(dir);
        said(dir, kept.as_ref().map(|(r, _)| r), &rights);
        *kept = Some((rights.clone(), now()));
        folder.probes.fetch_add(1, std::sync::atomic::Ordering::Release);
        rights
    }

    /// `dir`'s kept answer, its lock and its probes' count.
    fn folder(&self, dir: &std::path::Path) -> std::sync::Arc<Folder> {
        self.folders.lock().unwrap_or_else(|p| p.into_inner()).entry(dir.to_path_buf()).or_default().clone()
    }

    /// A write in `dir` failed, `why` (WR9): its rights a no at once, so the next offer hides what needs them.
    pub fn failed(&self, dir: &std::path::Path, why: &str) {
        let folder = self.folder(dir);
        let mut kept = folder.kept.lock().unwrap_or_else(|p| p.into_inner());
        let rights = Rights::both(cratarr_domain::writability::Answer::No(why.to_string()));
        said(dir, kept.as_ref().map(|(r, _)| r), &rights);
        *kept = Some((rights, now()));
    }
}

/// A folder's answer said in the log where it changed (WR2: once per change, never per read): a no at warn with its reason.
fn said(dir: &std::path::Path, before: Option<&Rights>, now: &Rights) {
    let (create, remove) = (word(&now.create), word(&now.remove));
    match told(before, now) {
        Some(Told::Warn) => warn_changed(dir, create, remove),
        Some(Told::Info) => info_changed(dir, create, remove),
        None => {}
    }
}

/// How a folder's answer is told in the log (WR2): unchanged, or first found with no no in it, not at all; a no at warn; any
/// other change at info. Pure.
fn told(before: Option<&Rights>, now: &Rights) -> Option<Told> {
    use cratarr_domain::writability::Answer;
    if before == Some(now) {
        None
    } else if matches!(now.create, Answer::No(_)) || matches!(now.remove, Answer::No(_)) {
        Some(Told::Warn)
    } else {
        before.map(|_| Told::Info)
    }
}

/// `told`'s levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Told {
    Warn,
    Info,
}

/// An answer in the log's words: yes, not known, or no with its reason.
fn word(a: &cratarr_domain::writability::Answer) -> String {
    use cratarr_domain::writability::Answer;
    match a {
        Answer::Yes => "yes".to_string(),
        Answer::Unknown => "not known".to_string(),
        Answer::No(why) => format!("no ({why})"),
    }
}

/// `said`'s warn line.
fn warn_changed(dir: &std::path::Path, create: String, remove: String) {
    tracing::warn!(target: "library", folder = %dir.display(), create, remove, "what Cratarr may do in a library folder changed");
}

/// `said`'s info line.
fn info_changed(dir: &std::path::Path, create: String, remove: String) {
    tracing::info!(target: "library", folder = %dir.display(), create, remove, "what Cratarr may do in a library folder changed");
}

/// One folder's kept rights (with when they were found) and how many probes have answered for it.
#[derive(Default)]
struct Folder {
    kept: std::sync::Mutex<Option<(Rights, i64)>>,
    probes: std::sync::atomic::AtomicU64,
}

/// Now, in seconds since the epoch.
fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// The process's one owner, over the disk's probe.
pub fn owner() -> &'static Owner {
    static OWNER: std::sync::OnceLock<Owner> = std::sync::OnceLock::new();
    OWNER.get_or_init(|| Owner::new(crate::mounts::probe))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cratarr_domain::writability::Answer;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    /// N26: eight askers at once of a folder never tested, for an action: one probe, every asker its answer.
    #[test]
    fn askers_at_once_share_one_probe() {
        let probes = Arc::new(AtomicUsize::new(0));
        let p = probes.clone();
        let owner = Owner::new(move |_| {
            p.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(100));
            Rights::both(Answer::Yes)
        });
        let dir = std::path::Path::new("/music");
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| assert_eq!(owner.rights(dir, Use::Act), Rights::both(Answer::Yes)));
            }
        });
        assert_eq!(probes.load(Ordering::SeqCst), 1, "one probe in flight, shared");
    }

    /// WR8, WR10, WR11, WR9: a no found hides offers for a while but never refuses an action untested: the action probes again and
    /// finds the folder fixed; a failed write is a no at once.
    #[test]
    fn a_no_hides_offers_and_an_action_tests_it_again() {
        let answers = Arc::new(std::sync::Mutex::new(vec![Rights::both(Answer::Yes), Rights::both(Answer::No("cannot create a file here: denied".into()))]));
        let probes = Arc::new(AtomicUsize::new(0));
        let (a, p) = (answers.clone(), probes.clone());
        let owner = Owner::new(move |_| {
            p.fetch_add(1, Ordering::SeqCst);
            a.lock().unwrap().pop().unwrap_or(Rights::both(Answer::Yes))
        });
        let dir = std::path::Path::new("/incoming");
        assert!(matches!(owner.rights(dir, Use::Act).create, Answer::No(_)), "found no");
        assert!(matches!(owner.rights(dir, Use::Offer).create, Answer::No(_)), "WR11: the offer hides on it, untested");
        assert_eq!(probes.load(Ordering::SeqCst), 1);
        assert_eq!(owner.rights(dir, Use::Act), Rights::both(Answer::Yes), "WR8, WR10: the action tests again, fixed");
        assert_eq!(probes.load(Ordering::SeqCst), 2);
        assert_eq!(owner.rights(dir, Use::Offer), Rights::both(Answer::Yes), "kept now");
        owner.failed(dir, "Permission denied (os error 13)");
        assert!(matches!(owner.rights(dir, Use::Offer).remove, Answer::No(_)), "WR9: a failed write hides the next offer");
        assert_eq!(probes.load(Ordering::SeqCst), 2, "no probe for it");
    }
}
