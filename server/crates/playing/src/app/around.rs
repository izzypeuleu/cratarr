//! Discover's Around artists you play (0.9.7, the owner: nine seeds "will get me very repetitive results still"): the
//! related artists (`app::related`) of three of the account's artists at a time, an album each, taken from every artist
//! it has played (with a MusicBrainz id), the most played first. Refresh moves on to the three most played not shown
//! yet; once every one has been, the round starts again. The group after the one showing is looked up ahead (related
//! artists and their albums are kept), so Refresh shows it at once and Discover's look waits on none of them. Kept per
//! account on the server, so a reload or another device goes on where it was.

use cratarr_domain::ids::AccountId;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;

use cratarr_records::{app::around_records::change, app::around_records::kept};
use cratarr_records::app::around_records::State;
use cratarr_records::app::discover::Suggestion;
use super::playing_host::PlayingHost;

/// The seeds a group has.
const GROUP: usize = 3;
/// How long Refresh waits for its group before the page is told it is on its way (and asks again).
const WAIT: Duration = Duration::from_secs(5);

/// Around's make and its look ahead on the runner (SCENARIOS-LOOKUPS LK.D5): the account's own jobs, begun by Discover's open or Around's
/// Refresh, never by a GET.
pub const KIND: &str = "around";
/// The look ahead, a job of its own (a make waits for it).
pub const AHEAD_KIND: &str = "around:ahead";
/// How long a group being made waits for the look ahead of the same account to finish (it looks up the same seeds).
const AHEAD_WAIT: Duration = Duration::from_secs(180);

/// The accounts whose group showing is being made, and those whose next group is being looked up.
static MAKING: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static AHEAD: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn claim(set: &Mutex<Option<HashSet<String>>>, account: &str) -> bool {
    set.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::new).insert(account.to_string())
}

fn release(set: &Mutex<Option<HashSet<String>>>, account: &str) {
    if let Some(s) = set.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        s.remove(account);
    }
}

fn busy(set: &Mutex<Option<HashSet<String>>>, account: &str) -> bool {
    set.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.contains(account))
}

/// The account's seeds: every artist it has played with a MusicBrainz id, the most played first.
fn pool(artists: &[cratarr_records::app::discover::OwnArtist]) -> Vec<(String, String)> {
    artists.iter().filter(|a| a.plays > 0).filter_map(|a| Some((a.name.clone(), a.mbid.clone()?))).collect()
}

/// The next group of `pool` (the most played first): the most played neither shown this round nor `showing`; where
/// fewer are left, the round starts again and the group is filled from the top, the group showing last of all.
fn pick(pool: &[(String, String)], shown: &[String], showing: &[(String, String)]) -> Vec<(String, String)> {
    let in_showing = |s: &(String, String)| showing.iter().any(|x| x.1 == s.1);
    let mut group: Vec<(String, String)> = pool.iter().filter(|s| !shown.contains(&s.1) && !in_showing(s)).take(GROUP).cloned().collect();
    for pass in [false, true] {
        for s in pool {
            if group.len() >= GROUP {
                return group;
            }
            if !group.contains(s) && (pass || !in_showing(s)) {
                group.push(s.clone());
            }
        }
    }
    group
}

/// The seeds shown once `group` shows: theirs added, after the round began again where it holds one shown already.
fn shown_with(shown: &[String], group: &[(String, String)]) -> Vec<String> {
    let mut out = if group.iter().any(|g| shown.contains(&g.1)) { Vec::new() } else { shown.to_vec() };
    out.extend(group.iter().map(|g| g.1.clone()));
    out
}

/// The account's own artists and what the library has; none where it keeps no play history (its seeds are its plays).
async fn own(cat: &Arc<cratarr_store::catalogue::Catalogue>, serve: &Arc<cratarr_served::serve::Serve>, account: &str) -> Result<Option<(cratarr_records::app::discover::Have, Vec<cratarr_records::app::discover::OwnArtist>)>> {
    let (ud, a) = (serve.userdata.clone(), account.to_string());
    if !cratarr_core::run::spawn_blocking(move || ud.tracking(&AccountId::from_raw(a.clone()) /* I2: playing next */)).await? {
        return Ok(None);
    }
    Ok(Some(cratarr_records::app::discover::own(serve, cat.clone(), account).await?))
}

