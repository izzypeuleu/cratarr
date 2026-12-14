//! One's own account and, for the administrators, everyone's (decision 0051, several users): `/api/me` (who one is and
//! the name one goes by, what one may do, whether one's OpenSubsonic password is set, one's devices and sign-ins, one's
//! room) and `/api/users` (the Users panel).
//! A room (AL01, `app::room`) is `{ size, used, full }` in bytes; none (`null`) for an administrator.
//! A device is a Play On player of the account's (`{ id, name, kind, online, last_seen }`, its id its name).
//! With signing in off (one user) there is no one to be: `/api/me` answers 404, and the page takes it for the owner.

use cratarr_served::serve::error_body::refused;
use cratarr_domain::ids::AccountId;
use cratarr_core::run::Blocking;
use std::collections::HashMap;
use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, put};
use cratarr_requests::app::room::Room;

use cratarr_served::serve::signin::session_of;
use cratarr_served::{serve::users::Permissions, serve::users::Refusal, serve::users::User};
use cratarr_served::{serve::now, serve::Serve};

pub fn router(serve: Arc<Serve>) -> Router {
    Router::new()
        .route("/api/me", get(me))
        .route("/api/me/password", put(change_own_password))
        .route("/api/me/subsonic-password", put(set_app_password))
        .route("/api/me/sessions/{id}", delete(end_own_session))
        .route("/api/me/devices/{id}", delete(forget_own_device))
        .route("/api/me/settings", get(own_settings).put(set_own_settings))
        .route("/api/me/history", delete(forget_own_history))
        .merge(
            Router::new()
                .route("/api/users", get(users).post(create_user))
                .route("/api/users/{name}/role", put(set_role))
                .route("/api/users/{name}/password", put(set_password))
                .route("/api/users/{name}/active", put(set_active))
                .route("/api/users/{name}/permissions", put(set_permissions))
                .route("/api/users/{name}/room", put(set_room))
                .route("/api/users/{name}/sessions/{id}", delete(end_session))
                .route("/api/users/{name}/devices/{id}", delete(forget_device))
                .layer(axum::middleware::from_fn_with_state(Some(serve.clone()), cratarr_served::serve::access::admin)),
        )
        .with_state(serve)
}

/// An account as `/api/me` and the Users panel see it (TYPED-CONTRACT-T1 rank 4, D8): one shape for both. `display_name`: the
/// name the directory gives it (null: none), which the page greets one with, else the name. `room`: its room (AL01), none
/// for an administrator.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct AccountView {
    pub name: String,
    pub display_name: Option<String>,
    pub admin: bool,
    pub active: bool,
    pub directory: bool,
    pub permissions: cratarr_served::serve::users::Permissions,
    pub own_library: Option<String>,
    pub app_password: bool,
    pub devices: Vec<AccountDevice>,
    pub sessions: Vec<AccountSession>,
    pub room: Option<Room>,
}

/// One of an account's devices: its Play On player.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct AccountDevice {
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    pub online: bool,
    pub last_seen: u64,
}

/// One of an account's sign-ins, the one the request came with marked `current`.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct AccountSession {
    pub id: String,
    pub device: String,
    pub created: i64,
    pub last_used: i64,
    pub current: bool,
}

/// Why there is no account to answer for (TYPED-CONTRACT-T1 D17): its `reason` tells a client which, its `error` says it.
/// `sign_in_off`: signing in is off, there is one user; `no_one_signed_in`: it is on, and no one is signed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum NoAccount {
    SignInOff,
    NoOneSignedIn,
}

/// The 404 where there is no account to answer for.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct NoAccountAnswer {
    pub error: &'static str,
    pub reason: NoAccount,
}

impl NoAccount {
    pub fn answer(self) -> NoAccountAnswer {
        let error = match self {
            NoAccount::SignInOff => "Signing in is off: there is one user.",
            NoAccount::NoOneSignedIn => "No one is signed in.",
        };
        NoAccountAnswer { error, reason: self }
    }
}

/// An account change refused, as the Users panel shows it.
fn refusal(r: Refusal) -> Response {
    let status = match r {
        Refusal::Bad(_) => StatusCode::BAD_REQUEST,
        Refusal::Conflict(_) => StatusCode::CONFLICT,
        Refusal::Missing => StatusCode::NOT_FOUND,
        Refusal::Unsaved => StatusCode::INTERNAL_SERVER_ERROR,
    };
    refused(status, r.message())
}

