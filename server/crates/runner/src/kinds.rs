//! The job kinds the runner knows (C.8's carriers): what each is called where it has no step yet, whether a restart lets it go on
//! from its own checkpoints, and the decoding work it does, where it does one (its room is that work's own measured peak, the domain's
//! `pace::peak`, against the container's own count: OQ-RN-1, settled by SCENARIOS-AN1 AN1.1; no budget of declared peaks). A kind not
//! listed is a person's long work with no checkpoints, decoding nothing.

use cratarr_domain::pace::Work;

/// A kind's facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    /// Its name, or the first part of it (`covers:<album>`, `renumber:<album>`).
    pub kind: &'static str,
    /// What Activity calls it before its first step.
    pub named: &'static str,
    /// A restart lets it go on from its own checkpoints (its rows, its own reading of what it did): the old job ends cancelled
    /// and a new one begins, rather than failing with "It stopped before it was done.".
    pub resumes: bool,
    /// The decoding work it does, where it does one: `memwatch::room_of` its own peak is its last check.
    pub work: Option<Work>,
}

const fn k(kind: &'static str, named: &'static str, resumes: bool, work: Option<Work>) -> Kind {
    Kind { kind, named, resumes, work }
}

/// Every kind.
pub const KINDS: [Kind; 48] = [
    k("import:lastfm", "Reading scrobbles", false, None),
    k("import:listenbrainz", "Reading listens", false, None),
    k("import:file", "Reading the file", false, None),
    k("covers", "Looking for covers", false, None),
    // SCENARIOS-S3.1: the crate facts (and the one similarity's library over them) built behind the requests, one at a time.
    k("crate:facts", "Building the crate facts", false, None),
    // COU.21: Change cover's run (`cover:<album>`), the picture fetched and kept on the one path.
    k("cover", "Changing the cover", false, None),
    k("discover", "Looking for music", false, None),
    k("copy", "Copying", false, None),
    k("replace", "Replacing", false, None),
    k("intake", "Hearing", false, Some(Work::Check)),
    k("matching", "Matching", false, None),
    k("renumber", "Renumbering", false, None),
    k("analysis", "Analysis", true, Some(Work::Analysis)),
    // The 0.19 foundation: files marked for the analysis pass to work out again (it decodes nothing itself).
    k("analyse-again", "Analysing again", false, None),
    k("soulseek:check", "Checking", true, Some(Work::Check)),
    k("soulseek:place", "Placing", true, None),
    k("discogs:type", "Typing records", true, None),
    k("references:lists", "Reading MusicBrainz lists", true, None),
    // RV12: a record's read at its open (its sources' lists and what they say besides).
    k("record:read", "Reading the record", false, None),
    // NAMES.14 (b): an artist's name read at its open (MusicBrainz's record of its id).
    k("artist:name", "Reading the artist", false, None),
    // LK.D3, LK.D4, ENT.14 (3a-4): an artist's reads at its open, one job an artist: its name, its facts, its lists, what is due.
    k("artist:reads", "Reading the artist", false, None),
    // LK.P1 (3a-4): an artist opened by a MusicBrainz id, where MusicBrainz's answer decides who they are: one job an id.
    k("artist:open", "Opening the artist", false, None),
    // LK.D5 (3a-4): Around's group made and the next looked up ahead, at Discover's open or Around's Refresh; a new artist's albums.
    k("around", "Looking around your artists", false, None),
    k("discover:albums", "Reading their albums", false, None),
    // LK.D8 (3a-4): a typed search, one job a query, whoever asks.
    k("search", "Searching", false, None),
    k("decode", "Decoding", false, Some(Work::Check)),
    // LK.E1: Spotify's look (a schedule) and an account's Sync, its lists read and MusicBrainz asked about them.
    k("spotify", "Reading Spotify", false, None),
    // LK.E1: Spotify's look, a schedule (RN2.1: a schedule's kind is known by its whole name).
    k("spotify:look", "Reading Spotify", true, None),
    // LK.B4: Soulseek's round, a schedule: the next record searched.
    k("soulseek:round", "Searching Soulseek", true, None),
    // CRED.11 (g): the one scheduled Discogs job, its records read by their due markers (its own checkpoints).
    k("discogs:records", "Reading Discogs", true, None),
    // RN2.1: the repeating loops moved onto the runner, each a schedule of its own kind; each resumes, its next round reading what is
    // due again, so a round a stop cut off ends quietly.
    // Who is still in the directory's group (decision 0051), hourly.
    k("directory", "Reading the directory", true, None),
    // The servers' Music libraries' albums read again, a minute after an album action.
    k("collection", "Reading the servers' albums", true, None),
    // The next tracks' signals worked out before they play (decision 0046, amended).
    k("look-ahead", "Looking ahead", true, Some(Work::Signals)),
    // The library's words: MusicBrainz, Last.fm and the albums missing tracks, a batch a round.
    k("harvest", "Reading the library's words", true, None),
    // A player carried on with an album moved while it played, once its server knows the moved files.
    k("carry-on", "Carrying on", true, None),
    // The bulk queue's worker: each track due searched or fetched.
    k("bulk", "Fetching tracks", true, None),
    // The players' leases: one gone quiet goes offline and leaves its group.
    k("players", "Watching the players", true, None),
    // The library artists' facts and photos from TheAudioDB, one at a time.
    k("artists", "Reading artists", true, None),
    // MusicBrainz' pass: the lists 0.17's step left, the original years and types, then the works.
    k("musicbrainz", "Reading MusicBrainz", true, None),
    // The requests' round (X1): what is out handed over, what arrived stops the other fetcher.
    k("requests", "Looking at the requests", true, None),
    // Records not had that nothing keeps, forgotten; the library artists' lists read again (RT01).
    k("retention", "Tidying records not had", true, None),
    // Soulseek's downloads followed, each until it ends (SK1).
    k("soulseek:follow", "Following downloads", true, None),
    // What offline writes keep, forgotten after its 30 days (decision 0087).
    k("offline", "Forgetting old offline writes", true, None),
    // A Last.fm key refused its reads, asked again once a day (SCENARIOS-LF LF.4).
    k("lastfm:pro", "Asking Last.fm again", true, None),
    // The tracks a work names, worked out from the classical index (decision 0110).
    k("work-titles", "Naming movements", true, None),
    // The background pass that keeps Cratarr in step with the sources and the library (`App::sync`).
    k("sync", "Keeping in step", true, None),
    // RN2.2: a subject's own reads, begun by its event (an arrival, an open, a reference newly kept), one job a subject.
    k("record:reads", "Reading the record's sources", false, None),
    // SE1b: the steps of changes that cross a boundary, taken on as they come due (`Commands::resume`); each step is done once.
    k("changes:steps", "Finishing changes", true, None),
];

/// Whether `kind` is one the runner knows by its whole name (a schedule's kind must be: RN2.1's "a schedule without a kind").
pub fn known(kind: &str) -> bool {
    KINDS.iter().any(|k| k.kind == kind)
}

/// A kind's facts, by its name or its first part; a person's work with nothing declared where it is none of these.
pub fn of(kind: &str) -> Kind {
    let head = kind.split(':').next().unwrap_or(kind);
    KINDS
        .iter()
        .find(|k| k.kind == kind)
        .or_else(|| KINDS.iter().find(|k| k.kind == head))
        .copied()
        .unwrap_or(Kind { kind: "", named: "Working", resumes: false, work: None })
}

/// What Activity calls a job before its first step.
pub fn named(kind: &str) -> String {
    of(kind).named.to_string()
}

#[cfg(test)]
mod tests {
    /// COU.21's Change cover runs as `cover:<album>`: Activity names it before its first step, never "Working"; the covers look keeps
    /// its own name.
    #[test]
    fn a_cover_job_is_named_before_its_first_step() {
        assert_eq!(super::named("cover:al-12"), "Changing the cover");
        assert_eq!(super::named("covers:al-12"), "Looking for covers");
    }
}
