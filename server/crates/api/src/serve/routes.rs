//! The `/rest` endpoints (decision 0030). Requests are read from the query string and, for POST, a form body (Navidrome
//! treats form fields as query parameters, `server/subsonic/middlewares.go`); `getAlbum.view` is `getAlbum`. Every
//! answer is the JSON envelope with HTTP 200, errors included; endpoints not implemented answer 501, as Navidrome's.
//! XML (Subsonic's default when `f` is missing) is not offered yet: the clients in view ask for JSON.

use cratarr_served::serve::error_body::refused;
use cratarr_domain::ids::{AccountId, FolderKey};
use cratarr_core::run::Blocking;
use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, RawQuery, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use serde_json::{Value, json};

use cratarr_served::serve::Serve;
use cratarr_store::{serve::api, serve::api::Album, serve::api::Artist, serve::api::Song};
use cratarr_store::serve::read::AlbumOrder;
use cratarr_served::serve::users::User;
use cratarr_library::change_log::{ChangeKind, Op, item_id};
use cratarr_store::{userdata::Annotation, userdata::Kind};

/// A request's parameters; a name may repeat (`id=1&id=2`).
pub struct Params(Vec<(String, String)>);

impl Params {
    pub fn parse(query: Option<&str>, body: &[u8]) -> Self {
        let mut pairs: Vec<(String, String)> = query.map(|q| serde_urlencoded::from_str(q).unwrap_or_default()).unwrap_or_default();
        if !body.is_empty()
            && let Ok(more) = serde_urlencoded::from_bytes::<Vec<(String, String)>>(body)
        {
            pairs.extend(more);
        }
        Self(pairs)
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    pub fn all(&self, name: &str) -> Vec<String> {
        self.0.iter().filter(|(n, _)| n == name).map(|(_, v)| v.clone()).collect()
    }

    fn number(&self, name: &str) -> Option<i64> {
        self.get(name).and_then(|v| v.trim().parse().ok())
    }

    fn size(&self, name: &str, default: usize, max: usize) -> usize {
        self.number(name).map_or(default, |n| (n.max(0) as usize).min(max))
    }
}

/// What a handler answers: a JSON body, or bytes (a stream, a cover).
pub enum Answer {
    Json(Value),
    Raw(Response),
}

/// A handler's failure, as a Subsonic error code and message.
pub struct Failed(pub(super) u32, pub(super) String);

impl<E: std::fmt::Display> From<E> for Failed {
    fn from(e: E) -> Self {
        Failed(0, format!("{e:#}"))
    }
}

pub(super) fn missing(name: &str) -> Failed {
    Failed(10, format!("Required parameter is missing: {name}"))
}

/// What the account's permissions do not let its apps do (decision 0051): "not authorized for the given operation".
fn not_permitted(what: &str) -> Failed {
    Failed(50, format!("This account may not {what}."))
}

/// `startScan`: the library's folders read now. A scan is a change of the library, the administrators' (decision 0051): any other
/// account's app is not authorized for it.
fn start_scan(serve: &Serve, user: &User) -> Result<Answer, Failed> {
    if !user.admin {
        return Err(not_permitted("start a scan of the library"));
    }
    serve.catalogue().poke();
    Ok(Answer::Json(json!({ "scanStatus": { "scanning": true } })))
}

pub(super) fn not_found(what: &str) -> Failed {
    Failed(70, format!("{what} not found"))
}

pub fn router(serve: Arc<Serve>) -> Router {
    Router::new()
        .route("/rest/{method}", get(rest).post(rest))
        .route("/api/subsonic/password", axum::routing::post(change_password))
        // The administrators' (decision 0051): the accounts, and the import, which reads another server's users'
        // listening into an account.
        .merge(
            Router::new()
                .route("/api/subsonic/accounts", get(accounts).post(create_account))
                .route("/api/subsonic/import", get(super::import::status).post(super::import::start).delete(super::import::undo))
                .route("/api/subsonic/import/sources", get(super::import::sources))
                .layer(axum::middleware::from_fn_with_state(Some(serve.clone()), cratarr_served::serve::access::admin)),
        )
        .with_state(serve.clone())
        .merge(super::auth_check::router(serve.clone()))
        .merge(cratarr_served::serve::signin::router(serve.clone()))
        .merge(cratarr_served::serve::access::router(serve.clone()))
        .merge(super::accounts::router(serve.clone()))
        .merge(cratarr_served::serve::ldap::router(serve.clone()))
        .merge(super::library_api::router(serve))
}

/// The Subsonic accounts (decision 0030): their names, administrators first; passwords are never sent back.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct SubsonicAccounts {
    pub accounts: Vec<String>,
}

/// The Settings page's Subsonic section: the accounts, and creating the first one (decision 0030).
async fn accounts(State(serve): State<Arc<Serve>>) -> Response {
    axum::Json(SubsonicAccounts { accounts: serve.users.names() }).into_response()
}

#[derive(serde::Deserialize)]
struct NewAccount {
    username: String,
    password: String,
}

async fn create_account(State(serve): State<Arc<Serve>>, axum::Json(a): axum::Json<NewAccount>) -> Response {
    match serve.users.create_first(&a.username, &a.password) {
        Ok(()) => axum::Json(SubsonicAccounts { accounts: serve.users.names() }).into_response(),
        Err(why) => refused(StatusCode::CONFLICT, why),
    }
}

#[derive(serde::Deserialize)]
struct NewPassword {
    username: String,
    current: String,
    password: String,
}

/// One's own account's (an administrator's: any, knowing its password). With a sign-in, as `/api/me/password`.
async fn change_password(State(serve): State<Arc<Serve>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, headers: HeaderMap, axum::Json(p): axum::Json<NewPassword>) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    if !cratarr_served::serve::access::signed_in(&serve, acting) {
        return refused(StatusCode::FORBIDDEN, "This takes a sign-in, not a key.");
    }
    if !cratarr_served::serve::access::administering(Some(&*serve), acting) && serve.account_for(acting).as_ref().map(AccountId::as_str) != Some(p.username.as_str()) {
        return refused(StatusCode::FORBIDDEN, "Only your own account's.");
    }
    match serve.users.change_password(&p.username, &p.current, &p.password) {
        Ok(()) => {
            // The account's other signed-in devices sign in again with the new password (decision 0039).
            let keep = cratarr_served::serve::signin::session_of(&serve, &headers).map(|s| s.id);
            if let Err(e) = serve.sessions.blocking({ let username = p.username.to_owned(); let keep = keep.clone(); move |ses| ses.revoke_user(&username, keep.as_deref()) }).await {
                tracing::warn!("sessions: {}'s not ended after the new password: {e:#}", p.username);
            }
            axum::Json(SubsonicAccounts { accounts: serve.users.names() }).into_response()
        }
        Err(why) => refused(StatusCode::BAD_REQUEST, why),
    }
}

async fn rest(
    State(serve): State<Arc<Serve>>,
    Path(method): Path<String>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
    peer: Option<axum::Extension<axum::extract::ConnectInfo<std::net::SocketAddr>>>,
    body: Bytes,
) -> Response {
    let params = Params::parse(query.as_deref(), if is_form(&headers) { &body } else { &[] });
    let method = method.strip_suffix(".view").unwrap_or(&method).to_string();
    // Repeated wrong passwords hold the account and the client back a while (decision 0051), as the sign-in page does.
    let client = cratarr_served::serve::signin::client(&headers, peer.map(|p| p.0.0));
    let keys = [format!("client {client}"), format!("account {}", params.get("u").unwrap_or("").to_lowercase())];
    if let Some(wait) = serve.throttle.wait(&keys, cratarr_served::serve::now()) {
        let message = format!("Too many tries. Try again in {} min.", (wait + 59) / 60);
        return json_response(api::error(40, &message));
    }
    let user = match serve.users.check(params.get("u"), params.get("t"), params.get("s"), params.get("p")) {
        Ok(u) => {
            serve.throttle.succeeded(&keys);
            u
        }
        Err(refused) => {
            // A Subsonic app with a wrong or missing login (decision 0045): the app's own name (`c`), never what it sent.
            let (user, app) = (params.get("u").unwrap_or(""), params.get("c").unwrap_or(""));
            if refused == cratarr_served::serve::users::Refused::Wrong {
                serve.throttle.failed(&keys, cratarr_served::serve::now());
            }
            tracing::warn!(target: "subsonic", client, path = %format!("/rest/{method}"), user, app, code = refused.code(), reason = refused.message(), "login refused");
            return json_response(api::error(refused.code(), refused.message()));
        }
    };
    // As its account (decision 0051): its own players, favourites and plays. An app controls; it administers nothing.
    let acting = cratarr_core::serve::who::Acting::of(&cratarr_core::serve::who::Who { user: user.name.clone(), admin: user.admin, scope: cratarr_core::serve::who::Scope::Control, home: cratarr_core::serve::proxy::at_home(&client) });
    match handle(&serve, &user, &method, &params, &headers, &acting).await {
        Ok(Answer::Json(body)) => json_response(api::ok(body)),
        Ok(Answer::Raw(r)) => r,
        Err(Failed(501, m)) => (StatusCode::NOT_IMPLEMENTED, axum::Json(api::error(0, &m))).into_response(),
        Err(Failed(code, message)) => json_response(api::error(code, &message)),
    }
}