/// An account's sign-ins, the one this request came with marked `current`.
fn sessions_of(serve: &Serve, user: &str, current: Option<&str>) -> Vec<AccountSession> {
    serve
        .sessions
        .list(now())
        .unwrap_or_default()
        .into_iter()
        .filter(|s| s.user == user)
        .map(|s| AccountSession { current: current == Some(s.id.as_str()), id: s.id, device: s.device, created: s.created, last_used: s.last_used })
        .collect()
}

/// An account's devices: its Play On players.
fn devices_of(serve: &Serve, user: &str, acting: &cratarr_core::serve::who::Acting) -> Vec<AccountDevice> {
    let Some(on) = cratarr_playing::app::playon::PlayOn::held_by(serve) else { return Vec::new() };
    on.list_for(Some(user), acting)
        .into_iter()
        .map(|p| AccountDevice { id: p.name.clone(), name: p.name, kind: p.kind, online: p.online, last_seen: p.seen })
        .collect()
}

/// An account as the Users panel and `/api/me` show it (AccountView); its room from `rooms_of`.
fn view(serve: &Serve, u: &User, current: Option<&str>, room: Option<&Room>, acting: &cratarr_core::serve::who::Acting) -> AccountView {
    AccountView {
        name: u.name.clone(),
        display_name: u.display_name.clone(),
        admin: u.admin,
        active: u.active,
        directory: u.directory,
        permissions: u.permissions,
        own_library: serve.own_music().map(|o| o.join(&u.name)).filter(|p| p.is_dir()).map(|p| p.display().to_string()),
        app_password: !u.password.is_empty(),
        devices: devices_of(serve, &u.name, acting),
        sessions: sessions_of(serve, &u.name, current),
        room: room.copied(),
    }
}

/// The rooms of `users` (AL01), every one from one read, off the runtime: none for an administrator, and none where they could
/// not be read (said in the log).
async fn rooms_of(serve: &Arc<Serve>, users: &[User]) -> HashMap<String, Room> {
    let (s, us) = (serve.clone(), users.to_vec());
    match cratarr_core::run::spawn_blocking(move || cratarr_requests::app::room::rooms(&s, &us)).await.map_err(anyhow::Error::from).and_then(|r| r) {
        Ok(rooms) => rooms,
        Err(e) => {
            tracing::warn!("the accounts' rooms were not read: {e:#}");
            HashMap::new()
        }
    }
}

async fn me(State(serve): State<Arc<Serve>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, headers: HeaderMap) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    // Off, one still signed in is that account all the same (`access::require`): the page must show what they may,
    // not the administrator's (a test account's phone showed the server's settings, each refused, 2026-10-24).
    if !serve.sign_in_required() && session_of(&serve, &headers).is_none() {
        return (StatusCode::NOT_FOUND, axum::Json(NoAccount::SignInOff.answer())).into_response();
    }
    let Some(u) = serve.account_for(acting).and_then(|n| serve.users.get(n.as_str())) else { return (StatusCode::NOT_FOUND, axum::Json(NoAccount::NoOneSignedIn.answer())).into_response() };
    let current = session_of(&serve, &headers).map(|s| s.id);
    let rooms = rooms_of(&serve, std::slice::from_ref(&u)).await;
    axum::Json(view(&serve, &u, current.as_deref(), rooms.get(&u.name), acting)).into_response()
}

#[derive(serde::Deserialize)]
struct AppPassword {
    password: String,
}

/// One's own OpenSubsonic password, for an account from the directory (none until then: its apps sign in with this). A
/// Cratarr account's own password is its OpenSubsonic one too (`/api/me/password`). Asked with a sign-in and the
/// password it signs in with (`current`), as what it sets is a lasting way in: a key, or a page left open, may not make
/// one.
async fn set_app_password(State(serve): State<Arc<Serve>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, headers: HeaderMap, axum::Json(b): axum::Json<OwnPassword>) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    if !cratarr_served::serve::access::signed_in(&serve, acting) {
        return refused(StatusCode::FORBIDDEN, "This takes a sign-in, not a key.");
    }
    let Some(me) = serve.account_for(acting) else { return (StatusCode::NOT_FOUND, axum::Json(NoAccount::NoOneSignedIn.answer())).into_response() };
    if serve.users.get(me.as_str()).is_some_and(|u| !u.directory) {
        return refused(StatusCode::CONFLICT, "Your password is your app password too: change that.");
    }
    if let Err(r) = cratarr_served::serve::access::reauthenticate(&serve, &headers, &b.current).await {
        return r;
    }
    match serve.users.set_app_password(me.as_str(), &b.password) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(why) => refused(StatusCode::BAD_REQUEST, why),
    }
}

