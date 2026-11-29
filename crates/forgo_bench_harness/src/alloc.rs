//! A counting global allocator, for the memory binaries only.
//!
//! ```ignore
//! #[global_allocator]
//! static ALLOC: forgo_bench_harness::alloc::Counting = forgo_bench_harness::alloc::Counting;
//! ```
//!
//! Timing binaries must not install it: every allocation would pay for the
//! counters, and allocation-heavy crates would pay the most.

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

/// Counts allocations, and live and peak heap, while [`measure`] runs.
pub struct Counting;

static ON: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
/// Bytes requested and not yet freed.
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
/// The same, in the sizes the system allocator actually reserved.
static LIVE_ROUNDED: AtomicUsize = AtomicUsize::new(0);
static PEAK_ROUNDED: AtomicUsize = AtomicUsize::new(0);
/// Live bytes at the last [`checkpoint`], and whether there was one.
static KEPT: AtomicUsize = AtomicUsize::new(0);
static CHECKED: AtomicBool = AtomicBool::new(false);

/// The size the system allocator reserved for a block.
fn usable(p: *mut u8) -> usize {
    #[cfg(target_vendor = "apple")]
    {
        // SAFETY: `p` was returned by the system allocator and is live.
        unsafe { libc::malloc_size(p.cast()) }
    }
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        // SAFETY: as above.
        unsafe { libc::malloc_usable_size(p.cast()) }
    }
    #[cfg(not(any(target_vendor = "apple", all(target_os = "linux", target_env = "gnu"))))]
    {
        let _ = p;
        0
    }
}

fn add(live: &AtomicUsize, peak: &AtomicUsize, n: usize) {
    let now = live.fetch_add(n, Relaxed) + n;
    peak.fetch_max(now, Relaxed);
}

fn sub(live: &AtomicUsize, n: usize) {
    // Blocks allocated before counting started may be freed during it.
    let mut cur = live.load(Relaxed);
    while let Err(actual) = live.compare_exchange_weak(cur, cur.saturating_sub(n), Relaxed, Relaxed)
    {
        cur = actual;
    }
}

// SAFETY: delegates every call to the system allocator, and only updates
// counters around it.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if ON.load(Relaxed) && !p.is_null() {
            ALLOCS.fetch_add(1, Relaxed);
            add(&LIVE, &PEAK, l.size());
            add(&LIVE_ROUNDED, &PEAK_ROUNDED, usable(p));
        }
        p
    }

    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(l) };
        if ON.load(Relaxed) && !p.is_null() {
            ALLOCS.fetch_add(1, Relaxed);
            add(&LIVE, &PEAK, l.size());
            add(&LIVE_ROUNDED, &PEAK_ROUNDED, usable(p));
        }
        p
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if ON.load(Relaxed) {
            sub(&LIVE, l.size());
            sub(&LIVE_ROUNDED, usable(p));
        }
        unsafe { System.dealloc(p, l) }
    }

    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let on = ON.load(Relaxed);
        let old_rounded = if on { usable(p) } else { 0 };
        let q = unsafe { System.realloc(p, l, new) };
        if on && !q.is_null() {
            ALLOCS.fetch_add(1, Relaxed);
            sub(&LIVE, l.size());
            add(&LIVE, &PEAK, new);
            sub(&LIVE_ROUNDED, old_rounded);
            add(&LIVE_ROUNDED, &PEAK_ROUNDED, usable(q));
        }
        q
    }
}

/// What one call allocated.
#[derive(Clone, Copy, Debug, Default)]
pub struct Memory {
    /// Allocations, reallocations included.
    pub allocations: usize,
    /// The most heap held at once, in bytes requested.
    pub peak: usize,
    /// The same in bytes the system allocator reserved (its size classes).
    pub peak_rounded: usize,
    /// Heap still held when the call returned: what its result keeps.
    pub kept: usize,
    /// Whether the call recorded what it keeps with [`checkpoint`].
    pub checkpointed: bool,
}

fn reset() {
    for c in [&ALLOCS, &LIVE, &PEAK, &LIVE_ROUNDED, &PEAK_ROUNDED, &KEPT] {
        c.store(0, Relaxed);
    }
    CHECKED.store(false, Relaxed);
}

/// Records what is live now, as what the result keeps: call it from inside
/// [`measure`] while the result is still held (and its arena, if it has
/// one, is still on the stack).
pub fn checkpoint() {
    // Timing runs call this too: only a read of a line nobody writes, so
    // threads loading at once don't contend on it.
    if ON.load(Relaxed) {
        KEPT.store(LIVE.load(Relaxed), Relaxed);
        CHECKED.store(true, Relaxed);
    }
}

/// Runs `f` once, counting what it allocates. `kept` is what was live at
/// the [`checkpoint`] inside `f`, or, without one, when `f` returned (what
/// its returned value holds; the caller drops it after measuring).
pub fn measure<T>(f: impl FnOnce() -> T) -> (T, Memory) {
    reset();
    ON.store(true, Relaxed);
    let out = black_box(f());
    ON.store(false, Relaxed);
    let checkpointed = CHECKED.load(Relaxed);
    let kept = if checkpointed {
        KEPT.load(Relaxed)
    } else {
        LIVE.load(Relaxed)
    };
    let m = Memory {
        allocations: ALLOCS.load(Relaxed),
        peak: PEAK.load(Relaxed),
        peak_rounded: PEAK_ROUNDED.load(Relaxed),
        kept,
        checkpointed,
    };
    (out, m)
}

/// Whether [`Counting`] is this program's global allocator.
pub fn installed() -> bool {
    let (b, m) = measure(|| Box::new(black_box(1u64)));
    drop(b);
    m.allocations > 0
}
