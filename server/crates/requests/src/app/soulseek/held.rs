//! SKR2.2: a passing file held in the data folder for its record until every track holds one, and an item's held files removed as
//! it leaves the list. Music writes: a fetched file moved (or copied, then removed) into the held folder; a held folder removed.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::{HELD, REFUSED_COPIES};

/// A track's file that passed moved into item `id`'s held folder (SKR2.2), where it lay under the batch folder `from` kept (a disc's
/// folder with it); where it went.
pub(super) fn hold_file(data: &Path, id: &str, from: &Path, file: &Path) -> Result<PathBuf> {
    move_into(&held_folder(data, id), from, file)
}

/// Track `key`'s best refused copy kept in item `id`'s held folder for the owner's word (SKR3.5), where it lay under the batch folder
/// `from` kept (a disc's folder with it), the copy kept before it gone; where it went.
pub(super) fn keep_refused(data: &Path, id: &str, key: (u32, u32), from: &Path, file: &Path) -> Result<PathBuf> {
    let at = refused_folder(data, id, key);
    std::fs::remove_dir_all(&at).ok();
    move_into(&at, from, file)
}

/// Track `key`'s kept refused copy removed (SKR3.6, SKR3.7): its track holds a passing file now, or the owner let it go.
pub(super) fn drop_kept(data: &Path, id: &str, key: (u32, u32)) {
    std::fs::remove_dir_all(refused_folder(data, id, key)).ok();
}

/// Where track `key`'s refused copy is kept (SKR3.5): inside its item's held folder, so out of the sweep and going with the item.
fn refused_folder(data: &Path, id: &str, (disc, position): (u32, u32)) -> PathBuf {
    held_folder(data, id).join(REFUSED_COPIES).join(format!("{disc}-{position}"))
}

/// `file` moved into the folder `into`, where it lay under `from` kept (a disc's folder with it); where it went.
fn move_into(into: &Path, from: &Path, file: &Path) -> Result<PathBuf> {
    let inside = file.strip_prefix(from).unwrap_or(file.file_name().map(Path::new).context("no file name")?);
    let to = into.join(inside);
    std::fs::create_dir_all(to.parent().context("no folder")?).with_context(|| format!("{} cannot be made", to.display()))?;
    if std::fs::rename(file, &to).is_err() {
        std::fs::copy(file, &to).with_context(|| format!("holding {}", file.display()))?;
        std::fs::remove_file(file).ok();
    }
    Ok(to)
}

/// Item `id`'s held folder.
pub(super) fn held_folder(data: &Path, id: &str) -> PathBuf {
    data.join(HELD).join(id)
}

/// The held folders of exactly these items removed (SKR2.2: an item taken off the list takes its held files with it). Never a walk of
/// what is not on the list: a list set aside as unreadable reads as empty. Blocking.
pub(super) fn let_go_held(data: &Path, ids: &[String]) {
    for id in ids {
        let at = held_folder(data, id);
        if at.is_dir() && std::fs::remove_dir_all(&at).is_ok() {
            tracing::info!(target: "soulseek", item = %id, "the held files of an item taken off the list removed");
        }
    }
}