async fn end_own_session(State(serve): State<Arc<Serve>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let Some(me) = serve.account_for(acting) else { return (StatusCode::NOT_FOUND, axum::Json(NoAccount::NoOneSignedIn.answer())).into_response() };
    end(&serve, me.as_str(), &id)
}

/// Ends `user`'s sign-in `id`; not found when it is someone else's.
fn end(serve: &Serve, user: &str, id: &str) -> Response {
    let theirs = serve.sessions.list(now()).ok().and_then(|l| l.into_iter().find(|s| s.id == id)).is_some_and(|s| s.user == user);
    if !theirs {
        return refused(StatusCode::NOT_FOUND, "No such sign-in.");
    }
    match serve.sessions.revoke(id) {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => refused(StatusCode::INTERNAL_SERVER_ERROR, &format!("{e:#}")),
    }
}

async fn forget_own_device(State(serve): State<Arc<Serve>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(id): Path<String>) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let Some(me) = serve.account_for(acting) else { return (StatusCode::NOT_FOUND, axum::Json(NoAccount::NoOneSignedIn.answer())).into_response() };
    forget(&serve, me.as_str(), &id)
}

/// Forgets `user`'s device `id` (its queue with it); not found when it is someone else's.
fn forget(serve: &Serve, user: &str, id: &str) -> Response {
    let Some(on) = cratarr_playing::app::playon::PlayOn::held_by(serve) else { return refused(StatusCode::NOT_FOUND, "No such device.") };
    match on.forget(id, user) {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => refused(StatusCode::NOT_FOUND, "No such device."),
        Err(e) => refused(StatusCode::CONFLICT, &e.to_string()),
    }
}

async fn forget_device(State(serve): State<Arc<Serve>>, Path((name, id)): Path<(String, String)>) -> Response {
    forget(&serve, &name, &id)
}

/// "Delete play history" (0.9.5): the account's plays and what was made of them; its favourites, ratings and
/// exclusions stay. The page asks once more before.
/// What `DELETE /api/me/history` answers (SCENARIOS-S3 T2: generated for the page): how many plays went.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
struct HistoryRemoved {
    removed: usize,
}