/// The group showing as kept, and whether it is being made (the page asks again): read alone, nothing picked, made or asked
/// (SCENARIOS-LOOKUPS LK.D5: a GET begins nothing; Discover's open does, `open`).
pub async fn showing<H: PlayingHost + ?Sized>(_app: &Arc<H>, serve: &Arc<cratarr_served::serve::Serve>, account: &AccountId) -> Result<(Vec<String>, Vec<Suggestion>, bool)> {
    let (s, a) = (serve.clone(), account.to_string());
    let st = cratarr_core::run::spawn_blocking(move || kept(&s, &a)).await??;
    answered(serve, account.as_str(), st).await
}

/// Discover's open (LK.D5): a group picked where none is, and made as a job of the account's; else the next looked up ahead.
pub async fn open<H: PlayingHost + ?Sized>(app: &Arc<H>, serve: &Arc<cratarr_served::serve::Serve>, account: &str) -> Result<()> {
    open_in(&app.library().catalogue(), serve, account).await
}

/// `open`, on the library's catalogue.
async fn open_in(cat: &Arc<cratarr_store::catalogue::Catalogue>, serve: &Arc<cratarr_served::serve::Serve>, account: &str) -> Result<()> {
    let Some((_, artists)) = own(cat, serve, account).await? else { return Ok(()) };
    let pool = pool(&artists);
    let (s, a) = (serve.clone(), account.to_string());
    let (st, _) = cratarr_core::run::spawn_blocking(move || {
        change(&s, &a, |st| {
            if st.seeds.is_empty() {
                let group = pick(&pool, &st.shown, &[]);
                (st.shown, st.seeds, st.albums) = (shown_with(&st.shown, &group), group, None);
            }
        })
    })
    .await??;
    if st.albums.is_none() && !st.seeds.is_empty() {
        make(cat.clone(), serve.clone(), account.to_string());
    } else {
        ahead(cat.clone(), serve.clone(), account.to_string());
    }
    Ok(())
}

/// Refresh: on to the next group (the one looked up ahead), shown once made, waiting a few seconds for it.
pub async fn next<H: PlayingHost + ?Sized>(app: &Arc<H>, serve: &Arc<cratarr_served::serve::Serve>, account: &str) -> Result<(Vec<String>, Vec<Suggestion>, bool)> {
    next_in(&app.library().catalogue(), serve, account).await
}

