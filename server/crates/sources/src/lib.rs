//! Cratarr's music sources (O2): the library servers it reads, Jellyfin and Subsonic, as `Source` plugins (the trait is the
//! store's), with Jellyfin's client and its now playing (its sessions and activity log).

pub mod jellyfin;
pub mod nowplaying;
pub mod source;
