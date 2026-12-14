//! An artist Out everywhere (decision 0083), on the one path (GF core's real kind): `PUT` and `DELETE /api/me/excluded-artists/
//! {key}` are commands whose answer is `{ result, undo, rev }`, the token `j<n>`; its Undo goes through `POST /api/undo` alone
//! and answers a Redo, a new Change on the path. Per account (the account's alone to undo), a day to undo it. Its write and its
//! change-log row are one transaction in the user data (CP9).

use cratarr_domain::ids::ArtistId;
use cratarr_domain::ids::AccountId;
use std::sync::Arc;

use cratarr_domain::can::{Decision, Scope, Viewer, Why, said};
use cratarr_domain::change::{Change, ChangeId, ChangeKind, Refusal};
use serde::{Deserialize, Serialize};

use cratarr_store::app::error::ToggleError;
use cratarr_base::{
    app::commands::Applied, app::commands::Boxed, app::commands::Command, app::commands::Commands, app::commands::Failed,
    app::commands::Plan, app::commands::Planned, app::commands::Shows, app::commands::Undoable, app::commands::Undone,
};
use cratarr_served::serve::Serve;

/// What it answers: the artist as listed (put on), or their key alone (taken off).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct Outed {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(optional))]
    pub at: Option<i64>,
}

/// What its Change keeps: the artist, and whether it put them on.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Data {
    key: String,
    name: String,
    out: bool,
}

/// Put on the asking account's everywhere list, or taken off.
pub struct Out {
    serve: Arc<Serve>,
    key: String,
    name: String,
    out: bool,
}

impl Out {
    /// `name` put on the list: `key` an artist's id (a page's or a chip's Out), else the name's (NAMES.17: kept by artist, `entry_of`).
    pub fn on(serve: Arc<Serve>, key: &str, name: &str) -> Self {
        Self { serve, key: key.trim().to_string(), name: name.trim().to_string(), out: true }
    }

    /// The entry of `key` taken off it (an artist's id, or a name's key).
    pub fn off(serve: Arc<Serve>, key: &str) -> Self {
        Self { serve, key: key.trim().to_string(), name: String::new(), out: false }
    }
}

/// What an Out names (NAMES.17 (d), T-NAMES-6, T-NAMES-8): an artist here by its id (`key` `ar-<n>`, one joined into another being
/// that one), else the artist a bare name opens, kept by its id and shown by its one name; a name no artist here has, by its key.
/// `name` none: `key` read as the name. The entry's key and the name it shows. Blocking.
pub fn entry_of(serve: &Serve, key: &str, name: &str) -> anyhow::Result<(String, String)> {
    // No catalogue attached (a server before its catalogue opens): no artist here, the id or the name as given.
    if !serve.has_catalogue() {
        let name = if name.trim().is_empty() { key.trim() } else { name.trim() };
        return Ok(match cratarr_library::ids::artist_number(key) {
            Some(id) => (cratarr_library::ids::artist(id), name.to_string()),
            None => (cratarr_rules::excluded_artists::key(name), name.to_string()),
        });
    }
    let cat = serve.catalogue();
    let shown = |id: i64, or: &str| -> anyhow::Result<(String, String)> { Ok((cratarr_library::ids::artist(id), cat.artist_named(ArtistId::from_raw(id))?.map_or_else(|| or.to_string(), |n| n.name))) };
    if let Some(id) = cratarr_library::ids::artist_number(key) {
        return match cat.artist_state(ArtistId::from_raw(id))? {
            cratarr_store::catalogue::ArtistState::Known => shown(id, name),
            cratarr_store::catalogue::ArtistState::Merged { into } => shown(into, name),
            // Forgotten (its entry kept as it was) or never made: the id as given.
            _ => Ok((cratarr_library::ids::artist(id), name.trim().to_string())),
        };
    }
    let name = if name.trim().is_empty() { key.trim() } else { name.trim() };
    if let Some(id) = cat.artist_of(name)? {
        return shown(id, name);
    }
    Ok((cratarr_rules::excluded_artists::key(name), name.to_string()))
}

