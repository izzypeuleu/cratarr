//! Cratarr's outside services (O2): the services asked for facts and pictures (MusicBrainz, AcoustID, Bandcamp, and the turns
//! every service is asked in). The music sources are `sources`, the fetchers `fetchers`, Snapcast `playing`'s.

pub mod acoustid;
pub mod app;
pub mod bandcamp;

