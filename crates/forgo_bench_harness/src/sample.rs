//! What a measurement child does: time calls, take latency samples, count
//! page faults, run threads. Each function measures in the calling process.

use std::hint::black_box;
use std::sync::Barrier;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// Seconds per call of `f`: calls during `warm` to warm up and to size the
/// batch, then one timed batch lasting about `window`.
pub fn per_call(mut f: impl FnMut(), warm: Duration, window: Duration) -> f64 {
    let start = Instant::now();
    let mut calls = 0u64;
    while calls == 0 || start.elapsed() < warm {
        f();
        calls += 1;
    }
    let each = start.elapsed().as_secs_f64() / calls as f64;
    let batch = ((window.as_secs_f64() / each.max(1e-9)).ceil() as u64).max(1);
    let t = Instant::now();
    for _ in 0..batch {
        f();
    }
    t.elapsed().as_secs_f64() / batch as f64
}

/// Latency of single calls, in seconds.
#[derive(Clone, Copy, Debug)]
pub struct Latency {
    /// The first call in a fresh process.
    pub cold: f64,
    pub p50: f64,
    pub p90: f64,
    pub p99: f64,
    pub p999: f64,
}

/// Times `samples` single calls of `f`, after the first (cold) call and a
/// warm-up. Samples go into a buffer allocated beforehand.
pub fn latency(samples: usize, mut f: impl FnMut()) -> Latency {
    let t = Instant::now();
    f();
    let cold = t.elapsed().as_secs_f64();
    for _ in 0..(samples / 100).max(100) {
        f();
    }
    let mut ns: Vec<u32> = Vec::with_capacity(samples);
    for _ in 0..samples {
        let t = Instant::now();
        f();
        ns.push(t.elapsed().as_nanos().min(u128::from(u32::MAX)) as u32);
    }
    ns.sort_unstable();
    let at = |q: f64| {
        let i = ((ns.len() as f64 * q) as usize).min(ns.len() - 1);
        f64::from(ns[i]) * 1e-9
    };
    Latency {
        cold,
        p50: at(0.50),
        p90: at(0.90),
        p99: at(0.99),
        p999: at(0.999),
    }
}

/// Minor page faults of this process so far.
pub fn minor_faults() -> u64 {
    // SAFETY: getrusage writes the struct it's given.
    let mut u: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: as above; RUSAGE_SELF is always valid.
    let ok = unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) } == 0;
    if ok { u.ru_minflt as u64 } else { 0 }
}

/// Minor page faults per call of `f`, in a steady state: after `warm`
/// calls, over `calls` calls.
pub fn faults_per_call(mut f: impl FnMut(), warm: usize, calls: usize) -> f64 {
    for _ in 0..warm {
        f();
    }
    let before = minor_faults();
    for _ in 0..calls {
        f();
    }
    (minor_faults() - before) as f64 / calls.max(1) as f64
}

/// Aggregate throughput with `threads` threads: each calls `work` on its own
/// copy of `input` in a loop. Returns calls per second, summed over the
/// threads, over a `window` that starts once every thread has warmed up
/// for `warm`.
pub fn aggregate<I: Clone + Send + Sync>(
    threads: usize,
    input: &I,
    work: impl Fn(&I) -> u64 + Sync,
    warm: Duration,
    window: Duration,
) -> f64 {
    let stop = AtomicBool::new(false);
    let barrier = Barrier::new(threads + 1);
    std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                let (stop, barrier, work) = (&stop, &barrier, &work);
                s.spawn(move || {
                    let mine = input.clone();
                    let w = Instant::now();
                    while w.elapsed() < warm {
                        black_box(work(black_box(&mine)));
                    }
                    barrier.wait();
                    let mut n = 0u64;
                    while !stop.load(Relaxed) {
                        black_box(work(black_box(&mine)));
                        n += 1;
                    }
                    n
                })
            })
            .collect();
        barrier.wait();
        let start = Instant::now();
        std::thread::sleep(window);
        stop.store(true, Relaxed);
        let calls: u64 = handles.into_iter().map(|h| h.join().expect("worker")).sum();
        calls as f64 / start.elapsed().as_secs_f64()
    })
}

/// Like [`aggregate`], but every thread calls `work` on the same `shared`
/// value: reads of one parsed document from many threads.
pub fn shared<D: Sync>(
    threads: usize,
    shared: &D,
    work: impl Fn(&D) -> u64 + Sync,
    warm: Duration,
    window: Duration,
) -> f64 {
    let stop = AtomicBool::new(false);
    let barrier = Barrier::new(threads + 1);
    std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                let (stop, barrier, work) = (&stop, &barrier, &work);
                s.spawn(move || {
                    let w = Instant::now();
                    while w.elapsed() < warm {
                        black_box(work(black_box(shared)));
                    }
                    barrier.wait();
                    let mut n = 0u64;
                    while !stop.load(Relaxed) {
                        black_box(work(black_box(shared)));
                        n += 1;
                    }
                    n
                })
            })
            .collect();
        barrier.wait();
        let start = Instant::now();
        std::thread::sleep(window);
        stop.store(true, Relaxed);
        let calls: u64 = handles.into_iter().map(|h| h.join().expect("worker")).sum();
        calls as f64 / start.elapsed().as_secs_f64()
    })
}

/// Whether a type is `Sync`, decided at compile time without
/// specialization: an inherent associated const (only where `T: Sync`)
/// shadows the trait's.
///
/// ```ignore
/// use forgo_bench_harness::sample::{IsSync, NotSync};
/// assert!(IsSync::<u8>::SYNC);
/// assert!(!IsSync::<std::cell::Cell<u8>>::SYNC);
/// ```
pub struct IsSync<T: ?Sized>(std::marker::PhantomData<T>);

pub trait NotSync {
    const SYNC: bool = false;
}
impl<T: ?Sized> NotSync for IsSync<T> {}

impl<T: ?Sized + Sync> IsSync<T> {
    pub const SYNC: bool = true;
}

/// The thread counts to measure: 1, 2, 4, the performance cores, and all
/// cores, without duplicates.
pub fn thread_counts(p_cores: usize, all: usize) -> Vec<usize> {
    let mut v = vec![1, 2, 4, p_cores.max(1), all.max(1)];
    v.retain(|&t| t <= all.max(1));
    v.sort_unstable();
    v.dedup();
    v
}
