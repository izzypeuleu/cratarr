//! Health's finding as every check makes it (decision 0063), below the areas whose checks make them (moved from `app::health`,
//! which keeps their names): how much it asks, where it is dealt with, what it is about, one by one; a finding's row, by its key.

use serde::Serialize;

use super::health_base::name_of;

use cratarr_domain::issues::Level;

/// Where a finding is dealt with: a page, and the switch to turn on there (the Library's `upgrades`). `connections`: Settings'
/// Connections list itself, where the switches of every service are (G9: background reading).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "HealthOpen"))]
#[cfg_attr(test, ts(export))]
pub struct Open {
    pub page: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub switch: Option<&'static str>,
    /// The thing on that page it opens (a connection in Settings: `musicbrainz`, `discogs`, `lastfm`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub thing: Option<&'static str>,
}

/// What a check finds.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "HealthFinding"))]
#[cfg_attr(test, ts(export))]
pub struct Finding {
    pub domain: &'static str,
    /// Stable while the same thing is found (its first sight is kept by it).
    pub key: String,
    /// A short name for it, a noun phrase in title case (0.9.6, the owner: the panel's breadcrumb): "Missing covers".
    pub name: String,
    pub title: String,
    /// Health's row, in two parts (0.13, the owner): what it is about and how it is, read "{thing} · {count} {state}"
    /// ("Covers · 3 missing"). `None` where no such pair fits; the page falls back on the name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub thing: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub detail: Option<String>,
    pub count: u64,
    /// Of how many, where it is a share (AudioMuse's tracks heard).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub of: Option<u64>,
    pub level: Level,
    /// When it was first found (epoch s).
    pub since: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub open: Option<Open>,
    /// What it is about, one by one (the owner, 2026-10-23: "more deeper information"): the albums waiting, the
    /// playlists and their missing tracks, the pages that answered slowly; each item opens where it is, when it is a
    /// thing of its own.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<Vec<Item>>", optional))]
    pub items: Vec<Item>,
}

/// One thing a finding is about.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "HealthItem"))]
#[cfg_attr(test, ts(export))]
pub struct Item {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub line: Option<String>,
    /// An album it opens: (server, album id); its cover shows.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub album: Option<(String, String)>,
    /// That record's type, as the Library list serves it (GOTO.S1): its Go to names it (F31.1).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub album_type: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<Vec<String>>", optional))]
    pub album_secondary: Vec<String>,
    /// A playlist it opens (on its Repair tab).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub playlist: Option<String>,
    /// The files it is about, by name (a folder's tracks AudioMuse has not heard), at most `FILES`: its own page lists
    /// them (the owner, 2026-10-24: the third level).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<Vec<String>>", optional))]
    pub files: Vec<String>,
    /// An album's missing tracks (0.9.7, `library:incomplete`): "06 · Title", "Disc 2 · 03 · Title".
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<Vec<String>>", optional))]
    pub missing: Vec<String>,
    /// Its release group, for "Ask for the full album" (a request, as Discover's Want), and the request already out.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub release_group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub request: Option<super::requests_base::Mark>,
    /// The track it is about (0.9.14, `files:short-*`): its song id, for replacing it on its own (the album's single
    /// track replacement).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub track: Option<String>,
    /// Since when it stands so (epoch s, `library:missing`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub since: Option<i64>,
    /// The catalogue folder it is about, by its id for life as text (CU17, R16: `library:held`): what "They are gone" names.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub folder: Option<String>,
    /// A stuck change's token (SE1b, `changes:stuck`): Try again.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub retry: Option<String>,
    /// Its token where it may be dropped (still being taken on, not dropped already): Drop.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub drop: Option<String>,
    /// The sources the words store asked about its record, as kept (`library:genre`, RI.4 (b): its sheet says each answered with no
    /// words, or not answered).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<Vec<Asked>>", optional))]
    pub asked: Vec<Asked>,
    /// The artists it is about, each (`ar-<n>`, name), the one kept by default first (`library:artists-alike`, class 1 of the
    /// 0.19.1 artist audit: names that fold alike, perhaps one artist): Keep one joins the others into it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<Vec<(String, String)>>", optional))]
    pub artists: Vec<(String, String)>,
    /// A Want whose copy arrived short (K7, `requests:short`): its request's id, for Accept as delivered.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub accept: Option<String>,
}

/// A source asked about a record's words, as kept: whether it answered (`words_asked.ok`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "test-utils"), ts(rename = "IssueAsked"))]
pub struct Asked {
    pub source: String,
    pub answered: bool,
}

/// One subject of an issue as the issue's own read pages it (RI.3): a record, a track, a file, a folder, as Health's item has it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
pub struct IssueSubject {
    pub title: String,
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub line: Option<String>,
    /// The record it opens: (server, album id).
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub album: Option<(String, String)>,
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub album_type: Option<String>,
    pub album_secondary: Vec<String>,
    pub files: Vec<String>,
    pub missing: Vec<String>,
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub release_group: Option<String>,
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub request: Option<super::requests_base::Mark>,
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub track: Option<String>,
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub since: Option<i64>,
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub folder: Option<String>,
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub retry: Option<String>,
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub drop: Option<String>,
    pub asked: Vec<Asked>,
}

