//! Tests: the outside services' fake, one per App (SCENARIOS-S3 G4's seam). An App's [`Outside`](super::outside::Outside) built
//! with one sends every question to it instead of the network: it answers by method and path, counts every ask by its source and
//! path as it comes, and may hold a source's answers until the test lets them go. Its state is its own: two tests, each with its
//! own App, never see or hold each other's asks, and need no lock between them.

use std::sync::{Arc, Mutex};

/// One ask and what answers it: the stand-ins' (`reach::stand_ins`), the one shape of every test fake of the outside (G4: one
/// counting fake), so a test's answer is written once for either. An ask's body is the form or JSON as sent.
pub use cratarr_store::app::reach::stand_ins::{Answer, Asked};

/// The fake of one App's outside services.
/// An answer a test makes whole (a stream's bytes and headers, as Bandcamp's media hosts answer a range): the request as sent, its
/// response; `None` leaves it to the fake's [`Answer`].
pub type Whole = Arc<dyn Fn(&reqwest::Request) -> Option<reqwest::Response> + Send + Sync>;

pub struct Fake {
    answer: Answer,
    whole: Mutex<Option<Whole>>,
    asked: Mutex<Vec<Asked>>,
    held: Mutex<Vec<&'static str>>,
    silent: Mutex<Vec<&'static str>>,
    let_go: tokio::sync::Notify,
}

impl Fake {
    /// A fake answering every ask by `answer`.
    pub fn new(answer: Answer) -> Arc<Fake> {
        Arc::new(Fake { answer, whole: Mutex::new(None), asked: Mutex::new(Vec::new()), held: Mutex::new(Vec::new()), silent: Mutex::new(Vec::new()), let_go: tokio::sync::Notify::new() })
    }

    /// Every ask so far, in the order they came.
    pub fn asked(&self) -> Vec<Asked> {
        self.asked.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// How many asks of `source` so far.
    pub fn count(&self, source: &str) -> usize {
        self.asked().iter().filter(|a| a.source == source).count()
    }

    /// How many asks of `path` so far, whatever their source and query.
    pub fn count_path(&self, path: &str) -> usize {
        self.asked().iter().filter(|a| a.path == path).count()
    }

    /// The asks counted so far forgotten.
    pub fn clear(&self) {
        self.asked.lock().unwrap_or_else(|p| p.into_inner()).clear();
    }

    /// Asks answered whole by `whole` where it answers them (bytes and headers of their own), counted as every ask is.
    pub fn answer_whole(&self, whole: Whole) {
        *self.whole.lock().unwrap_or_else(|p| p.into_inner()) = Some(whole);
    }

    /// The file at `url` answered whole: `body` as `mime` (a picture's bytes, as its host gives them); any other ask as before.
    pub fn answer_file(&self, url: &str, mime: &'static str, body: Vec<u8>) {
        let url = url.to_string();
        self.answer_whole(Arc::new(move |req: &reqwest::Request| {
            (req.url().as_str() == url)
                .then(|| reqwest::Response::from(axum::http::Response::builder().header(axum::http::header::CONTENT_TYPE, mime).body(body.clone()).expect("a file's answer")))
        }));
    }

    /// `source`'s answers held: its asks counted as they come, answered once let go.
    pub fn hold(&self, source: &'static str) {
        self.held.lock().unwrap_or_else(|p| p.into_inner()).push(source);
    }

    /// Every held source answers.
    pub fn let_go(&self) {
        self.held.lock().unwrap_or_else(|p| p.into_inner()).clear();
        self.let_go.notify_waiters();
    }

    /// `source` never answers: its asks counted, each ended as its client's timeout ends a question to a server that took the
    /// connection and said nothing (the client's own words, `is_timeout`).
    pub fn silence(&self, source: &'static str) {
        self.silent.lock().unwrap_or_else(|p| p.into_inner()).push(source);
    }

    fn is_silent(&self, source: &str) -> bool {
        self.silent.lock().unwrap_or_else(|p| p.into_inner()).contains(&source)
    }

    /// The answer to `req`, sent by a client whose timeout is `within`: a silenced source's ask, counted, ends as that timeout ends it.
    pub(crate) async fn answer_within(&self, req: reqwest::Request, within: std::time::Duration) -> reqwest::Result<reqwest::Response> {
        let source = cratarr_store::app::reach::name_of(req.url()).unwrap_or("unknown");
        if !self.is_silent(source) {
            return Ok(self.answer(req).await);
        }
        let url = req.url().clone();
        self.asked.lock().unwrap_or_else(|p| p.into_inner()).push(cratarr_store::app::reach::stand_ins::asked_of(&req, source));
        tokio::time::sleep(within).await;
        Err(timed_out(url).await)
    }

    fn is_held(&self, source: &str) -> bool {
        self.held.lock().unwrap_or_else(|p| p.into_inner()).contains(&source)
    }

    /// The answer to `req`: counted now, answered once its source is not held.
    pub(crate) async fn answer(&self, req: reqwest::Request) -> reqwest::Response {
        let asked = cratarr_store::app::reach::stand_ins::asked_of(&req, cratarr_store::app::reach::name_of(req.url()).unwrap_or("unknown"));
        self.asked.lock().unwrap_or_else(|p| p.into_inner()).push(asked.clone());
        loop {
            let let_go = self.let_go.notified();
            if !self.is_held(asked.source) {
                break;
            }
            let_go.await;
        }
        let whole = self.whole.lock().unwrap_or_else(|p| p.into_inner()).clone();
        if let Some(r) = whole.and_then(|w| w(&req)) {
            return r;
        }
        let (status, body) = (self.answer)(&asked).unwrap_or((599, "no answer of the fake's".into()));
        cratarr_store::app::reach::stand_ins::answered(status, body)
    }
}

/// A client's timeout as the network gives it (its question to a socket that took the connection and never answered), said of `url`:
/// the error a silenced source's ask ends with, as the source's own client's would be.
async fn timed_out(url: reqwest::Url) -> reqwest::Error {
    let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a socket of the test's own");
    let at = format!("http://{}/", silent.local_addr().expect("its address"));
    let e = reqwest::Client::new().get(at).timeout(std::time::Duration::from_millis(1)).send().await.expect_err("a socket that never answers");
    drop(silent);
    e.with_url(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// G4, the one fake: an ask carries its body (a form as posted, AcoustID's), and an answer may say how long to wait
    /// (`Retry-After`, a busy MusicBrainz's): both the old fakes' needs, now the fake's. Red: an ask had no body, an answer no wait.
    #[tokio::test]
    async fn an_ask_carries_its_body_and_an_answer_its_wait() {
        let fake = Fake::new(Arc::new(|a: &Asked| Some((503, format!("Retry-After: 1\n{{\"heard\": \"{}\"}}", a.body)))));
        let req = reqwest::Client::new().post("https://api.acoustid.org/v2/lookup").form(&[("client", "k"), ("fingerprint", "AQAA")]).build().unwrap();
        let r = fake.answer(req).await;
        assert_eq!(r.status(), reqwest::StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(r.headers().get("retry-after").and_then(|v| v.to_str().ok()), Some("1"), "the answer's wait");
        let asked = fake.asked();
        assert_eq!((asked.len(), asked[0].source, asked[0].body.as_str()), (1, "acoustid", "client=k&fingerprint=AQAA"), "the form as posted");
        let body: serde_json::Value = serde_json::from_str(&r.text().await.unwrap()).unwrap();
        assert_eq!(body["heard"], "client=k&fingerprint=AQAA", "its body after the wait's line");
    }
}
