//! Ports (decision 0011): the outside things a feature acts on, as traits, so the services can be tested with fakes.
//! The media server's port is `source::Source` (decision 0005); the playlist files are `playlists::Store`.

use std::path::Path;
use std::sync::Arc;

use anyhow::Result;

use cratarr_store::source::Fut;

/// Files on disk. Blocking: call from `spawn_blocking`.
pub trait Files: Send + Sync {
    /// Move `rel` (an album folder or file) into the trash inside `folder`: a rename on the same file system, never a
    /// copy. Returns the token that restores it.
    fn trash(&self, folder: &Path, rel: &str, now_epoch: i64) -> Result<String>;
    /// Put a trashed item back where it was. Returns where that is.
    fn restore(&self, folder: &Path, token: &str) -> Result<String>;
    /// Empty what has been in the trash inside `folder` longer than `keep_days`. Returns how many went.
    fn purge(&self, folder: &Path, now_epoch: i64, keep_days: u32) -> Result<usize>;
    /// Whether Cratarr can create and remove a file in `folder` (decision 0010).
    fn can_write(&self, folder: &Path) -> bool;
    /// Move files between Cratarr's folders, all or none, nothing overwritten (Keep and Replace, decision 0013).
    fn move_all(&self, plan: &[crate::moves::Step]) -> Result<()>;
    /// Undo `move_all`.
    fn move_back(&self, plan: &[crate::moves::Step]) -> Result<()>;
    /// Take away what a `move_all` stopped before any file arrived left at its targets.
    fn clear_parts(&self, plan: &[crate::moves::Step]);
    /// Copy files between Cratarr's folders, all or none, nothing overwritten, safe to repeat (Copy to, C38): which copies share
    /// the original's blocks, in the plan's order.
    #[allow(dead_code)] // Copy to's action (C40) is its first caller.
    fn copy_all(&self, plan: &[crate::moves::Step]) -> Result<Vec<bool>>;
    /// `copy_all`, `told` how many of its files are there as each lands (RN's TU2). Where a port copies all at once: told at its end.
    fn copy_all_told(&self, plan: &[crate::moves::Step], told: &dyn Fn(usize)) -> Result<Vec<bool>> {
        let shared = self.copy_all(plan)?;
        told(plan.len());
        Ok(shared)
    }
    /// Whether a copy from folder `from` into folder `to` shares its blocks: tried once, and kept. Read below the disk floor, where a
    /// Want's copy is made only if it takes no new space (AL03.1).
    fn shares(&self, from: &Path, to: &Path) -> bool;
}

/// The disk itself.
pub struct Disk;

impl Files for Disk {
    fn trash(&self, folder: &Path, rel: &str, now_epoch: i64) -> Result<String> {
        crate::trash::trash(folder, rel, now_epoch)
    }

    fn restore(&self, folder: &Path, token: &str) -> Result<String> {
        crate::trash::restore(folder, token)
    }

    fn purge(&self, folder: &Path, now_epoch: i64, keep_days: u32) -> Result<usize> {
        crate::trash::purge(folder, now_epoch, keep_days)
    }

    fn can_write(&self, folder: &Path) -> bool {
        cratarr_core::mounts::writable(folder)
    }

    fn move_all(&self, plan: &[crate::moves::Step]) -> Result<()> {
        crate::moves::apply(plan)
    }

    fn move_back(&self, plan: &[crate::moves::Step]) -> Result<()> {
        crate::moves::revert(plan)
    }

    fn clear_parts(&self, plan: &[crate::moves::Step]) {
        crate::moves::clear_parts(plan)
    }

    fn copy_all(&self, plan: &[crate::moves::Step]) -> Result<Vec<bool>> {
        crate::moves::copy(plan)
    }

    fn copy_all_told(&self, plan: &[crate::moves::Step], told: &dyn Fn(usize)) -> Result<Vec<bool>> {
        crate::moves::copy_told(plan, told)
    }

    fn shares(&self, from: &Path, to: &Path) -> bool {
        crate::moves::shares(from, to)
    }
}