impl From<Item> for IssueSubject {
    fn from(i: Item) -> Self {
        IssueSubject {
            title: i.title,
            line: i.line,
            album: i.album,
            album_type: i.album_type,
            album_secondary: i.album_secondary,
            files: i.files,
            missing: i.missing,
            release_group: i.release_group,
            request: i.request,
            track: i.track,
            since: i.since,
            folder: i.folder,
            retry: i.retry,
            drop: i.drop,
            asked: i.asked,
        }
    }
}

/// An issue's own read (RI.3, T-HS01-6: `GET /api/health/issues/{key}`): every subject the check found, a page of them at a time, the
/// report's cut never applying. `count` is the finding's whole count; `matched`, how many its search (`q`) leaves; `items`, the page
/// from `offset`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct IssuePage {
    pub key: String,
    pub count: u64,
    pub matched: u64,
    pub offset: u64,
    pub items: Vec<IssueSubject>,
}

/// At most this many items a finding lists. Its check finds them all, the report keeps the first: a record's own are
/// looked for among all (`record_health`).
pub const ITEMS: usize = 100;

/// A finding as a check makes it; its time is set by the report.
pub fn finding(domain: &'static str, key: impl Into<String>, level: Level, count: u64, title: impl Into<String>) -> Finding {
    let key = key.into();
    let (thing, state) = label_of(&key).map_or((None, None), |(t, s)| (Some(t.to_string()), Some(s.to_string())));
    Finding { domain, name: name_of(&key).into(), key, title: title.into(), thing, state, detail: None, count, of: None, level, since: 0, open: None, items: Vec::new() }
}

/// A finding's row, by its key: what it is about (a plural noun, Records where it counts records) and how it is (the
/// owner's table, 2026-11-01). An unreachable server's thing is its own name, set where it is found.
pub fn label_of(key: &str) -> Option<(&'static str, &'static str)> {
    Some(match key {
        "library:cover" => ("Covers", "missing"),
        "library:year" => ("Years", "missing"),
        "library:genre" => ("Genres", "missing"),
        "library:album-artist" => ("Album artists", "missing"),
        "library:track-numbers" => ("Track numbers", "off"),
        "library:discs" => ("Disc numbers", "off"),
        "library:incomplete" => ("Tracks", "missing"),
        "library:references" => ("References", "missing"),
        "library:missing" => ("Music", "missing"),
        "library:held" => ("Libraries", "held"),
        "library:compaction" => ("Catalogue", "not compacted"),
        "library:facts-failing" => ("Crate facts", "failing"),
        "changes:stuck" => ("Changes", "stuck"),
        "library:rules" => ("Names", "set by a rule"),
        "files:broken" => ("Files", "unreadable"),
        "files:cut-short" => ("Files", "cut off"),
        "files:damaged_tag" => ("Tags", "damaged"),
        "files:no_tags" => ("Tags", "missing"),
        "files:no_length" => ("Lengths", "missing"),
        "files:length-misread" => ("Lengths", "read wrong"),
        "files:length-guessed" => ("Lengths", "guessed"),
        "files:sound-breaks" => ("Sound", "breaking off"),
        "incoming:upgrades" => ("Replacements", "better"),
        "incoming:duplicates" => ("Duplicates", "found"),
        "incoming:failed" => ("Conversions", "failed"),
        "incoming:arrived" => ("Records", "arrived"),
        "incoming:conversions-set-aside" => ("Conversion queue", "set aside"),
        "incoming:conversions-frozen" => ("Conversion queue", "not kept"),
        "requests:fetcher-down" => ("Fetchers", "down"),
        "playlists:missing" => ("Playlist tracks", "missing"),
        "analysis:audiomuse" => ("AudioMuse", "to do"),
        "sign-in:refused" => ("Sign-ins", "refused"),
        "sign-in:throttled" => ("Sign-ins", "throttled"),
        "server:runaway" => ("Clients", "running away"),
        "server:slow" => ("Responses", "slow"),
        "server:settings-file" => ("Settings file", "unreadable"),
        "server:short-of-space" => ("Disk space", "short"),
        "servers:lidarr" => ("Lidarr", "unreachable"),
        "servers:lidarr-refused" => ("Lidarr", "refusing"),
        "requests:nothing-fetches" => ("Wants", "nothing fetches"),
        "library:ids-lost" => ("Track ids", "lost"),
        "library:artist-ids" => ("Artist ids", "to settle"),
        "library:artists-alike" => ("Artists", "perhaps one"),
        "requests:waiting" => ("Requests", "waiting"),
        "requests:soulseek-set-aside" => ("Soulseek queue", "set aside"),
        "requests:bulk-set-aside" => ("Bulk queue", "set aside"),
        "requests:soulseek-frozen" => ("Soulseek queue", "not kept"),
        "words:genre" => ("Genres", "differ in the files"),
        "words:style" => ("Styles", "differ in the files"),
        "words:mood" => ("Moods", "differ in the files"),
        "words:tag" => ("Tags", "differ in the files"),
        k if k.starts_with("servers:") => ("Server", "unreachable"),
        // A player's own (the owner, 2026-11-01: "The player as the thing"): named where it is found.
        k if k.starts_with("players:held:") => ("Player", "play held"),
        k if k.starts_with("players:away:") => ("Player", "silent"),
        k if k.starts_with("players:stuck:") => ("Player", "stopped on an expired link"),
        k if k.ends_with(":check") => ("Checks", "failed"),
        _ => return None,
    })
}

pub fn n(count: u64, one: &str, many: &str) -> String {
    format!("{} {}", thousands(count), if count == 1 { one } else { many })
}

/// A count with its thousands apart, as the page shows numbers ("22,729").
pub fn thousands(count: u64) -> String {
    let digits = count.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}