fn is_form(headers: &HeaderMap) -> bool {
    headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|c| c.starts_with("application/x-www-form-urlencoded"))
}

fn json_response(v: Value) -> Response {
    axum::Json(v).into_response()
}

/// Runs blocking library work off the async threads.
pub(super) async fn blocking<T: Send + 'static>(f: impl FnOnce() -> anyhow::Result<T> + Send + 'static) -> Result<T, Failed> {
    cratarr_core::run::spawn_blocking(f).await.map_err(|e| Failed(0, e.to_string()))?.map_err(Failed::from)
}

/// The music folder a request limits itself to (`musicFolderId`: Cratarr's folder number plus one).
fn folder_of(p: &Params) -> Option<FolderKey> {
    p.number("musicFolderId").filter(|n| *n > 0).map(|n| FolderKey::of_row(n - 1))
}

/// A music folder's name for `user`: own music by whose it is (0101 point 9), any other by its folder.
fn folder_name(folder: &std::path::Path, own: Option<&std::path::Path>, user: &str) -> String {
    let name = folder.file_name().map_or_else(|| folder.display().to_string(), |n| n.to_string_lossy().to_string());
    match own {
        Some(_) if folder.parent() == own && name == user => cratarr_store::settings::YOUR_MUSIC.to_string(),
        Some(_) if folder.parent() == own => format!("{name}'s music"),
        _ => name,
    }
}