async fn forget_own_history(State(serve): State<Arc<Serve>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let Some(me) = serve.account_for(acting) else { return (StatusCode::NOT_FOUND, axum::Json(NoAccount::NoOneSignedIn.answer())).into_response() };
    let ud = serve.userdata.clone();
    match cratarr_core::run::spawn_blocking(move || ud.forget_history(&me)).await {
        Ok(Ok(removed)) => axum::Json(HistoryRemoved { removed }).into_response(),
        Ok(Err(e)) => refused(StatusCode::INTERNAL_SERVER_ERROR, &format!("{e:#}")),
        Err(e) => refused(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

/// One's own settings (decision 0051's split: the server's are the administrators', these each user's): what the apps
/// keep for the account (Radio's and Autoplay's defaults, leaving favourites out, and the like), as `{ version, settings }`.
/// The server reads two of them (decision 0079): `followable` (Others may follow me; absent: off) and `auto_accept`
/// (the users whose queue requests go straight in).
/// Signed in or not: while signing in is off, the owner's.
async fn own_settings(State(serve): State<Arc<Serve>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let Some(me) = serve.account_for(acting) else { return (StatusCode::NOT_FOUND, axum::Json(NoAccount::NoOneSignedIn.answer())).into_response() };
    // ST1.5: the user data read off the async workers.
    let userdata = serve.userdata.clone();
    match cratarr_core::run::spawn_blocking(move || userdata.settings_of(&me)).await {
        Ok(Ok((version, settings))) => axum::Json(OwnSettingsAnswer { version, settings }).into_response(),
        Ok(Err(e)) => refused(StatusCode::INTERNAL_SERVER_ERROR, &format!("{e:#}")),
        Err(e) => refused(StatusCode::INTERNAL_SERVER_ERROR, &format!("{e:#}")),
    }
}

/// `base`: the version last had (0 while none is kept); `settings`: all of them, as the app keeps them.
#[derive(serde::Deserialize)]
struct SettingsBody {
    base: i64,
    settings: serde_json::Map<String, serde_json::Value>,
}

/// The most one's settings may hold, as JSON (bytes).
const SETTINGS_BYTES: usize = 16 * 1024;

async fn set_own_settings(State(serve): State<Arc<Serve>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, axum::Json(b): axum::Json<SettingsBody>) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let Some(me) = serve.account_for(acting) else { return (StatusCode::NOT_FOUND, axum::Json(NoAccount::NoOneSignedIn.answer())).into_response() };
    let settings = serde_json::Value::Object(b.settings);
    if settings.to_string().len() > SETTINGS_BYTES {
        return refused(StatusCode::PAYLOAD_TOO_LARGE, "Those settings are too large to keep.");
    }
    match serve.userdata.blocking({ let me = me.to_owned(); let base = b.base.to_owned(); let settings = settings.to_owned(); move |ud| ud.put_settings(&me, base, &settings) }).await {
        Ok(Ok(version)) => {
            // "Others may follow me" off (decision 0079): whoever follows them follows no one now.
            if settings["followable"].as_bool() != Some(true)
                && let Some(on) = cratarr_playing::app::playon::PlayOn::held_by(&serve)
            {
                on.end_following_of(me.as_str());
            }
            axum::Json(OwnSettingsSaved { version }).into_response()
        }
        Ok(Err(cratarr_store::userdata::Stale)) => refused(StatusCode::CONFLICT, "They changed meanwhile."),
        Err(e) => refused(StatusCode::INTERNAL_SERVER_ERROR, &format!("{e:#}")),
    }
}

#[derive(serde::Deserialize)]
struct OwnPassword {
    current: String,
    password: String,
}

/// One's own password, for a Cratarr account (any user; the directory keeps its own accounts'): the current one asked.
/// The other sign-ins end.
async fn change_own_password(State(serve): State<Arc<Serve>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, headers: HeaderMap, axum::Json(b): axum::Json<OwnPassword>) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    if !cratarr_served::serve::access::signed_in(&serve, acting) {
        return refused(StatusCode::FORBIDDEN, "This takes a sign-in, not a key.");
    }
    let Some(me) = serve.account_for(acting) else { return (StatusCode::NOT_FOUND, axum::Json(NoAccount::NoOneSignedIn.answer())).into_response() };
    if serve.users.get(me.as_str()).is_some_and(|u| u.directory) {
        return refused(StatusCode::CONFLICT, "Set in the directory.");
    }
    if let Err(why) = serve.users.change_password(me.as_str(), &b.current, &b.password) {
        let status = if why == "The current password is wrong." { StatusCode::FORBIDDEN } else { StatusCode::BAD_REQUEST };
        return refused(status, why);
    }
    let keep = session_of(&serve, &headers).map(|s| s.id);
    let _ = serve.sessions.blocking({ let me = me.to_owned(); let keep = keep.clone(); move |ses| ses.revoke_user(me.as_str(), keep.as_deref()) }).await;
    StatusCode::NO_CONTENT.into_response()
}

#[derive(serde::Deserialize)]
struct NewUser {
    name: String,
    password: String,
    #[serde(default)]
    admin: bool,
}

/// A new Cratarr account (decision 0051, amended): answered as the Users panel shows it.
async fn create_user(State(serve): State<Arc<Serve>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, axum::Json(b): axum::Json<NewUser>) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    match serve.users.create(&b.name, &b.password, b.admin) {
        Ok(u) => {
            tracing::info!(target: "signin", user = %u.name, admin = u.admin, "account made");
            serve.others_own_off(&u.name);
            let rooms = rooms_of(&serve, std::slice::from_ref(&u)).await;
            axum::Json(view(&serve, &u, None, rooms.get(&u.name), acting)).into_response()
        }
        Err(r) => refusal(r),
    }
}

