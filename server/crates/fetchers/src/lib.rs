//! Cratarr's fetchers (O2): the services an administrator sets up to fetch music, Lidarr and Soulseek (slskd). Their
//! kinds of trouble are `domain::failures`, so they need no `outside`.

pub mod lidarr;
pub mod slskd;

#[cfg(test)]
mod moved_tests;
