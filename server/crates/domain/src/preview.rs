//! Which Bandcamp track plays a row of a record not had (the owner, 2026-12-20: "When Discogs is the tracklist provider, the
//! tracklist cannot be used to queue the Bandcamp tracks"; 0.19.9). The record's page lists its tracks from one source; where its
//! Bandcamp page has a track, that row plays the page's track, as the page's own album view does. Pure.

use crate::facts::RefTrack;

/// Each row of `shown` (the list the page shows; `own`: Bandcamp's own) and the number of the track of `bandcamp` (the Bandcamp
/// page's list as kept) that plays it, none where the page has no such track. Bandcamp's own list: each row its own track. Another's:
/// the page's track whose title folds alike (`alike_key`: marks, case, punctuation), each of the page's tracks one row's at most, in
/// the list's order; a title of no letters or digits matches nothing.
pub fn bandcamp_places(own: bool, shown: &[RefTrack], bandcamp: &[RefTrack]) -> Vec<Option<u32>> {
    if own {
        return shown.iter().map(|t| Some(t.position)).collect();
    }
    let keys: Vec<String> = bandcamp.iter().map(|t| cratarr_rules::names::alike_key(&t.title)).collect();
    let mut taken = vec![false; bandcamp.len()];
    shown
        .iter()
        .map(|row| {
            let key = cratarr_rules::names::alike_key(&row.title);
            if key.is_empty() {
                return None;
            }
            let i = (0..bandcamp.len()).find(|&i| !taken[i] && keys[i] == key)?;
            taken[i] = true;
            Some(bandcamp[i].position)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::bandcamp_places;
    use crate::facts::RefTrack;

    fn t(position: u32, title: &str) -> RefTrack {
        RefTrack { side: None, disc: 1, position, title: title.into(), length_ms: None, recording: None }
    }

    #[test]
    fn a_row_plays_the_bandcamp_track_of_its_title() {
        let page = [t(1, "Morning"), t(2, "Lamplight"), t(3, "Night Walk")];
        assert_eq!(bandcamp_places(true, &page, &page), [Some(1), Some(2), Some(3)], "Bandcamp's own list: each row its own track");
        let discogs = [t(1, "Lamplight"), t(2, "morning"), t(3, "Night-Walk"), t(4, "Coda")];
        assert_eq!(bandcamp_places(false, &discogs, &page), [Some(2), Some(1), Some(3), None], "by title as names fold; none where the page has none");
        let twice = [t(1, "Intro"), t(2, "Intro")];
        assert_eq!(bandcamp_places(false, &twice, &[t(1, "Intro"), t(2, "Outro")]), [Some(1), None], "each of the page's tracks one row's");
        assert_eq!(bandcamp_places(false, &discogs, &[]), [None, None, None, None], "no page's list, none");
        assert_eq!(bandcamp_places(false, &[t(1, "...")], &[t(1, "!!!")]), [None], "a title of no letters matches nothing");
    }
}
