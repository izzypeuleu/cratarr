//! The outside sources behind one gate (SCENARIOS-S3 OS1; the outside sources' specification SRC-1 to SRC-3). Every question to an
//! outside source goes through [`ask`]: refused while its source is switched off (SRC-3), refused while background reading is paused
//! when the background asks (Y7), in its source's turn where it has one (SRC-2, TN), sent through `reach::Sent` (Health's note of
//! whether it answered), and its answer heard by the turn (a limit answer holds every asker, TN.1; unreachable in a row holds it,
//! RN2.4). So no question goes without them, whatever its caller remembers (0.18.9's AcoustID checks went on through a pause). A
//! source with its own reading of an answer asks through [`ask_with`] (Discogs' limits in its headers) or [`begin`] and [`sent`]
//! (AcoustID's code 14 and Bandcamp's bot check, in their bodies); an image goes through [`picture`], a stream played through
//! [`stream`]. A source scan pins that nothing else sends a question out (`tests/outside_gate.rs`, OS3).
//!
//! Every way through takes who asks, [`By`] (OS2, SRC-1: a lookup is a job): a job's work, which holds the runner's `Job`, or a
//! request that still asks before it answers, which holds a listed [`Page`] (made only where `tests/outside_gate.rs` lists it, each
//! with its reason, until it moves to a job). A request's code has neither (their fields are private, `Page::listed` pinned by
//! the scan), so it can't ask a source.
//!
//! The LAN's servers (Jellyfin, Lidarr, a Subsonic server, Kodi, Play On, slskd) are no outside sources: their own lanes.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use anyhow::Result;

use cratarr_core::run::job::Job;

use cratarr_store::app::reach::{self, Purpose, Sent};
use cratarr_store::app::switches;
use super::turn::{Asking, Paused, Turn};

/// An outside source Cratarr asks, by the connection `reach` notes it as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    MusicBrainz,
    Discogs,
    AcoustId,
    Bandcamp,
    /// Last.fm with the server's key (Discover's reads, an artist's tags): its switch holds it.
    LastFm,
    /// Last.fm with a person's own key and sign-in (scrobbles, "now playing", their history's import): Last.fm's turn, never its
    /// switch, which is the server's key's (the owner 2026-12-04: a person's scrobbles go on with it off).
    LastFmAccount,
    /// ListenBrainz with no one's account (Discover's and an artist's similar artists): its switch holds it.
    ListenBrainz,
    /// ListenBrainz with a person's own token (their scrobbles, their history's import): ListenBrainz's turn, never its switch
    /// (EQ1, the owner 2026-12-04: a switch stops the server's own asking).
    ListenBrainzAccount,
    /// Wikidata and Wikimedia Commons (an artist's picture and facts).
    Wikimedia,
    CoverArtArchive,
    TheAudioDb,
    Spotify,
    /// Deezer (the owner, 2026-12-20): an album's thirty seconds, played from a Discover card before it is asked for. Asked only
    /// while someone waits, so no switch of the server's own (as Spotify's).
    Deezer,
}

impl Source {
    /// Every outside source.
    pub const ALL: [Source; 13] = [
        Source::MusicBrainz,
        Source::Discogs,
        Source::AcoustId,
        Source::Bandcamp,
        Source::LastFm,
        Source::LastFmAccount,
        Source::ListenBrainz,
        Source::ListenBrainzAccount,
        Source::Wikimedia,
        Source::CoverArtArchive,
        Source::TheAudioDb,
        Source::Spotify,
        Source::Deezer,
    ];

    /// Its connection's name, as `reach` notes it and Health says it.
    pub fn name(self) -> &'static str {
        match self {
            Source::MusicBrainz => "musicbrainz",
            Source::Discogs => "discogs",
            Source::AcoustId => "acoustid",
            Source::Bandcamp => "bandcamp",
            Source::LastFm | Source::LastFmAccount => "lastfm",
            Source::ListenBrainz | Source::ListenBrainzAccount => "listenbrainz",
            Source::Wikimedia => "wikimedia",
            Source::CoverArtArchive => "coverartarchive",
            Source::TheAudioDb => "theaudiodb",
            Source::Spotify => "spotify",
            Source::Deezer => "deezer",
        }
    }

    /// A person's own account's half of a source (EQ1): asked in its source's turn, never held by its switch, and not listed apart
    /// in Settings, where its source's row stands for both.
    pub fn is_account(self) -> bool {
        matches!(self, Source::LastFmAccount | Source::ListenBrainzAccount)
    }

    /// Its service, its row in [`SERVICES`] (OS4).
    pub fn service(self) -> &'static Service {
        &SERVICES.rows[self as usize]
    }

    fn label(self) -> &'static str {
        cratarr_store::app::reach::label(self.name())
    }
}

/// A service: a source written down once (OS4, SRC-2, O5): its switch, its turn's policy and its client's, what the gate reads for
/// every question to it, and Settings' Sources section for what it shows. Configuration only: each App's turn and kept client of it
/// are its [`Outside`]'s.
pub struct Service {
    pub source: Source,
    /// The switch an administrator turns it off with (SRC-3), where it has one.
    pub switch: Option<&'static str>,
    /// Its turn's policy (`turn::Policy`: how far apart, how long its limit answer holds); rows of one policy share one turn (a
    /// person's own Last.fm and ListenBrainz with the server's).
    pub policy: super::turn::Policy,
    /// How long a question waits out its turn's hold before it is told until when instead (OQ-T1 (a)); none where a job waits a
    /// hold out. A page's never waits past PATIENCE, whatever this says (TN.13, [`begin`]).
    pub patience: Option<Duration>,
    /// Its client's purpose and timeout (O5): every question to it asked with its App's kept client ([`ask`] hands it to who makes
    /// the question).
    client: Client,
}

/// A client's purpose (`reach::client`: its hosts) and timeout.
#[derive(Debug, Clone, Copy)]
pub struct Client {
    purpose: Purpose,
    timeout: Duration,
}

impl Client {
    const fn new(purpose: Purpose, timeout_secs: u64) -> Self {
        Self { purpose, timeout: Duration::from_secs(timeout_secs) }
    }
}

/// A service's client, kept (O5): its purpose's hosts (`reach::client`) and its timeout, built at its first question and every
/// later one's, so its connections are reused. Held only by an App's [`Outside`]: never a client in a module's own static, or one
/// built per question (`tests/outside_gate.rs`' `CLIENTS` lists where one still is).
struct Kept {
    purpose: Purpose,
    timeout: Duration,
    client: OnceLock<reqwest::Client>,
}