pub async fn handle(serve: &Arc<Serve>, user: &User, method: &str, p: &Params, headers: &HeaderMap, acting: &cratarr_core::serve::who::Acting) -> Result<Answer, Failed> {
    let s = serve.clone();
    let me = user.name.clone();
    match method {
        "ping" => Ok(Answer::Json(json!({}))),
        "getLicense" => Ok(Answer::Json(json!({ "license": { "valid": true } }))),
        "getOpenSubsonicExtensions" => Ok(Answer::Json(json!({ "openSubsonicExtensions": [
            { "name": "formPost", "versions": [1] },
            { "name": "indexBasedQueue", "versions": [1] },
            { "name": "playbackReport", "versions": [1] },
        ] }))),
        // Its roles as its permissions say (decision 0051): keeping tracks offline, playlists, public share links.
        "getUser" => {
            Ok(Answer::Json(json!({ "user": {
                "username": user.name, "adminRole": user.admin, "settingsRole": user.admin, "streamRole": true,
                "downloadRole": user.permissions.offline, "playlistRole": user.permissions.playlists, "coverArtRole": true,
                "commentRole": false, "podcastRole": false, "shareRole": user.permissions.links, "jukeboxRole": false,
                "uploadRole": false, "videoConversionRole": false, "scrobblingEnabled": true,
                "folder": serve.catalogue().folders().ids().map(|i| i.number() + 1).collect::<Vec<_>>(),
            } })))
        }
        "getMusicFolders" => {
            // Every library: the Library page's filter is that page's (the owner, 2026-11-07), and an app has its own.
            let own = serve.own_music();
            let folders: Vec<Value> = serve
                .catalogue()
                .folders()
                .iter()
                .map(|(i, f)| json!({ "id": i.number() + 1, "name": folder_name(f, own.as_deref(), &me) }))
                .collect();
            Ok(Answer::Json(json!({ "musicFolders": { "musicFolder": folders } })))
        }
        "getScanStatus" => Ok(Answer::Json(json!({ "scanStatus": { "scanning": serve.catalogue().doing().is_some() } }))),
        "startScan" => start_scan(serve, user),
        "getArtists" | "getIndexes" => {
            // getIndexes: nothing new since the client's copy (Navidrome's `ifModifiedSince`, `server/subsonic/browsing.go`).
            let built = serve.built_at();
            if method == "getIndexes" && p.number("ifModifiedSince").is_some_and(|since| since >= built * 1000) {
                return Ok(Answer::Json(json!({ "indexes": { "lastModified": built * 1000, "ignoredArticles": "The A An" } })));
            }
            let mut artists = blocking(move || s.library.album_artists_index()).await?;
            annotate_artists(serve, &me, &mut artists)?;
            let mut index: Vec<(String, Vec<Artist>)> = Vec::new();
            for a in artists {
                let letter = a.sort_name.chars().next().map_or("#".to_string(), |c| if c.is_alphabetic() { c.to_uppercase().collect() } else { "#".into() });
                match index.last_mut() {
                    Some((l, list)) if *l == letter => list.push(a),
                    _ => index.push((letter, vec![a])),
                }
            }
            let index: Vec<Value> = index.into_iter().map(|(name, artist)| json!({ "name": name, "artist": artist })).collect();
            let key = if method == "getIndexes" { "indexes" } else { "artists" };
            Ok(Answer::Json(json!({ key: { "ignoredArticles": "The A An", "lastModified": built * 1000, "index": index } })))
        }
        "getArtist" => {
            let id = p.get("id").ok_or_else(|| missing("id"))?.to_string();
            // ENT.4, ENT.10: an artist joined into another answers as that one, as a merged record does (RV3).
            let id = match cratarr_library::ids::artist_number(&id) {
                Some(a) => serve.catalogue().blocking(move |cat| cat.merged_artists()).await?.get(&a).map_or(id, |into| cratarr_library::ids::artist(*into)),
                None => id,
            };
            let mut artist = blocking(move || s.library.artist(&id)).await?.ok_or_else(|| not_found("Artist"))?;
            if let Some(albums) = artist.album.as_mut() {
                annotate_albums(serve, &me, albums)?;
            }
            annotate_artists(serve, &me, std::slice::from_mut(&mut artist))?;
            // NAMES.25 (T-NAMES-15): its plays are its tracks' plays, by its credits by id, worked out now; none read by artist.
            let (lib, of) = (serve.library.clone(), artist.id.clone());
            let songs = blocking(move || lib.artist_songs(&of)).await?;
            let plays: u32 = serve.userdata.blocking({ let me = me.to_owned(); let songs = songs.to_owned(); move |ud| ud.get(&AccountId::from_raw(me) /* I2: api next */, Kind::Song, &songs) }).await?.values().map(|a| a.play_count).sum();
            artist.play_count = (plays > 0).then_some(plays);
            Ok(Answer::Json(json!({ "artist": artist })))
        }
        // What online services know (biography, pictures, top songs). Navidrome asks Last.fm and Spotify when they are
        // set up and answers empty without them; Cratarr has none, so it answers so too. Similar artists come from the
        // radio's choice over the owner's own library (decision 0036).
        "getArtistInfo" | "getArtistInfo2" => {
            let id = p.get("id").ok_or_else(|| missing("id"))?.to_string();
            let count = p.size("count", 20, 100);
            // An unknown artist answers so before the radio's scorer runs.
            let (lib, wanted) = (s.library.clone(), id.clone());
            let artist = blocking(move || lib.artist(&wanted)).await?.ok_or_else(|| not_found("Artist"))?;
            let similar = cratarr_playing::app::radio::similar_artists(serve, &id, count, acting).await.unwrap_or_else(|e| {
                tracing::warn!(target: "subsonic", id = %id, reason = %e, "similar artists failed");
                Vec::new()
            });
            let lib = s.library.clone();
            let mut found = blocking(move || {
                let mut out = Vec::new();
                for a in &similar {
                    out.extend(lib.artist(a)?);
                }
                Ok(out)
            })
            .await?;
            for a in found.iter_mut() {
                a.album = None;
            }
            annotate_artists(serve, &me, &mut found)?;
            let mut info = json!({ "similarArtist": found });
            if let Some(mbid) = artist.music_brainz_id {
                info["musicBrainzId"] = mbid.into();
            }
            let mut out = json!({});
            out[if method == "getArtistInfo" { "artistInfo" } else { "artistInfo2" }] = info;
            Ok(Answer::Json(out))
        }
        "getAlbumInfo" | "getAlbumInfo2" => {
            let id = p.get("id").ok_or_else(|| missing("id"))?.to_string();
            let album = blocking(move || s.library.album(&id)).await?.ok_or_else(|| not_found("Album"))?;
            let mut info = json!({});
            if let Some(mbid) = album.music_brainz_id {
                info["musicBrainzId"] = mbid.into();
            }
            Ok(Answer::Json(json!({ "albumInfo": info })))
        }
        "getTopSongs" => Ok(Answer::Json(json!({ "topSongs": { "song": [] } }))),
        // Songs like a song, an album or an artist: the radio's Similar over the owner's own library (decision 0036).
        "getSimilarSongs" | "getSimilarSongs2" => {
            let id = p.get("id").ok_or_else(|| missing("id"))?.to_string();
            let count = p.size("count", 50, 50);
            let ids = cratarr_playing::app::radio::similar_songs(serve, &id, count, acting).await.unwrap_or_else(|e| {
                tracing::warn!(target: "subsonic", id = %id, reason = %e, "similar songs failed");
                Vec::new()
            });
            let mut songs = blocking(move || s.library.songs_by_id(&ids)).await?;
            annotate_songs(serve, &me, &mut songs)?;
            let mut out = json!({});
            out[if method == "getSimilarSongs" { "similarSongs" } else { "similarSongs2" }] = json!({ "song": songs });
            Ok(Answer::Json(out))
        }
        "getAlbum" => {
            let id = p.get("id").ok_or_else(|| missing("id"))?.to_string();
            let mut album = blocking(move || s.library.album(&id)).await?.ok_or_else(|| not_found("Album"))?;
            if let Some(songs) = album.song.as_mut() {
                annotate_songs(serve, &me, songs)?;
            }
            annotate_albums(serve, &me, std::slice::from_mut(&mut album))?;
            Ok(Answer::Json(json!({ "album": album })))
        }
        "getSong" => {
            let id = p.get("id").ok_or_else(|| missing("id"))?.to_string();
            let mut songs = blocking(move || s.library.songs_by_id(&[id])).await?;
            annotate_songs(serve, &me, &mut songs)?;
            let song = songs.pop().ok_or_else(|| not_found("Song"))?;
            Ok(Answer::Json(json!({ "song": song })))
        }
        "getGenres" => {
            let genres = blocking(move || s.library.genres()).await?;
            let genres: Vec<Value> = genres.into_iter().map(|(name, songs, albums)| json!({ "value": name, "songCount": songs, "albumCount": albums })).collect();
            Ok(Answer::Json(json!({ "genres": { "genre": genres } })))
        }
        "getAlbumList2" | "getAlbumList" => {
            let kind = p.get("type").ok_or_else(|| missing("type"))?.to_string();
            let size = p.size("size", 10, 500);
            let offset = p.size("offset", 0, usize::MAX);
            let folder = folder_of(p);
            let mut albums = match kind.as_str() {
                "starred" | "frequent" | "recent" | "highest" => {
                    let ids = serve.userdata.blocking({ let me = me.to_owned(); let kind = kind.to_owned(); let size = size.to_owned(); let offset = offset.to_owned(); move |ud| ud.album_list(&AccountId::from_raw(me.clone()) /* I2: api next */, &kind, size, offset) }).await?;
                    blocking(move || s.library.albums_by_id(&ids)).await?
                }
                other => {
                    let order = match other {
                        "newest" => AlbumOrder::Newest,
                        "alphabeticalByName" => AlbumOrder::ByName,
                        "alphabeticalByArtist" => AlbumOrder::ByArtist,
                        "random" => AlbumOrder::Random,
                        "byYear" => AlbumOrder::ByYear {
                            from: p.number("fromYear").ok_or_else(|| missing("fromYear"))?.max(0) as u32,
                            to: p.number("toYear").ok_or_else(|| missing("toYear"))?.max(0) as u32,
                        },
                        "byGenre" => AlbumOrder::ByGenre(p.get("genre").ok_or_else(|| missing("genre"))?.to_string()),
                        _ => return Err(Failed(0, format!("Unknown list type: {other}"))),
                    };
                    blocking(move || s.library.album_list(&order, size, offset, folder)).await?
                }
            };
            annotate_albums(serve, &me, &mut albums)?;
            if method == "getAlbumList" {
                // The folder-based form: each album as a directory.
                let albums: Vec<Value> = albums.iter().map(album_as_directory).collect();
                return Ok(Answer::Json(json!({ "albumList": { "album": albums } })));
            }
            Ok(Answer::Json(json!({ "albumList2": { "album": albums } })))
        }
        "getRandomSongs" => {
            let size = p.size("size", 10, 500);
            let genre = p.get("genre").map(str::to_string);
            let years = (p.number("fromYear").map(|y| y.max(0) as u32), p.number("toYear").map(|y| y.max(0) as u32));
            let folder = folder_of(p);
            // Never what the listener excluded from automatic picks (Cratarr's decision 0024, amended 2026-10-19).
            let excluded = match cratarr_crates::app::crates::CrateService::held_by(serve) {
                Some(pl) => pl.excluded_songs_of(Some(me.as_str())).await.unwrap_or_default(),
                None => Default::default(),
            };
            let more = excluded.len();
            let mut songs = blocking(move || s.library.random_songs(size + more, genre.as_deref(), years, folder)).await?;
            songs.retain(|x| !excluded.contains(&x.id));
            songs.truncate(size);
            annotate_songs(serve, &me, &mut songs)?;
            Ok(Answer::Json(json!({ "randomSongs": { "song": songs } })))
        }
        "getSongsByGenre" => {
            let genre = p.get("genre").ok_or_else(|| missing("genre"))?.to_string();
            let size = p.size("count", 10, 500);
            let offset = p.size("offset", 0, usize::MAX);
            let folder = folder_of(p);
            let mut songs = blocking(move || s.library.songs_by_genre(&genre, size, offset, folder)).await?;
            annotate_songs(serve, &me, &mut songs)?;
            Ok(Answer::Json(json!({ "songsByGenre": { "song": songs } })))
        }
        "getStarred2" | "getStarred" => {
            let (songs, albums, artists) = serve
                .userdata
                .blocking({
                    let me = me.to_owned();
                    move |ud| Ok((ud.starred(&AccountId::from_raw(me.clone()) /* I2: api next */, Kind::Song)?, ud.starred(&AccountId::from_raw(me.clone()) /* I2: api next */, Kind::Album)?, ud.starred(&AccountId::from_raw(me) /* I2: api next */, Kind::Artist)?))
                })
                .await?;
            let (mut songs, mut albums, mut artists) = blocking(move || {
                let artists: Vec<Artist> = artists.iter().filter_map(|id| s.library.artist(id).ok().flatten()).map(|mut a| {
                    a.album = None;
                    a
                }).collect();
                Ok((s.library.songs_by_id(&songs)?, s.library.albums_by_id(&albums)?, artists))
            })
            .await?;
            annotate_songs(serve, &me, &mut songs)?;
            annotate_albums(serve, &me, &mut albums)?;
            annotate_artists(serve, &me, &mut artists)?;
            let key = if method == "getStarred2" { "starred2" } else { "starred" };
            Ok(Answer::Json(json!({ key: { "artist": artists, "album": albums, "song": songs } })))
        }
        "search3" | "search2" => {
            let query = p.get("query").unwrap_or("").to_string();
            let counts = (
                (p.size("artistCount", 20, 500), p.size("artistOffset", 0, usize::MAX)),
                (p.size("albumCount", 20, 500), p.size("albumOffset", 0, usize::MAX)),
                (p.size("songCount", 20, 500), p.size("songOffset", 0, usize::MAX)),
            );
            let folder = folder_of(p);
            let (mut artists, mut albums, mut songs) = blocking(move || s.library.search(&query, counts.0, counts.1, counts.2, folder)).await?;
            annotate_artists(serve, &me, &mut artists)?;
            annotate_albums(serve, &me, &mut albums)?;
            annotate_songs(serve, &me, &mut songs)?;
            let key = if method == "search3" { "searchResult3" } else { "searchResult2" };
            Ok(Answer::Json(json!({ key: { "artist": artists, "album": albums, "song": songs } })))
        }
        "star" | "unstar" => {
            let on = method == "star";
            let songs = p.all("id");
            let (albums, artists) = (p.all("albumId"), p.all("artistId"));
            // `id` may name an album or an artist too (the folder-based form).
            let (mut song_ids, mut album_ids, mut artist_ids) = (Vec::new(), albums, artists);
            for id in songs {
                match id.get(..3) {
                    Some(cratarr_rules::ids::ALBUM) => album_ids.push(id),
                    Some(cratarr_rules::ids::ARTIST) => artist_ids.push(id),
                    _ => song_ids.push(id),
                }
            }
            // An app's saved list can hold an old id: left on it, a heart sits where no list shows it.
            let song_ids = blocking(move || Ok(song_ids.iter().map(|id| s.song_now(id)).collect::<Vec<_>>())).await?;
            // An artist joined into another: its star lands on that one (MATCH.8, MATCH.9).
            let merged = serve.catalogue().blocking(move |cat| cat.merged_artists()).await?;
            let artist_ids: Vec<String> = artist_ids.into_iter().map(|id| cratarr_library::ids::artist_number(&id).and_then(|a| merged.get(&a)).map_or(id, |into| cratarr_library::ids::artist(*into))).collect();
            serve.userdata.blocking({ let me = me.to_owned(); let song_ids = song_ids.to_owned(); let on = on.to_owned(); move |ud| ud.set_starred(&AccountId::from_raw(me) /* I2: api next */, Kind::Song, &song_ids, on) }).await?;
            serve.userdata.blocking({ let me = me.to_owned(); let album_ids = album_ids.to_owned(); let on = on.to_owned(); move |ud| ud.set_starred(&AccountId::from_raw(me) /* I2: api next */, Kind::Album, &album_ids, on) }).await?;
            serve.userdata.blocking({ let me = me.to_owned(); let artist_ids = artist_ids.to_owned(); let on = on.to_owned(); move |ud| ud.set_starred(&AccountId::from_raw(me) /* I2: api next */, Kind::Artist, &artist_ids, on) }).await?;
            // Changes made now (decision 0087): an older one an app's outbox sends later does not undo them. An artist's by its id
            // (UPG.5), as every heart of it is stamped.
            let marked = song_ids.iter().map(|id| ("track", id.clone()))
                .chain(album_ids.iter().map(|id| ("album", id.clone())))
                .chain(artist_ids.iter().map(|id| ("artist", id.clone())));
            for (what, id) in marked.collect::<Vec<_>>() {
                mark_now(serve, &me, ChangeKind::Favourite, &item_id(what, CRATARR, &id), Op::of(on));
            }
            Ok(Answer::Json(json!({})))
        }
        "setRating" => {
            let id = p.get("id").ok_or_else(|| missing("id"))?.to_string();
            let rating = p.number("rating").ok_or_else(|| missing("rating"))?.clamp(0, 5) as u8;
            let kind = match id.get(..3) {
                Some(cratarr_rules::ids::ALBUM) => Kind::Album,
                Some(cratarr_rules::ids::ARTIST) => Kind::Artist,
                _ => Kind::Song,
            };
            let id = if kind == Kind::Song { blocking(move || Ok(s.song_now(&id))).await? } else { id };
            serve.userdata.blocking({ let me = me.to_owned(); let kind = kind.to_owned(); let id = id.to_owned(); let rating = rating.to_owned(); move |ud| ud.set_rating(&AccountId::from_raw(me) /* I2: api next */, kind, &id, rating) }).await?;
            let named = match kind {
                Kind::Album => Some(("album", id)),
                // By its id (UPG.5), as its hearts are.
                Kind::Artist => Some(("artist", id)),
                _ => Some(("track", id)),
            };
            if let Some((what, id)) = named {
                mark_now(serve, &me, ChangeKind::Rating, &item_id(what, CRATARR, &id), Op::of(rating > 0));
            }
            Ok(Answer::Json(json!({})))
        }
        "scrobble" => {
            // A submission counts a play; `submission=false` says what plays now (`getNowPlaying`).
            if p.get("submission").is_some_and(|v| v == "false") {
                super::queues::now_playing_from_scrobble(serve, user, p).await?;
            } else {
                let times = p.all("time");
                for (i, id) in p.all("id").into_iter().enumerate() {
                    let at = times.get(i).and_then(|t| t.parse::<i64>().ok()).map_or_else(now, |ms| ms / 1000);
                    // One way in for listening (decision 0068).
                    cratarr_base::app::listening_base::heard(serve, &me, &id, &cratarr_store::userdata::Heard::counted(at)).await?;
                }
            }
            Ok(Answer::Json(json!({})))
        }
        "createBookmark" => {
            let id = p.get("id").ok_or_else(|| missing("id"))?.to_string();
            let position = p.number("position").ok_or_else(|| missing("position"))?.max(0) as u64;
            let lib = serve.library.clone();
            let song = id.clone();
            let (pid, _, _) = blocking(move || lib.play_targets(&song)).await?.ok_or_else(|| not_found("Song"))?;
            serve.userdata.blocking({ let me = me.to_owned(); let id = id.to_owned(); let pid = pid.to_owned(); let position = position.to_owned(); let comment = p.get("comment").unwrap_or_default().to_owned(); let by = p.get("c").map(str::to_owned); move |ud| ud.set_bookmark(&AccountId::from_raw(me.clone()) /* I2: api next */, &id, Some(&pid), position, &comment, by.as_deref().map(AccountId::from_raw).as_ref() /* I2: api next */) }).await?;
            Ok(Answer::Json(json!({})))
        }
        "getBookmarks" => {
            let marks = serve.userdata.blocking({ let me = me.to_owned(); move |ud| ud.bookmarks(&AccountId::from_raw(me.clone()) /* I2: api next */) }).await?;
            let ids: Vec<String> = marks.iter().map(|b| b.item.clone()).collect();
            let mut songs = blocking(move || s.library.songs_by_id(&ids)).await?;
            annotate_songs(serve, &me, &mut songs)?;
            // Bookmarks of songs the library no longer has are kept, not shown (as Navidrome's join leaves them out).
            let out: Vec<Value> = marks
                .iter()
                .filter_map(|b| {
                    let song = songs.iter().find(|x| x.id == b.item)?;
                    Some(json!({ "position": b.position_ms, "username": me, "comment": b.comment, "created": api::iso(b.created),
                        "changed": api::iso(b.changed), "entry": song }))
                })
                .collect();
            Ok(Answer::Json(json!({ "bookmarks": { "bookmark": out } })))
        }
        "deleteBookmark" => {
            let id = p.get("id").ok_or_else(|| missing("id"))?;
            serve.userdata.blocking({ let me = me.to_owned(); let id = id.to_owned(); move |ud| ud.delete_bookmark(&AccountId::from_raw(me.clone()) /* I2: api next */, &id) }).await?;
            Ok(Answer::Json(json!({})))
        }
        "getPlayQueue" => super::queues::get(serve, user, false, acting).await,
        "getPlayQueueByIndex" => super::queues::get(serve, user, true, acting).await,
        "savePlayQueue" => super::queues::save(serve, user, p, false),
        "savePlayQueueByIndex" => super::queues::save(serve, user, p, true),
        "getNowPlaying" => super::queues::now_playing(serve, user, acting).await,
        "reportPlayback" => super::queues::report_playback(serve, user, p).await,
        "download" if !user.permissions.offline => Err(not_permitted("keep tracks offline")),
        "createPlaylist" | "updatePlaylist" | "deletePlaylist" if !user.permissions.playlists => Err(not_permitted("change playlists")),
        "stream" | "download" => {
            let id = p.get("id").ok_or_else(|| missing("id"))?.to_string();
            let path = serve.song_path(&id, Some(&user.name)).await?.ok_or_else(|| not_found("Song"))?;
            Ok(Answer::Raw(cratarr_served::serve::files::serve_file(&path, headers, method == "download").await))
        }
        "getCoverArt" => {
            let id = p.get("id").ok_or_else(|| missing("id"))?.to_string();
            let size = p.number("size").filter(|n| *n > 0).map(|n| n as u32);
            Ok(Answer::Raw(serve.cover(&id, size, headers).await?))
        }
        "getPlaylists" => playlists_listed(serve, acting).await,
        "getPlaylist" => {
            let service = playlist_service(serve)?;
            let (name, lines) = playlist_named(&service, p.get("id"), acting).await?;
            let lines = serve.held.shown(&held_key(&service, &name, acting)?, lines);
            let mut songs = shown_songs(serve, &lines).await?;
            annotate_songs(serve, &me, &mut songs)?;
            let mut body = playlist_json(&service, &name, &songs, acting)?;
            // Asked by a name it had: answered under that id, the one the client keeps (its next listing has the new).
            body["id"] = p.get("id").unwrap_or_default().into();
            body["entry"] = serde_json::to_value(&songs)?;
            Ok(Answer::Json(json!({ "playlist": body })))
        }
        "createPlaylist" => {
            let service = playlist_service(serve)?;
            let add = lines_of_songs(serve, &p.all("songId")).await?;
            let name = match p.get("playlistId") {
                // With an id: the playlist's songs become these (lines of missing files stay).
                Some(id) => {
                    let (name, lines) = playlist_named(&service, Some(id), acting).await?;
                    // Its songs replaced: an emptying held for it comes to the same.
                    serve.held.take(&held_key(&service, &name, acting)?);
                    // Shown as they play now, edited as kept: line for line, so a position names the same song.
                    let shown = shown_flags(serve, &lines.now).await?;
                    let all: Vec<usize> = (0..shown.iter().filter(|s| **s).count()).collect();
                    let new = cratarr_served::serve::playlists::edited(&lines.kept, &shown, &all, &add);
                    if new != lines.kept {
                        service.set_entries(&name, &lines.kept, &new, acting).await.map_err(toggle_failed)?;
                    }
                    name
                }
                None => {
                    let wanted = p.get("name").filter(|n| !n.trim().is_empty()).ok_or_else(|| missing("name"))?;
                    let taken = service.own_names(acting).await.map_err(toggle_failed)?;
                    let name = cratarr_served::serve::playlists::new_name(wanted, &taken);
                    service.create_with(&name, &add, acting).await.map_err(toggle_failed)?;
                    service.id_of_name(&name, acting).map_err(toggle_failed)?
                }
            };
            let lines = service.lines(&name, acting).await.map_err(toggle_failed)?;
            let mut songs = shown_songs(serve, &lines.now).await?;
            annotate_songs(serve, &me, &mut songs)?;
            let mut body = playlist_json(&service, &name, &songs, acting)?;
            body["entry"] = serde_json::to_value(&songs)?;
            Ok(Answer::Json(json!({ "playlist": body })))
        }
        "updatePlaylist" => {
            let service = playlist_service(serve)?;
            let (name, _) = playlist_named(&service, p.get("playlistId"), acting).await?;
            let key = held_key(&service, &name, acting)?;
            let remove: Vec<usize> = p.all("songIndexToRemove").iter().filter_map(|i| i.trim().parse().ok()).collect();
            let add = lines_of_songs(serve, &p.all("songIdToAdd")).await?;
            let current = service.reach(&name, acting).map_err(toggle_failed)?.name;
            let renamed = p.get("name").filter(|n| !n.trim().is_empty() && *n != current);
            if !remove.is_empty() || !add.is_empty() {
                // Shown as they play now, edited as kept (as createPlaylist's).
                let lines = service.lines(&name, acting).await.map_err(toggle_failed)?;
                let shown = shown_flags(serve, &lines.now).await?;
                let lines = lines.kept;
                let emptied = serve.held.take(&key).filter(|e| e.before == lines).map(|e| e.after);
                match cratarr_served::serve::playlists::update_step(&lines, &shown, emptied, &remove, &add) {
                    cratarr_served::serve::playlists::Step::Hold(new) if renamed.is_none() => hold_emptying(serve, &service, &name, lines, new, acting),
                    cratarr_served::serve::playlists::Step::Hold(new) | cratarr_served::serve::playlists::Step::Write(new) => {
                        service.set_entries(&name, &lines, &new, acting).await.map_err(toggle_failed)?;
                    }
                    cratarr_served::serve::playlists::Step::Unchanged => {}
                }
            } else if renamed.is_some() {
                write_held(&service, &name, serve.held.take(&key), acting).await;
            }
            if let Some(wanted) = renamed {
                let taken: Vec<String> = service.own_names(acting).await.map_err(toggle_failed)?.into_iter().filter(|n| *n != current).collect();
                let new_name = cratarr_served::serve::playlists::new_name(wanted, &taken);
                if new_name != current {
                    service.rename(&name, &new_name, acting).await.map_err(toggle_failed)?;
                }
            }
            Ok(Answer::Json(json!({})))
        }
        "deletePlaylist" => {
            let service = playlist_service(serve)?;
            let (name, _) = playlist_named(&service, p.get("id"), acting).await?;
            serve.held.take(&held_key(&service, &name, acting)?);
            service.delete(&name, acting).await.map_err(toggle_failed)?;
            Ok(Answer::Json(json!({})))
        }
        _ => Err(Failed(501, format!("{method} is not implemented"))),
    }
}

