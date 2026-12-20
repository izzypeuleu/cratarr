//! What Cratarr may do in a library folder (0.19.9, SCENARIOS-WR, the owner: "if the cache says the write won't work, then why did I
//! get a button in the first place?"): per folder, whether it can create a file there and whether it can remove one (K11: a move
//! removes from its source and creates in its target; a SaveTo only creates), each a yes, a no with its reason, or not known yet. A
//! probe's outcome read into those answers (`rights`); the probe itself is core's (`mounts::probe`), the answers kept by their one
//! owner, and the offer and the action both decided on them (can.rs). Pure.

/// One right in one folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Never tested (WR3: offered, the action testing it afresh).
    Unknown,
    Yes,
    /// Tested and refused, why (the log's words; WR14: the person is told which library).
    No(String),
}

impl Answer {
    pub fn is_yes(&self) -> bool {
        matches!(self, Answer::Yes)
    }
}

/// A folder's rights (K11).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rights {
    pub create: Answer,
    pub remove: Answer,
}

impl Rights {
    /// Both rights the same answer.
    pub fn both(a: Answer) -> Rights {
        Rights { create: a.clone(), remove: a }
    }
}

/// WR13: the folder is not there (unmounted, deleted).
pub const NOT_FOUND: &str = "folder not found";
/// WR12: its mount is read-only, so no write is tried (final for the process: a mount stays read-only until a restart).
pub const READ_ONLY_MOUNT: &str = "read-only mount";
/// WR6: a file made there could not be removed (a sticky folder, an ACL): a move's source refused, a SaveTo's target not.
pub const CANNOT_REMOVE: &str = "cannot remove a file here";

/// What a probe of one folder found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe {
    /// No such folder.
    Gone,
    /// Its mount is read-only (mountinfo's `ro`): nothing tried.
    ReadOnlyMount,
    /// A probe file made (or why not), then removed (or why not; none where none was made).
    Tried { created: Result<(), String>, removed: Option<Result<(), String>> },
}

/// A probe's outcome as the folder's rights. A file that could not be made: neither right (both need the folder's own write right,
/// POSIX's w on a directory), with its reason. Made but not removed: create yes, remove no (WR6). Pure.
pub fn rights(probe: &Probe) -> Rights {
    match probe {
        Probe::Gone => Rights::both(Answer::No(NOT_FOUND.into())),
        Probe::ReadOnlyMount => Rights::both(Answer::No(READ_ONLY_MOUNT.into())),
        Probe::Tried { created: Err(e), .. } => Rights::both(Answer::No(format!("cannot create a file here: {e}"))),
        Probe::Tried { created: Ok(()), removed: Some(Ok(())) } => Rights::both(Answer::Yes),
        Probe::Tried { created: Ok(()), removed: Some(Err(_)) } => Rights { create: Answer::Yes, remove: Answer::No(CANNOT_REMOVE.into()) },
        // Made and never asked to go: the remove is not known.
        Probe::Tried { created: Ok(()), removed: None } => Rights { create: Answer::Yes, remove: Answer::Unknown },
    }
}

/// What a folder's rights are asked for: an offer (a sheet's actions, Settings' badge) or an action about to write (a POST).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    Offer,
    Act,
}

/// How long a yes is kept (WR7), for offers and actions alike: the time Cratarr has tested a folder at most every since 0.10.
pub const YES_KEPT_SECS: i64 = 600;
/// How long a no is kept for hiding an offer (WR11, the owner: "at most every 30 s"); never for refusing an action (WR8).
pub const NO_KEPT_SECS: i64 = 30;

/// The kept answer to use for `use_` at `now`, or none where the folder is to be probed afresh (SCENARIOS-WR): `kept` its rights and
/// when they were found; `shared` where a probe answered while this asker waited for it (another asker's: N26), used as it is.
/// Never tested: an offer offers (WR3), an action probes. A yes: kept `YES_KEPT_SECS` (WR7). A no: kept `NO_KEPT_SECS` for an offer
/// (WR11), never on its own word for an action (WR8); a read-only mount's is final for the process (WR12). Pure.
pub fn kept_for(kept: Option<&(Rights, i64)>, shared: bool, now: i64, use_: Use) -> Option<Rights> {
    let Some((rights, at)) = kept else {
        return (use_ == Use::Offer).then(|| Rights::both(Answer::Unknown));
    };
    let is_no = |a: &Answer| matches!(a, Answer::No(_));
    let final_no = |a: &Answer| matches!(a, Answer::No(why) if why == READ_ONLY_MOUNT);
    let age = now - at;
    let kept = if final_no(&rights.create) || shared {
        true
    } else if is_no(&rights.create) || is_no(&rights.remove) {
        use_ == Use::Offer && age < NO_KEPT_SECS
    } else {
        age < YES_KEPT_SECS
    };
    kept.then(|| rights.clone())
}