/// The account's list as Settings shows it (NAMES.17): each entry by its artist's one name now (its number where another artist has
/// the name, C55), an entry by a name as said, an entry kept as its own list with its records. Blocking.
pub fn named_list(serve: &Serve, user: &str) -> anyhow::Result<Vec<cratarr_store::userdata::ExcludedArtist>> {
    let mut list = serve.userdata.excluded_artist_list(&AccountId::from_raw(user) /* I2: crates next */)?;
    // No catalogue attached yet: each entry as kept.
    if !serve.has_catalogue() {
        return Ok(list);
    }
    for a in &mut list {
        let Some(id) = ArtistId::of_served(&a.key) else { continue };
        if let Some(shown) = shown_name(serve, id)? {
            a.name = shown;
        }
    }
    Ok(list)
}

/// An artist here by its one name, its number where another artist has the name (C55): how an Out entry and a crate's "Artist is"
/// kept by id show it. None for an id the catalogue never gave. Blocking.
pub fn shown_name(serve: &Serve, artist: ArtistId) -> anyhow::Result<Option<String>> {
    Ok(serve.catalogue().artist_named(artist)?.map(|n| match n.number.filter(|_| n.namesakes) {
        Some(number) => format!("{} ({number})", n.name),
        None => n.name,
    }))
}

/// Changing what one's own account picks: a sign-in or a full key; a key that reads or controls changes none of it.
fn may(v: &Viewer) -> Decision {
    if v.scope == Scope::Full { Decision::Allow } else { Decision::Deny(Why::Right(said::KEY)) }
}

fn blocking<T: Send + 'static>(f: impl FnOnce() -> anyhow::Result<T> + Send + 'static) -> impl std::future::Future<Output = Result<T, ToggleError>> {
    async move { Ok(cratarr_core::run::spawn_blocking(f).await.map_err(|e| anyhow::anyhow!("{e}"))??) }
}

/// The account's list as it stands: `key`'s row, if they are on it, named as the list shows it (`named_list`).
async fn listed(serve: &Arc<Serve>, user: &str, key: &str) -> Result<Option<cratarr_store::userdata::ExcludedArtist>, ToggleError> {
    let (serve, user, key) = (serve.clone(), user.to_string(), key.to_string());
    blocking(move || Ok(named_list(&serve, &user)?.into_iter().find(|a| a.key == key))).await
}

fn user(v: &Viewer) -> Result<String, ToggleError> {
    Some(v.account.clone()).filter(|a| !a.is_empty()).ok_or_else(|| ToggleError::Refused("Sign in first: what is excluded is an account's own.".into()))
}

impl Command for Out {
    type Result = Outed;

    fn kind(&self) -> ChangeKind {
        ChangeKind::ArtistOut
    }

    fn decide(&self, v: &Viewer) -> Decision {
        may(v)
    }

    fn plan<'a>(&'a self, v: &'a Viewer) -> Boxed<'a, Result<Plan<Outed>, ToggleError>> {
        Box::pin(async move {
            let user = user(v)?;
            if self.key.is_empty() && self.name.is_empty() {
                return Err(ToggleError::Refused("Which artist?".into()));
            }
            // Kept by artist (NAMES.17): the entry's key and the name it shows.
            let (serve, key_in, name_in) = (self.serve.clone(), self.key.clone(), self.name.clone());
            let (key, said) = blocking(move || entry_of(&serve, &key_in, &name_in)).await?;
            if key.is_empty() {
                return Err(ToggleError::Refused("Which artist?".into()));
            }
            let now = listed(&self.serve, &user, &key).await?;
            let name = match (&now, self.out) {
                // On already: the name is the latest said, and nothing to undo (as before the path).
                (Some(_), true) => {
                    let (serve, k, n) = (self.serve.clone(), key.clone(), said.clone());
                    let u = user.clone();
                    blocking(move || serve.userdata.set_artist_out(&AccountId::from_raw(u.clone()) /* I2: crates next */, &k, &n, true)).await?;
                    let a = listed(&self.serve, &user, &key).await?;
                    return Ok(Plan::Nothing(Outed { key, name: a.as_ref().map(|a| a.name.clone()), at: a.map(|a| a.at) }));
                }
                (None, false) => return Ok(Plan::Nothing(Outed { key, name: None, at: None })),
                (None, true) => said,
                (Some(a), false) => a.name.clone(),
            };
            let words = if self.out { format!("{name} excluded everywhere.") } else { format!("{name} back everywhere.") };
            let data = Data { key: key.clone(), name, out: self.out };
            Ok(Plan::Change(Planned {
                object: format!("artist:{key}"),
                name: words,
                data: serde_json::to_value(data).map_err(|e| anyhow::anyhow!("{e}"))?,
            }))
        })
    }

