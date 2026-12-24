//! Camera photographs made at test time, so the detectors' tests need no
//! one else's images: a scene rendered in linear light, sampled through a
//! Bayer filter, given the noise a sensor has (photon shot noise, which
//! grows with the light, and read noise), read by a 12-bit converter,
//! demosaiced, reduced to half the sensor's resolution, gamma-encoded,
//! sharpened and rounded to 8 bits.
//! What the detectors measure (the correlation of neighbouring samples,
//! the noise in them, and the parity of their histograms) comes from those
//! steps, as it does in a real camera.
//!
//! Each photo is fixed by its seed; the sizes and settings vary by seed,
//! from a bright, clean exposure to a dim one at high gain.

use forgo_lib_image::{Format, Image};

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// Uniform in [0, 1).
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Standard normal, by Box–Muller.
    pub fn normal(&mut self) -> f64 {
        let u = 1.0 - self.unit();
        let v = self.unit();
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }
}

/// Smooth value noise in [0, 1): a lattice of random values, blended.
struct ValueNoise {
    lattice: Vec<f64>,
    size: usize,
}

impl ValueNoise {
    fn new(rng: &mut Rng) -> ValueNoise {
        let size = 64;
        ValueNoise {
            lattice: (0..size * size).map(|_| rng.unit()).collect(),
            size,
        }
    }

    fn at(&self, x: f64, y: f64) -> f64 {
        let (fx, fy) = (x.floor(), y.floor());
        let (tx, ty) = (x - fx, y - fy);
        let (sx, sy) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
        let n = self.size as i64;
        let v = |i: i64, j: i64| self.lattice[(j.rem_euclid(n) * n + i.rem_euclid(n)) as usize];
        let (i, j) = (fx as i64, fy as i64);
        let top = v(i, j) + (v(i + 1, j) - v(i, j)) * sx;
        let bottom = v(i, j + 1) + (v(i + 1, j + 1) - v(i, j + 1)) * sx;
        top + (bottom - top) * sy
    }

    /// Several octaves: texture at every scale, as surfaces have.
    fn fractal(&self, x: f64, y: f64, octaves: u32) -> f64 {
        let (mut sum, mut amp, mut freq, mut norm) = (0.0, 1.0, 1.0, 0.0);
        for _ in 0..octaves {
            sum += amp * self.at(x * freq, y * freq);
            norm += amp;
            amp *= 0.55;
            freq *= 2.03;
        }
        sum / norm
    }
}

/// One object in the scene: a soft-edged ellipse with its own color and
/// texture.
struct Shape {
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    angle: f64,
    color: [f64; 3],
    texture: f64,
    scale: f64,
}

/// The scene's linear radiance at (x, y), in [0, 1] per channel.
struct Scene {
    noise: ValueNoise,
    shapes: Vec<Shape>,
    sky: [f64; 3],
    ground: [f64; 3],
    horizon: f64,
    light: (f64, f64),
}

impl Scene {
    fn new(rng: &mut Rng, w: f64, h: f64) -> Scene {
        let color = |rng: &mut Rng, lo: f64, hi: f64| [0; 3].map(|_| lo + (hi - lo) * rng.unit());
        let sky = color(rng, 0.2, 0.8);
        let ground = color(rng, 0.05, 0.5);
        let shapes = (0..6 + rng.next() % 14)
            .map(|_| Shape {
                cx: rng.unit() * w,
                cy: rng.unit() * h,
                rx: (0.03 + 0.25 * rng.unit()) * w,
                ry: (0.03 + 0.25 * rng.unit()) * h,
                angle: rng.unit() * std::f64::consts::PI,
                color: color(rng, 0.01, 0.95),
                texture: 0.1 + 0.6 * rng.unit(),
                scale: 4.0 + 40.0 * rng.unit(),
            })
            .collect();
        Scene {
            noise: ValueNoise::new(rng),
            shapes,
            sky,
            ground,
            horizon: (0.3 + 0.4 * rng.unit()) * h,
            light: (rng.unit() * w, rng.unit() * h * 0.5),
        }
    }

    fn radiance(&self, x: f64, y: f64, w: f64) -> [f64; 3] {
        // Background: sky over textured ground, with a soft horizon.
        let t = ((y - self.horizon) / 6.0).tanh() * 0.5 + 0.5;
        let grain = self.noise.fractal(x / 24.0, y / 24.0, 6);
        let mut c = [0.0; 3];
        for (i, v) in c.iter_mut().enumerate() {
            let ground = self.ground[i] * (0.4 + 1.2 * grain);
            let sky = self.sky[i] * (0.85 + 0.3 * self.noise.at(x / 300.0, y / 300.0 + 7.0));
            *v = sky * (1.0 - t) + ground * t;
        }
        // Objects, nearest last, each blended at its edge over a pixel.
        for (k, s) in self.shapes.iter().enumerate() {
            let (dx, dy) = (x - s.cx, y - s.cy);
            let (sin, cos) = s.angle.sin_cos();
            let (u, v) = ((dx * cos + dy * sin) / s.rx, (-dx * sin + dy * cos) / s.ry);
            let r = (u * u + v * v).sqrt();
            let edge = ((1.0 - r) * s.rx.min(s.ry)).clamp(0.0, 1.0);
            if edge <= 0.0 {
                continue;
            }
            let tex = self
                .noise
                .fractal(x / s.scale + k as f64 * 17.0, y / s.scale, 5);
            // Shaded as a dome lit from one side.
            let shade = 0.55 + 0.45 * (1.0 - r * r).max(0.0).sqrt() - 0.25 * u;
            for (i, out) in c.iter_mut().enumerate() {
                let obj = s.color[i] * shade * (1.0 - s.texture + 2.0 * s.texture * tex);
                *out = *out * (1.0 - edge) + obj * edge;
            }
        }
        // Light falls off from one point, and the lens vignettes.
        let (lx, ly) = self.light;
        let d = ((x - lx).powi(2) + (y - ly).powi(2)).sqrt() / w;
        let fall = 1.0 / (1.0 + 1.5 * d * d);
        c.map(|v| (v * fall).clamp(0.0, 1.0))
    }
}

