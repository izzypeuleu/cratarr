//! Albums' original years from MusicBrainz (0.9.5, the owner: Ott's Skylon showed 2012, its reissue's year, not 2008).
//! Every album whose files carry no original date but a MusicBrainz release gets its release group's first release
//! year, asked in the background one album at a time and kept (user data `original_years`); the library is built with
//! it (`Library::set_originals`), no file changed. The same question gives the release group's types (0.9.6, the owner:
//! hide EPs and singles), asked of every album with a release and kept in `release_types` (`mb:<release>`) as said: the
//! owner's rule reads it as the library is built (0.13, `serve::library`; it replaced 0.10's edition rule).

use std::time::Duration;

use anyhow::Result;

/// Releases asked about in one pass, kept together at its end: each keeping builds the library again.
const BATCH: usize = 500;
/// Between two questions: the turn keeps MusicBrainz's one a second (`musicbrainz::get`), and a background pass takes no
/// more than every other one of it, so a page asking meanwhile waits little.
/// A release MusicBrainz knew no date for is asked about again after this.
const AGAIN_SECS: i64 = 90 * 86_400;
/// Nothing left to ask: looked at again after this (new albums).
pub const IDLE: Duration = Duration::from_secs(3600);
/// MusicBrainz' pass as a schedule on the runner (SCENARIOS-RN2 RN2.1): the lists 0.17's step left, the years and types, the works.
pub const KIND: &str = "musicbrainz";
/// MusicBrainz busy (503): once more after this.
const BUSY: Duration = Duration::from_secs(3);

/// MusicBrainz' pass held: switched off (0.9.6), or the background reading paused (O5); Settings then shows no next time.
fn held() -> bool {
    !cratarr_store::app::switches::is_on(cratarr_store::app::switches::MUSICBRAINZ) || cratarr_store::app::switches::background_paused()
}

/// Whether anything is due MusicBrainz' pass now, asked without a job: the lists 0.17's step left, a release's year or types, or the
/// works' releases and artists.
async fn anything_due(served: &std::sync::Arc<cratarr_served::serve::Serve>) -> bool {
    let served = served.clone();
    let (s, now) = (served.clone(), cratarr_store::app::moment::now_secs());
    let lists = cratarr_core::run::spawn_blocking(move || s.catalogue().lists_to_read(1).map(|l| !l.is_empty())).await.ok().and_then(Result::ok).unwrap_or(false);
    if lists {
        return true;
    }
    let s = served.clone();
    let years = cratarr_core::run::spawn_blocking(move || due_now(&s, now).map(|d| !d.is_empty())).await.ok().and_then(Result::ok).unwrap_or(false);
    years || super::works::anything_due(&served).await
}

/// The background asker (SCENARIOS-RN2 RN2.1): a schedule on the runner, from the server's start (a few minutes in, after its own
/// work), looked at every `IDLE` while nothing is due; a round drains what is due, a pass at a time: the lists 0.17's step left
/// first (their records wait off Health's item), then the years and types, then the works, in turn with them, so the two keep one
/// pace. Its questions go behind any page's (`musicbrainz::behind`): no one waits for these.
pub fn start(served: &std::sync::Arc<cratarr_served::serve::Serve>) {
    // Its server held, not looked up (G2.2); `Weak`: the runner is the process's until G2.1, and a server gone (a stop, a test's end)
    // is due nothing.
    let (d, w) = (std::sync::Arc::downgrade(served), std::sync::Arc::downgrade(served));
    let outside = served.outside();
    let due = move || {
        let d = d.clone();
        async move {
            let served = d.upgrade()?;
            anything_due(&served).await.then(|| (KIND.to_string(), ()))
        }
    };
    let work = move |(), job: std::sync::Arc<cratarr_runner::Running>| {
        let w = w.clone();
        // Background work: the pause holds its questions (OS2).
        let by = cratarr_outside::app::outside::By::background(&outside, job.job());
        async move {
            let Some(served) = w.upgrade() else { return Ok(()) };
            let mut asked = 0usize;
            while !held() {
                job.step("Reading MusicBrainz", asked as u64, None);
                let now = round(&served, by.clone()).await;
                if now == 0 {
                    break;
                }
                asked += now;
            }
            Ok(())
        }
    };
    // RN2.3: held by background reading's pause as well as switched off; what is due asked again as a round ends, so Activity shows its
    // next round, and a record its due reads by it, while something is left.
    let when = cratarr_runner::When::every(IDLE).spread().first(Duration::from_secs(300)).paused(held).background().asks_again();
    if let Err(e) = cratarr_runner::runner().every_with(KIND, when, due, work) {
        tracing::warn!("MusicBrainz' pass not scheduled: {e}");
    }
}