/// Cratarr's own library, as the change log names its items' source.
const CRATARR: &str = cratarr_base::source::cratarr::KIND.id;

/// A Subsonic app's change, made now (decision 0087): kept as the item's last change. Not kept costs only that.
fn mark_now(serve: &Serve, me: &str, kind: ChangeKind, item: &str, op: Op) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    if let Err(e) = serve.userdata.mark_changed(&AccountId::from_raw(me) /* I2: api next */, kind, item, op, now) {
        tracing::warn!("subsonic: the change of {item} not kept: {e:#}");
    }
}

fn playlist_service(serve: &Serve) -> Result<Arc<cratarr_playlists::app::playlists::PlaylistService>, Failed> {
    cratarr_crates::app::crates::CrateService::held_by(serve).map(|c| c.playlists().clone()).ok_or_else(|| Failed(0, "Playlists are not ready yet".into()))
}

/// A playlist's key among everyone's (decision 0051: two accounts' playlists may have one name), for what is kept of
/// it here: an emptying held, when it was seen, its old names.
fn held_key(service: &cratarr_playlists::app::playlists::PlaylistService, id: &str, acting: &cratarr_core::serve::who::Acting) -> Result<String, Failed> {
    Ok(service.reach(id, acting).map_err(toggle_failed)?.key())
}