/// A photograph of a random scene, `seed` choosing the scene, its size
/// (768×512 or 512×384) and the exposure.
pub fn photo(seed: u64) -> Image {
    let mut rng = Rng::new(seed);
    let (w, h) = if seed.is_multiple_of(2) {
        (768, 512)
    } else {
        (512, 384)
    };
    let scene = Scene::new(&mut rng, w as f64, h as f64);

    // Exposure: electrons a sensor pixel holds at full scale, from a
    // bright scene at low gain (many electrons, so little shot noise) to a
    // dim one at high gain; read noise in electrons; and how much of the
    // range the scene fills, short of clipping, as a camera meters it.
    let full_well = 80.0 + 900.0 * rng.unit();
    let read_noise = 1.5 + 4.0 * rng.unit();
    let exposure = 0.35 + 0.5 * rng.unit();
    // How hard the camera sharpens its output: lightly. (Strong
    // sharpening is common too, but it biases the detectors' estimates of
    // clean images, and these covers are for showing that they work.)
    let sharpen = 0.3 * rng.unit();

    // The sensor has twice the output's resolution, as most cameras'
    // sensors have more pixels than the photos they deliver.
    let (sw, sh) = (2 * w, 2 * h);
    let mut raw = vec![0.0f64; sw * sh];
    for y in 0..sh {
        for x in 0..sw {
            // RGGB: which channel this pixel's filter passes.
            let ch = match (y % 2, x % 2) {
                (0, 0) => 0,
                (1, 1) => 2,
                _ => 1,
            };
            let v = scene.radiance((x as f64 + 0.5) / 2.0, (y as f64 + 0.5) / 2.0, w as f64)[ch];
            let electrons = (v * exposure).min(1.0) * full_well;
            // Shot noise (Poisson, near enough normal at these counts) and
            // read noise, then a 12-bit converter.
            let noisy = electrons + electrons.sqrt() * rng.normal() + read_noise * rng.normal();
            raw[y * sw + x] = (noisy / full_well * 4095.0).round().clamp(0.0, 4095.0) / 4095.0;
        }
    }

    // Bilinear demosaicing, at the sensor's resolution.
    let at = |x: isize, y: isize| {
        let x = x.clamp(0, sw as isize - 1) as usize;
        let y = y.clamp(0, sh as isize - 1) as usize;
        raw[y * sw + x]
    };
    let mut full = vec![[0.0f64; 3]; sw * sh];
    for y in 0..sh as isize {
        for x in 0..sw as isize {
            let cross = (at(x - 1, y) + at(x + 1, y) + at(x, y - 1) + at(x, y + 1)) / 4.0;
            let diag =
                (at(x - 1, y - 1) + at(x + 1, y - 1) + at(x - 1, y + 1) + at(x + 1, y + 1)) / 4.0;
            let horiz = (at(x - 1, y) + at(x + 1, y)) / 2.0;
            let vert = (at(x, y - 1) + at(x, y + 1)) / 2.0;
            let here = at(x, y);
            full[y as usize * sw + x as usize] = match (y % 2, x % 2) {
                (0, 0) => [here, cross, diag],
                (0, _) => [horiz, here, vert],
                (_, 0) => [vert, here, horiz],
                _ => [diag, cross, here],
            };
        }
    }

    // Down to the output's size, averaging each 2×2, then sRGB's transfer
    // curve.
    let mut encoded = vec![[0.0f64; 3]; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut rgb = [0.0; 3];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let p = full[(2 * y + dy) * sw + 2 * x + dx];
                for c in 0..3 {
                    rgb[c] += p[c] / 4.0;
                }
            }
            encoded[y * w + x] = rgb.map(|v| {
                if v <= 0.003_130_8 {
                    12.92 * v
                } else {
                    1.055 * v.powf(1.0 / 2.4) - 0.055
                }
            });
        }
    }

    // Sharpening (an unsharp mask over 3×3), then 8 bits.
    let mut img = Image::new(w as u32, h as u32, Format::RGB8).unwrap();
    for y in 0..h {
        for x in 0..w {
            let mut px = [0u16; 3];
            for (c, out) in px.iter_mut().enumerate() {
                let mut blur = 0.0;
                for dy in [-1isize, 0, 1] {
                    for dx in [-1isize, 0, 1] {
                        let xx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                        let yy = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                        blur += encoded[yy * w + xx][c];
                    }
                }
                let v = encoded[y * w + x][c];
                let sharp = v + sharpen * (v - blur / 9.0);
                *out = (sharp * 255.0).round().clamp(0.0, 255.0) as u16;
            }
            img.set_pixel(x as u32, y as u32, &px);
        }
    }
    img
}

/// The covers the gating tests use.
pub fn covers() -> Vec<(String, Image)> {
    (0..16)
        .map(|s| (format!("camera{s:02}"), photo(s)))
        .collect()
}
