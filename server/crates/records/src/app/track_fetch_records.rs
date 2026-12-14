//! `track_fetch`'s release, in records: a release by its MusicBrainz id, as MusicBrainz lists its tracks, which records'
//! references read. It asks through Discover's client, so it sits beside it. `track_fetch` re-exports it.

use std::path::PathBuf;

use anyhow::Result;
use serde::Serialize;
use serde_json::Value;


/// The file that holds a release's track.
#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq)]
pub struct Have {
    pub source: String,
    pub id: String,
}

/// One of the release's tracks, as the page lists them.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseTrack {
    pub disc: u32,
    pub position: u32,
    pub title: String,
    pub artist: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length_ms: Option<i64>,
    pub recording: String,
    pub have: Option<Have>,
    #[serde(skip)]
    pub track_id: String,
    #[serde(skip)]
    pub artist_id: Option<String>,
    #[serde(skip)]
    pub path: Option<PathBuf>,
    /// The release groups of the record it is fetched for (SKR1.4): the twin rule's second route; empty where none is known.
    #[serde(skip)]
    pub groups: Vec<String>,
    /// Whether its recording has fingerprints at AcoustID, as its request keeps it (SKR1.5).
    #[serde(skip)]
    pub prints: PrintsKnown,
}

/// Whether a requested recording has fingerprints at AcoustID (`track/list_by_mbid`, SKR1.5), as its request keeps it: unknown until
/// asked, asked at most once. A track's clones share it, so what the gate learns reaches the request that keeps it.
#[derive(Debug, Clone, Default)]
pub struct PrintsKnown(std::sync::Arc<std::sync::Mutex<Option<bool>>>);

impl PrintsKnown {
    /// As kept: known or not.
    pub fn of(known: Option<bool>) -> Self {
        PrintsKnown(std::sync::Arc::new(std::sync::Mutex::new(known)))
    }

    pub fn get(&self) -> Option<bool> {
        *self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn set(&self, has: bool) {
        *self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(has);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseView {
    pub release: String,
    pub title: String,
    pub artist: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<u32>,
    pub tracks: Vec<ReleaseTrack>,
    /// Its pages elsewhere as MusicBrainz links them (`url-rels`, F14.5): its Bandcamp page among them.
    #[serde(skip)]
    pub links: Vec<String>,
    /// Every credit its answer gives (CRED.5 (b), T-CRED-8, T-CRED-12: the works pass's one question, its credits kept for any
    /// opener), as the credits store keeps them.
    #[serde(skip)]
    pub credits: Vec<cratarr_store::catalogue::credits::CreditRow>,
    /// What matching reads of it besides (CU15's door, `references_door::About`): its first artist credit's id, its first medium's
    /// format, its release group.
    #[serde(skip)]
    pub artist_id: Option<String>,
    /// Its artist credit's artists by their MusicBrainz ids, each with their name there, in order, Various Artists none (SCENARIOS-CI
    /// CI.4: a read credits a record not had by them, `musicbrainz_more`).
    #[serde(skip)]
    pub credit: Vec<(String, String)>,
    #[serde(skip)]
    pub format: String,
    #[serde(skip)]
    pub group: Option<String>,
    /// Its labels (`label-info`, RLB.1: a record not had's open's job ties them), each by its MusicBrainz id.
    #[serde(skip)]
    pub labels: Vec<super::discogs::MbLabel>,
}

/// A release's tracks as MusicBrainz gives them (with its recordings and artist credits).
pub fn release_of(v: &Value) -> ReleaseView {
    let credit = |c: &Value| -> (String, Option<String>) {
        let parts = c.as_array().cloned().unwrap_or_default();
        let name = parts.iter().map(|p| format!("{}{}", p["name"].as_str().unwrap_or_default(), p["joinphrase"].as_str().unwrap_or_default())).collect::<String>();
        (name.trim().to_string(), parts.first().and_then(|p| p["artist"]["id"].as_str()).map(str::to_string))
    };
    let groups: Vec<String> = v["release-group"]["id"].as_str().map(str::to_string).into_iter().collect();
    let mut tracks = Vec::new();
    for (d, m) in v["media"].as_array().into_iter().flatten().enumerate() {
        let disc = m["position"].as_u64().map_or(d as u32 + 1, |p| p as u32);
        for (i, t) in m["tracks"].as_array().into_iter().flatten().enumerate() {
            let (artist, artist_id) = credit(&t["artist-credit"]);
            tracks.push(ReleaseTrack {
                disc,
                position: t["position"].as_u64().map_or(i as u32 + 1, |p| p as u32),
                title: t["title"].as_str().unwrap_or_default().to_string(),
                artist,
                length_ms: t["length"].as_i64().or_else(|| t["recording"]["length"].as_i64()),
                recording: t["recording"]["id"].as_str().unwrap_or_default().to_string(),
                have: None,
                track_id: t["id"].as_str().unwrap_or_default().to_string(),
                artist_id,
                path: None,
                groups: groups.clone(),
                prints: PrintsKnown::default(),
            });
        }
    }
    let (artist, artist_id) = credit(&v["artist-credit"]);
    ReleaseView {
        release: v["id"].as_str().unwrap_or_default().to_string(),
        title: v["title"].as_str().unwrap_or_default().to_string(),
        artist,
        artist_id,
        credit: v["artist-credit"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| Some((p["artist"]["id"].as_str()?.trim().to_ascii_lowercase(), p["artist"]["name"].as_str()?.trim().to_string())))
            .filter(|(id, name)| !id.is_empty() && !name.is_empty() && id != super::discover::VARIOUS_ARTISTS)
            .collect(),
        format: v["media"][0]["format"].as_str().unwrap_or_default().to_string(),
        group: v["release-group"]["id"].as_str().map(str::to_string),
        year: v["date"].as_str().and_then(|d| d.get(..4)).and_then(|y| y.parse().ok()),
        tracks,
        links: v["relations"].as_array().into_iter().flatten().filter_map(|r| r["url"]["resource"].as_str().map(str::to_string)).collect(),
        credits: super::works::release_credits(v),
        labels: super::discogs::mb_labels_of(v),
    }
}

/// A release by its MusicBrainz id, as MusicBrainz lists its tracks (none held: a record not in the library yet), with its release
/// group. Asked at MusicBrainz's web service (`discover::mb_ws`, the tests' fake).
pub async fn release_by_id(id: &str, by: cratarr_outside::app::outside::By) -> Result<ReleaseView> {
    // T-CRED-12: the works pass's one question, its relationships with it, so its credits are kept; never a second question.
    let v: Value = cratarr_outside::app::musicbrainz::get(format!("{}/release/{id}?inc={}&fmt=json", super::discover::mb_ws(&by), super::works::INC), by)
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(release_of(&v))
}