/// Holds a playlist's emptying for the call that refills it (`playlists::Held`); written on its own when none comes,
/// as the account that asked.
fn hold_emptying(serve: &Arc<Serve>, service: &Arc<cratarr_playlists::app::playlists::PlaylistService>, name: &str, before: Vec<String>, after: Vec<String>, acting: &cratarr_core::serve::who::Acting) {
    let Ok(key) = held_key(service, name, acting) else { return };
    let ticket = serve.held.hold(&key, before, after);
    // The asking account's, handed to the task (it was carried there before).
    let (serve, service, name, acting) = (serve.clone(), service.clone(), name.to_string(), acting.clone());
    cratarr_core::run::spawn(async move {
        tokio::time::sleep(cratarr_served::serve::playlists::REFILL_WAIT).await;
        write_held(&service, &name, serve.held.take_ticket(&key, ticket), &acting).await;
    });
}

/// Writes an emptying that was held (`None`: nothing held).
async fn write_held(service: &cratarr_playlists::app::playlists::PlaylistService, name: &str, held: Option<cratarr_served::serve::playlists::Emptied>, acting: &cratarr_core::serve::who::Acting) {
    if let Some(e) = held
        && let Err(err) = service.set_entries(name, &e.before, &e.after, acting).await
    {
        tracing::warn!(target: "subsonic", playlist = %name, reason = %err, "emptied playlist not written");
    }
}