#[derive(serde::Deserialize)]
struct Role {
    admin: bool,
}

async fn set_role(State(serve): State<Arc<Serve>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(name): Path<String>, axum::Json(b): axum::Json<Role>) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    match serve.users.set_admin(&name, b.admin, serve.account_for(acting).as_ref().map(AccountId::as_str)) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(r) => refusal(r),
    }
}

/// A Cratarr account's password, set by an administrator: its sign-ins end (the administrator's own, when it is theirs,
/// stays).
async fn set_password(State(serve): State<Arc<Serve>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, headers: HeaderMap, Path(name): Path<String>, axum::Json(b): axum::Json<AppPassword>) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    if let Err(r) = serve.users.set_password(&name, &b.password) {
        return refusal(r);
    }
    let keep = (serve.account_for(acting).as_ref().map(AccountId::as_str) == Some(name.as_str())).then(|| session_of(&serve, &headers).map(|s| s.id)).flatten();
    let _ = serve.sessions.blocking({ let name = name.to_owned(); let keep = keep.clone(); move |ses| ses.revoke_user(&name, keep.as_deref()) }).await;
    StatusCode::NO_CONTENT.into_response()
}

#[derive(serde::Deserialize)]
struct Active {
    active: bool,
}

/// A Cratarr account removed (inactive, its data kept) or restored.
async fn set_active(State(serve): State<Arc<Serve>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, Path(name): Path<String>, axum::Json(b): axum::Json<Active>) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    match serve.users.set_active(&name, b.active, serve.account_for(acting).as_ref().map(AccountId::as_str)) {
        Ok(changed) => {
            if changed && !b.active {
                let ended = left(&serve, &name, acting).await;
                tracing::warn!(target: "signin", user = %name, sessions = ended, "account removed: deactivated");
            } else if changed {
                tracing::info!(target: "signin", user = %name, "account restored");
            }
            StatusCode::NO_CONTENT.into_response()
        }
        Err(r) => refusal(r),
    }
}

/// An account that may no longer use Cratarr (removed, or out of the directory's group): its sign-ins end and its
/// devices stop playing for it (paused: their queues stay, as its data does). Returns how many sign-ins ended.
async fn left(serve: &Serve, name: &str, acting: &cratarr_core::serve::who::Acting) -> usize {
    let ended = serve.sessions.blocking({ let name = name.to_owned(); move |ses| ses.revoke_user(&name, None) }).await.unwrap_or(0);
    // Its jobs asked to stop (RN's AC6): none of an account that is gone goes on.
    cratarr_runner::runner().stop_account(name);
    if let Some(on) = cratarr_playing::app::playon::PlayOn::held_by(serve) {
        for p in on.list_for(Some(name), acting).into_iter().filter(|p| p.online && p.playing) {
            if let Err(e) = on.command(&p.name, cratarr_base::app::playon_base::Command::Pause, acting).await {
                tracing::warn!(target: "signin", user = %name, player = %p.name, "could not stop its player: {e}");
            }
        }
    }
    ended
}

async fn users(State(serve): State<Arc<Serve>>, who: Option<axum::Extension<cratarr_core::serve::who::Who>>, headers: HeaderMap) -> Response {
    // Who acts: who the access check let through (A2), else Cratarr's own work (an open route).
    let acting = &who.map_or(cratarr_core::serve::who::Acting::Cratarr, |axum::Extension(w)| cratarr_core::serve::who::Acting::of(&w));
    let current = session_of(&serve, &headers).map(|s| s.id);
    let all = serve.users.all();
    let rooms = rooms_of(&serve, &all).await;
    let users: Vec<_> = all.iter().map(|u| view(&serve, u, current.as_deref(), rooms.get(&u.name), acting)).collect();
    axum::Json(UsersAnswer { users }).into_response()
}

/// Every account, for the administrators' Users panel.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct UsersAnswer {
    pub users: Vec<AccountView>,
}

/// One's own settings (decision 0051), one object per account as the pages and the app name its parts; `version` counts
/// its saves (0: none kept yet).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct OwnSettingsAnswer {
    pub version: i64,
    #[cfg_attr(test, ts(type = "Record<string, unknown>"))]
    pub settings: serde_json::Value,
}

/// One's own settings kept: the version they are now.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct OwnSettingsSaved {
    pub version: i64,
}

