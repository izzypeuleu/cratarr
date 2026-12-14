//! The whole-library turn (SCENARIOS-S4 S4.6, S4.15): the requests that walk the whole library (`domain::pace::whole_read`) take
//! their share of it (`whole_need_mb`), side by side while they fit its budget; the library's and the crate facts' builds take all of
//! it, so they never run beside one. In the order they came (the semaphore is fair: a big ask at the head is not passed by small
//! ones). Taken before the work and held across it; the waits are said (a request's in its slow line, `turn_wait_ms`).

use cratarr_domain::pace::WHOLE_BUDGET_MB;

/// The turn, its budget in MB as permits.
static TURN: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(WHOLE_BUDGET_MB as usize);

/// A share of the turn, `need_mb` of its budget (at least one, at most all), waited for in the order asked; given back when dropped.
/// None only if the turn were closed, which it never is.
async fn turn_of(need_mb: u32) -> Option<tokio::sync::SemaphorePermit<'static>> {
    TURN.acquire_many(need_mb.clamp(1, WHOLE_BUDGET_MB)).await.ok()
}

/// A request's whole-library read, let in: its share of the turn and its room in memory, both given back when dropped.
pub struct ReadTurn {
    _share: tokio::sync::SemaphorePermit<'static>,
    _room: crate::memwatch::ReadRoom,
}

/// Why a whole-library read was not let in.
#[derive(Debug, PartialEq, Eq)]
pub enum NotLetIn {
    /// No room for it beside the reads let in within `READ_ROOM_MOST` (speed-11): it is refused as busy, never let go on.
    Busy,
    /// The turn closed, which it never is.
    Closed,
}

/// A request's whole-library read let in (speed-10, speed-11): its share of the turn, then room for its need in memory beside the
/// reads let in (`memwatch::wait_for_room_of_read`), as builds wait for theirs: speed-9's gate overlapped five reads on a 600 MB
/// floor, speed-10's let seven in at once and 22 on without room, and the container killed both. The share held while it waits, so
/// no build starts in between.
pub async fn read_turn(need_mb: u32) -> Result<ReadTurn, NotLetIn> {
    let share = turn_of(need_mb).await.ok_or(NotLetIn::Closed)?;
    let room = crate::memwatch::wait_for_room_of_read(u64::from(need_mb)).await.ok_or(NotLetIn::Busy)?;
    Ok(ReadTurn { _share: share, _room: room })
}

/// The whole turn (a build's): never beside any whole-library read. A job's alone (H2: a request holds no `Job`).
pub async fn turn(_job: &super::job::Job) -> Option<tokio::sync::SemaphorePermit<'static>> {
    turn_of(WHOLE_BUDGET_MB).await
}