/// Whether Settings shows a library read-only (SCENARIOS-WR WR18), by its folders' rights as the one owner gives them for an offer:
/// any folder's no to making or taking files away; a folder not known offers (WR3), so it is not. Pure.
pub fn read_only(folders: &[Rights]) -> bool {
    let no = |a: &Answer| matches!(a, Answer::No(_));
    folders.iter().any(|r| no(&r.create) || no(&r.remove))
}

/// Why a copy into someone's own music is not made (SCENARIOS-WR WR24), by that folder's rights for an action: its no to making
/// files there. Taking files away is no matter, as the copy's source keeps its own; yes or not known copies. Pure.
pub fn cannot_create(rights: &Rights) -> Option<&str> {
    match &rights.create {
        Answer::No(why) => Some(why),
        Answer::Yes | Answer::Unknown => None,
    }
}

/// What a library refuses (SCENARIOS-WR WR22), by its folders' rights for an offer: making files there, and taking them away, each
/// with the first folder's reason for its no; not known offers (WR3), so it refuses nothing. Pure.
pub fn refusals(folders: &[Rights]) -> (Option<String>, Option<String>) {
    let why = |a: &Answer| match a {
        Answer::No(why) => Some(why.clone()),
        Answer::Yes | Answer::Unknown => None,
    };
    (folders.iter().find_map(|r| why(&r.create)), folders.iter().find_map(|r| why(&r.remove)))
}

/// What a write that failed was doing (SCENARIOS-WR WR14): moving files from one folder to another, copying them, or putting them
/// in the trash in their own folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrote {
    Move,
    Copy,
    Trash,
}