impl Kept {
    fn of(c: Client) -> Self {
        Self { purpose: c.purpose, timeout: c.timeout, client: OnceLock::new() }
    }

    /// The client, built at the first ask; a build that fails (its TLS refused to start) is the question's error, tried again at
    /// the next.
    fn get(&self) -> Result<&reqwest::Client> {
        if let Some(c) = self.client.get() {
            return Ok(c);
        }
        let b = reach::client(self.purpose).timeout(self.timeout);
        // Tests: no idle connection kept. A kept client outlives each `#[tokio::test]`'s runtime, and a connection pooled in a
        // runtime since ended fails the next test's first question; production keeps its pool. And plain http let through: the
        // tests' servers on this machine that a fake App does not yet stand for, which a client built per question let through before.
        #[cfg(any(test, feature = "test-utils"))]
        let b = b.pool_max_idle_per_host(0).https_only(false);
        let c = b.build()?;
        Ok(self.client.get_or_init(|| c))
    }
}

/// Every service, in [`Source::ALL`]'s order (OS4); every one has its turn's policy (PC4) and its client's (O5). Beside them the
/// pictures' clients ([`picture`]). Configuration: no turn or client is held here.
pub static SERVICES: Services = Services {
    rows: [
    Service {
        source: Source::MusicBrainz,
        switch: Some(switches::MUSICBRAINZ),
        policy: super::turn::MUSICBRAINZ,
        patience: Some(super::musicbrainz::PATIENCE),
        client: Client::new(Purpose::Metadata, 20),
    },
    Service { source: Source::Discogs, switch: Some(switches::DISCOGS), policy: super::turn::DISCOGS, patience: None, client: Client::new(Purpose::Metadata, 30) },
    Service { source: Source::AcoustId, switch: Some(switches::ACOUSTID), policy: super::turn::ACOUSTID, patience: None, client: Client::new(Purpose::Metadata, 30) },
    Service {
        source: Source::Bandcamp,
        switch: Some(switches::BANDCAMP),
        policy: super::turn::BANDCAMP,
        patience: Some(super::musicbrainz::PATIENCE),
        client: Client::new(Purpose::BandcampPages, 20),
    },
    Service { source: Source::LastFm, switch: Some(switches::LASTFM), policy: super::turn::LASTFM, patience: None, client: Client::new(Purpose::Metadata, 30) },
    Service { source: Source::LastFmAccount, switch: None, policy: super::turn::LASTFM, patience: None, client: Client::new(Purpose::Metadata, 30) },
    Service {
        source: Source::ListenBrainz,
        switch: Some(switches::LISTENBRAINZ),
        policy: super::turn::LISTENBRAINZ,
        patience: Some(PATIENCE),
        client: Client::new(Purpose::Metadata, 30),
    },
    Service { source: Source::ListenBrainzAccount, switch: None, policy: super::turn::LISTENBRAINZ, patience: Some(PATIENCE), client: Client::new(Purpose::Metadata, 30) },
    Service { source: Source::Wikimedia, switch: Some(switches::WIKIMEDIA), policy: super::turn::WIKIMEDIA, patience: Some(PATIENCE), client: Client::new(Purpose::Metadata, 30) },
    Service {
        source: Source::CoverArtArchive,
        switch: Some(switches::COVERARTARCHIVE),
        policy: super::turn::COVERARTARCHIVE,
        patience: Some(PATIENCE),
        client: Client::new(Purpose::Metadata, 30),
    },
    Service {
        source: Source::TheAudioDb,
        switch: Some(switches::THEAUDIODB),
        policy: super::turn::THEAUDIODB,
        patience: Some(PATIENCE),
        client: Client::new(Purpose::Metadata, 30),
    },
    Service { source: Source::Spotify, switch: None, policy: super::turn::SPOTIFY, patience: Some(PATIENCE), client: Client::new(Purpose::Metadata, 30) },
    Service { source: Source::Deezer, switch: None, policy: super::turn::DEEZER, patience: Some(PATIENCE), client: Client::new(Purpose::Previews, 20) },
    ],
    covers: Client::new(Purpose::Covers, 30),
    photos: Client::new(Purpose::ArtistPhotos, 20),
};

/// The services' table (OS4, O5): a row a source, and the pictures' clients, which are no source's API.
pub struct Services {
    rows: [Service; 13],
    covers: Client,
    photos: Client,
}

impl Services {
    /// Every service's row, in [`Source::ALL`]'s order.
    pub fn iter(&self) -> std::slice::Iter<'_, Service> {
        self.rows.iter()
    }
}

/// The outside services of one App (SCENARIOS-S3 G4's seam): the transport every question to them goes out by, the network or the
/// App's fake. Built once where the App starts and held by its server (`Serve::outside`), carried to every question by who asks it
/// ([`By`]): never a process static, so two Apps in one process (two tests) never hold or count each other's questions.
pub struct Outside {
    transport: Transport,
    /// Its turns, one a policy, in the rows' order.
    turns: Vec<Turn>,
    /// Its kept clients, one a row, in the rows' order; and the pictures'.
    clients: Vec<Kept>,
    covers: Kept,
    photos: Kept,
    /// Where its Bandcamp reads keep each album page's count (CN4, `bandcamp_pages`): its server's catalogue, once it has one.
    pages: OnceLock<Arc<cratarr_store::catalogue::Catalogue>>,
    /// Tests: an App alone's own switches (`faked_alone`), the ones it holds off; none, the process's switches (`switches::is_on`).
    #[cfg(any(test, feature = "test-utils"))]
    own_switches: Option<Vec<&'static str>>,
}

/// How an App's questions go out.
enum Transport {
    /// The network, through `reach::Sent` (Health's note of whether each answered).
    Network,
    /// Tests: the App's fake, answering and counting each question (`fake::Fake`).
    #[cfg(any(test, feature = "test-utils"))]
    Fake(Arc<super::fake::Fake>),
}

impl Outside {
    /// An App's outside services, asked over the network.
    pub fn new() -> Arc<Outside> {
        Outside::with(Transport::Network)
    }

