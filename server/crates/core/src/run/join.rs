//! SCENARIOS-0181: identical asks in flight worked out once. An ask that comes while the same one (the same key: the account and
//! every part of the ask that changes its answer) is being worked out waits for that run and answers what it answers; an ask after it
//! answered runs anew (nothing is kept: keeping answers is DD1's, 0.20). A run that fails fails every ask that joined it, with its
//! error. The joining is async_singleflight's (MIT OR Apache-2.0); this module only counts who waits, for the log line.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

/// What a run gives every ask that joined it: its answer, or its error, shared.
pub type Shared<V, E> = Result<Arc<V>, Arc<E>>;

/// The asks of one kind in flight (a crate's rows, a crate's fit, a playlist's Similar), by key.
pub struct Joining<V, E> {
    /// async_singleflight's group: one run per key in flight, its outcome every waiting ask's. Its own error never happens: a run's
    /// error is its outcome (`Shared`), so every ask that joined a failed run gets that error, not only the first.
    group: async_singleflight::Group<String, Shared<V, E>, std::convert::Infallible>,
    /// How many asks wait on each key's run, the first included.
    waiting: Mutex<HashMap<String, usize>>,
}

impl<V, E> Default for Joining<V, E>
where
    V: Send + Sync + 'static,
    E: Send + Sync + 'static,
{
    fn default() -> Self {
        Self { group: async_singleflight::Group::new(), waiting: Mutex::default() }
    }
}

impl<V, E> Joining<V, E>
where
    V: Send + Sync + 'static,
    E: Send + Sync + 'static,
{
    /// `work`'s answer for `key`, worked out once for every ask of `key` in flight. With it, how many asks were waiting on the run
    /// before this one: `Some(n)` where this ask joined (the caller's log line), `None` where it ran. A run whose ask went away (its
    /// page gone) is taken over by one that waits on it, as async_singleflight does.
    pub async fn join<F>(&self, key: &str, work: F) -> (Shared<V, E>, Option<usize>)
    where
        F: Future<Output = Result<V, E>> + Send,
    {
        let before = {
            let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
            let n = waiting.entry(key.to_string()).or_insert(0);
            *n += 1;
            *n - 1
        };
        let _left = Left { waiting: &self.waiting, key };
        let run = async move { Ok::<_, std::convert::Infallible>(work.await.map(Arc::new).map_err(Arc::new)) };
        let shared = match self.group.work(key, run).await {
            Ok(shared) => shared,
            Err(_) => unreachable!("a run never fails: its error is its outcome"),
        };
        (shared, (before > 0).then_some(before))
    }

    /// How many asks wait on `key`'s run now (tests).
    pub fn waiting(&self, key: &str) -> usize {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner).get(key).copied().unwrap_or(0)
    }
}

/// The key of an ask (SCENARIOS-0181.2, 0181.5): the account (none is not an empty one), the kind of ask, and every part of it that
/// changes its answer. Never across accounts: what an account sees depends on its rights, its own data and its libraries.
pub fn ask_key(account: Option<&str>, kind: &str, parts: &impl std::fmt::Debug) -> String {
    format!("{account:?}\u{1f}{kind}\u{1f}{parts:?}")
}

/// An ask's place among those waiting on its key, given up however it ends (answered, failed, or its page gone).
struct Left<'a> {
    waiting: &'a Mutex<HashMap<String, usize>>,
    key: &'a str,
}