/// `next`, on the library's catalogue.
async fn next_in(cat: &Arc<cratarr_store::catalogue::Catalogue>, serve: &Arc<cratarr_served::serve::Serve>, account: &str) -> Result<(Vec<String>, Vec<Suggestion>, bool)> {
    let Some((_, artists)) = own(cat, serve, account).await? else { return Ok(Default::default()) };
    let pool = pool(&artists);
    let (s, a) = (serve.clone(), account.to_string());
    cratarr_core::run::spawn_blocking(move || {
        change(&s, &a, |st| {
            // The one looked up ahead, unless a seed of it is no longer the account's (its plays deleted).
            let ahead = std::mem::take(&mut st.next);
            let group = if !ahead.is_empty() && ahead.iter().all(|s| pool.contains(s)) { ahead } else { pick(&pool, &st.shown, &st.seeds) };
            (st.shown, st.seeds, st.albums) = (shown_with(&st.shown, &group), group, None);
        })
    })
    .await??;
    make(cat.clone(), serve.clone(), account.to_string());
    let until = tokio::time::Instant::now() + WAIT;
    loop {
        let (s, a) = (serve.clone(), account.to_string());
        let st = cratarr_core::run::spawn_blocking(move || kept(&s, &a)).await??;
        if st.albums.is_some() || tokio::time::Instant::now() >= until {
            return answered(serve, account, st).await;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// The group's seeds' names and its suggestions not answered since (as `discover::kept` reads the look's), and whether
/// they are still being made.
async fn answered(serve: &Arc<cratarr_served::serve::Serve>, account: &str, st: State) -> Result<(Vec<String>, Vec<Suggestion>, bool)> {
    let making = st.albums.is_none() && !st.seeds.is_empty() && busy(&MAKING, account);
    let (s, a) = (serve.clone(), account.to_string());
    let (answered, no_artists, everywhere) = cratarr_core::run::spawn_blocking(move || cratarr_records::app::discover::leaves_out(&s, &a)).await??;
    let mut albums = st.albums.unwrap_or_default();
    albums.retain(|s| !answered.contains(s.key.as_str()) && !no_artists.contains(&s.artist_key) && !cratarr_records::app::discover::excluded_everywhere(s, &everywhere));
    Ok((st.seeds.into_iter().map(|(name, _)| name).collect(), albums, making))
}

/// The group showing made as a job of the account's (`KIND`, LK.D5: on the runner, never a bare task), after the look ahead, which asks
/// for the same seeds, and kept; then the next group looked up ahead in the same job.
fn make(cat: Arc<cratarr_store::catalogue::Catalogue>, serve: Arc<cratarr_served::serve::Serve>, account: String) {
    if !claim(&MAKING, &account) {
        return;
    }
    let a = account.clone();
    let begun = cratarr_runner::spawn(KIND, &a, false, move |running| async move {
        // Its questions are its job's (OS2), asked as they were before the gate: for someone, so the pause never stops one midway.
        let by = cratarr_outside::app::outside::By::job(&serve.outside(), running.job());
        let until = tokio::time::Instant::now() + AHEAD_WAIT;
        while busy(&AHEAD, &account) && tokio::time::Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        let made = make_now(&cat, &serve, &account, by.clone()).await;
        release(&MAKING, &account);
        if let Err(e) = &made {
            tracing::info!("discover: around artists not made: {e:#}");
        }
        if claim(&AHEAD, &account) {
            look_ahead(&cat, &serve, &account, by).await;
        }
        made
    });
    if let Err(e) = begun {
        release(&MAKING, &a);
        tracing::info!("discover: around artists not made: {e}");
    }
}

async fn make_now(cat: &Arc<cratarr_store::catalogue::Catalogue>, serve: &Arc<cratarr_served::serve::Serve>, account: &str, by: cratarr_outside::app::outside::By) -> Result<()> {
    let (s, a) = (serve.clone(), account.to_string());
    let seeds = cratarr_core::run::spawn_blocking(move || kept(&s, &a)).await??.seeds;
    if seeds.is_empty() {
        return Ok(());
    }
    let Some((have, _)) = own(cat, serve, account).await? else { return Ok(()) };
    // The kept groups are names and ids alone: Around's cards are its tiles' arrangement, not the look's ranking, so no
    // seed there carries plays to be weighed by (they all stand at one weight).
    let weighed: Vec<cratarr_records::app::discover::Seed> = seeds.iter().map(|(name, mbid)| cratarr_records::app::discover::Seed::unplayed(name, mbid)).collect();
    let candidates = cratarr_records::app::discover::from_related(serve, &weighed, &|_, _, _| {}, by).await;
    let (s, a) = (serve.clone(), account.to_string());
    let (answered, no_artists, everywhere) = cratarr_core::run::spawn_blocking(move || cratarr_records::app::discover::leaves_out(&s, &a)).await??;
    let mut albums = cratarr_records::app::discover::one_list(candidates, &|c| have.has(c), &have.known, &answered, &no_artists);
    albums.retain(|s| !cratarr_records::app::discover::excluded_everywhere(s, &everywhere));
    cratarr_records::app::cover_cache::warm(serve.clone(), albums.iter().filter_map(|s| s.cover.clone()).collect());
    let (s, a) = (serve.clone(), account.to_string());
    cratarr_core::run::spawn_blocking(move || {
        change(&s, &a, |st| {
            // Kept for the group it was made for only (another Refresh may have moved on meanwhile).
            if st.seeds == seeds {
                st.albums = Some(albums);
            }
        })
    })
    .await??;
    Ok(())
}

/// The group after the one showing picked and looked up in the background (its related artists and their albums kept,
/// so making it later asks nothing).
fn ahead(cat: Arc<cratarr_store::catalogue::Catalogue>, serve: Arc<cratarr_served::serve::Serve>, account: String) {
    if busy(&MAKING, &account) || !claim(&AHEAD, &account) {
        return;
    }
    let a = account.clone();
    let begun = cratarr_runner::spawn(AHEAD_KIND, &a, false, move |running| async move {
        // Its questions are its job's (OS2), asked as they were before the gate: for someone, so the pause never stops one midway.
        let by = cratarr_outside::app::outside::By::job(&serve.outside(), running.job());
        look_ahead(&cat, &serve, &account, by).await;
        anyhow::Ok(())
    });
    if begun.is_err() {
        release(&AHEAD, &a);
    }
}

/// The look ahead itself (`ahead`'s job, or a make's after it), its claim let go of at its end.
async fn look_ahead(cat: &Arc<cratarr_store::catalogue::Catalogue>, serve: &Arc<cratarr_served::serve::Serve>, account: &str, by: cratarr_outside::app::outside::By) {
    let (cat, serve, account) = (cat.clone(), serve.clone(), account.to_string());
    {
        let looked = async {
            let Some((_, artists)) = own(&cat, &serve, &account).await? else { return Ok(()) };
            let pool = pool(&artists);
            let (s, a) = (serve.clone(), account.clone());
            let (st, _) = cratarr_core::run::spawn_blocking(move || {
                change(&s, &a, |st| {
                    if st.next.is_empty() {
                        st.next = pick(&pool, &st.shown, &st.seeds);
                    }
                })
            })
            .await??;
            // Asked again where it was picked before: what was kept is read (nothing asked), what was not is looked up.
            if !st.next.is_empty() {
                let asked: Vec<cratarr_records::app::discover::Seed> =
                    st.next.iter().map(|(name, mbid)| cratarr_records::app::discover::Seed::unplayed(name, mbid)).collect();
                cratarr_records::app::discover::from_related(&serve, &asked, &|_, _, _| {}, by).await;
            }
            anyhow::Ok(())
        };
        if let Err(e) = looked.await {
            tracing::info!("discover: around artists' next group not looked up: {e:#}");
        }
        release(&AHEAD, &account);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool(n: usize) -> Vec<(String, String)> {
        (1..=n).map(|i| (format!("A{i}"), format!("m{i}"))).collect()
    }

    fn ids(g: &[(String, String)]) -> Vec<&str> {
        g.iter().map(|(_, m)| m.as_str()).collect()
    }

    #[test]
    fn each_refresh_takes_the_most_played_not_shown_and_the_round_starts_again_once_all_were() {
        let p = pool(7);
        let mut shown = Vec::new();
        let mut showing: Vec<(String, String)> = Vec::new();
        let mut seen = Vec::new();
        for _ in 0..3 {
            let g = pick(&p, &shown, &showing);
            shown = shown_with(&shown, &g);
            seen.push(ids(&g).join(","));
            showing = g;
        }
        assert_eq!(seen, vec!["m1,m2,m3", "m4,m5,m6", "m7,m1,m2"], "the last one, then the round again from the top");
        assert_eq!(shown, vec!["m7", "m1", "m2"], "the new round counts from there");
        let g = pick(&p, &shown, &showing);
        assert_eq!(ids(&g), vec!["m3", "m4", "m5"]);
    }

    #[test]
    fn a_small_pool_shows_what_there_is() {
        let p = pool(3);
        let g = pick(&p, &[], &[]);
        assert_eq!(ids(&g), vec!["m1", "m2", "m3"]);
        let shown = shown_with(&[], &g);
        assert_eq!(ids(&pick(&p, &shown, &g)), vec!["m1", "m2", "m3"], "the same three, there being no others");
        assert!(pick(&[], &[], &[]).is_empty());
    }
}