    /// Tests: an App's outside services answered by `fake`.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn faked(fake: Arc<super::fake::Fake>) -> Arc<Outside> {
        Outside::with(Transport::Fake(fake))
    }

    /// Tests: an App alone, answered by `fake`, with switches of its own: every one on but those in `off`, never the process's
    /// (another test may switch the process's off mid-run), so its test takes no lock on them.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn faked_alone(fake: Arc<super::fake::Fake>, off: &[&'static str]) -> Arc<Outside> {
        let mut alone = Outside::built(Transport::Fake(fake));
        alone.own_switches = Some(off.to_vec());
        Arc::new(alone)
    }

    /// Whether `switch` is on for this App's questions: its own switches where it holds them (`faked_alone`), else the process's.
    fn switched_on(&self, switch: &'static str) -> bool {
        self.own_switch(switch).unwrap_or_else(|| switches::is_on(switch))
    }

    /// Tests: `switch` as an App alone holds it; none for any other App.
    #[cfg(any(test, feature = "test-utils"))]
    fn own_switch(&self, switch: &'static str) -> Option<bool> {
        self.own_switches.as_ref().map(|off| !off.contains(&switch))
    }

    #[cfg(not(any(test, feature = "test-utils")))]
    fn own_switch(&self, _: &'static str) -> Option<bool> {
        None
    }

    /// Tests: the one the tests that have no App of their own share, asked over the network (so the process's stand-ins answer
    /// it), until each has its App's (G4's fakes moved onto `faked`).
    #[cfg(any(test, feature = "test-utils"))]
    pub fn for_tests() -> Arc<Outside> {
        static SHARED: OnceLock<Arc<Outside>> = OnceLock::new();
        SHARED.get_or_init(Outside::new).clone()
    }

    fn with(transport: Transport) -> Arc<Outside> {
        Arc::new(Outside::built(transport))
    }

    fn built(transport: Transport) -> Outside {
        let mut turns: Vec<Turn> = Vec::new();
        for row in SERVICES.iter() {
            if !turns.iter().any(|t| t.policy().name == row.policy.name) {
                turns.push(Turn::new(row.policy));
            }
        }
        let clients = SERVICES.iter().map(|row| Kept::of(row.client)).collect();
        Outside {
            transport,
            turns,
            clients,
            covers: Kept::of(SERVICES.covers),
            photos: Kept::of(SERVICES.photos),
            pages: OnceLock::new(),
            #[cfg(any(test, feature = "test-utils"))]
            own_switches: None,
        }
    }

    /// Its turns, each once (Health's rows, a start's kept holds).
    pub fn turns(&self) -> impl Iterator<Item = &Turn> {
        self.turns.iter()
    }

    /// Every turn's hold kept before a restart taken up first (`Turn::keep`, R4), from `journal`: at the start, before anything is
    /// asked.
    pub fn keep(&self, journal: &Arc<cratarr_store::journal::Journal>) {
        for turn in &self.turns {
            turn.keep(journal.clone());
        }
    }

    /// The catalogue its Bandcamp reads keep each album page's count in (CN4): its server's; the first given stays.
    pub fn keep_pages(&self, catalogue: &Arc<cratarr_store::catalogue::Catalogue>) {
        let _ = self.pages.set(catalogue.clone());
    }

    /// Where its Bandcamp reads keep each album page's count; none before its server has a catalogue.
    pub fn pages(&self) -> Option<&Arc<cratarr_store::catalogue::Catalogue>> {
        self.pages.get()
    }

    fn client(&self, source: Source) -> &Kept {
        &self.clients[source as usize]
    }

    /// Tests: its fake, where it has one.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn fake(&self) -> Option<&Arc<super::fake::Fake>> {
        match &self.transport {
            Transport::Fake(f) => Some(f),
            Transport::Network => None,
        }
    }

    /// `source`'s turn: its questions' pace and its holds, this App's.
    pub fn turn(&self, source: Source) -> &Turn {
        let name = source.service().policy.name;
        self.turns.iter().find(|t| t.policy().name == name).expect("a turn for every policy of the rows")
    }

    /// Tests: the timeout of the client a question to `url` goes by (its source's kept client, else the pictures'): what a fake's
    /// silenced source keeps to, as the network's would.
    #[cfg(any(test, feature = "test-utils"))]
    fn within(&self, url: &reqwest::Url) -> Duration {
        let name = reach::name_of(url);
        Source::ALL.iter().find(|s| Some(s.name()) == name).map_or(self.covers.timeout, |s| self.client(*s).timeout)
    }

    /// The question sent by its transport.
    async fn send(&self, req: reqwest::RequestBuilder) -> reqwest::Result<reqwest::Response> {
        match &self.transport {
            Transport::Network => Sent::sent(req).await,
            #[cfg(any(test, feature = "test-utils"))]
            Transport::Fake(f) => {
                let (_, req) = req.build_split();
                let req = req?;
                let within = self.within(req.url());
                f.answer_within(req, within).await
            }
        }
    }

}

/// The switch of the source named `name`, where it has one (EQ1): Settings' one way to turn a source on or off.
pub fn switch_of(name: &str) -> Option<&'static str> {
    SERVICES.iter().find(|p| !p.source.is_account() && p.source.name() == name).and_then(|p| p.switch)
}

/// A page's patience with a hold (OQ-T1 (a)), the five paced in PC4 too.
const PATIENCE: Duration = super::musicbrainz::PATIENCE;

/// Why a question is asked (SRC-3): for someone (what a person opened, played or asked for) or by the background (what Cratarr
/// reads on its own: lists, years, artist facts, Spotify's looks, a fetch's checks). Only the background's is held by the pause,
/// and it goes behind any other question waiting for its source's turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    ForSomeone,
    Background,
}

/// Who asks an outside source (OS2): a job's work, with why it asks, or a listed page; and its App's outside services, which its
/// questions go to (G4's seam).
#[derive(Clone)]
pub struct By {
    asker: Asker,
    outside: Arc<Outside>,
}

/// Who asks.
#[derive(Debug, Clone, Copy)]
enum Asker {
    /// A job's work (the runner's `Job`, `Running::job`, or `job::background`'s).
    Job(Job, Why),
    /// A request that asks before it answers, listed until it moves to a job.
    Page(Page),
}

impl std::fmt::Debug for By {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.asker.fmt(f)
    }
}

impl By {
    /// A job's work for someone: what a person opened, played or asked for, read in a job; asked of `outside`, its App's.
    pub fn job(outside: &Arc<Outside>, job: &Job) -> Self {
        By { asker: Asker::Job(*job, Why::ForSomeone), outside: outside.clone() }
    }

    /// A job's work of the background's own: held by the pause, behind any other question in its turn; asked of `outside`.
    pub fn background(outside: &Arc<Outside>, job: &Job) -> Self {
        By { asker: Asker::Job(*job, Why::Background), outside: outside.clone() }
    }

    /// Its App's outside services, which its questions go to.
    pub fn outside(&self) -> &Arc<Outside> {
        &self.outside
    }

    /// The same asker, its questions going to `outside`, its App's.
    pub fn of(self, outside: &Arc<Outside>) -> Self {
        By { outside: outside.clone(), ..self }
    }