/// One pass of the round: the lists 0.17's step left, else the years and types, else the works. How many were asked.
async fn round(served: &std::sync::Arc<cratarr_served::serve::Serve>, by: cratarr_outside::app::outside::By) -> usize {
    let asked = super::references::lists_pass(served, by.clone()).await.unwrap_or_else(|e| {
        tracing::info!("the lists 0.17's step left: MusicBrainz could not be asked now: {e:#}");
        0
    });
    if asked > 0 {
        return asked;
    }
    let asked = pass(served, by.clone()).await.unwrap_or_else(|e| {
        tracing::info!("original years: MusicBrainz could not be asked now: {e:#}");
        0
    });
    match asked {
        0 => super::works::pass(served, by).await.unwrap_or_else(|e| {
            tracing::info!("works: MusicBrainz could not be asked now: {e:#}");
            0
        }),
        n => n,
    }
}

/// The releases due their year or types at `now` (those without a year not asked yet, then those whose types are not asked yet), up
/// to `BATCH`: (release, its year wanted). Blocking.
fn due_now(served: &cratarr_served::serve::Serve, now: i64) -> Result<Vec<(String, bool)>> {
    let (lib, ud) = (&served.library, &served.userdata);
    let asked = ud.original_years_asked(now - AGAIN_SECS)?;
    let typed = ud.release_types_asked("mb:", now - AGAIN_SECS)?;
    let years: std::collections::HashSet<String> = lib.releases_without_original()?.into_iter().filter(|r| !asked.contains(r)).collect();
    let mut due: Vec<(String, bool)> = years.iter().map(|r| (r.clone(), true)).collect();
    due.extend(lib.album_releases()?.into_iter().filter(|r| !typed.contains(r) && !years.contains(r)).map(|r| (r, false)));
    due.truncate(BATCH);
    Ok(due)
}

/// One pass: up to `BATCH` releases not asked about yet, their years kept at the end. How many were asked.
async fn pass(served: &std::sync::Arc<cratarr_served::serve::Serve>, by: cratarr_outside::app::outside::By) -> Result<usize> {
    let served = served.clone();
    let now = cratarr_store::app::moment::now_secs();
    // (release, its year wanted): those without a year not asked yet, then those whose types are not asked yet.
    let s = served.clone();
    let due: Vec<(String, bool)> = cratarr_core::run::spawn_blocking(move || due_now(&s, now)).await??;
    if due.is_empty() {
        return Ok(0);
    }
    let (mut found, mut types) = (Vec::with_capacity(due.len()), Vec::with_capacity(due.len()));
    for (release, year_wanted) in &due {
        match release_group(release, by.clone()).await {
            Ok(group) => {
                let (year, primary, secondary) = group.unwrap_or_default();
                if *year_wanted {
                    found.push((release.clone(), year));
                }
                types.push((format!("mb:{release}"), primary, secondary));
            }
            // MusicBrainz out of reach: what was found is kept, the rest asked next time.
            Err(e) => {
                tracing::info!("original years: stopped after {} of {}: {e:#}", found.len(), due.len());
                break;
            }
        }
    }
    let n = types.len();
    let ud = served.userdata.clone();
    cratarr_core::run::spawn_blocking(move || -> Result<()> {
        let at = cratarr_store::app::moment::now_secs();
        ud.set_original_years(&found, at)?;
        ud.set_release_types(&types, at)
    })
    .await??;
    tracing::info!("original years and release types: {n} albums asked of MusicBrainz");
    Ok(n)
}

/// One release's group read (SCENARIOS-RN2 RN2.2, a subject's own reads): its first year kept where `year_wanted`, its types kept,
/// as the pass keeps them; asked on MusicBrainz' turn. MusicBrainz out of reach: an error, nothing kept.
pub async fn read_group(served: &cratarr_served::serve::Serve, release: &str, year_wanted: bool, by: cratarr_outside::app::outside::By) -> Result<()> {
    // O7: from the release's kept answer where it is fresh and came with its group; asked else.
    let (year, primary, secondary) = match super::works::kept_group_of(served, release).await? {
        Some((g, _)) => {
            let (primary, secondary) = cratarr_store::serve::library::release_words(g.primary.iter().chain(&g.secondary).map(String::as_str));
            (g.first_year, primary, secondary)
        }
        None => release_group(release, by).await?.unwrap_or_default(),
    };
    let (ud, r) = (served.userdata.clone(), release.to_string());
    cratarr_core::run::spawn_blocking(move || -> Result<()> {
        let at = cratarr_store::app::moment::now_secs();
        if year_wanted {
            ud.set_original_years(&[(r.clone(), year)], at)?;
        }
        ud.set_release_types(&[(format!("mb:{r}"), primary, secondary)], at)
    })
    .await?
}

/// A release's original years' and types' freshness (SCENARIOS-RN2 RN2.2): what is not found is asked again after it.
pub const GROUP_NONE_SECS: i64 = AGAIN_SECS;