/// Where new music comes from (Lidarr). Best effort: an action Cratarr takes stands when this fails. A read and a
/// write, so a caller can record what it will change before changing it (plan, then act: a retry after a crash
/// re-applies the recorded plan instead of reading a state it already changed).
pub trait Acquisition: Send + Sync {
    /// What is being fetched now for this MusicBrainz release group (empty when nothing is).
    fn fetching<'a>(&'a self, release_group: &'a str) -> Fut<'a, Vec<i64>>;
    /// Fetch, or stop fetching, these. Safe to repeat.
    fn set_fetching<'a>(&'a self, ids: &'a [i64], on: bool) -> Fut<'a, ()>;
}

impl Acquisition for cratarr_fetchers::lidarr::Lidarr {
    fn fetching<'a>(&'a self, release_group: &'a str) -> Fut<'a, Vec<i64>> {
        Box::pin(self.monitored(release_group))
    }

    fn set_fetching<'a>(&'a self, ids: &'a [i64], on: bool) -> Fut<'a, ()> {
        Box::pin(self.set_monitored(ids, on))
    }
}

/// What carries out an approved request (decision 0070): Lidarr first; slskd directly, say, could take its place without
/// the requests, their queue or their statuses changing. An album is named by its MusicBrainz release group where known.
pub trait Fetcher: Send + Sync {
    /// Fetch this album into Incoming. What was done, in words, and its release group. `credited`: its record's credited artists,
    /// each by its one name, a fetcher's search may try after the whole credit (F54.4 (5)).
    fn want<'a>(&'a self, release_group: Option<&'a str>, artist: &'a str, credited: &'a [String], album: &'a str) -> Fut<'a, cratarr_fetchers::lidarr::Handed>;
    /// How far it is with each of these albums, all asked at once (the Requests page shows many).
    fn statuses<'a>(&'a self, release_groups: &'a [String]) -> Fut<'a, std::collections::HashMap<String, cratarr_fetchers::lidarr::Progress>>;
    /// Stop fetching it (what is there already stays).
    fn cancel<'a>(&'a self, release_group: &'a str) -> Fut<'a, ()>;
    /// A deleted copy lying in `folder` (`Artist/Album (Year)`), as its history has it (U5, T9): whether it imported there, and the
    /// grab of the album's newest import marked failed where that import went there, so that release is not taken again and another
    /// is looked for.
    fn fail_grab<'a>(&'a self, release_group: &'a str, folder: &'a str) -> Fut<'a, cratarr_fetchers::lidarr::Imported>;
}

/// Lidarr as the fetcher: Want with the profiles and root folder chosen on its page in Connections.
pub struct LidarrFetcher {
    pub lidarr: cratarr_fetchers::lidarr::Lidarr,
    pub with: cratarr_fetchers::lidarr::AddWith,
}

impl Fetcher for LidarrFetcher {
    fn want<'a>(&'a self, release_group: Option<&'a str>, artist: &'a str, credited: &'a [String], album: &'a str) -> Fut<'a, cratarr_fetchers::lidarr::Handed> {
        Box::pin(self.lidarr.want(&self.with, release_group, artist, credited, album))
    }

    fn statuses<'a>(&'a self, release_groups: &'a [String]) -> Fut<'a, std::collections::HashMap<String, cratarr_fetchers::lidarr::Progress>> {
        Box::pin(self.lidarr.progress(release_groups))
    }

    fn cancel<'a>(&'a self, release_group: &'a str) -> Fut<'a, ()> {
        Box::pin(self.lidarr.unwant(release_group))
    }

    fn fail_grab<'a>(&'a self, release_group: &'a str, folder: &'a str) -> Fut<'a, cratarr_fetchers::lidarr::Imported> {
        Box::pin(self.lidarr.fail_grab(release_group, folder))
    }
}

/// The real adapters, as the services hold them.
pub fn disk() -> Arc<dyn Files> {
    Arc::new(Disk)
}