    /// Why it asks: a page's is always for someone.
    pub fn why(&self) -> Why {
        match self.asker {
            Asker::Job(_, why) => why,
            Asker::Page(_) => Why::ForSomeone,
        }
    }

    /// Whether a page asks (a page is never held for minutes, TN.13).
    fn is_page(&self) -> bool {
        matches!(self.asker, Asker::Page(_))
    }

    /// A listed page's (`Page::listed`): only the files `tests/outside_gate.rs` lists call it, each with its reason.
    pub fn listed_page(outside: &Arc<Outside>) -> Self {
        By { asker: Asker::Page(Page::listed()), outside: outside.clone() }
    }

    /// Tests: a job's work for someone.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn for_tests() -> Self {
        By::job(&Outside::for_tests(), &Job::for_tests())
    }

    /// Tests: a job's work of the background's.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn background_for_tests() -> Self {
        By::background(&Outside::for_tests(), &Job::for_tests())
    }

    /// Tests with no App of their own: a job's work for someone, its questions answered and counted by `fake` (G4: the old fakes'
    /// place), in turns of its own.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn faked(fake: &Arc<super::fake::Fake>) -> Self {
        By::job(&Outside::faked(fake.clone()), &Job::for_tests())
    }

    /// Tests: a job's work for someone on an App alone (`Outside::faked_alone`): answered and counted by `fake`, in turns of its
    /// own, every switch its own and on, so its test takes no lock on the process's switches.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn faked_alone(fake: &Arc<super::fake::Fake>) -> Self {
        By::job(&Outside::faked_alone(fake.clone(), &[]), &Job::for_tests())
    }
}

/// A request that asks an outside source before it answers (OS2): made only where `tests/outside_gate.rs` lists it, each with its
/// reason, until it moves to a job (SRC-1). Copied freely by who holds one.
#[derive(Debug, Clone, Copy)]
pub struct Page {
    _only_listed: (),
}

impl Page {
    /// A listed page's: only the files `tests/outside_gate.rs` lists call it.
    #[doc(hidden)]
    pub fn listed() -> Self {
        Self { _only_listed: () }
    }
}

/// The question `make` makes with `source`'s kept client, asked through the gate in its turn (`Service::turn`, O5).
pub async fn ask(source: Source, by: By, make: impl FnOnce(&reqwest::Client) -> reqwest::RequestBuilder) -> Result<reqwest::Response> {
    let req = make(by.outside.client(source).get()?);
    let outside = by.outside.clone();
    ask_in(Some(outside.turn(source)), source, by, req).await
}

/// A picture through the gate: an image on the covers' and photos' hosts (`reach::Purpose`), not a question to a source's API.
/// Refused while paused when the background's, as [`ask`]; never a source's switch or turn, as before the gate (an image host is no
/// source's API: Bandcamp's covers are read with Bandcamp switched off, Discogs' images do not count against its API's limit).
/// `make` makes the question with the image's kept client (O5): a cover's (`Purpose::Covers`) or an artist's photo's
/// (`Purpose::ArtistPhotos`).
pub async fn picture(image: Image, by: By, make: impl FnOnce(&reqwest::Client) -> reqwest::RequestBuilder) -> Result<reqwest::Response> {
    if by.why() == Why::Background && switches::background_paused() {
        anyhow::bail!(switches::PAUSED);
    }
    let kept = match image {
        Image::Cover => &by.outside.covers,
        Image::Photo => &by.outside.photos,
    };
    Ok(by.outside.send(make(kept.get()?)).await?)
}

/// What a picture is (O5): its hosts, and so its kept client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Image {
    /// A cover: the Cover Art Archive's, Discogs', Spotify's, Bandcamp's.
    Cover,
    /// An artist's photo: TheAudioDB's, Wikimedia's, Discogs'.
    Photo,
}

/// [`ask`] in `turn` (a test's own turn; `Source::turn` otherwise). Switched off, `SwitchedOff`; paused for the background, the
/// pause's words (`switches::PAUSED`), looked at before its turn and again once it comes (a background question may wait long
/// behind a page's); its turn's hold past its patience, `Paused`; out of reach, the error, its turn holding at its threshold; its
/// limit answer, `Paused`.
///
/// The background's question refused by its own answer waits the hold out and is asked again ([`waited_out`], O6). A question that
/// cannot be copied (a streamed body) is asked once.
pub async fn ask_in(turn: Option<&Turn>, source: Source, by: By, req: reqwest::RequestBuilder) -> Result<reqwest::Response> {
    let mut req = Some(req);
    let outside = by.outside.clone();
    let send = move || {
        let next = req.as_ref().and_then(reqwest::RequestBuilder::try_clone).or_else(|| req.take());
        let outside = outside.clone();
        async move {
            match next {
                Some(r) => outside.send(r).await.map_err(anyhow::Error::from),
                None => Err(anyhow::anyhow!("a question with a streamed body is asked once")),
            }
        }
    };
    ask_with(turn, source, by, send, |_| {}).await
}

/// The refusals in a row the background's question waits out before it is the asker's (O6): with O4's doubling about two minutes
/// of MusicBrainz's holds (5, 10, 20, 40 s).
pub const REFUSALS_MOST: u32 = 5;

/// A question's own answer heard as the pause (its limit answer, or out of reach at its turn's threshold): what [`waited_out`] waits
/// out for the background. Never told: the asker is told its `Paused`.
#[derive(Debug)]
pub struct HeldByItsAnswer(pub Paused);

impl std::fmt::Display for HeldByItsAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for HeldByItsAnswer {}

/// O6, one rule for every service: a question asked once ended in `e`, its `refused`th refusal in a row so far. The background's
/// refused by its own answer ([`HeldByItsAnswer`]) waits the hold out (`Ok`: ask again, in its turn), up to [`REFUSALS_MOST`]
/// refusals in a row: a busy service makes background work late, never failed. Else the error to tell: the last refusal, a page's
/// or a job's for someone (told at once), told as its `Paused` (the asker's read keeps its backoff); a hold past patience met at its
/// turn is never its own answer (OQ-T1 (a): its loop takes other work).
pub async fn waited_out(turn: Option<&Turn>, by: &By, refused: &mut u32, e: anyhow::Error) -> Result<()> {
    let paused = match e.downcast::<HeldByItsAnswer>() {
        Ok(HeldByItsAnswer(paused)) => paused,
        Err(e) => return Err(e),
    };
    if by.why() != Why::Background || *refused + 1 >= REFUSALS_MOST {
        return Err(paused.into());
    }
    *refused += 1;
    if let Some(at) = turn.and_then(Turn::held_at) {
        tokio::time::sleep_until(at).await;
    }
    Ok(())
}