/// What a release's release group says: (its first release year, its primary type, its secondary types); none where
/// there is no such release.
type Group = (Option<u32>, Option<String>, Vec<String>);

/// One question to MusicBrainz, once more when it is busy; none where it has no such thing.
async fn ask(url: &str, by: cratarr_outside::app::outside::By) -> Result<Option<serde_json::Value>> {
    let mut again = true;
    loop {
        let r = match cratarr_outside::app::musicbrainz::get(url, by.clone()).await {
            // Busy (its 503, the pause its turn holds for): once more, in its turn, for a page or a person; the background's has
            // waited the gate's refusals out already (O6).
            Err(e) if e.is::<cratarr_outside::app::turn::Paused>() && by.why() != cratarr_outside::app::outside::Why::Background && std::mem::take(&mut again) => {
                tokio::time::sleep(BUSY).await;
                continue;
            }
            r => r?,
        };
        match r.status() {
            reqwest::StatusCode::NOT_FOUND | reqwest::StatusCode::BAD_REQUEST => return Ok(None),
            _ => return Ok(Some(r.error_for_status()?.json().await?)),
        }
    }
}

async fn release_group(release: &str, by: cratarr_outside::app::outside::By) -> Result<Option<Group>> {
    if !cratarr_store::userdata::is_mbid(release) {
        return Ok(None);
    }
    let Some(v) = ask(&format!("https://musicbrainz.org/ws/2/release/{release}?inc=release-groups&fmt=json"), by).await? else { return Ok(None) };
    let g = &v["release-group"];
    let words = g["primary-type"].as_str().into_iter().chain(g["secondary-types"].as_array().into_iter().flatten().filter_map(|t| t.as_str()));
    let (primary, secondary) = cratarr_store::serve::library::release_words(words);
    Ok(Some((year_of(&v), primary, secondary)))
}

/// The year of a release's `release-group.first-release-date` ("2008-01-25", "2008").
pub(crate) fn year_of(release: &serde_json::Value) -> Option<u32> {
    release["release-group"]["first-release-date"].as_str()?.get(..4)?.parse().ok().filter(|y| *y > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O6c: a background read under a busy MusicBrainz is asked as the gate's rule says (5 refusals, each hold waited out) and is
    /// told the pause at the 5th, with no wait of this reader's own after it: its once-more is a page's and a person's (the owner's
    /// sync 2026-10-25), not the background's.
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn a_background_read_waits_only_the_gates_refusals() {
        use cratarr_store::app::switches::{BACKGROUND, MUSICBRAINZ, TEST_STATE, set_for_tests};
        let _one = TEST_STATE.write().await;
        let (reading, on) = (set_for_tests(BACKGROUND, true), set_for_tests(MUSICBRAINZ, true));
        let last = std::sync::Arc::new(std::sync::Mutex::new(None::<tokio::time::Instant>));
        let seen = last.clone();
        let stand = cratarr_store::app::reach::stand_ins::StandIns::set(std::sync::Arc::new(move |_: &cratarr_store::app::reach::stand_ins::Asked| {
            *seen.lock().unwrap() = Some(tokio::time::Instant::now());
            Some((503, String::new()))
        }))
        .await;
        cratarr_outside::app::outside::Outside::for_tests().turn(cratarr_outside::app::outside::Source::MusicBrainz).lift(None);
        let read = ask("https://musicbrainz.org/ws/2/release/0f0e0d0c-0b0a-4909-8807-060504030201?inc=release-groups&fmt=json", cratarr_outside::app::outside::By::background_for_tests()).await;
        let done = tokio::time::Instant::now();
        cratarr_outside::app::outside::Outside::for_tests().turn(cratarr_outside::app::outside::Source::MusicBrainz).lift(None);
        set_for_tests(BACKGROUND, reading);
        set_for_tests(MUSICBRAINZ, on);
        assert!(read.is_err_and(|e| e.is::<cratarr_outside::app::turn::Paused>()), "told the pause");
        assert_eq!(stand.count(cratarr_outside::app::outside::Source::MusicBrainz.name()), 5, "the gate's five refusals, no more");
        let last = last.lock().unwrap().expect("asked");
        assert!(done - last < BUSY, "no wait of its own after the gate's last refusal: {:?}", done - last);
    }

    #[test]
    fn the_year_is_the_release_group_s_first() {
        let skylon = serde_json::json!({ "date": "2012-09-24", "release-group": { "first-release-date": "2008-01-25" } });
        assert_eq!(year_of(&skylon), Some(2008));
        assert_eq!(year_of(&serde_json::json!({ "release-group": { "first-release-date": "1997" } })), Some(1997));
        assert_eq!(year_of(&serde_json::json!({ "release-group": { "first-release-date": "" } })), None);
        assert_eq!(year_of(&serde_json::json!({ "date": "2012" })), None);
    }
}