/// The playlist a client means by an id, with its lines (as kept and as they play now, `PlaylistService::lines`): by its id; one
/// kept from before 0.16 by the name it had then, else (renamed since: clients keep a playlist's id across a rename) by where that
/// name leads.
async fn playlist_named(service: &cratarr_playlists::app::playlists::PlaylistService, id: Option<&str>, acting: &cratarr_core::serve::who::Acting) -> Result<(String, cratarr_store::playlists::Lines), Failed> {
    let name = playlist_name(id)?;
    match service.lines(&name, acting).await {
        Err(cratarr_store::app::error::ToggleError::UnknownPlaylist) => {
            let now = service.moved(&name).ok_or_else(|| not_found("Playlist"))?;
            let lines = service.lines(&now, acting).await.map_err(toggle_failed)?;
            Ok((now, lines))
        }
        found => Ok((name, found.map_err(toggle_failed)?)),
    }
}

/// `getPlaylists`: the asking account's playlists and the shared ones, each with its songs as they play now (`PlaylistService::lines`,
/// as the page shows them); one gone since the listing is not listed. Its own function so `handle` keeps to its complexity line
/// (decision 0114).
async fn playlists_listed(serve: &Arc<Serve>, acting: &cratarr_core::serve::who::Acting) -> Result<Answer, Failed> {
    let service = playlist_service(serve)?;
    let all = service.snapshot(acting).await.map_err(toggle_failed)?;
    let mut out = Vec::with_capacity(all.len());
    for (name, _, _) in all {
        let lines = match service.lines(&name, acting).await {
            Err(cratarr_store::app::error::ToggleError::UnknownPlaylist) => continue,
            read => read.map_err(toggle_failed)?,
        };
        let lines = serve.held.shown(&held_key(&service, &name, acting)?, lines);
        let songs = shown_songs(serve, &lines).await?;
        out.push(playlist_json(&service, &name, &songs, acting)?);
    }
    Ok(Answer::Json(json!({ "playlists": { "playlist": out } })))
}

fn playlist_name(id: Option<&str>) -> Result<String, Failed> {
    let id = id.ok_or_else(|| missing("id"))?;
    cratarr_served::serve::playlists::name_of(id).map(str::to_string).ok_or_else(|| not_found("Playlist"))
}

fn toggle_failed(e: cratarr_store::app::error::ToggleError) -> Failed {
    match e {
        cratarr_store::app::error::ToggleError::UnknownPlaylist => not_found("Playlist"),
        // Another's playlist (decision 0051): "not authorized for the given operation".
        cratarr_store::app::error::ToggleError::Forbidden(m) => Failed(50, m),
        other => Failed(0, other.to_string()),
    }
}

/// Which of a playlist's lines are songs the library has (the others are not shown).
async fn shown_flags(serve: &Arc<Serve>, lines: &[String]) -> Result<Vec<bool>, Failed> {
    let cat = serve.catalogue().clone();
    let lines = lines.to_vec();
    blocking(move || Ok(lines.iter().map(|l| cratarr_served::serve::playlists::song_of_line(&cat, l).is_some()).collect())).await
}

/// A playlist's songs in order: its lines the library has.
async fn shown_songs(serve: &Arc<Serve>, lines: &[String]) -> Result<Vec<Song>, Failed> {
    let (cat, lib) = (serve.catalogue().clone(), serve.library.clone());
    let lines = lines.to_vec();
    blocking(move || {
        let ids: Vec<String> = lines.iter().filter_map(|l| cratarr_served::serve::playlists::song_of_line(&cat, l)).collect();
        lib.songs_by_id(&ids)
    })
    .await
}

/// The playlist lines of songs a client named; songs the library does not know are left out.
async fn lines_of_songs(serve: &Arc<Serve>, songs: &[String]) -> Result<Vec<String>, Failed> {
    let cat = serve.catalogue().clone();
    let songs = songs.to_vec();
    blocking(move || Ok(songs.iter().filter_map(|s| cratarr_served::serve::playlists::line_of_song(&cat, s)).collect())).await
}

