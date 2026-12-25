//! What a piece of work holds in memory, counted by the thread that does it, so a test can say how much a read holds at most and the
//! tests beside it do not show in it. A test binary counts once it names [`Counted`] its allocator:
//! `#[global_allocator] static COUNTED: cratarr_test_utils::held::Counted = cratarr_test_utils::held::Counted;`. SQLite's own memory is
//! not Rust's, and is not in it.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

/// The system's allocator, each thread's bytes counted.
pub struct Counted;

thread_local! {
    /// What this thread holds and the most it has held, in bytes; below nothing where it let go what another thread took.
    static HELD: Cell<(isize, isize)> = const { Cell::new((0, 0)) };
}

fn count(bytes: isize) {
    // A thread on its way out has let its count go: nothing to count then.
    let _ = HELD.try_with(|held| {
        let (now, most) = held.get();
        held.set((now + bytes, most.max(now + bytes)));
    });
}

// SAFETY: every call is the system allocator's own, with what it was given.
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size() as isize);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        count(-(layout.size() as isize));
        unsafe { System.dealloc(at, layout) }
    }
}

/// What `work` gives; the most it held at once beyond what was held before it; and what it still holds as it ends, its result's. In
/// bytes. Not one inside another: the inner one starts the count of the most anew.
pub fn held<T>(work: impl FnOnce() -> T) -> (T, usize, usize) {
    let (before, _) = HELD.get();
    HELD.set((before, before));
    let out = work();
    let (now, most) = HELD.get();
    (out, usize::try_from(most - before).unwrap_or(0), usize::try_from(now - before).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[global_allocator]
    static COUNTED: Counted = Counted;

    #[test]
    fn the_most_held_and_what_is_kept_are_counted_apart() {
        let (kept, most, keeps) = held(|| {
            let gone = vec![0u8; 3000];
            drop(gone);
            vec![1u8; 1000]
        });
        assert_eq!((most, keeps), (3000, 1000));
        let ((), most, keeps) = held(|| drop(kept));
        assert_eq!((most, keeps), (0, 0), "what was held before it is not its own");
    }
}
