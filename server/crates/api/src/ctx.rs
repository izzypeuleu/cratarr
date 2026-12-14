//! What a request reaches (the audit, 0.10): the app, Cratarr's own library, the players and who asks, handed to each
//! handler instead of read from process-wide statics. What a handler uses is in its signature, and a test hands it its
//! own.

use cratarr_domain::ids::AccountId;
use std::convert::Infallible;
use std::sync::Arc;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use cratarr_app::app::App;
use cratarr_store::app::error::ToggleError;
use cratarr_served::serve::Serve;
use cratarr_store::serve::listener::Listener;
use cratarr_core::{serve::who, serve::who::Who};

/// A handler's way to the app (`api::router`'s state), Cratarr's own library, sync play and who asks.
#[derive(Clone)]
pub struct Ctx {
    pub app: Arc<App>,
    /// Cratarr's own library (decision 0030): `main` always opens it; none only where a test builds the app without it.
    pub served: Option<Arc<Serve>>,
    /// Who the request is for (`access::require`); none on an open route.
    pub who: Option<Who>,
    /// Who acts (A2): the request's account, else Cratarr's own work (an open route); what every reader below is handed.
    pub acting: who::Acting,
}

impl Ctx {
    /// The context of a request for `who` (none: no one asks).
    pub fn of(app: &Arc<App>, who: Option<Who>) -> Self {
        let acting = who.as_ref().map_or(who::Acting::Cratarr, who::Acting::of);
        Self { app: app.clone(), served: app.served.clone(), who, acting }
    }

    /// Cratarr's own library, or the refusal every handler gives without it.
    pub fn serve(&self) -> Result<Arc<Serve>, ToggleError> {
        self.served.clone().ok_or_else(|| ToggleError::Refused("Cratarr's own library is not open.".into()))
    }

    /// The account the request acts for (`Serve::user_for`): none without Cratarr's own library.
    pub fn account(&self) -> Option<AccountId> {
        self.served.as_ref().and_then(|s| s.user_for(self.who.as_ref()))
    }

    /// Who a stream is for: read here, before the blocking work, which has no request of its own.
    pub fn listener(&self) -> Listener {
        self.served.as_ref().map_or_else(Listener::default, |s| s.listener(self.account().as_ref().map(AccountId::as_str)))
    }

    /// The sync play server, once it listens (`main`).
    pub fn snapcast(&self) -> Option<Arc<cratarr_playing::snapcast::Snapcast>> {
        self.app.snapcast.get().cloned()
    }
}

impl FromRequestParts<Arc<App>> for Ctx {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, app: &Arc<App>) -> Result<Self, Self::Rejection> {
        // Who the access check let through, as it put them in the request (A2): never read from the task.
        Ok(Self::of(app, parts.extensions.get::<Who>().cloned()))
    }
}

/// When a change was made on the device (0.12, decision 0087): the `X-Cratarr-At` header (epoch milliseconds) an outbox
/// sends with every write it sends late, read here once for every handler. `None` without it, or unreadable: made now.
/// A time ahead of the server's clock is taken as now, so a device whose clock runs ahead cannot outlast later changes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChangeAt(pub Option<i64>);

impl ChangeAt {
    pub const HEADER: &'static str = "x-cratarr-at";

    /// As the header says it, against `now` (epoch ms).
    pub fn read(value: Option<&str>, now: i64) -> Self {
        Self(value.and_then(|v| v.trim().parse::<i64>().ok()).filter(|&ms| ms > 0).map(|ms| ms.min(now)))
    }

    /// Whether the header was sent: the answer then says whether the change was made (`applied`).
    pub fn sent(self) -> bool {
        self.0.is_some()
    }

    /// The change's time, or now (epoch ms).
    pub fn or_now(self) -> i64 {
        self.0.unwrap_or_else(now_ms)
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

impl<S: Send + Sync> FromRequestParts<S> for ChangeAt {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(Self::read(parts.headers.get(Self::HEADER).and_then(|v| v.to_str().ok()), now_ms()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changes_time_is_read_from_its_header_and_never_ahead_of_now() {
        assert_eq!(ChangeAt::read(Some("1792000000000"), 1_800_000_000_000), ChangeAt(Some(1_792_000_000_000)));
        assert_eq!(ChangeAt::read(Some(" 5 "), 10), ChangeAt(Some(5)));
        assert_eq!(ChangeAt::read(Some("1900000000000"), 1_800_000_000_000), ChangeAt(Some(1_800_000_000_000)), "ahead: now");
        assert_eq!(ChangeAt::read(Some("soon"), 10), ChangeAt(None));
        assert_eq!(ChangeAt::read(Some("-3"), 10), ChangeAt(None));
        assert_eq!(ChangeAt::read(None, 10), ChangeAt(None));
        assert!(!ChangeAt(None).sent() && ChangeAt(Some(1)).sent());
    }
}