    fn apply<'a>(&'a self, v: &'a Viewer, _id: ChangeId, planned: &'a Planned) -> Boxed<'a, Result<Applied<Outed>, ToggleError>> {
        Box::pin(async move {
            let user = user(v)?;
            let d: Data = serde_json::from_value(planned.data.clone()).map_err(|e| anyhow::anyhow!("{e}"))?;
            let (serve, u, key, name, out) = (self.serve.clone(), user.clone(), d.key.clone(), d.name.clone(), d.out);
            let Some(rev) = blocking(move || {
                let rev = serve.userdata.set_artist_out(&AccountId::from_raw(u.clone()) /* I2: crates next */, &key, &name, out)?;
                // LVA.1: the view of the entry's artist changed for this account alone (kept by artist, NAMES.17).
                if rev.is_some() && cratarr_library::ids::artist_number(&key).is_some() {
                    serve.userdata.artist_changed_for(&AccountId::from_raw(u.clone()) /* I2: crates next */, &key)?;
                }
                Ok(rev)
            })
            .await?
            else {
                return Err(ToggleError::Refused(Refusal::ChangedSince(None).words().into()));
            };
            let result = if out {
                let a = listed(&self.serve, &user, &d.key).await?;
                Outed { key: d.key, name: Some(d.name), at: a.map(|a| a.at) }
            } else {
                Outed { key: d.key, name: None, at: None }
            };
            Ok(Applied { result, rev: Some(rev), records: Vec::new() })
        })
    }
}

/// Its Undo: the artist back as they were, where the list still holds what the Change left; the Undo's Change is the Redo.
pub struct OutKind {
    pub serve: Arc<Serve>,
}

fn data(c: &Change) -> Result<Data, ToggleError> {
    Ok(serde_json::from_str(&c.data).map_err(|e| anyhow::anyhow!("{e}"))?)
}

impl Undoable for OutKind {
    fn kind(&self) -> ChangeKind {
        ChangeKind::ArtistOut
    }

    fn may(&self, v: &Viewer, _c: &Change) -> Decision {
        may(v)
    }

    fn shows<'a>(&'a self, c: &'a Change) -> Boxed<'a, Result<Shows, ToggleError>> {
        Box::pin(async move {
            let d = data(c)?;
            let Some(user) = c.who.as_deref() else { return Ok(Shows::NotApplied) };
            let on = listed(&self.serve, user, &d.key).await?.is_some();
            Ok(if on == d.out { Shows::Applied } else { Shows::NotApplied })
        })
    }

    fn undo<'a>(&'a self, path: &'a Commands, c: &'a Change, by: &'a Viewer, _parts: Option<&'a [String]>) -> Boxed<'a, Result<Undone, Failed>> {
        Box::pin(async move {
            let d = data(c).map_err(Failed::Error)?;
            let user = c.who.as_deref().ok_or(Failed::Refused(Refusal::NoLonger))?;
            if listed(&self.serve, user, &d.key).await.map_err(Failed::Error)?.is_some() != d.out {
                return Err(Failed::Refused(Refusal::ChangedSince(None)));
            }
            let back = Out { serve: self.serve.clone(), key: d.key, name: d.name, out: !d.out };
            let answer = path.run(by, None, &back).await.map_err(Failed::Error)?;
            let redo = answer.undo.as_deref().and_then(ChangeId::of).ok_or(Failed::Refused(Refusal::ChangedSince(None)))?;
            Ok(Undone { rev: Some(answer.rev), redo: Some(redo), records: Vec::new() })
        })
    }
}