/// The gate's first half, before a question goes: refused switched off, refused paused when the background's (looked at before its
/// turn and again once it comes: a background question may wait long behind a page's), and its turn taken (a hold past its
/// patience refused). [`ask_with`] begins with it; a source whose answer is heard in its body (AcoustID's code 14) begins with it
/// alone, then sends through [`sent`] and tells its turn what it heard itself. The question is open (PC2) until the `Asking` is
/// dropped, once its answer is heard.
pub async fn begin<'t>(turn: Option<&'t Turn>, source: Source, by: &By) -> Result<Asking<'t>> {
    if let Some(switch) = source.service().switch
        && !by.outside.switched_on(switch)
    {
        return Err(super::references_turn::SwitchedOff(source.label()).into());
    }
    let behind = by.why() == Why::Background;
    let paused = || behind && switches::background_paused();
    if paused() {
        anyhow::bail!(switches::PAUSED);
    }
    let Some(turn) = turn else {
        return Ok(Asking::unpaced());
    };
    // A page is never held for minutes (TN.13), even by a service whose jobs wait its holds out (Discogs' spent minute).
    let patience = if by.is_page() {
        Some(source.service().patience.map_or(super::musicbrainz::PATIENCE, |p| p.min(super::musicbrainz::PATIENCE)))
    } else {
        source.service().patience
    };
    let asking = turn.open(behind, patience).await?;
    if paused() {
        anyhow::bail!(switches::PAUSED);
    }
    Ok(asking)
}

/// A stream played (Bandcamp's track, as it is played) through the gate: refused with its source switched off, never paced or
/// paused (a listener's, as before the gate).
pub async fn stream(source: Source, by: By, req: reqwest::RequestBuilder) -> Result<reqwest::Response> {
    if let Some(switch) = source.service().switch
        && !switches::is_on(switch)
    {
        return Err(super::references_turn::SwitchedOff(source.label()).into());
    }
    Ok(by.outside.send(req).await?)
}

/// The question `make` makes with `source`'s kept client (O5), sent as the gate sends it (`reach::Sent`: Health's note): for
/// [`ask_with`]'s `send` and after [`begin`].
pub async fn sent(source: Source, by: &By, make: impl FnOnce(&reqwest::Client) -> reqwest::RequestBuilder) -> Result<reqwest::Response> {
    let req = make(by.outside.client(source).get()?);
    Ok(by.outside.send(req).await?)
}

/// [`ask_in`] with its question sent by `send`, called only once its turn has come (a stand-in that answers as it is called, not as
/// it is awaited, is then paced as a real question is), and every
/// answer read first by `heard` (the source's own reading of it: Discogs' limits in its headers, TN.4), its limit answer too. For a
/// source whose tests stand in for its address (`discogs::get_in`, as a paused clock and sockets do not mix).
pub async fn ask_with<F, E>(
    turn: Option<&Turn>,
    source: Source,
    by: By,
    mut send: impl FnMut() -> F,
    mut heard: impl FnMut(&reqwest::Response),
) -> Result<reqwest::Response>
where
    F: std::future::Future<Output = std::result::Result<reqwest::Response, E>>,
    E: Into<anyhow::Error>,
{
    let mut refused = 0;
    loop {
        match Box::pin(ask_once(turn, source, &by, &mut send, &mut heard)).await {
            Err(e) => waited_out(turn, &by, &mut refused, e).await?,
            asked => return asked,
        }
    }
}

