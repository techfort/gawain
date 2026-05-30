/// Lock-free, wait-free Single-Producer Single-Consumer ring buffer.
///
/// # Design
/// - `N` must be a power of two (asserted at construction).
/// - `head` is written **only** by the producer (sender).
/// - `tail` is written **only** by the consumer (receiver).
/// - Both indices are wrapped with a bitmask (no modulo division).
/// - The queue lives in a `Box<SpscQueue<T, N>>` allocated at init time;
///   the audio thread never allocates.
///
/// # Safety
/// `Sender` and `Receiver` hold raw pointers to the boxed `SpscQueue`.
/// The caller must ensure the `Box` outlives both endpoints, and that
/// `Sender` is used on exactly one thread while `Receiver` is on exactly one
/// (possibly different) thread.
use core::{
    cell::UnsafeCell,
    mem::MaybeUninit,
    sync::atomic::{AtomicUsize, Ordering},
};

#[cfg(feature = "std")]
extern crate std;

/// Shared queue storage, allocated on the heap exactly once.
pub struct SpscQueue<T, const N: usize> {
    slots: [UnsafeCell<MaybeUninit<T>>; N],
    /// Written by sender, read by receiver.
    head: AtomicUsize,
    /// Written by receiver, read by sender.
    tail: AtomicUsize,
}

// SAFETY: Access is strictly partitioned: head → sender, tail → receiver.
unsafe impl<T: Send, const N: usize> Sync for SpscQueue<T, N> {}

impl<T, const N: usize> SpscQueue<T, N> {
    const MASK: usize = N - 1;

    fn new_uninit() -> Self {
        assert!(N.is_power_of_two(), "SpscQueue capacity must be a power of two");
        // SAFETY: MaybeUninit arrays can be safely created uninitialised.
        let slots = unsafe {
            MaybeUninit::<[UnsafeCell<MaybeUninit<T>>; N]>::uninit().assume_init()
        };
        Self { slots, head: AtomicUsize::new(0), tail: AtomicUsize::new(0) }
    }
}

// ── Producer handle ───────────────────────────────────────────────────────────

/// Producer/sender end.  Must stay on the same thread that calls `try_send`.
pub struct Sender<T, const N: usize> {
    queue: *const SpscQueue<T, N>,
}

unsafe impl<T: Send, const N: usize> Send for Sender<T, N> {}

impl<T, const N: usize> Sender<T, N> {
    /// Attempt to enqueue `value`. Returns `Err(value)` if the queue is full.
    /// **Zero allocation.** Safe to call from the audio thread only as a
    /// writer (e.g. the control thread pushing parameter updates).
    #[inline]
    pub fn try_send(&self, value: T) -> Result<(), T> {
        let q = unsafe { &*self.queue };
        let head = q.head.load(Ordering::Relaxed);
        let tail = q.tail.load(Ordering::Acquire);

        if head.wrapping_sub(tail) >= N {
            return Err(value); // full
        }
        let slot = &q.slots[head & SpscQueue::<T, N>::MASK];
        unsafe { (*slot.get()).write(value) };
        q.head.store(head.wrapping_add(1), Ordering::Release);
        Ok(())
    }

    /// Returns `true` if the queue currently has space for at least one item.
    #[inline]
    pub fn has_space(&self) -> bool {
        let q = unsafe { &*self.queue };
        let head = q.head.load(Ordering::Relaxed);
        let tail = q.tail.load(Ordering::Acquire);
        head.wrapping_sub(tail) < N
    }
}

// ── Consumer handle ───────────────────────────────────────────────────────────

/// Consumer/receiver end. Must stay on the same thread that calls `try_recv`.
pub struct Receiver<T, const N: usize> {
    queue: *const SpscQueue<T, N>,
}

unsafe impl<T: Send, const N: usize> Send for Receiver<T, N> {}

impl<T, const N: usize> Receiver<T, N> {
    /// Attempt to dequeue one value. Returns `None` if the queue is empty.
    /// **Zero allocation.** Safe to call from the audio thread.
    #[inline]
    pub fn try_recv(&self) -> Option<T> {
        let q = unsafe { &*self.queue };
        let tail = q.tail.load(Ordering::Relaxed);
        let head = q.head.load(Ordering::Acquire);

        if tail == head {
            return None; // empty
        }
        let slot = &q.slots[tail & SpscQueue::<T, N>::MASK];
        let value = unsafe { (*slot.get()).assume_init_read() };
        q.tail.store(tail.wrapping_add(1), Ordering::Release);
        Some(value)
    }

    /// Drain all pending items, calling `f` for each.
    #[inline]
    pub fn drain(&self, mut f: impl FnMut(T)) {
        while let Some(v) = self.try_recv() {
            f(v);
        }
    }

    /// Number of items currently available (snapshot; may be stale).
    #[inline]
    pub fn len(&self) -> usize {
        let q = unsafe { &*self.queue };
        q.head.load(Ordering::Acquire).wrapping_sub(q.tail.load(Ordering::Relaxed))
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

// ── Constructor ───────────────────────────────────────────────────────────────

/// Allocate a new SPSC queue and split it into `(Sender, Receiver)`.
///
/// Call this **once** from the control/init thread. The returned handles
/// can be moved to different threads.
///
/// The queue storage lives in the returned `Box`; **the caller must keep the
/// `Box` alive for the entire lifetime of the sender/receiver pair.**
pub fn channel<T, const N: usize>() -> (Sender<T, N>, Receiver<T, N>, Box<SpscQueue<T, N>>) {
    let storage = Box::new(SpscQueue::<T, N>::new_uninit());
    let ptr: *const SpscQueue<T, N> = &*storage;
    let sender   = Sender   { queue: ptr };
    let receiver = Receiver { queue: ptr };
    (sender, receiver, storage)
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_send_recv() {
        let (_s, _r, _q) = channel::<u32, 4>();
        let (s, r, _q) = channel::<u32, 4>();
        assert!(s.try_send(1).is_ok());
        assert!(s.try_send(2).is_ok());
        assert!(s.try_send(3).is_ok());
        assert!(s.try_send(4).is_ok());
        // Full
        assert!(s.try_send(5).is_err());
        assert_eq!(r.try_recv(), Some(1));
        assert_eq!(r.try_recv(), Some(2));
        assert!(s.try_send(5).is_ok()); // now space again
        assert_eq!(r.try_recv(), Some(3));
        assert_eq!(r.try_recv(), Some(4));
        assert_eq!(r.try_recv(), Some(5));
        assert_eq!(r.try_recv(), None);
    }

    #[test]
    fn empty_queue_returns_none() {
        let (_s, r, _q) = channel::<i32, 8>();
        assert_eq!(r.try_recv(), None);
        assert!(r.is_empty());
    }

    #[test]
    #[should_panic]
    fn non_power_of_two_panics() {
        channel::<u8, 3>();
    }
}
