//! A quick look at decode and encode speed and size, against the png
//! crate: on synthetic photos, and on every PNG in `inputs/` if there are
//! any. Timings are the best of a few runs; for anything published, run on
//! a quiet machine.
//!
//!   cargo run --release --bin quick [-- --size WxH]

use std::hint::black_box;
use std::time::{Duration, Instant};

use forgo_lib_image::{Format, Image};
use forgo_lib_png_bench::{ours_encode, photo, theirs_bytes, theirs_encode};

fn best<T>(mut f: impl FnMut() -> T) -> (Duration, T) {
    let mut out = f();
    let mut best = Duration::MAX;
    let start = Instant::now();
    let mut runs = 0;
    while runs < 3 || (start.elapsed() < Duration::from_secs(1) && runs < 20) {
        let t = Instant::now();
        out = black_box(f());
        best = best.min(t.elapsed());
        runs += 1;
    }
    (best, out)
}

fn mbs(bytes: usize, d: Duration) -> String {
    format!("{:7.1}", bytes as f64 / d.as_secs_f64() / 1e6)
}

fn row(name: &str, image: &Image, file: &[u8]) {
    let raw = forgo_lib_png_bench::bytes(image).len();
    let (d_ours, _) = best(|| forgo_lib_png::decode(file).unwrap());
    let (d_theirs, _) = best(|| theirs_bytes(file));
    print!(
        "{name:<24} decode MB/s  ours {}  png {}",
        mbs(raw, d_ours),
        mbs(raw, d_theirs)
    );
    println!();
    for (label, ours_level, high) in [("default", 6, false), ("high", 9, true)] {
        let (e_ours, f_ours) = best(|| ours_encode(image, ours_level));
        let (e_theirs, f_theirs) = best(|| theirs_encode(image, high));
        println!(
            "{:<24} encode {label:<7}  ours {} MB/s {:>10} B   png {} MB/s {:>10} B",
            "",
            mbs(raw, e_ours),
            f_ours.len(),
            mbs(raw, e_theirs),
            f_theirs.len()
        );
    }
}

fn main() {
    let mut size = (2048, 1536);
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [flag, value] = args.as_slice()
        && flag == "--size"
    {
        let (w, h) = value.split_once('x').expect("--size WxH");
        size = (w.parse().unwrap(), h.parse().unwrap());
    }
    for (label, format) in [
        ("photo RGB8", Format::RGB8),
        ("photo RGBA16", Format::RGBA16),
    ] {
        let image = photo(size.0, size.1, format);
        let file = ours_encode(&image, 6);
        row(&format!("{label} {}x{}", size.0, size.1), &image, &file);
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("inputs");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<_> = entries
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    paths.sort();
    for path in paths {
        let file = std::fs::read(&path).unwrap();
        let image = forgo_lib_png::decode(&file).unwrap().image;
        row(&path.file_name().unwrap().to_string_lossy(), &image, &file);
    }
}