/// [`ask_with`] once: its turn taken, its question sent, its answer heard; its own answer the pause, [`HeldByItsAnswer`].
async fn ask_once<F, E>(
    turn: Option<&Turn>,
    source: Source,
    by: &By,
    send: &mut impl FnMut() -> F,
    heard: &mut impl FnMut(&reqwest::Response),
) -> Result<reqwest::Response>
where
    F: std::future::Future<Output = std::result::Result<reqwest::Response, E>>,
    E: Into<anyhow::Error>,
{
    // Both boxed (S8): the turn's wait and the send held on the heap, so no asker's future carries the gate's state inline.
    let _asking = Box::pin(begin(turn, source, by)).await?;
    let r = match Box::pin(send()).await {
        Ok(r) => r,
        Err(e) => {
            let e: anyhow::Error = e.into();
            return Err(turn.and_then(|t| t.heard_error(&e)).map_or(e, anyhow::Error::from));
        }
    };
    heard(&r);
    if let Some(turn) = turn {
        turn.heard_answer(r.status(), r.headers()).map_err(HeldByItsAnswer)?;
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use cratarr_store::{app::reach::stand_ins::Asked, app::reach::stand_ins::StandIns};
    use cratarr_store::{
        app::switches::BACKGROUND, app::switches::PAUSED, app::switches::set_for_tests, app::switches::TEST_STATE,
    };
    use super::*;

    /// G4's seam: an App answered by a fake giving `status` to every question.
    fn app_answering(status: u16) -> Arc<Outside> {
        Outside::faked(super::super::fake::Fake::new(Arc::new(move |_: &super::super::fake::Asked| Some((status, "{}".to_string())))))
    }

    const RELEASE: &str = "https://musicbrainz.org/ws/2/release/r1?fmt=json";

    /// Three of an App's questions to MusicBrainz, each answered: how long they took.
    async fn three_answered(app: &Arc<Outside>) -> Duration {
        let start = tokio::time::Instant::now();
        for _ in 0..3 {
            let r = super::super::musicbrainz::get(RELEASE, By::for_tests().of(app)).await.expect("answered");
            assert_eq!(r.status(), 200);
        }
        tokio::time::Instant::now() - start
    }

    /// The slow, once failing records test (works' release read: 2026-11-27 "MusicBrainz is switched off", another test of its
    /// binary having switched the process's switch off mid-run; and over a minute waiting on the switches' lock): an App alone holds
    /// its own switches, all on unless it says, never the process's, so a test of one takes no lock. Red first.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "this test turns the process's switch off to show the App alone never reads it")]
    async fn an_app_alone_holds_its_own_switches_never_the_processes() {
        use cratarr_store::app::switches::MUSICBRAINZ;
        let fake = super::super::fake::Fake::new(Arc::new(|_: &super::super::fake::Asked| Some((200, "{}".to_string()))));
        let _one = TEST_STATE.write().await;
        let was = set_for_tests(MUSICBRAINZ, false);
        let alone = super::super::musicbrainz::get(RELEASE, By::faked_alone(&fake)).await;
        let off = super::super::musicbrainz::get(RELEASE, By::for_tests().of(&Outside::faked_alone(fake.clone(), &[MUSICBRAINZ]))).await;
        set_for_tests(MUSICBRAINZ, was);
        assert!(alone.is_ok_and(|r| r.status() == 200), "the process's switch off, its own on: asked");
        assert!(off.is_err_and(|e| e.downcast_ref::<super::super::references_turn::SwitchedOff>().is_some()), "its own switch off: refused");
        assert_eq!(fake.count("musicbrainz"), 1, "asked once, by the App whose own switch is on");
    }

    /// G4's seam (red first), one of two Apps run side by side: MusicBrainz refuses this App's question (a 503), which holds this
    /// App's turn, counted by its own fake alone. No test lock between the Apps: only the switches' read side (the process's until
    /// G1).
    #[tokio::test(start_paused = true)]
    async fn an_app_refused_by_musicbrainz_holds_its_own_turn() {
        let _switches = TEST_STATE.read().await;
        let app = app_answering(503);
        let refused = super::super::musicbrainz::get(RELEASE, By::for_tests().of(&app)).await;
        assert!(refused.is_err_and(|e| e.downcast_ref::<Paused>().is_some()), "its 503 is its pause");
        assert!(app.turn(Source::MusicBrainz).paused_until().is_some(), "its own turn held");
        assert_eq!(app.fake().map(|f| f.count("musicbrainz")), Some(1), "asked once, counted by its own fake");
    }

    /// G4's seam (red first), the other App beside it: MusicBrainz answers its questions, three a turn apart, never held by
    /// another App's refusal, counted by its own fake alone.
    #[tokio::test(start_paused = true)]
    async fn an_app_answered_by_musicbrainz_is_never_held_by_another() {
        let _switches = TEST_STATE.read().await;
        let app = app_answering(200);
        let took = three_answered(&app).await;
        assert!(took <= super::super::turn::MUSICBRAINZ.apart * 2 + Duration::from_millis(100), "a turn apart, never held: {took:?}");
        assert_eq!(app.turn(Source::MusicBrainz).paused_until(), None, "its turn never held");
        assert_eq!(app.fake().map(|f| f.count_path("/ws/2/release/r1")), Some(3), "its own three, never another App's");
    }

    /// G4's seam (red first), the two in one test, one after the other: one App's limit answer holds only its own turn; the other
    /// App's questions then go at once.
    #[tokio::test(start_paused = true)]
    async fn one_apps_limit_answer_never_holds_another_apps_asks() {
        let _switches = TEST_STATE.read().await;
        let (refusing, answering) = (app_answering(503), app_answering(200));
        let refused = super::super::musicbrainz::get(RELEASE, By::for_tests().of(&refusing)).await;
        assert!(refused.is_err_and(|e| e.downcast_ref::<Paused>().is_some()), "the first App's 503 is its pause");
        assert_eq!(answering.turn(Source::MusicBrainz).paused_until(), None, "the other App's turn not held");
        let took = three_answered(&answering).await;
        assert!(took <= super::super::turn::MUSICBRAINZ.apart * 2 + Duration::from_millis(100), "the other App's asks go at once: {took:?}");
        assert_eq!(refusing.fake().map(|f| f.count("musicbrainz")), Some(1), "each fake counts its own App's");
        assert_eq!(answering.fake().map(|f| f.count("musicbrainz")), Some(3), "each fake counts its own App's");
    }

    /// An address of `source` the stand-ins know it by (`reach::name_of`).
    fn home(source: Source) -> &'static str {
        match source {
            Source::MusicBrainz => "https://musicbrainz.org",
            Source::Discogs => "https://api.discogs.com",
            Source::AcoustId => "https://api.acoustid.org",
            Source::Bandcamp => "https://bandcamp.com",
            Source::LastFm | Source::LastFmAccount => "https://ws.audioscrobbler.com",
            Source::ListenBrainz | Source::ListenBrainzAccount => "https://api.listenbrainz.org",
            Source::Wikimedia => "https://www.wikidata.org",
            Source::CoverArtArchive => "https://coverartarchive.org",
            Source::TheAudioDb => "https://www.theaudiodb.com",
            Source::Spotify => "https://api.spotify.com",
            Source::Deezer => "https://api.deezer.com",
        }
    }

    /// OS1 (SRC-2, SRC-3, Y7, TN.1), every source alike: switched off, it is asked nothing; background reading paused, the
    /// background's question is refused and a person's still goes; its limit answer holds its turn for the next asker. Answered by
    /// the stand-ins (`reach::stand_ins`): `/limit/<status>` answers that status, anything else 200. On a paused clock, as the
    /// turns' paces would otherwise take seconds.
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn every_source_is_asked_through_one_gate() {
        let _one = TEST_STATE.write().await;
        let answer = |a: &Asked| Some((a.path.strip_prefix("/limit/").and_then(|s| s.parse::<u16>().ok()).unwrap_or(200), "{}".to_string()));
        let stand = StandIns::set(Arc::new(answer)).await;
        let shared = Outside::for_tests();
        for source in Source::ALL {
            shared.turn(source).lift(None);
            let at = |path: &str| {
                let url = format!("{}{path}", home(source));
                move |c: &reqwest::Client| c.get(url)
            };
            if let Some(switch) = source.service().switch {
                stand.clear();
                let was = set_for_tests(switch, false);
                let off = ask(source, By::for_tests(), at("/off")).await;
                set_for_tests(switch, was);
                assert!(off.is_err_and(|e| e.downcast_ref::<super::super::references_turn::SwitchedOff>().is_some()), "{source:?} switched off is refused");
                assert_eq!(stand.count(source.name()), 0, "{source:?} switched off is asked nothing");
            }
            stand.clear();
            let was = set_for_tests(BACKGROUND, false);
            let background = ask(source, By::background_for_tests(), at("/background")).await;
            let person = ask(source, By::for_tests(), at("/person")).await;
            set_for_tests(BACKGROUND, was);
            assert!(background.is_err_and(|e| e.to_string() == PAUSED), "{source:?}: the background's question refused while paused");
            assert!(person.is_ok_and(|r| r.status().is_success()), "{source:?}: a person's question still goes while paused");
            assert_eq!(stand.count(source.name()), 1, "{source:?}: only the person's question reached it");
            let limit = super::super::turn::policy(source.name()).and_then(|p| p.limits.first().copied());
            if let (turn, Some(limit)) = (shared.turn(source), limit) {
                let limited = ask(source, By::for_tests(), at(&format!("/limit/{limit}"))).await;
                assert!(limited.is_err_and(|e| e.downcast_ref::<super::super::turn::Paused>().is_some()), "{source:?}: its limit answer is the pause");
                assert!(turn.paused_until().is_some(), "{source:?}: its limit answer holds its turn for the next asker");
                turn.lift(None);
            }
        }
    }

    /// O6: the background's question refused by a limit answer waits the hold out and asks again in its turn, up to 5 refusals in
    /// a row (O4's doubling: 5, 10, 20, 40 s for MusicBrainz); answered, it is as if nothing happened. The 5th is the asker's to keep
    /// (its read's backoff). A page's is told at once, asked once. The log says one line per run of refusals, not one per refusal.
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn a_busy_service_makes_a_job_late_never_failed() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let _one = TEST_STATE.write().await;
        let busy_first = Arc::new(AtomicUsize::new(0));
        let left = busy_first.clone();
        // The first `busy_first` asks answered 503 (MusicBrainz's limit answer), every later one 200.
        let stand = StandIns::set(Arc::new(move |_: &Asked| {
            let busy = left.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1)).is_ok();
            Some(if busy { (503, String::new()) } else { (200, "{}".to_string()) })
        }))
        .await;
        let mb = Outside::for_tests().client(Source::MusicBrainz).get().unwrap().clone();
        let at = |path: &str| mb.get(format!("{}{path}", home(Source::MusicBrainz)));
        let warned = |log: &cratarr_core::diagnostics::Printed| {
            log.lines().iter().filter(|l| cratarr_core::diagnostics::level_of(l) == "WARN" && l.contains("asked Cratarr to wait")).count()
        };

        // Twice busy, then answered: the job has its answer, asked three times, one line said.
        let log = cratarr_core::diagnostics::printed();
        let turn = super::super::turn::Turn::new(super::super::turn::MUSICBRAINZ);
        busy_first.store(2, Ordering::SeqCst);
        let r = ask_in(Some(&turn), Source::MusicBrainz, By::background_for_tests(), at("/twice")).await;
        assert!(r.is_ok_and(|r| r.status().is_success()), "answered after two refusals");
        assert_eq!(stand.count(Source::MusicBrainz.name()), 3, "asked again after each hold");
        assert_eq!(warned(&log), 1, "one line for the run: {:?}", log.lines());
        drop(log);

        // Busy every time: refused the 5th time, never asked a 6th; told the pause.
        stand.clear();
        let turn = super::super::turn::Turn::new(super::super::turn::MUSICBRAINZ);
        busy_first.store(usize::MAX, Ordering::SeqCst);
        let r = ask_in(Some(&turn), Source::MusicBrainz, By::background_for_tests(), at("/always")).await;
        assert!(r.is_err_and(|e| e.downcast_ref::<super::super::turn::Paused>().is_some()), "the 5th refusal is the asker's");
        assert_eq!(stand.count(Source::MusicBrainz.name()), 5, "five refusals in a row, never a sixth ask");

        // A page's: told at once, asked once.
        stand.clear();
        let turn = super::super::turn::Turn::new(super::super::turn::MUSICBRAINZ);
        let r = ask_in(Some(&turn), Source::MusicBrainz, By::listed_page(&Outside::for_tests()), at("/page")).await;
        assert!(r.is_err_and(|e| e.downcast_ref::<super::super::turn::Paused>().is_some()), "a page is told at once");
        assert_eq!(stand.count(Source::MusicBrainz.name()), 1, "a page asks once");
    }

    /// TN.13's Never ("a page's request held for minutes"), for every service: a page's question to a service that waits its holds
    /// out (Discogs: no patience, its jobs wait a spent minute) is told until when past PATIENCE, at once; a job's still waits it out.
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn a_page_is_never_held_for_minutes_by_any_service() {
        let _one = TEST_STATE.write().await;
        let was = set_for_tests(switches::DISCOGS, true);
        let turn = super::super::turn::Turn::new(super::super::turn::DISCOGS);
        turn.hold_for(Duration::from_secs(240));
        let before = tokio::time::Instant::now();
        let page = begin(Some(&turn), Source::Discogs, &By::listed_page(&Outside::for_tests())).await.map(drop);
        let took = tokio::time::Instant::now() - before;
        let before = tokio::time::Instant::now();
        let job = begin(Some(&turn), Source::Discogs, &By::for_tests()).await.map(drop);
        let waited = tokio::time::Instant::now() - before;
        set_for_tests(switches::DISCOGS, was);
        assert!(page.is_err_and(|e| e.downcast_ref::<super::super::turn::Paused>().is_some()), "the page is told until when");
        assert!(took < super::super::musicbrainz::PATIENCE, "never held past PATIENCE: {took:?}");
        assert!(job.is_ok(), "a job's question goes once the hold is out");
        assert!(waited >= Duration::from_secs(200), "a job waits a Discogs hold out: {waited:?}");
    }

    /// O3 (Y7): background reading paused while a background question waits its turn behind a page's refuses it once its turn
    /// comes, and it is never sent: the pause is looked at before its turn and again after.
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn a_pause_set_while_the_background_waits_refuses_it_at_its_turn() {
        let _one = TEST_STATE.write().await;
        let stand = StandIns::set(Arc::new(|_: &Asked| Some((200, "{}".to_string())))).await;
        let turn = super::super::turn::Turn::new(super::super::turn::MUSICBRAINZ);
        let mb = Outside::for_tests().client(Source::MusicBrainz).get().unwrap().clone();
        let at = |path: &str| mb.get(format!("{}{path}", home(Source::MusicBrainz)));
        let page = ask_in(Some(&turn), Source::MusicBrainz, By::for_tests(), at("/page")).await;
        assert!(page.is_ok_and(|r| r.status().is_success()), "the page's question goes");
        let was = set_for_tests(BACKGROUND, true);
        let (background, ()) = tokio::join!(ask_in(Some(&turn), Source::MusicBrainz, By::background_for_tests(), at("/background")), async {
            // Its turn is a pace after the page's: paused meanwhile.
            tokio::time::sleep(Duration::from_millis(100)).await;
            set_for_tests(BACKGROUND, false);
        });
        set_for_tests(BACKGROUND, was);
        assert!(background.is_err_and(|e| e.to_string() == PAUSED), "refused at its turn, paused while it waited");
        assert_eq!(stand.count(Source::MusicBrainz.name()), 1, "only the page's question reached it");
    }

    /// PC4: ListenBrainz has its turn, paced by its own word alone: three asked of a quiet answerer go at once.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn listenbrainz_is_paced_by_its_own_word_alone() {
        let shared = Outside::for_tests();
        let turn = shared.turn(Source::ListenBrainz);
        let _one = TEST_STATE.write().await;
        // Its static turn from nothing asked, as every source's is in the gate's test before its asks.
        turn.lift(None);
        let stand = StandIns::set(Arc::new(|_: &Asked| Some((200u16, "{}".to_string())))).await;
        let began = tokio::time::Instant::now();
        for _ in 0..3 {
            ask(Source::ListenBrainz, By::for_tests(), |c| c.get("https://api.listenbrainz.org/1/x")).await.unwrap();
        }
        assert!(began.elapsed() < Duration::from_millis(500), "no pace: {:?}", began.elapsed());
        assert_eq!(stand.count("listenbrainz"), 3);
    }

    /// PC2 (Picard's window, Wikimedia's etiquette): no more of a source's questions open at once than its turn allows. Two asked at
    /// once of a turn that allows one, with no gap between, its answers slow: the second goes only once the first is answered.
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn no_more_questions_open_at_once_than_its_turn_allows() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let _one = TEST_STATE.write().await;
        let turn = Turn::new(super::super::turn::Policy { apart: Duration::ZERO, ..super::super::turn::MUSICBRAINZ });
        assert_eq!(turn.policy().at_once, 1, "MusicBrainz: one at a time");
        let (open, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let slow = || async {
            let now = open.fetch_add(1, Ordering::SeqCst) + 1;
            most.fetch_max(now, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_secs(3)).await;
            open.fetch_sub(1, Ordering::SeqCst);
            Ok::<_, reqwest::Error>(reqwest::Response::from(axum::http::Response::new(String::new())))
        };
        let ask = || ask_with(Some(&turn), Source::AcoustId, By::for_tests(), slow, |_| {});
        let began = tokio::time::Instant::now();
        let (a, b) = tokio::join!(ask(), ask());
        assert!(a.is_ok() && b.is_ok());
        assert_eq!(most.load(Ordering::SeqCst), 1, "one open at a time");
        assert!(began.elapsed() >= Duration::from_secs(6), "the second after the first's answer: {:?}", began.elapsed());
    }

    /// EQ1 (the owner 2026-12-04: a switch stops the server's own asking): a person's own account's questions (their scrobbles,
    /// their history's import) go on with its source switched off; the server's own are refused. A switch is named by its source.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests share the switches' state: one test at a time (TEST_STATE), until G4 removes it")]
    async fn an_accounts_own_questions_go_with_its_source_switched_off() {
        let _one = TEST_STATE.write().await;
        let stand = StandIns::set(Arc::new(|_: &Asked| Some((200u16, "{}".to_string())))).await;
        for (server, account, home) in [
            (Source::ListenBrainz, Source::ListenBrainzAccount, "https://api.listenbrainz.org/1/x"),
            (Source::LastFm, Source::LastFmAccount, "https://ws.audioscrobbler.com/2.0/"),
        ] {
            stand.clear();
            let was = set_for_tests(server.name(), false);
            let theirs = ask(account, By::for_tests(), |c| c.get(home)).await;
            let ours = ask(server, By::for_tests(), |c| c.get(home)).await;
            set_for_tests(server.name(), was);
            assert!(theirs.is_ok(), "{account:?}: an account's own goes");
            assert!(ours.is_err_and(|e| e.downcast_ref::<super::super::references_turn::SwitchedOff>().is_some()), "{server:?}: refused");
            assert_eq!(stand.count(server.name()), 1, "{server:?}: only the account's question reached it");
        }
        assert_eq!(switch_of("wikimedia"), Some(switches::WIKIMEDIA));
        assert_eq!(switch_of("lastfm"), Some(switches::LASTFM));
        assert_eq!(switch_of("spotify"), None, "Spotify: a person's own connection alone, no switch of the server's");
        assert_eq!(switch_of("slskd"), None, "no source of the gate's");
    }

    /// OS4 (SRC-2): every source's pace written down once, in `SERVICES`, in `Source::ALL`'s order: its switch, its turn (whose policy
    /// is its own, by name), how long a page waits out a hold, and its background pass's pace (Settings' "Pace"). Every source
    /// has its turn (PC4).
    #[test]
    fn every_source_has_its_pace_written_down_once() {
        assert_eq!(SERVICES.iter().map(|p| p.source).collect::<Vec<_>>(), Source::ALL, "one row a source, in its order");
        for p in SERVICES.iter() {
            assert_eq!(p.policy.name, p.source.name(), "{:?}'s turn is its own", p.source);
        }
        let policy = |s: Source| s.service().policy;
        assert_eq!(policy(Source::TheAudioDb).apart, Duration::from_secs(2), "TheAudioDB: its free key's 30 a minute");
        assert_eq!([Source::ListenBrainz, Source::Wikimedia].map(|s| policy(s).at_once), [1, 1], "one at a time");
        assert_eq!(policy(Source::CoverArtArchive).apart, Duration::ZERO, "the Cover Art Archive: no limit, its open questions capped");
        assert_eq!(policy(Source::Spotify).longest, Duration::from_secs(86_400), "Spotify: its holds may run hours");
        let switched: Vec<_> = SERVICES.iter().filter(|p| p.switch.is_some()).map(|p| p.source).collect();
        assert_eq!(
            switched,
            [
                Source::MusicBrainz,
                Source::Discogs,
                Source::AcoustId,
                Source::Bandcamp,
                Source::LastFm,
                Source::ListenBrainz,
                Source::Wikimedia,
                Source::CoverArtArchive,
                Source::TheAudioDb
            ],
            "every source the server asks on its own has its switch (EQ1); an account's own and Spotify's have none"
        );
        assert!(Source::ALL.iter().all(|s| s.service().switch.is_none_or(|w| w == s.name())), "each switch its source's own name");
        let accounts: Vec<_> = Source::ALL.into_iter().filter(|s| s.is_account()).collect();
        assert_eq!(accounts, [Source::LastFmAccount, Source::ListenBrainzAccount], "the account halves, their server halves listed");
        let patient: Vec<_> = SERVICES.iter().filter(|p| p.patience.is_some()).map(|p| p.source).collect();
        assert_eq!(
            patient,
            [
                Source::MusicBrainz,
                Source::Bandcamp,
                Source::ListenBrainz,
                Source::ListenBrainzAccount,
                Source::Wikimedia,
                Source::CoverArtArchive,
                Source::TheAudioDb,
                Source::Spotify,
                Source::Deezer
            ],
            "a page's patience: the five paced now too (PC4)"
        );
    }
}
