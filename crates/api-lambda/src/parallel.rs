//! Reads made at once (E0.12-T02-S03; D247): one function, [`concurrently`], which runs a read for
//! each of a list's items on a few threads, so that a route's reads of many searches do not wait on
//! one another.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **No more than [`MAX_AT_ONCE`] reads MAY run at once**, the calling thread's among them, so
//!   that a long list of searches cannot ask the table for a hundred reads at the same moment.
//! - **Every read MUST have ended before [`concurrently`] returns**: the threads are scoped, and
//!   each read a store makes ends by the request's deadline (`crate::REQUEST_DEADLINE`), which the
//!   stores hold themselves (`store::DynamoStore::with_deadline`). A read the deadline cuts off is
//!   the read's own error, and its caller makes it the 500 any store error is.
//! - **The results MUST come back in the order of the items**, whichever read ended first.
//! - **The calling thread MUST do work too**, so that a list of one item, or a host that will not
//!   start another thread, is read as it was before, in place.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;

/// The most reads that run at once, the calling thread's among them.
pub(crate) const MAX_AT_ONCE: usize = 8;

/// The result of `work` for each of `items`, in the order of the items, with at most
/// [`MAX_AT_ONCE`] of them running at once.
///
/// A panic in `work` is a panic here, once the other reads have ended.
pub(crate) fn concurrently<T, R, F>(items: &[T], work: F) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(&T) -> R + Sync,
{
    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<R>>> = items.iter().map(|_| Mutex::new(None)).collect();
    // Each worker takes the next item that no other has, until none is left. It borrows only, so
    // that every thread runs the same closure.
    let run = || {
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            let (Some(item), Some(slot)) = (items.get(at), slots.get(at)) else {
                break;
            };
            let result = work(item);
            *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(result);
        }
    };
    thread::scope(|scope| {
        for _ in 1..items.len().min(MAX_AT_ONCE) {
            // A thread the host will not start leaves its work to the others.
            if thread::Builder::new().spawn_scoped(scope, run).is_err() {
                break;
            }
        }
        run();
    });
    slots
        .into_iter()
        .filter_map(|slot| slot.into_inner().unwrap_or_else(PoisonError::into_inner))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;

    #[test]
    fn the_results_come_back_in_the_order_of_the_items() {
        let items: Vec<u64> = (0..40).collect();
        // The first items take the longest, so that they end last.
        let doubled = concurrently(&items, |&item| {
            thread::sleep(Duration::from_millis(40_u64.saturating_sub(item)));
            item * 2
        });
        assert_eq!(
            doubled,
            items.iter().map(|item| item * 2).collect::<Vec<_>>()
        );
    }

    #[test]
    fn nothing_and_one_item_are_read_in_place() {
        let caller = thread::current().id();
        assert_eq!(
            concurrently::<u8, u8, _>(&[], |&item| item),
            Vec::<u8>::new()
        );
        assert_eq!(
            concurrently(&[7], |&item| (item, thread::current().id() == caller)),
            vec![(7, true)]
        );
    }

    /// Runs `count` reads that each wait 30 milliseconds, and gives the most that were running at
    /// one moment.
    fn most_at_once(count: usize) -> usize {
        let running = AtomicUsize::new(0);
        let most = AtomicUsize::new(0);
        let items = vec![(); count];
        concurrently(&items, |()| {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            most.fetch_max(now, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(30));
            running.fetch_sub(1, Ordering::SeqCst);
        });
        most.load(Ordering::SeqCst)
    }

    #[test]
    fn reads_overlap_and_never_pass_the_limit() {
        assert!(most_at_once(6) > 1, "The reads ran one after another");
        let most = most_at_once(40);
        assert!(most > 1, "The reads ran one after another");
        assert!(most <= MAX_AT_ONCE, "{most} reads ran at once");
    }
}