/// An account's room, set by an administrator (AL01; 0084: per user, in the Users panel): GB with decimals (OQ-R5), kept in bytes
/// (1 GB = 10^9). Kept on an administrator too, for when it is a user again (OQ-R3). Anything but a number from 0 is refused with 400
/// (AL04.4, `room::gb_given`), the old room kept.
async fn set_room(State(serve): State<Arc<Serve>>, Path(name): Path<String>, axum::Json(b): axum::Json<serde_json::Value>) -> Response {
    let Some(gb) = cratarr_requests::app::room::gb_given(&b) else { return refused(StatusCode::BAD_REQUEST, "Give the room in GB, from 0.") };
    match serve.users.set_room(&name, (gb * cratarr_requests::app::room::GB as f64).round() as u64) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(r) => refusal(r),
    }
}

async fn set_permissions(State(serve): State<Arc<Serve>>, Path(name): Path<String>, axum::Json(p): axum::Json<Permissions>) -> Response {
    match serve.users.set_permissions(&name, p) {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => refused(StatusCode::NOT_FOUND, "No such user."),
        Err(e) => refused(StatusCode::INTERNAL_SERVER_ERROR, &format!("{e:#}")),
    }
}

async fn end_session(State(serve): State<Arc<Serve>>, Path((name, id)): Path<(String, String)>) -> Response {
    end(&serve, &name, &id)
}

/// The hourly check (decision 0051): who is still in the directory's group, who of them is an administrator, and the
/// name each goes by (kept on any account of theirs, Cratarr's own of the same name too). One who left can no longer
/// sign in; their sign-ins end and their kept password stops standing in when the directory is down; their data stays.
/// Nothing changes when the directory cannot be asked.
pub async fn check_directory(serve: &Serve) {
    let Some((members, admins)) = serve.directory.census().await else { return };
    for u in serve.users.all() {
        if let Some(m) = members.iter().find(|m| m.name == u.name) {
            let display_name = m.display_name.as_deref();
            let kept = if u.directory && u.active && u.admin != admins.iter().any(|a| a == &u.name) {
                serve.users.from_directory(&u.name, !u.admin, display_name).map(|_| ())
            } else {
                serve.users.set_display_name(&u.name, display_name).map(|_| ())
            };
            if let Err(e) = kept {
                tracing::warn!(target: "signin", user = %u.name, "could not keep what the directory says of the account: {e:#}");
            }
            continue;
        }
        if !u.directory {
            continue;
        }
        match serve.users.deactivate(&u.name) {
            Ok(true) => {
        // The directory's own check: Cratarr's own work, as before (no request).
                let ended = left(serve, &u.name, &cratarr_core::serve::who::Acting::Cratarr).await;
                serve.directory.forget_account(&u.name);
                tracing::warn!(target: "signin", user = %u.name, sessions = ended, "left the directory's group: deactivated");
            }
            Ok(false) => {}
            Err(e) => tracing::warn!(target: "signin", user = %u.name, "could not deactivate: {e:#}"),
        }
    }
}

/// The directory's check as a schedule on the runner (SCENARIOS-RN2 RN2.1): its kind, and its hour.
pub const DIRECTORY_KIND: &str = "directory";
pub const DIRECTORY_EVERY: std::time::Duration = std::time::Duration::from_secs(3600);

/// Runs the check every hour, the first at once (the owner: "it will hardly ever happen. Maybe every hour is fine"): a schedule on
/// the runner, its round a job only while a directory is switched on.
pub fn watch_directory(serve: Arc<Serve>) {
    let due = move || {
        let serve = serve.clone();
        async move { serve.directory.config().enabled.then(|| (DIRECTORY_KIND.to_string(), serve)) }
    };
    let when = cratarr_runner::When::every(DIRECTORY_EVERY).first(std::time::Duration::ZERO);
    if let Err(e) = cratarr_runner::runner().every_with(DIRECTORY_KIND, when, due, |serve: Arc<Serve>, _| async move {
        check_directory(&serve).await;
        Ok(())
    }) {
        tracing::warn!(target: "signin", "the directory's check not scheduled: {e}");
    }
}

#[cfg(test)]
mod t1_tests {
    use super::*;
    use serde_json::json;
    use serde_json::to_value;

