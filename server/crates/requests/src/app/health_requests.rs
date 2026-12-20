//! Health's checks of the requests (decision 0063), beside them (moved from `app::health`, which keeps their names): the
//! fetchers out of reach, Soulseek's records held, its queue set aside, the requests waiting for an answer, and the disk floor.

use cratarr_base::{
    app::health_findings::Finding, app::health_findings::finding, app::health_findings::Item, app::health_findings::ITEMS,
    app::health_findings::n, app::health_findings::Open,
};
use cratarr_domain::issues::Level;
use cratarr_domain::request::Handed;

/// The fetchers out of reach for over an hour (X1: a dead fetcher raises an alert), each named with since when. None, no finding.
/// Pure.
pub fn fetchers_down(down: &[(&'static str, i64)], now: i64) -> Option<Finding> {
    if down.is_empty() {
        return None;
    }
    let name = |f: &str| if f == "lidarr" { "Lidarr" } else { "Soulseek" };
    let count = down.len() as u64;
    let mut f = finding("requests", "requests:fetcher-down", Level::Warning, count, n(count, "fetcher can't be reached", "fetchers can't be reached"));
    f.items = down.iter().map(|(fetcher, since)| Item { title: name(fetcher).to_string(), line: Some(match (now - since) / 60 {
                m if m < 120 => format!("for {m} min"),
                m => format!("for {} hours", m / 60),
            }), ..Item::default() }).collect();
    Some(f)
}

/// The Wants Lidarr refused (DW6; the owner by question: counted on Health's Lidarr row): approved and open, Lidarr's part Refused,
/// their count, the newest answered one's reason its detail (a known limit: `decided_at` is when it was approved, not refused); Soulseek
/// may fetch them meanwhile. None refused, no finding. Pure.
pub fn lidarr_refused(open: &[cratarr_store::userdata::Request]) -> Option<Finding> {
    let refused: Vec<(&cratarr_store::userdata::Request, Handed)> =
        handed(open).filter(|(_, h)| h.lidarr == cratarr_domain::request::Lidarr::Refused).collect();
    let (_, newest) = refused.iter().max_by_key(|(r, _)| r.decided_at)?;
    let count = refused.len() as u64;
    let state = format!("refused {}", n(count, "Want", "Wants"));
    let mut f = finding("servers", "servers:lidarr-refused", Level::Warning, count, format!("Lidarr · {state}"));
    f.name = "Lidarr".to_string();
    (f.thing, f.state) = (Some(f.name.clone()), Some(state));
    f.detail = newest.said.clone();
    f.open = Some(Open { page: "requests", switch: None, thing: None });
    Some(f)
}

/// The Wants nothing fetches (DW17; the owner by question: one counted item): approved and open, handed, neither Lidarr taking it
/// nor Soulseek searching for it while each is `on`, each with the line saying why. A Want waiting on purpose (for room, for its
/// release) is not one. None, no finding. Pure.
pub fn nothing_fetches(open: &[cratarr_store::userdata::Request], on: cratarr_domain::request::On) -> Option<Finding> {
    let none: Vec<(&cratarr_store::userdata::Request, Handed)> = handed(open).filter(|(_, h)| !h.fetches(on)).collect();
    if none.is_empty() {
        return None;
    }
    let count = none.len() as u64;
    let mut f = finding("requests", "requests:nothing-fetches", Level::Warning, count, n(count, "Want nothing fetches", "Wants nothing fetches"));
    f.open = Some(Open { page: "requests", switch: None, thing: None });
    f.items = none
        .into_iter()
        .take(ITEMS)
        .map(|(r, h)| Item { title: r.album.clone(), line: Some(super::handover::shown_line(&h, on)), ..Item::default() })
        .collect();
    Some(f)
}

/// Of these requests, the approved ones handed to the fetchers, each with its hand-over as its line reads (`handover::line_of`): never
/// one waiting on purpose, stopped, nor one whose line is not a hand-over's.
fn handed(open: &[cratarr_store::userdata::Request]) -> impl Iterator<Item = (&cratarr_store::userdata::Request, Handed)> {
    open.iter().filter(|r| r.status == super::requests::APPROVED).filter_map(|r| match super::handover::line_of(r.fetched.as_deref()) {
        super::handover::Line::Handed(h) if super::handover::handing(&h) => Some((r, h)),
        _ => None,
    })
}

/// A Want whose copy, placed for its record, arrived short (K7): its request, its record, the album's name, and the tracks there of
/// the list that judges them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Short {
    pub request: i64,
    pub record: i64,
    pub album: String,
    pub has: u32,
    pub of: u32,
}

/// The Wants whose copy, placed for their record, arrived short (K7, P31, P36; the owner's ruling by question): one warning, each
/// Want an item opening its record, "Arrived short: {has} of {of} tracks", with Accept as delivered by its request. None, no
/// finding. Pure.
pub fn arrived_short(short: &[Short]) -> Option<Finding> {
    if short.is_empty() {
        return None;
    }
    let count = short.len() as u64;
    let mut f = finding("requests", "requests:short", Level::Warning, count, n(count, "Want arrived short", "Wants arrived short"));
    f.open = Some(Open { page: "requests", switch: None, thing: None });
    f.items = short
        .iter()
        .take(ITEMS)
        .map(|s| Item {
            title: s.album.clone(),
            line: Some(format!("Arrived short: {} of {} tracks", s.has, s.of)),
            album: Some((cratarr_domain::record::SOURCE.to_string(), cratarr_domain::record::record_id(s.record))),
            accept: Some(s.request.to_string()),
            ..Item::default()
        })
        .collect();
    Some(f)
}

/// Soulseek's records held a day for its own disk's trouble (Y9): slskd could not store their files three times in a row (its disk
/// full or read-only, its folder not writable or gone: U1), so their users are not asked again every five minutes. `held` as `soulseek::cant_store`
/// gives them, the latest held first: its why is the detail. None held, no finding. Pure.
pub fn soulseek_cant_store(held: &[(String, String)]) -> Option<Finding> {
    soulseek_held("requests:soulseek-store", "can't store files", held)
}

/// Soulseek's records held a day because their placing failed three times in a row (Y12): the Incoming library gone or not writable,
/// a name it cannot take, every folder another record's. `held` as `soulseek::cant_place` gives them, the latest held first: its
/// why is the detail. None held, no finding. Pure.
pub fn soulseek_cant_place(held: &[(String, String)]) -> Option<Finding> {
    soulseek_held("requests:soulseek-place", "can't place albums", held)
}

/// Soulseek's records out of its round until their list is chosen (C51a; the owner, 2026-12-08): their files where no list agrees,
/// nothing counts. `records` as `soulseek::choosing_a_list` gives them; each opens its record, where its list is chosen. None, no
/// finding. Pure.
pub fn soulseek_choose_a_list(records: &[(String, i64)]) -> Option<Finding> {
    if records.is_empty() {
        return None;
    }
    let count = records.len() as u64;
    let state = "waits for a list to be chosen";
    let mut f = finding("requests", "requests:soulseek-choose-list", Level::Info, count, n(count, "record waits for its list to be chosen", "records wait for their list to be chosen"));
    f.name = "Soulseek".to_string();
    (f.thing, f.state) = (Some(f.name.clone()), Some(state.into()));
    f.items = records
        .iter()
        .take(ITEMS)
        .map(|(title, record)| Item {
            title: title.clone(),
            line: Some(super::soulseek::CHOOSE_A_LIST.into()),
            album: Some((cratarr_domain::record::SOURCE.to_string(), cratarr_domain::record::record_id(*record))),
            ..Item::default()
        })
        .collect();
    Some(f)
}

/// Soulseek's records held a day for one trouble (Y9, Y12): "Soulseek {state}", a warning, as it tries again by itself; the latest
/// held record's why as its detail, and each held record listed. None held, no finding. Pure.
fn soulseek_held(key: &str, state: &str, held: &[(String, String)]) -> Option<Finding> {
    let (_, why) = held.first()?;
    let count = held.len() as u64;
    let mut f = finding("requests", key, Level::Warning, count, format!("Soulseek {state}"));
    f.name = "Soulseek".to_string();
    (f.thing, f.state) = (Some(f.name.clone()), Some(state.into()));
    f.detail = Some(why.clone());
    f.items = held.iter().map(|(record, _)| Item { title: record.clone(), line: Some("held a day".into()), ..Item::default() }).collect();
    Some(f)
}

/// Soulseek's queue as the starts left it (P7, W7; said in the log alone before): one that could not be read and was set aside,
/// read from the data folder (`soulseek::queues_set_aside`), so it is said after a restart too, until the file set aside is put back or
/// removed: a warning, its detail how to put it back. And one that could be neither read nor set aside at this start (`frozen`),
/// to which nothing is written: critical. Blocking.
pub fn soulseek_queue(data: &std::path::Path, frozen: bool) -> Vec<Finding> {
    let mut out = Vec::new();
    if frozen {
        // No count: it is kept or not ("Soulseek queue · not kept").
        let mut f = finding("requests", "requests:soulseek-frozen", Level::Critical, 0, "Soulseek's queue can't be kept");
        f.detail = Some(
            "soulseek.json in the data folder could not be read nor set aside, so Cratarr writes nothing to it, and the queue is not \
             kept over a restart. Make the data folder writable, or move the file out of it, and start Cratarr again."
                .into(),
        );
        out.push(f);
    }
    let aside = super::soulseek::queues_set_aside(data);
    if let Some((latest, _)) = aside.first() {
        let count = aside.len() as u64;
        let mut f = finding("requests", "requests:soulseek-set-aside", Level::Warning, count, "Soulseek's queue was set aside");
        f.detail = Some(format!(
            "It could not be read at a start, so Cratarr set it aside as {latest} and began an empty queue. To put it back: stop \
             Cratarr, rename {latest} in the data folder to soulseek.json, and start Cratarr. Or remove {latest}."
        ));
        f.items = aside.iter().map(|(name, at)| Item { title: name.clone(), line: Some("set aside".into()), since: *at, ..Item::default() }).collect();
        out.push(f);
    }
    out
}

/// Requests waiting for an answer (decision 0070), each named, opening the Requests page; the fetchers out of reach (X1);
/// Soulseek's records held for its own disk's trouble (Y9), or for their placing failing (Y12); and Soulseek's queue set aside or
/// not kept (P7).
pub fn check_requests(sk: &super::soulseek::Soulseek, served: Option<&cratarr_served::serve::Serve>) -> anyhow::Result<Vec<Finding>> {
    let now = cratarr_store::app::moment::now_secs();
    let queue = served.and_then(|s| s.data_dir.as_deref()).map(|d| soulseek_queue(d, super::soulseek::frozen(sk))).unwrap_or_default();
    let down: Vec<Finding> = fetchers_down(&super::requests::fetchers_down(now), now)
        .into_iter()
        .chain(soulseek_cant_store(&super::soulseek::cant_store(sk, now)))
        .chain(soulseek_cant_place(&super::soulseek::cant_place(sk, now)))
        .chain(soulseek_choose_a_list(&super::soulseek::choosing_a_list(sk)))
        .chain(queue)
        .collect();
    let Some(serve) = served else { return Ok(down.into_iter().collect()) };
    // Those whose state says they wait for an answer (W5): one whose album the library has meanwhile waits for no one. Each by its
    // record's names (C49b): a label's "Artist - Title" is the artist's title.
    let mut waiting = super::requests::waiting(serve)?;
    if waiting.is_empty() {
        return Ok(down.into_iter().collect());
    }
    let count = waiting.len() as u64;
    waiting.truncate(ITEMS);
    let mut f = finding("requests", "requests:waiting", Level::Info, count, format!("{} waiting", n(count, "request", "requests")));
    f.open = Some(Open { page: "requests", switch: None, thing: None });
    f.items = waiting.into_iter().map(|r| Item { title: r.album, line: Some(format!("{} · asked by {}", r.artist, r.user)), ..Item::default() }).collect();
    Ok(std::iter::once(f).chain(down).collect())
}

/// The disk floor (AL03; Q6, OQ-F5): the server short of space, one warning for the whole server, never one per user: its detail the
/// free space where users' music lands, the floor, and what the trash there holds, as emptying it frees that; opening Settings. None
/// while it is not short. What cratarr-ha reads is `/api/health`'s flag; Cratarr calls no one. Blocking.
pub fn short_of_space(served: &cratarr_served::serve::Serve, disks: &dyn super::room::Disks) -> Option<Finding> {
    use super::room::{MARGIN, size_text};
    let space = super::room::space_on(served, disks);
    if !space.short {
        return None;
    }
    // No count: it is short or not ("Disk space · short").
    let mut f = finding("server", "server:short-of-space", Level::Warning, 0, "The server is short of space");
    let mut detail = format!(
        "{} free, below the floor of {}. Users' new Wants wait until {} is free.",
        size_text(space.free.unwrap_or(0)),
        size_text(space.floor),
        size_text(space.floor.saturating_add(MARGIN))
    );
    let trash = super::room::in_the_trash(served).unwrap_or_else(|e| {
        tracing::warn!(target: "room", reason = %format!("{e:#}"), "what the trash holds was not read");
        0
    });
    if trash > 0 {
        detail.push_str(&format!(" The trash holds {}: emptying it frees that.", size_text(trash)));
    }
    f.detail = Some(detail);
    f.open = Some(Open { page: "settings", switch: None, thing: None });
    Some(f)
}

#[cfg(test)]
mod soulseek_named {
    /// Soulseek everywhere a page names the source (the owner, 2026-12-07): Health's fetchers out of reach say "Soulseek", never slskd.
    #[test]
    fn healths_fetchers_out_of_reach_name_soulseek() {
        let f = super::fetchers_down(&[("lidarr", 0), ("slskd", 0)], 600).unwrap();
        assert_eq!(f.items.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["Lidarr", "Soulseek"]);
    }

    /// K7 (P31, P36): Health's Arrived short, one item per Want, its line the tracks there of its list, opening its record, Accept as
    /// delivered by its request; none, nothing. Red first: never said.
    #[test]
    fn healths_arrived_short_names_each_want_and_its_count() {
        assert!(super::arrived_short(&[]).is_none());
        let f = super::arrived_short(&[super::Short { request: 7, record: 160, album: "Long Pier".into(), has: 8, of: 10 }]).expect("one Want");
        assert_eq!((f.key.as_str(), f.count, f.title.as_str()), ("requests:short", 1, "1 Want arrived short"));
        let i = &f.items[0];
        assert_eq!((i.title.as_str(), i.line.as_deref(), i.accept.as_deref()), ("Long Pier", Some("Arrived short: 8 of 10 tracks"), Some("7")));
        assert_eq!(i.album, Some(("cratarr".to_string(), "al-160".to_string())));
    }

    /// The owner, 2026-12-08: Soulseek's records out of its round until their list is chosen, each opening its record, where it is
    /// chosen. None, no finding.
    #[test]
    fn healths_choose_a_list_opens_each_record() {
        assert!(super::soulseek_choose_a_list(&[]).is_none());
        let f = super::soulseek_choose_a_list(&[("Glass Harbour - Tide Tables".into(), 7)]).unwrap();
        assert_eq!((f.key.as_str(), f.count, f.state.as_deref()), ("requests:soulseek-choose-list", 1, Some("waits for a list to be chosen")));
        let i = &f.items[0];
        assert_eq!((i.title.as_str(), i.line.as_deref()), ("Glass Harbour - Tide Tables", Some("Choose a list")));
        assert_eq!(i.album, Some(("cratarr".to_string(), "al-7".to_string())));
    }
}