/// A playlist as OpenSubsonic shows it (`id`: as the asking account knows it): whose it is, shared (`public`) or not,
/// and read-only when it is another's (decision 0051).
fn playlist_json(service: &cratarr_playlists::app::playlists::PlaylistService, id: &str, songs: &[Song], acting: &cratarr_core::serve::who::Acting) -> Result<Value, Failed> {
    let r = service.reach(id, acting).map_err(toggle_failed)?;
    let (created, changed) = r.store.dates(&r.name).unwrap_or_default();
    let mut v = json!({
        "id": r.key(), "name": r.name, "owner": r.owner, "public": r.shared,
        "songCount": songs.len(), "duration": songs.iter().map(|s| s.duration).sum::<u64>(),
        "created": api::iso(created), "changed": api::iso(changed), "readonly": !r.mine,
    });
    if let Some(first) = songs.first() {
        v["coverArt"] = first.cover_art.clone().into();
    }
    Ok(v)
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// An album as the folder-based API shows it (`getAlbumList`): a directory.
fn album_as_directory(a: &Album) -> Value {
    json!({ "id": a.id, "parent": a.artist_id, "isDir": true, "title": a.name, "album": a.name, "artist": a.artist,
        "year": a.year, "genre": a.genre, "coverArt": a.cover_art, "created": a.created, "starred": a.starred,
        "userRating": a.user_rating, "playCount": a.play_count, "songCount": a.song_count, "duration": a.duration })
}

fn apply(a: Option<&Annotation>, starred: &mut Option<String>, plays: &mut Option<u32>, played: &mut Option<String>, rating: &mut Option<u8>) {
    let Some(a) = a else { return };
    *starred = a.starred_at.map(api::iso);
    *plays = (a.play_count > 0).then_some(a.play_count);
    *played = a.play_date.filter(|d| *d > 0).map(api::iso);
    *rating = (a.rating > 0).then_some(a.rating);
}

pub(super) fn annotate_songs(serve: &Serve, user: &str, songs: &mut [Song]) -> Result<(), Failed> {
    let ids: Vec<String> = songs.iter().map(|s| s.id.clone()).collect();
    let found = serve.userdata.get(&AccountId::from_raw(user) /* I2: api next */, Kind::Song, &ids)?;
    for s in songs {
        apply(found.get(&s.id), &mut s.starred, &mut s.play_count, &mut s.played, &mut s.user_rating);
    }
    Ok(())
}

fn annotate_albums(serve: &Serve, user: &str, albums: &mut [Album]) -> Result<(), Failed> {
    let ids: Vec<String> = albums.iter().map(|a| a.id.clone()).collect();
    let found = serve.userdata.get(&AccountId::from_raw(user) /* I2: api next */, Kind::Album, &ids)?;
    for a in albums {
        apply(found.get(&a.id), &mut a.starred, &mut a.play_count, &mut a.played, &mut a.user_rating);
    }
    Ok(())
}

fn annotate_artists(serve: &Serve, user: &str, artists: &mut [Artist]) -> Result<(), Failed> {
    let ids: Vec<String> = artists.iter().map(|a| a.id.clone()).collect();
    let found = serve.userdata.get(&AccountId::from_raw(user) /* I2: api next */, Kind::Artist, &ids)?;
    for a in artists {
        let (mut plays, mut played) = (None, None);
        apply(found.get(&a.id), &mut a.starred, &mut plays, &mut played, &mut a.user_rating);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cratarr_store::{catalogue::Catalogue, catalogue::FolderRules, catalogue::ServedRow};
    use cratarr_domain::list_values::Rules;
    use cratarr_store::userdata::AppQueue;
    use cratarr_store::serve::library::FolderRows;

    fn row(track: i64, rel: &str, tags: &[(&str, &str)]) -> ServedRow {
        ServedRow {
            rel: rel.into(),
            track: Some(track),
            born: Some(1_700_000_000 + track),
            format: Some("FLAC".into()),
            kbps: Some(900),
            duration_ms: Some(200_000),
            size: 1000,
            mtime: 1,
            tags: tags.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect(),
            analysis: None,
            ..ServedRow::default()
        }
    }

    fn server() -> (Arc<Serve>, User) {
        let cat = Arc::new(Catalogue::open(None, vec!["/music".into()]).unwrap());
        let serve = Serve::open(None, Rules::default(), &|_| None).unwrap();
        serve.attach_catalogue(cat);
        let t = |n: i64, title: &str| {
            row(n, &format!("Björk/Homogenic (1997)/0{n} {title}.flac"), &[
                ("title", title),
                ("artist", "Björk"),
                ("album", "Homogenic"),
                ("tracknumber", &n.to_string()),
                ("date", "1997"),
                ("genre", "Electronic"),
            ])
        };
        serve.library.refresh(&[FolderRows { folder: FolderKey::of_row(0), root: "/music".into(), rows: vec![t(1, "Hunter"), t(2, "Jóga")] }], &FolderRules::default()).unwrap();
        serve.users.set("me", "pw").unwrap();
        serve.sessions.set_required(false).unwrap();
        let me = serve.users.check(Some("me"), None, None, Some("pw")).unwrap();
        (serve, me)
    }

    async fn call(serve: &Arc<Serve>, me: &User, method: &str, query: &str) -> Value {
        match handle(serve, me, method, &Params::parse(Some(query), &[]), &HeaderMap::new(), &cratarr_core::serve::who::Acting::Cratarr).await {
            Ok(Answer::Json(v)) => v,
            Ok(Answer::Raw(_)) => panic!("{method} answered bytes"),
            Err(Failed(code, m)) => json!({ "error": code, "message": m }),
        }
    }

    #[tokio::test]
    async fn a_client_browses_the_library() {
        let (s, me) = server();
        assert_eq!(call(&s, &me, "ping", "").await, json!({}));
        let folders = call(&s, &me, "getMusicFolders", "").await;
        assert_eq!(folders["musicFolders"]["musicFolder"][0], json!({ "id": 1, "name": "music" }));
        let list = call(&s, &me, "getAlbumList2", "type=newest&size=5").await;
        let album = &list["albumList2"]["album"][0];
        assert_eq!((album["name"].as_str(), album["songCount"].as_u64(), album["year"].as_u64()), (Some("Homogenic"), Some(2), Some(1997)));
        let id = album["id"].as_str().unwrap().to_string();
        let full = call(&s, &me, "getAlbum", &format!("id={id}")).await;
        let songs = full["album"]["song"].as_array().unwrap();
        assert_eq!(songs.iter().map(|x| x["title"].as_str().unwrap()).collect::<Vec<_>>(), ["Hunter", "Jóga"]);
        assert_eq!(songs[0]["contentType"], "audio/flac");
        assert_eq!(songs[0]["duration"], 200);
        let artists = call(&s, &me, "getArtists", "").await;
        assert_eq!(artists["artists"]["index"][0]["name"], "B");
        let found = call(&s, &me, "search3", "query=joga").await;
        assert_eq!(found["searchResult3"]["song"][0]["title"], "Jóga");
        let everything = call(&s, &me, "search3", "query=&songCount=500").await;
        assert_eq!(everything["searchResult3"]["song"].as_array().unwrap().len(), 2, "an empty query lists all");
        let missing = call(&s, &me, "getAlbum", "id=al-nothing").await;
        assert_eq!(missing["error"], 70);
        let unknown = call(&s, &me, "getPodcasts", "").await;
        assert_eq!(unknown["error"], 501);
    }

    /// NAMES.25 (T-NAMES-15): an artist's plays are its tracks' plays, worked out at read by its credits by id; nothing stored by
    /// artist. Red first: no playCount on an artist.
    #[tokio::test]
    async fn an_artists_plays_are_its_tracks_plays() {
        let (s, me) = server();
        let found = call(&s, &me, "search3", "query=&songCount=500").await;
        let songs: Vec<String> = found["searchResult3"]["song"].as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap().to_string()).collect();
        for (i, song) in songs.iter().enumerate() {
            call(&s, &me, "scrobble", &format!("id={song}&time={}", 1_792_065_086_000u64 + i as u64 * 1_000)).await;
        }
        let artist = call(&s, &me, "getSong", &format!("id={}", songs[0])).await["song"]["artistId"].as_str().unwrap().to_string();
        let a = call(&s, &me, "getArtist", &format!("id={artist}")).await;
        assert_eq!(a["artist"]["playCount"].as_u64(), Some(songs.len() as u64), "{a}");
    }

    #[tokio::test]
    async fn stars_plays_and_the_play_queue_are_kept() {
        let (s, me) = server();
        let song = call(&s, &me, "search3", "query=hunter").await["searchResult3"]["song"][0]["id"].as_str().unwrap().to_string();
        let album = call(&s, &me, "getAlbumList2", "type=newest").await["albumList2"]["album"][0]["id"].as_str().unwrap().to_string();
        call(&s, &me, "star", &format!("id={song}&albumId={album}")).await;
        let starred = call(&s, &me, "getStarred2", "").await;
        assert_eq!(starred["starred2"]["song"][0]["id"], song.as_str());
        assert_eq!(starred["starred2"]["album"][0]["id"], album.as_str());
        assert!(starred["starred2"]["song"][0]["starred"].is_string());
        call(&s, &me, "scrobble", &format!("id={song}&time=1792065086000")).await;
        let again = call(&s, &me, "getSong", &format!("id={song}")).await;
        assert_eq!((again["song"]["playCount"].as_u64(), again["song"]["played"].as_str()), (Some(1), Some("2026-10-15T11:51:26Z")));
        let frequent = call(&s, &me, "getAlbumList2", "type=frequent").await;
        assert_eq!(frequent["albumList2"]["album"][0]["id"], album.as_str());
        call(&s, &me, "savePlayQueue", &format!("id={song}&current={song}&position=1500&c=Feishin")).await;
        let q = call(&s, &me, "getPlayQueue", "").await;
        assert_eq!((q["playQueue"]["current"].as_str(), q["playQueue"]["position"].as_u64()), (Some(song.as_str()), Some(1500)));
        assert_eq!(q["playQueue"]["entry"][0]["id"], song.as_str());
        call(&s, &me, "unstar", &format!("id={song}")).await;
        assert!(call(&s, &me, "getStarred2", "").await["starred2"]["song"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn each_app_gets_back_its_queue_and_the_last_saved_is_given() {
        let (s, me) = server();
        let album = call(&s, &me, "getAlbumList2", "type=newest").await["albumList2"]["album"][0]["id"].as_str().unwrap().to_string();
        let songs = call(&s, &me, "getAlbum", &format!("id={album}")).await;
        let ids: Vec<String> = songs["album"]["song"].as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap().to_string()).collect();
        let (h, j) = (ids[0].clone(), ids[1].clone());
        let ext = call(&s, &me, "getOpenSubsonicExtensions", "").await;
        let names: Vec<&str> = ext["openSubsonicExtensions"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"indexBasedQueue") && names.contains(&"playbackReport"), "{names:?}");
        // The same song twice: by index, the second copy plays.
        assert_eq!(call(&s, &me, "savePlayQueueByIndex", &format!("id={h}&id={j}&id={h}&currentIndex=2&position=1500.7&c=Feishin")).await, json!({}));
        let q = call(&s, &me, "getPlayQueueByIndex", "").await["playQueueByIndex"].clone();
        assert_eq!((q["currentIndex"].as_u64(), q["position"].as_u64(), q["changedBy"].as_str()), (Some(2), Some(1500), Some("Feishin")));
        assert_eq!(q["entry"].as_array().unwrap().len(), 3);
        assert_eq!(q["username"], "me");
        let q = call(&s, &me, "getPlayQueue", "").await["playQueue"].clone();
        assert_eq!(q["current"], h.as_str(), "by id: the song");
        assert_eq!(call(&s, &me, "savePlayQueueByIndex", &format!("id={h}&currentIndex=1&c=Feishin")).await["error"], 10, "not a place in it");
        // Another app's save is the last: it is given, and the first app's stays its own.
        let older = AppQueue { client: "Feishin".into(), songs: vec![h.clone(), j.clone()], current: Some(1), position_ms: 9, changed: 100 };
        s.userdata.save_app_queue(&AccountId::from_raw("me"), &older).unwrap();
        // One `id` with commas (Castafiore), and a gone song left out with the place moving along.
        call(&s, &me, "savePlayQueue", &format!("id=tr-999,{j}&current={j}&position=40&c=DSub")).await;
        let q = call(&s, &me, "getPlayQueueByIndex", "").await["playQueueByIndex"].clone();
        assert_eq!((q["changedBy"].as_str(), q["currentIndex"].as_u64(), q["entry"][0]["id"].as_str()), (Some("DSub"), Some(0), Some(j.as_str())));
        assert_eq!(s.userdata.app_queues(&AccountId::from_raw("me")).unwrap().iter().find(|q| q.client == "Feishin"), Some(&older));
        // A save without songs clears that app's; then the other is given.
        assert_eq!(call(&s, &me, "savePlayQueue", "c=DSub").await, json!({}));
        assert_eq!(call(&s, &me, "getPlayQueue", "").await["playQueue"]["changedBy"], "Feishin");
        assert_eq!(call(&s, &me, "savePlayQueue", "c=Feishin").await, json!({}));
        assert_eq!(call(&s, &me, "getPlayQueue", "").await, json!({}), "nothing saved");
    }

    #[tokio::test]
    async fn apps_reports_show_what_plays_and_a_stop_late_enough_counts() {
        let (s, me) = server();
        let song = call(&s, &me, "search3", "query=hunter").await["searchResult3"]["song"][0]["id"].as_str().unwrap().to_string();
        let plays = |v: &Value| v["song"]["playCount"].as_u64().unwrap_or(0);
        assert_eq!(call(&s, &me, "getNowPlaying", "").await, json!({ "nowPlaying": { "entry": [] } }));
        let report = |state: &str, at: u64, more: &str| format!("mediaId={song}&mediaType=song&positionMs={at}&state={state}&c=Feishin{more}");
        assert_eq!(call(&s, &me, "reportPlayback", &report("starting", 0, "")).await, json!({}));
        call(&s, &me, "reportPlayback", &report("playing", 30_000, "&playbackRate=1.0")).await;
        let now = call(&s, &me, "getNowPlaying", "").await["nowPlaying"]["entry"][0].clone();
        assert_eq!((now["id"].as_str(), now["playerName"].as_str(), now["state"].as_str()), (Some(song.as_str()), Some("Feishin"), Some("playing")));
        assert_eq!((now["username"].as_str(), now["minutesAgo"].as_u64()), (Some("me"), Some(0)));
        assert!(now["positionMs"].as_u64().unwrap() >= 30_000 && now["playerId"].as_i64().unwrap() >= 0);
        // Half of the 200 s song is the line.
        call(&s, &me, "reportPlayback", &report("stopped", 99_000, "")).await;
        assert_eq!(plays(&call(&s, &me, "getSong", &format!("id={song}")).await), 0, "stopped too early");
        assert_eq!(call(&s, &me, "getNowPlaying", "").await["nowPlaying"]["entry"], json!([]), "a stop ends it");
        call(&s, &me, "reportPlayback", &report("stopped", 100_000, "&ignoreScrobble=true")).await;
        assert_eq!(plays(&call(&s, &me, "getSong", &format!("id={song}")).await), 0, "told not to count");
        call(&s, &me, "reportPlayback", &report("stopped", 100_000, "")).await;
        assert_eq!(plays(&call(&s, &me, "getSong", &format!("id={song}")).await), 1);
        // Subsonic's "now playing" scrobble shows it and counts nothing.
        call(&s, &me, "scrobble", &format!("id={song}&submission=false&c=DSub")).await;
        let now = call(&s, &me, "getNowPlaying", "").await["nowPlaying"]["entry"][0].clone();
        // Its position runs on from 0 as time passes: a millisecond or more under load (the gate's first full run, 2026-12-07).
        assert_eq!(now["playerName"].as_str(), Some("DSub"));
        assert!(now["positionMs"].as_u64().is_some_and(|ms| ms < 1_000), "played from its start: {now}");
        assert_eq!(plays(&call(&s, &me, "getSong", &format!("id={song}")).await), 1);
        assert_eq!(call(&s, &me, "reportPlayback", "mediaId=tr-999&mediaType=song&positionMs=0&state=playing").await["error"], 70);
        assert_eq!(call(&s, &me, "reportPlayback", &report("rewinding", 0, "")).await["error"], 0);
        assert_eq!(call(&s, &me, "reportPlayback", &format!("mediaId={song}&mediaType=song&state=playing")).await["error"], 10);
    }

    #[tokio::test]
    async fn what_online_services_would_know_is_answered_empty() {
        let (s, me) = server();
        let artist = call(&s, &me, "getArtists", "").await["artists"]["index"][0]["artist"][0]["id"].as_str().unwrap().to_string();
        let info = call(&s, &me, "getArtistInfo2", &format!("id={artist}&count=20")).await;
        assert_eq!(info["artistInfo2"]["similarArtist"], json!([]));
        assert_eq!(call(&s, &me, "getArtistInfo2", "id=ar-nothing").await["error"], 70);
        let album = call(&s, &me, "getAlbumList2", "type=newest").await["albumList2"]["album"][0]["id"].as_str().unwrap().to_string();
        assert!(call(&s, &me, "getAlbumInfo2", &format!("id={album}")).await["albumInfo"].is_object());
        assert_eq!(call(&s, &me, "getSimilarSongs2", "id=tr-1").await, json!({ "similarSongs2": { "song": [] } }));
        assert_eq!(call(&s, &me, "getTopSongs", "artist=Björk").await, json!({ "topSongs": { "song": [] } }));
    }

    #[tokio::test]
    async fn a_position_is_kept_in_a_song_until_it_ends() {
        let (s, me) = server();
        let song = call(&s, &me, "search3", "query=hunter").await["searchResult3"]["song"][0]["id"].as_str().unwrap().to_string();
        assert_eq!(call(&s, &me, "createBookmark", &format!("id={song}&position=135000&c=Symfonium")).await, json!({}));
        let marks = call(&s, &me, "getBookmarks", "").await;
        let mark = &marks["bookmarks"]["bookmark"][0];
        assert_eq!((mark["position"].as_u64(), mark["username"].as_str(), mark["entry"]["id"].as_str()), (Some(135_000), Some("me"), Some(song.as_str())));
        assert_eq!(call(&s, &me, "createBookmark", "id=tr-999&position=1").await["error"], 70, "no such song");
        assert_eq!(call(&s, &me, "deleteBookmark", &format!("id={song}")).await, json!({}));
        assert_eq!(call(&s, &me, "deleteBookmark", &format!("id={song}")).await, json!({}), "safe to repeat");
        assert!(call(&s, &me, "getBookmarks", "").await["bookmarks"]["bookmark"].as_array().unwrap().is_empty());
    }

    #[test]
    fn parameters_repeat_and_forms_count() {
        let p = Params::parse(Some("id=1&id=2&u=me"), b"songId=3");
        assert_eq!(p.all("id"), ["1", "2"]);
        assert_eq!(p.get("songId"), Some("3"));
    }
}

/// SCENARIOS-S3 T2 (family 4a): the Subsonic accounts as their type are the `json!` they were.
#[cfg(test)]
mod answers_tests {
    #[test]
    fn the_subsonic_accounts_are_their_json_as_a_type() {
        let accounts = vec!["ann".to_string(), "bo".to_string()];
        assert_eq!(serde_json::to_value(super::SubsonicAccounts { accounts: accounts.clone() }).unwrap(), serde_json::json!({ "accounts": accounts }));
    }
}
