//! Lane E's run 2 (SCENARIOS-DC3 LVA.4's server half, F8): every artist or label list read's end is told live, whatever it found or
//! failed, so a page drops its `looking` poll: the stream says `ids: [ar-<n>]` or `[la-<n>]` and the page reads what is on screen.

use cratarr_domain::ids::ArtistId;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cratarr_records::{
    app::discover::ArtistAsked, app::discover::ArtistList, app::discover::ListRead, app::discover::missing_albums,
    app::discover::missing_reading_told,
};
use cratarr_records::{app::labels::Found, app::labels::LabelList, app::labels::Page};
use cratarr_store::{app::reach::stand_ins::Asked, app::reach::stand_ins::StandIns};
use crate::catalogue::records::Ref;
use cratarr_served::serve::RecordsChanged;
use crate::whole_router::Whole;

/// An artist list that knows no one of the name: its read ends with nothing found.
struct KnowsNoArtist;

impl ArtistList for KnowsNoArtist {
    fn source(&self) -> &'static str {
        "musicbrainz"
    }

    fn read<'a>(&'a self, _: &'a ArtistAsked, _by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, ListRead> {
        Box::pin(async { Ok(None) })
    }
}

/// An artist list out of reach (F8 (b), staging's "connection reset"): its read fails.
struct ArtistsOutOfReach;

impl ArtistList for ArtistsOutOfReach {
    fn source(&self) -> &'static str {
        "musicbrainz"
    }

    fn read<'a>(&'a self, _: &'a ArtistAsked, _by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, ListRead> {
        Box::pin(async { Err(anyhow::anyhow!("connection reset")) })
    }
}

/// A label list that finds nothing of it: its read ends with no rows.
struct KnowsNoLabel;

impl LabelList for KnowsNoLabel {
    fn source(&self) -> &'static str {
        "musicbrainz"
    }

    fn find<'a>(&'a self, _: &'a str, _: &'a [Ref], _by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, Found> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn page<'a>(&'a self, _: &'a str, _: Option<i64>, _by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, Page> {
        Box::pin(async { Ok((Vec::new(), None)) })
    }
}

/// A label list out of reach: its read fails.
struct LabelsOutOfReach;

impl LabelList for LabelsOutOfReach {
    fn source(&self) -> &'static str {
        "musicbrainz"
    }

    fn find<'a>(&'a self, _: &'a str, _: &'a [Ref], _by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, Found> {
        Box::pin(async { Err(anyhow::anyhow!("connection reset")) })
    }

    fn page<'a>(&'a self, _: &'a str, _: Option<i64>, _by: cratarr_outside::app::outside::By) -> cratarr_store::source::Fut<'a, Page> {
        Box::pin(async { Ok((Vec::new(), None)) })
    }
}

/// How long after a read's end its subject must be told: promptly, never at the next minute's check.
const PROMPTLY: Duration = Duration::from_secs(2);

/// Whether `id` is told on `told` within `PROMPTLY` (nothing else refreshes meanwhile).
async fn told_within(told: &mut tokio::sync::broadcast::Receiver<Arc<RecordsChanged>>, id: &str) -> bool {
    let by = Instant::now() + PROMPTLY;
    loop {
        while let Ok(c) = told.try_recv() {
            if c.ids.iter().any(|i| i.id == id) {
                return true;
            }
        }
        if Instant::now() > by {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// LVA.4's server half (F8, red first): an artist's list read that ends with nothing found, and one that fails, each reaches every page's
/// stream as `ar-<n>` within moments of its end, so the page's "Not in your library" ends or says why with no poll. Never a read's end
/// told only at the next minute's check, or not at all. Red first: neither is told (the read's mark is no trigger's, a failure is in
/// memory alone).
#[tokio::test]
async fn an_artist_list_reads_end_is_told_whatever_it_found() {
    let w = Whole::open_own("e2-lva-4-artist").await;
    crate::artists_dc3a3::stepped(&w);
    let _refusing = StandIns::set(Arc::new(|_: &Asked| None)).await;
    let cat = w.served.catalogue().clone();
    let nothing = cat.artist_apart("Glass Harbour").unwrap();
    let failing = cat.artist_apart("Night Ferry").unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    let mut told = w.served.subscribe_artists();
    let cases: [(&str, i64, Arc<dyn ArtistList>); 2] = [("found nothing", nothing, Arc::new(KnowsNoArtist)), ("failed", failing, Arc::new(ArtistsOutOfReach))];
    for (case, artist, source) in cases {
        let sources = [source];
        // Begun as the artist's open's job begins it (3a-4, LK.D4: the GET begins no read), then watched through the GET.
        let now = cratarr_store::app::moment::now_secs();
        assert!(missing_reading_told(&w.served, ArtistId::from_raw(artist), &sources, now, cratarr_outside::app::outside::By::for_tests()).await.unwrap().read.looking, "{case}: its read begun");
        let mut ended = false;
        for _ in 0..500 {
            if !missing_albums(cat.clone(), ArtistId::from_raw(artist), &sources, cratarr_outside::app::outside::By::for_tests()).await.unwrap().read.looking {
                ended = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(ended, "{case}: its read ended");
        assert!(told_within(&mut told, &format!("ar-{artist}")).await, "{case}: ar-{artist} told at its read's end");
    }
    let why = missing_albums(cat.clone(), ArtistId::from_raw(failing), &[Arc::new(ArtistsOutOfReach) as Arc<dyn ArtistList>], cratarr_outside::app::outside::By::for_tests()).await.unwrap();
    assert!(!why.read.looking && why.read.no_list.as_ref().is_some_and(|n| !n.is_empty()), "the failed read says why (F8): {why:?}");
}

/// LVA.4's label half (red first): a label's list read that finds nothing, and one that fails, each reaches every page's stream as
/// `la-<n>` within moments of its end (LabelBody's `looking` poll goes). Never a label's read's end told late or not at all. Red first:
/// the found-nothing read is told only at the next check, the failed one never.
#[tokio::test]
async fn a_label_list_reads_end_is_told_whatever_it_found() {
    let w = Whole::open_own("e2-lva-4-label").await;
    let _refusing = StandIns::set(Arc::new(|_: &Asked| None)).await;
    let cat = w.served.catalogue().clone();
    let nothing = cat.label_for("Leaving Records").unwrap();
    let failing = cat.label_for("Warp").unwrap();
    w.served.refresh(crate::run::job::Builder::Job(crate::run::job::Job::for_tests())).unwrap();
    let mut told = w.served.subscribe_labels();
    let cases: [(&str, i64, Arc<dyn LabelList>); 2] = [("found nothing", nothing, Arc::new(KnowsNoLabel)), ("failed", failing, Arc::new(LabelsOutOfReach))];
    for (case, label, source) in cases {
        let sources = [source];
        assert!(cratarr_records::app::labels::page_told(&w.served, label, None, &sources, cratarr_outside::app::outside::By::for_tests()).await.unwrap().expect("the label").looking, "{case}: its read begun");
        let mut ended = false;
        for _ in 0..500 {
            if !cratarr_records::app::labels::page_told(&w.served, label, None, &sources, cratarr_outside::app::outside::By::for_tests()).await.unwrap().expect("the label").looking {
                ended = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(ended, "{case}: its read ended");
        assert!(told_within(&mut told, &format!("la-{label}")).await, "{case}: la-{label} told at its read's end");
    }
}