/// The whole turn from a blocking thread (the library build's: it runs on one, and may be a test's without a runtime): waited for
/// in the same order as `turn`, the thread parked until the semaphore wakes it.
pub fn turn_blocking(_job: &super::job::Job) -> Option<tokio::sync::SemaphorePermit<'static>> {
    struct Unpark(std::thread::Thread);
    impl std::task::Wake for Unpark {
        fn wake(self: std::sync::Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = std::task::Waker::from(std::sync::Arc::new(Unpark(std::thread::current())));
    let mut cx = std::task::Context::from_waker(&waker);
    let mut acquire = std::pin::pin!(TURN.acquire_many(WHOLE_BUDGET_MB));
    loop {
        if let std::task::Poll::Ready(permit) = std::future::Future::poll(acquire.as_mut(), &mut cx) {
            return permit.ok();
        }
        std::thread::park();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests here share the one turn: one at a time.
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// S4.6, the library build's way in: a blocking thread waits while the turn is held, and goes on once it is given back.
    #[test]
    fn a_blocking_thread_waits_for_the_turn() {
        let _one = ONE.blocking_lock();
        let held = TURN.try_acquire().expect("the turn free at the start");
        let (tx, rx) = std::sync::mpsc::channel();
        let waiter = std::thread::spawn(move || {
            let turn = turn_blocking(&super::super::job::Job::for_tests());
            tx.send(turn.is_some()).unwrap();
        });
        assert!(rx.recv_timeout(std::time::Duration::from_millis(300)).is_err(), "no turn while it is held");
        drop(held);
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)), Ok(true), "the turn once given back");
        waiter.join().unwrap();
    }

    /// S4.15 (red first): shares that fit go side by side; a build waits for them all, and a share asked after it waits behind it
    /// (fair: small asks never pass a big one).
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[allow(clippy::await_holding_invalid_type, reason = "the turn's tests: one at a time by design, they share its global state")]
    async fn shares_go_side_by_side_and_a_build_waits_for_them() {
        use std::time::Duration;
        let _one = ONE.lock().await;
        let (a, b) = (turn_of(25).await.expect("a share"), tokio::time::timeout(Duration::from_secs(1), turn_of(25)).await.expect("a second share beside it"));
        let build = tokio::spawn(async { turn(&super::super::job::Job::for_tests()).await });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!build.is_finished(), "the build waits while the shares are held");
        let late = tokio::spawn(turn_of(25));
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!late.is_finished(), "a share asked after the build waits behind it");
        drop((a, b));
        let held = tokio::time::timeout(Duration::from_secs(5), build).await.expect("the build once they are given back").unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!late.is_finished(), "nothing beside the build");
        drop(held);
        assert!(tokio::time::timeout(Duration::from_secs(5), late).await.expect("then the late share").unwrap().is_some());
    }

    /// speed-10, speed-11 (red first): a read with its share waits while memory has no room for its need, goes on once there is,
    /// and past `READ_ROOM_MOST` is refused as busy, never let go on; its share given back either way.
    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_invalid_type, reason = "the turn's tests: one at a time by design, they share its global state")]
    async fn a_read_waits_for_room_and_past_the_most_is_refused() {
        use std::time::Duration;
        let _one = ONE.lock().await;
        crate::memwatch::FULL.set(true);
        let read = tokio::spawn(read_turn(25));
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert!(!read.is_finished(), "no room: it waits");
        crate::memwatch::FULL.set(false);
        let turn = tokio::time::timeout(Duration::from_secs(5), read).await.expect("room: it goes on").unwrap().expect("let in");
        drop(turn);
        crate::memwatch::FULL.set(true);
        let refused = tokio::time::timeout(crate::memwatch::READ_ROOM_MOST + Duration::from_secs(5), read_turn(25)).await.expect("an answer past the most");
        assert_eq!(refused.err(), Some(NotLetIn::Busy), "refused as busy, not let go on");
        crate::memwatch::FULL.set(false);
        assert_eq!(TURN.available_permits(), WHOLE_BUDGET_MB as usize, "its share given back");
    }

    /// speed-11 (red first): the reads let in count against the next one's room until they are done, as what they will grow is not
    /// in memory yet (speed-10's gate: seven let in at once, each finding room on 438 MB).
    #[tokio::test(start_paused = true)]
    async fn the_reads_let_in_count_against_the_next() {
        let _one = ONE.lock().await;
        let dir = std::env::temp_dir().join(format!("cratarr-reads-in-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A 768 MB container holding 438 MB: the fill (90%) is 691, so 253 MB of room.
        std::fs::write(dir.join("memory.max"), (768u64 << 20).to_string()).unwrap();
        std::fs::write(dir.join("memory.current"), (438u64 << 20).to_string()).unwrap();
        std::fs::write(dir.join("memory.stat"), "inactive_file 0\n").unwrap();
        crate::memwatch::cgroup_for_tests(Some(dir.clone()));
        let taken: Vec<_> = (0..5).map(|_| crate::memwatch::take_room_for_read(50).expect("five of 50 MB fit in 253")).collect();
        assert_eq!(crate::memwatch::reads_in_mb(), 250);
        assert!(crate::memwatch::take_room_for_read(50).is_none(), "a sixth does not, though memory itself has not grown");
        drop(taken);
        assert_eq!(crate::memwatch::reads_in_mb(), 0, "given back when done");
        assert!(crate::memwatch::take_room_for_read(50).is_some(), "room again");
        crate::memwatch::cgroup_for_tests(None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
