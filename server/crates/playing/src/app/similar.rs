//! Lists like a list, of its own kind (the owner, 2026-10-23: "any list that has a profile at the top gets a similarity
//! set at the bottom"). An album's albums are `radio::similar_albums`; a playlist's playlists and a crate's crates are
//! here: the asking account's crates, each by the tracks it holds (its first page, newest first), through the one
//! similarity (`radio::similar_lists`). A crate made from a seed (a genre, Sounds like) has none: it is no crate of one's
//! own. Here in playing, beside radio, whose index the one similarity reads (SP3-U: `similar_playlists` was the playlist
//! service's).

use cratarr_crates::{app::crates::CrateLook, app::crates::CrateService};
use cratarr_playlists::app::playlists::PlaylistService;
use cratarr_store::app::error::ToggleError;
use cratarr_rules::{crates::GENRE, crates::LIKE};

/// How many of a crate's tracks stand for it: one page.
const SAMPLE: usize = 500;

fn seeded(id: &str) -> bool {
    id.starts_with(GENRE) || id.starts_with(LIKE)
}

/// A crate's tracks (Cratarr's own song ids), as saved, from every library: its first `SAMPLE`.
async fn songs_of(crates: &CrateService, id: &str, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<String>, ToggleError> {
    let page = crates.crate_rows(&cratarr_domain::ids::CrateId::from_raw(id), Some(cratarr_base::source::cratarr::KIND.id), 0, SAMPLE, &CrateLook::default(), acting).await?;
    Ok(page.rows.into_iter().filter_map(|r| r.id).collect())
}

/// Playlists like a playlist (one's own or a shared one; the owner, 2026-10-23: same kind under each list), among
/// those the asking account sees, the closest first, with how alike (0 to 100): radio::similar_lists.
/// The same ask in flight is worked out once (SCENARIOS-0181.5): an ask that comes while it works waits for its answer, said in the
/// log; an ask after it answered works it out anew.
pub async fn similar_playlists(playlists: &PlaylistService, id: &str, count: usize, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<(String, f64)>, ToggleError> {
    static SIMILAR: std::sync::LazyLock<cratarr_core::run::join::Joining<Vec<(String, f64)>, ToggleError>> = std::sync::LazyLock::new(Default::default);
    let key = cratarr_core::run::join::ask_key(playlists.asking_account(acting).as_deref(), "playlist similar", &(id, count));
    let (answer, joined) = SIMILAR.join(&key, similar_playlists_once(playlists, id, count, acting)).await;
    if let Some(waiting) = joined {
        tracing::info!(target: "crates", id, waiting, "similar ask joined");
    }
    answer.map(|found| (*found).clone()).map_err(|e| e.again())
}

async fn similar_playlists_once(playlists: &PlaylistService, id: &str, count: usize, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<(String, f64)>, ToggleError> {
    let Some(serve) = playlists.served() else { return Ok(Vec::new()) };
    let lists = playlists.visible_lines(acting).await?;
    let (id, own) = (id.to_string(), id.to_string());
    let (seed, candidates) = cratarr_core::run::spawn_blocking(move || {
        let cat = serve.catalogue();
        let songs = |lines: &[String]| lines.iter().filter_map(|l| cratarr_served::serve::playlists::song_of_line(cat, l)).collect::<Vec<_>>();
        let mut seed = Vec::new();
        let mut candidates = Vec::new();
        for (list, _, lines) in &lists {
            if *list == id {
                seed = songs(lines);
            } else {
                candidates.push((list.clone(), songs(lines)));
            }
        }
        (seed, candidates)
    })
    .await
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    super::radio::similar_lists(&playlists.served().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?, seed, Some(own), candidates, count, acting).await
}

/// Crates like a crate, among the asking account's, the closest first, with how alike (0 to 100).
pub async fn crates_like(crates: &CrateService, id: &str, count: usize, acting: &cratarr_core::serve::who::Acting) -> Result<Vec<(String, f64)>, ToggleError> {
    if seeded(id) {
        return Ok(Vec::new());
    }
    let seed = songs_of(crates, id, acting).await?;
    let mut candidates = Vec::new();
    for c in crates.crates(Some(cratarr_base::source::cratarr::KIND.id), &[], acting).await? {
        if c.id == id || seeded(&c.id) {
            continue;
        }
        // One that cannot be read now (its favourites' server away) is left out.
        if let Ok(songs) = songs_of(crates, &c.id, acting).await {
            candidates.push((c.id, songs));
        }
    }
    super::radio::similar_lists(&crates.playlists().served().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))?, seed, None, candidates, count, acting).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seeded_crate_is_none_of_ones_own() {
        assert!(seeded("genre:Ambient") && seeded("like:tr-1@50"));
        assert!(!seeded("c-1"));
    }
}