/// Which folders a failed write turns No (SCENARIOS-WR WR14, WR9), the source's and the target's: a refusal by the disk (no
/// permission, a read-only file system) blames the folder it was refused in, a copy's target, a trash's own folder, both of a move's
/// (it can't tell a create from a remove); any other failure (`kind` none: no error of the disk's) says nothing of a folder. Pure.
pub fn blamed(wrote: Wrote, kind: Option<std::io::ErrorKind>) -> (bool, bool) {
    use std::io::ErrorKind::{PermissionDenied, ReadOnlyFilesystem};
    if !matches!(kind, Some(PermissionDenied | ReadOnlyFilesystem)) {
        return (false, false);
    }
    match wrote {
        Wrote::Move => (true, true),
        Wrote::Copy => (false, true),
        Wrote::Trash => (true, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WR3, WR7, WR8, WR10, WR11, WR12, N26: when a kept answer is used and when the folder is probed afresh.
    #[test]
    fn a_kept_answer_is_used_or_probed_afresh() {
        let (yes, now) = (Rights::both(Answer::Yes), 10_000);
        let no = Rights::both(Answer::No("cannot create a file here: Permission denied (os error 13)".into()));
        let half = Rights { create: Answer::Yes, remove: Answer::No(CANNOT_REMOVE.into()) };
        let ro = Rights::both(Answer::No(READ_ONLY_MOUNT.into()));
        let at = |r: &Rights, ago: i64| (r.clone(), now - ago);
        assert_eq!(kept_for(None, false, now, Use::Offer), Some(Rights::both(Answer::Unknown)), "WR3: never tested, offered");
        assert_eq!(kept_for(None, false, now, Use::Act), None, "an action probes a folder never tested");
        assert_eq!(kept_for(Some(&at(&yes, 599)), false, now, Use::Offer), Some(yes.clone()), "WR7");
        assert_eq!(kept_for(Some(&at(&yes, 599)), false, now, Use::Act), Some(yes.clone()), "WR7: an action too");
        assert_eq!(kept_for(Some(&at(&yes, 600)), false, now, Use::Offer), None, "a yes ten minutes old is tested again");
        assert_eq!(kept_for(Some(&at(&no, 29)), false, now, Use::Offer), Some(no.clone()), "WR11: a fresh no hides");
        assert_eq!(kept_for(Some(&at(&no, 30)), false, now, Use::Offer), None, "WR10: an older no is tested again");
        assert_eq!(kept_for(Some(&at(&no, 5)), false, now, Use::Act), None, "WR8: never refused on a kept no");
        assert_eq!(kept_for(Some(&at(&half, 5)), false, now, Use::Act), None, "a no among yeses is a no");
        assert_eq!(kept_for(Some(&at(&no, 5)), true, now, Use::Act), Some(no.clone()), "N26: a probe that answered while this asker waited is shared");
        assert_eq!(kept_for(Some(&at(&ro, 9_000)), false, now, Use::Act), Some(ro), "WR12: a read-only mount stays so");
    }

    /// WR18, WR3: a library is read-only where any of its folders says no to making or taking files; a folder not known, or none
    /// at all, is not. Red first: never read-only.
    #[test]
    fn a_library_is_read_only_by_any_no() {
        let no = || Answer::No(READ_ONLY_MOUNT.into());
        let half = Rights { create: Answer::Yes, remove: Answer::No(CANNOT_REMOVE.into()) };
        assert!(read_only(&[Rights::both(no())]), "WR12: a read-only mount");
        assert!(read_only(&[Rights::both(Answer::Yes), half]), "one folder that cannot take files away");
        assert!(read_only(&[Rights { create: no(), remove: Answer::Unknown }]), "cannot make files");
        assert!(!read_only(&[Rights::both(Answer::Yes), Rights::both(Answer::Unknown)]), "WR3: not known is offered");
        assert!(!read_only(&[]), "no folders");
    }

    /// WR24: a copy into own music needs to make files there: a no says why; yes or not known (an action has probed it) copies.
    /// Taking files away is no matter: the copy's source keeps its own. Red first: never refused.
    #[test]
    fn a_copy_into_own_music_needs_to_make_files_there() {
        assert_eq!(cannot_create(&Rights::both(Answer::No(READ_ONLY_MOUNT.into()))), Some(READ_ONLY_MOUNT));
        assert_eq!(cannot_create(&Rights::both(Answer::Yes)), None);
        assert_eq!(cannot_create(&Rights { create: Answer::Yes, remove: Answer::No(CANNOT_REMOVE.into()) }), None, "makes files");
        assert_eq!(cannot_create(&Rights::both(Answer::Unknown)), None);
    }

    /// WR22: a library refuses making files where a folder says no to it, and taking them away likewise, each with the first
    /// folder's reason; not known (WR3), or no folders, refuses nothing. Red first: never refused.
    #[test]
    fn a_library_refuses_what_a_folder_says_no_to() {
        let half = Rights { create: Answer::Yes, remove: Answer::No(CANNOT_REMOVE.into()) };
        assert_eq!(refusals(&[Rights::both(Answer::Yes), half]), (None, Some(CANNOT_REMOVE.to_string())));
        assert_eq!(refusals(&[Rights::both(Answer::No(READ_ONLY_MOUNT.into()))]), (Some(READ_ONLY_MOUNT.to_string()), Some(READ_ONLY_MOUNT.to_string())));
        assert_eq!(refusals(&[Rights::both(Answer::Unknown)]), (None, None), "WR3");
        assert_eq!(refusals(&[]), (None, None));
    }

    /// WR14, WR9: a write refused by the disk (no permission, a read-only file system) turns No the folder it was refused in: a copy's
    /// target, a trash's own folder, and both of a move's, which can't tell a create from a remove. Any other failure (a file not
    /// there, one already at the target, a disk full) says nothing of the folder. Red first: nothing blamed.
    #[test]
    fn a_refused_write_blames_its_folders() {
        use std::io::ErrorKind::{AlreadyExists, NotFound, PermissionDenied, ReadOnlyFilesystem, StorageFull};
        for refused in [PermissionDenied, ReadOnlyFilesystem] {
            assert_eq!(blamed(Wrote::Copy, Some(refused)), (false, true), "a copy makes files in its target alone");
            assert_eq!(blamed(Wrote::Trash, Some(refused)), (true, false), "the trash is in its own folder");
            assert_eq!(blamed(Wrote::Move, Some(refused)), (true, true), "a move can't tell which");
        }
        for other in [Some(NotFound), Some(AlreadyExists), Some(StorageFull), None] {
            for wrote in [Wrote::Move, Wrote::Copy, Wrote::Trash] {
                assert_eq!(blamed(wrote, other), (false, false), "{wrote:?}, {other:?}");
            }
        }
    }

    #[test]
    fn a_probe_reads_into_each_right() {
        let no = |why: &str| Answer::No(why.into());
        assert_eq!(rights(&Probe::Gone), Rights::both(no(NOT_FOUND)), "WR13");
        assert_eq!(rights(&Probe::ReadOnlyMount), Rights::both(no(READ_ONLY_MOUNT)), "WR12");
        assert_eq!(rights(&Probe::Tried { created: Ok(()), removed: Some(Ok(())) }), Rights::both(Answer::Yes), "a writable folder");
        assert_eq!(
            rights(&Probe::Tried { created: Ok(()), removed: Some(Err("Operation not permitted (os error 1)".into())) }),
            Rights { create: Answer::Yes, remove: no(CANNOT_REMOVE) },
            "WR6: made, not removed"
        );
        assert_eq!(
            rights(&Probe::Tried { created: Err("Permission denied (os error 13)".into()), removed: None }),
            Rights::both(no("cannot create a file here: Permission denied (os error 13)")),
            "not made: neither"
        );
    }
}
