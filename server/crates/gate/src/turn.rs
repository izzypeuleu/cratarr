//! 0092's one turn over the libraries' files (the audit of 2026-12-10): Cratarr changes the files in its libraries one action at
//! a time. A [`Turn`] is the proof that its holder has that turn, and every gate call that changes a library's files asks for one
//! (`moves`, `trash`, `retag`, `covers_inside`, the `Files` port): a change made without the turn does not compile. So the Rust
//! Book's `Mutex` reaches its data only through its guard, Rust for Linux's `LockedBy` asks for the lock's owner, and Clang's
//! thread safety analysis has a function REQUIRE a lock.
//!
//! The lock is a value, not a process's global: Cratarr makes it once where it is put together ([`Turns::new`]), with what is
//! settled under it before each turn is handed out, and hands it to every writer of the files; each action takes the turn where
//! it begins and hands it down. A clone holds the turn too:
//! work sent off the runtime (`spawn_blocking`) takes one along, so the turn lasts until the last change ends, even when the
//! request that took it is dropped meanwhile.

use std::sync::Arc;

/// The one lock over the libraries' files, and what is settled under it before each turn is handed out. One per Cratarr; a
/// clone shares it.
#[derive(Clone)]
pub struct Turns {
    lock: Arc<tokio::sync::Mutex<()>>,
    settle: Arc<dyn Fn() + Send + Sync>,
}

impl Turns {
    /// The lock, `settle` run under it, off the runtime, before each turn is handed out: what a stop cut off, held to what it
    /// wrote before anything writes again.
    pub fn new(settle: impl Fn() + Send + Sync + 'static) -> Self {
        Self { lock: Arc::new(tokio::sync::Mutex::new(())), settle: Arc::new(settle) }
    }

    /// Waits for the turn: one action at a time, in the order they asked.
    #[allow(clippy::await_holding_invalid_type, reason = "the turn is taken, then settled under it")]
    pub async fn take(&self) -> Turn {
        let held = self.lock.clone().lock_owned().await;
        let settle = self.settle.clone();
        if let Err(e) = cratarr_core::run::spawn_blocking(move || settle()).await {
            tracing::warn!(target: "library", reason = %e, "what is settled before a turn stopped");
        }
        Turn { _held: Arc::new(held) }
    }

    /// `take`, for work that is all blocking: waited for on its blocking thread (`spawn_blocking`'s), never on the runtime's.
    pub fn take_blocking(&self) -> Turn {
        let held = self.lock.clone().blocking_lock_owned();
        (self.settle)();
        Turn { _held: Arc::new(held) }
    }
}

/// The proof of the one turn: held while it, or any clone of it, lives.
#[derive(Clone)]
#[must_use = "the turn is let go when the last clone of it drops"]
pub struct Turn {
    _held: Arc<tokio::sync::OwnedMutexGuard<()>>,
}

impl std::fmt::Debug for Turn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Turn")
    }
}

impl Turn {
    /// A turn of a lock of its own, for a test that changes files with no Cratarr around it.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn for_tests() -> Self {
        let lock = Arc::new(tokio::sync::Mutex::new(()));
        Turn { _held: Arc::new(lock.try_lock_owned().expect("a new lock is free")) }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;

    /// One turn at a time: a second waits while the first, or a clone of it, lives; each is settled first, under the lock.
    #[tokio::test]
    #[allow(clippy::await_holding_invalid_type, reason = "the tests of a turn: one at a time by design")]
    async fn one_turn_at_a_time_and_a_clone_holds_it() {
        let settled = Arc::new(AtomicUsize::new(0));
        let turns = Arc::new(Turns::new({
            let settled = settled.clone();
            move || {
                settled.fetch_add(1, Ordering::SeqCst);
            }
        }));
        let first = turns.take().await;
        assert_eq!(settled.load(Ordering::SeqCst), 1, "settled before the turn");
        let kept = first.clone();
        drop(first);
        let t = turns.clone();
        let second = tokio::spawn(async move { drop(t.take().await) });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!second.is_finished(), "a clone holds the turn");
        drop(kept);
        tokio::time::timeout(Duration::from_secs(10), second).await.expect("the turn let go").unwrap();
        assert_eq!(settled.load(Ordering::SeqCst), 2, "settled before each turn");
    }
}