impl Drop for Left<'_> {
    fn drop(&mut self) {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(n) = waiting.get_mut(self.key) {
            *n -= 1;
            if *n == 0 {
                waiting.remove(self.key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;
    use tokio::sync::Notify;

    /// A stand-in run: counts its runs, then waits on the latch, then answers `answer` (or fails with it).
    async fn stand_in(runs: Arc<AtomicUsize>, latch: Arc<Notify>, answer: Result<u32, String>) -> Result<u32, String> {
        runs.fetch_add(1, Ordering::SeqCst);
        latch.notified().await;
        answer
    }

    /// Until `n` asks wait on `key` (the first is running, the rest joined), or a second has passed.
    async fn until_waiting(j: &Joining<u32, String>, key: &str, n: usize) {
        for _ in 0..100 {
            if j.waiting(key) >= n {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// 0181.1 (red first): the same ask twice, the second while the first works: one run, the same answer, the second said joined.
    #[tokio::test]
    async fn two_identical_crate_asks_at_once_are_worked_out_once() {
        let j = Arc::new(Joining::<u32, String>::default());
        let (runs, latch) = (Arc::new(AtomicUsize::new(0)), Arc::new(Notify::new()));
        let ask = |j: Arc<Joining<u32, String>>| {
            let (runs, latch) = (runs.clone(), latch.clone());
            tokio::spawn(async move { j.join("a|c|q", stand_in(runs, latch, Ok(7))).await })
        };
        let first = ask(j.clone());
        until_waiting(&j, "a|c|q", 1).await;
        let second = ask(j.clone());
        until_waiting(&j, "a|c|q", 2).await;
        latch.notify_waiters();
        let (a, b) = (first.await.unwrap(), second.await.unwrap());
        assert_eq!(runs.load(Ordering::SeqCst), 1, "one run");
        assert_eq!((*a.0.unwrap(), *b.0.unwrap()), (7, 7));
        assert_eq!((a.1, b.1), (None, Some(1)), "the second joined the one waiting");
    }

    /// 0181.3 (red first): a run that fails fails every ask that joined it with its error; the next ask runs anew.
    #[tokio::test]
    async fn a_failed_crate_run_fails_its_joined_asks_and_is_not_kept() {
        let j = Arc::new(Joining::<u32, String>::default());
        let (runs, latch) = (Arc::new(AtomicUsize::new(0)), Arc::new(Notify::new()));
        let asks: Vec<_> = (0..3)
            .map(|_| {
                let (j, runs, latch) = (j.clone(), runs.clone(), latch.clone());
                tokio::spawn(async move { j.join("k", stand_in(runs, latch, Err("The crate could not be read.".into()))).await })
            })
            .collect();
        until_waiting(&j, "k", 3).await;
        latch.notify_waiters();
        for a in asks {
            assert_eq!(a.await.unwrap().0.unwrap_err().as_str(), "The crate could not be read.");
        }
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        let again = j.join("k", async { Ok::<u32, String>(9) }).await;
        assert_eq!((*again.0.unwrap(), again.1), (9, None), "not kept: it ran anew");
    }

    /// 0181.4 (red first): an ask after the answer runs anew.
    #[tokio::test]
    async fn an_answered_crate_ask_runs_anew() {
        let j = Joining::<u32, String>::default();
        let runs = AtomicUsize::new(0);
        for n in 0..2 {
            let (answer, joined) = j.join("k", async { Ok::<u32, String>(runs.fetch_add(1, Ordering::SeqCst) as u32) }).await;
            assert_eq!((*answer.unwrap(), joined), (n, None));
        }
        assert_eq!(j.waiting("k"), 0, "nothing left waiting");
    }

    /// 0181.5 (red first): a crate's fit and a playlist's Similar join too, keyed by the account, the kind and the ask; read from the
    /// routes' source as well, as the service does not run here.
    #[test]
    fn the_fit_and_similar_asks_join_too() {
        assert_ne!(ask_key(Some("ann"), "fit", &"like:list:pl-1"), ask_key(Some("bob"), "fit", &"like:list:pl-1"), "never across accounts");
        assert_ne!(ask_key(None, "similar", &"pl-1"), ask_key(Some(""), "similar", &"pl-1"));
        assert_ne!(ask_key(Some("ann"), "fit", &"x"), ask_key(Some("ann"), "similar", &"x"), "another kind");
        assert_eq!(ask_key(Some("ann"), "similar", &("pl-1", 5)), ask_key(Some("ann"), "similar", &("pl-1", 5)));
        let src = |f: &str| cratarr_test_utils::code::file(format!("{}/../{f}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let fit = src("crates/src/app/crates.rs");
        let fit = &fit[fit.find("pub async fn crate_fit(").unwrap()..];
        let fit = &fit[..fit.find("\n    }\n").unwrap()];
        assert!(fit.contains("FITS.join(") && fit.contains("ask_key("), "{fit}");
        let similar = src("playing/src/app/similar.rs");
        let similar = &similar[similar.find("pub async fn similar_playlists(").unwrap()..];
        let similar = &similar[..similar.find("\n}\n").unwrap()];
        assert!(similar.contains("SIMILAR.join(") && similar.contains("ask_key("), "{similar}");
    }

    /// 0181.7 (red first): five identical asks within a second (the 14:08 shape): one run, five answers, four said joined.
    #[tokio::test]
    async fn five_identical_asks_cost_one_run() {
        let j = Arc::new(Joining::<u32, String>::default());
        let (runs, latch) = (Arc::new(AtomicUsize::new(0)), Arc::new(Notify::new()));
        let mut asks = Vec::new();
        for n in 0..5 {
            let (j2, runs, latch) = (j.clone(), runs.clone(), latch.clone());
            asks.push(tokio::spawn(async move { j2.join("like:list:pl-3f3eca818efb", stand_in(runs, latch, Ok(5))).await }));
            until_waiting(&j, "like:list:pl-3f3eca818efb", n + 1).await;
        }
        latch.notify_waiters();
        let mut joined = 0;
        for a in asks {
            let (answer, said) = a.await.unwrap();
            assert_eq!(*answer.unwrap(), 5);
            joined += usize::from(said.is_some());
        }
        assert_eq!((runs.load(Ordering::SeqCst), joined), (1, 4));
    }
}