    /// `name`'s type as ts-rs writes it, afresh.
    fn written<T: ts_rs::TS + 'static>(name: &str) -> String {
        let out = std::env::temp_dir().join(format!("cratarr-t1-{name}-{}", std::process::id()));
        T::export_all(&ts_rs::Config::from_env().with_out_dir(&out)).unwrap();
        let text = std::fs::read_to_string(out.join(format!("{name}.ts"))).unwrap();
        std::fs::remove_dir_all(&out).ok();
        text
    }

    /// TYPED-CONTRACT-T1 rank 4 (D8, D17): the account as its type is the `json!` `view` built, value for value, its devices'
    /// and sign-ins' too; and where there is none, the 404 says which by its reason, its text as it was.
    #[test]
    fn an_account_is_its_json_as_a_type_and_no_account_says_why() {
        let permissions = cratarr_served::serve::users::Permissions::default();
        let device = AccountDevice { id: "Phone".into(), name: "Phone".into(), kind: "app", online: true, last_seen: 1_760_000_000 };
        let session = AccountSession { id: "s1".into(), device: "Firefox on Windows".into(), created: 1_759_000_000, last_used: 1_760_000_000, current: true };
        assert_eq!(to_value(&device).unwrap(), json!({ "id": "Phone", "name": "Phone", "kind": "app", "online": true, "last_seen": 1_760_000_000u64 }), "a device");
        assert_eq!(
            to_value(&session).unwrap(),
            json!({ "id": "s1", "device": "Firefox on Windows", "created": 1_759_000_000i64, "last_used": 1_760_000_000i64, "current": true }),
            "a sign-in"
        );
        let room = Room { size: 100, used: 40, full: false };
        for (display_name, own_library, room) in [(None, None, None), (Some("Ann B".to_string()), Some("/music/own/ann".to_string()), Some(room))] {
            let account = AccountView {
                name: "ann".into(),
                display_name: display_name.clone(),
                admin: false,
                active: true,
                directory: true,
                permissions,
                own_library: own_library.clone(),
                app_password: true,
                devices: vec![device.clone()],
                sessions: vec![session.clone()],
                room,
            };
            let was = json!({
                "name": "ann", "display_name": display_name, "admin": false, "active": true, "directory": true, "permissions": permissions,
                "own_library": own_library, "app_password": true, "devices": [to_value(&device).unwrap()], "sessions": [to_value(&session).unwrap()],
                "room": room,
            });
            assert_eq!(to_value(&account).unwrap(), was, "an account");
        }
        let view = written::<AccountView>("AccountView");
        for pin in ["name: string,", "display_name: string | null,", "permissions: Permissions,", "devices: Array<AccountDevice>,", "sessions: Array<AccountSession>,", "room: Room | null,"] {
            assert!(view.contains(pin), "AccountView holds `{pin}`:\n{view}");
        }

        assert_eq!(to_value(NoAccount::SignInOff.answer()).unwrap(), json!({ "error": "Signing in is off: there is one user.", "reason": "sign_in_off" }));
        assert_eq!(to_value(NoAccount::NoOneSignedIn.answer()).unwrap(), json!({ "error": "No one is signed in.", "reason": "no_one_signed_in" }));
        assert!(written::<NoAccountAnswer>("NoAccountAnswer").contains("reason: NoAccount,"));
        assert!(written::<NoAccount>("NoAccount").contains(r#""sign_in_off" | "no_one_signed_in""#));
    }
}

/// SCENARIOS-S3 T2 (family 4a): the users and one's own settings, each as its type, are the `json!` they were.
#[cfg(test)]
mod answers_tests {
    use serde_json::{json, to_value};

    #[test]
    fn the_users_and_own_settings_are_their_json_as_types() {
        assert_eq!(to_value(super::UsersAnswer { users: vec![] }).unwrap(), json!({ "users": [] }), "no users");
        let settings = json!({ "followable": true, "page": { "dense": false } });
        assert_eq!(
            to_value(super::OwnSettingsAnswer { version: 3, settings: settings.clone() }).unwrap(),
            json!({ "version": 3, "settings": settings }),
            "one's own settings"
        );
        assert_eq!(to_value(super::OwnSettingsSaved { version: 4 }).unwrap(), json!({ "version": 4 }), "kept");
    }
}
