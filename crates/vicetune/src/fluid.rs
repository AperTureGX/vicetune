//! Fluid background: ink swirling in water behind the whole interface,
//! tinted by the cover of the song that plays. Settings > Fluid background
//! turns it on.
//!
//! A small "stable fluids" simulation (semi-Lagrangian advection, vorticity
//! confinement and a Jacobi pressure solve) runs on its own thread at about
//! 30 steps a second. Each step renders the dye, lit from its own slopes so
//! it looks like marbled ink, into an RGBA frame that the interface streams
//! to the GPU and stretches over the window.

use rust_glass::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Width of the velocity grid, in cells.
const SIM_W: usize = 128;
/// Width of the dye grid, in pixels.
const DYE_W: usize = 384;
/// Steps a second.
const RATE: f32 = 30.;
/// Pressure solver iterations a step.
const PRESSURE_ITERATIONS: usize = 20;
/// How much of the pressure carries over to the next step.
const PRESSURE_KEEP: f32 = 0.8;
/// Swirl strength.
const CURL: f32 = 22.;
/// Fraction of the velocity and the dye kept per 60th of a second.
const VELOCITY_KEEP: f32 = 0.99;
const DYE_KEEP: f32 = 0.993;
/// Splat radius, as a fraction of the window's height.
const SPLAT_RADIUS: f32 = 0.16;
/// The near-black water.
const BACK: [f32; 3] = [4. / 255., 5. / 255., 12. / 255.];

/// What the interface tells the simulation.
#[derive(Clone, Copy)]
struct Params {
    /// Width over height of the window.
    aspect: f32,
    /// Hue (0 to 1) and saturation of the cover; none uses violet and cyan.
    tint: Option<(f32, f32)>,
    playing: bool,
}

struct Frame {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
    serial: u64,
}

struct Shared {
    running: AtomicBool,
    /// Milliseconds since `start` when the interface last drew the background.
    seen: AtomicU32,
    start: Instant,
    params: Mutex<Params>,
    frame: Mutex<Frame>,
    wake: Condvar,
    sleeping: Mutex<bool>,
}

/// The background, as the interface holds it.
#[derive(Default)]
pub struct Fluid {
    shared: Option<Arc<Shared>>,
    image: Option<ImageId>,
    serial: u64,
    size: (u32, u32),
}

impl Fluid {
    /// Draws the background over the whole window, behind everything else.
    /// `tint` is the cover's colour, `still` holds the ink where it is.
    pub fn draw(&mut self, ctx: &mut Context, tint: Option<u32>, playing: bool, still: bool) {
        let s = ctx.screen;
        if s.width() < 2. || s.height() < 2. {
            return;
        }
        let shared = self.shared.get_or_insert_with(start).clone();
        let tint = tint.map(|c| {
            let (h, sat, _) = Color::hex(c).to_hsv();
            (h, sat)
        });
        if let Ok(mut p) = shared.params.lock() {
            *p = Params {
                aspect: s.width() / s.height(),
                tint,
                playing,
            };
        }
        shared.running.store(!still, Ordering::Relaxed);
        let now = shared.start.elapsed().as_millis() as u32;
        shared.seen.store(now, Ordering::Relaxed);
        if !still {
            if let Ok(mut sleeping) = shared.sleeping.lock() {
                if *sleeping {
                    *sleeping = false;
                    shared.wake.notify_one();
                }
            }
        }
        let mut new = None;
        if let Ok(mut frame) = shared.frame.lock() {
            if frame.serial != self.serial && !frame.rgba.is_empty() {
                self.serial = frame.serial;
                new = Some((frame.w, frame.h, std::mem::take(&mut frame.rgba)));
            }
        }
        if let Some((w, h, rgba)) = new {
            // A new size needs a new texture; the old one goes.
            if self.size != (w, h) {
                if let Some(old) = self.image.take() {
                    ctx.remove_image(old);
                }
                self.size = (w, h);
            }
            self.image = Some(ctx.stream_image(self.image, w, h, rgba));
        }
        if let Some(id) = self.image {
            let mut p = ctx.background();
            p.image(s, 0., id, rect(0., 0., 1., 1.), Color::white(1.));
            // Dark enough at the edges for text and glass on top to read.
            p.gradient(
                s,
                0.,
                Color::hex(0x080714).fade(0.22),
                Color::hex(0x080714).fade(0.5),
                vec2(0.15, 1.),
            );
        }
        if !still {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }

    /// Lets the simulation sleep; drawing again wakes it.
    pub fn pause(&mut self) {
        if let Some(shared) = &self.shared {
            shared.running.store(false, Ordering::Relaxed);
        }
    }
}

impl crate::Desk {
    /// Draws the fluid background when it is on, and lets it sleep when off.
    pub fn fluid_background(&mut self, ctx: &mut Context, tint: Option<u32>) {
        if self.extra.fluid {
            let playing = self.audio.is_playing();
            let still = self.extra.reduce;
            self.v.fluid.draw(ctx, tint, playing, still);
        } else {
            self.v.fluid.pause();
        }
    }
}

fn start() -> Arc<Shared> {
    let shared = Arc::new(Shared {
        running: AtomicBool::new(true),
        seen: AtomicU32::new(0),
        start: Instant::now(),
        params: Mutex::new(Params {
            aspect: 16. / 10.,
            tint: None,
            playing: false,
        }),
        frame: Mutex::new(Frame {
            w: 0,
            h: 0,
            rgba: Vec::new(),
            serial: 0,
        }),
        wake: Condvar::new(),
        sleeping: Mutex::new(false),
    });
    let worker = shared.clone();
    let _ = std::thread::Builder::new()
        .name("fluid background".into())
        .spawn(move || run(worker));
    shared
}

fn run(shared: Arc<Shared>) {
    let mut sim: Option<Sim> = None;
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15 ^ shared.start.elapsed().as_nanos() as u64);
    let step = Duration::from_secs_f32(1. / RATE);
    loop {
        let began = Instant::now();
        let now = shared.start.elapsed().as_millis() as u32;
        // Stop when it is switched off or the window has not drawn it for a
        // while (hidden, minimized or covered by the mini player's absence).
        let idle = now.saturating_sub(shared.seen.load(Ordering::Relaxed)) > 1500;
        if !shared.running.load(Ordering::Relaxed) || idle {
            let Ok(mut sleeping) = shared.sleeping.lock() else { return };
            *sleeping = true;
            let _ = shared.wake.wait_timeout(sleeping, Duration::from_millis(500));
            continue;
        }
        let params = shared.params.lock().map(|p| *p).unwrap_or(Params {
            aspect: 1.6,
            tint: None,
            playing: false,
        });
        let aspect = params.aspect.clamp(0.4, 4.);
        let sim_h = ((SIM_W as f32 / aspect).round() as usize).clamp(24, 256);
        let dye_h = ((DYE_W as f32 / aspect).round() as usize).clamp(64, 768);
        let fresh = sim
            .as_ref()
            .is_none_or(|s| s.vel.h != sim_h || s.dye.h != dye_h);
        if fresh {
            sim = Some(Sim::new(SIM_W, sim_h, DYE_W, dye_h));
        }
        let Some(s) = sim.as_mut() else { continue };
        if fresh {
            for _ in 0..12 {
                s.random_splat(&mut rng, params);
            }
        }
        s.auto_splat(&mut rng, params, 1. / RATE);
        s.step(1. / RATE);
        let rgba = s.render();
        if let Ok(mut frame) = shared.frame.lock() {
            frame.w = s.dye.w as u32;
            frame.h = s.dye.h as u32;
            frame.rgba = rgba;
            frame.serial += 1;
        }
        if let Some(left) = step.checked_sub(began.elapsed()) {
            std::thread::sleep(left);
        }
    }
}

/// A small, fast random number generator (xorshift).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// A grid of `n` values a cell.
#[derive(Clone)]
struct Grid<const N: usize> {
    w: usize,
    h: usize,
    data: Vec<[f32; N]>,
}

impl<const N: usize> Grid<N> {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            data: vec![[0.; N]; w * h],
        }
    }

    #[inline]
    fn at(&self, x: usize, y: usize) -> [f32; N] {
        self.data[y * self.w + x]
    }

    /// The value at `(u, v)` (0 to 1 across the grid), interpolated.
    #[inline]
    fn sample(&self, u: f32, v: f32) -> [f32; N] {
        let x = (u * self.w as f32 - 0.5).clamp(0., (self.w - 1) as f32);
        let y = (v * self.h as f32 - 0.5).clamp(0., (self.h - 1) as f32);
        let x0 = x as usize;
        let y0 = y as usize;
        let x1 = (x0 + 1).min(self.w - 1);
        let y1 = (y0 + 1).min(self.h - 1);
        let fx = x - x0 as f32;
        let fy = y - y0 as f32;
        let a = self.at(x0, y0);
        let b = self.at(x1, y0);
        let c = self.at(x0, y1);
        let d = self.at(x1, y1);
        let mut out = [0.; N];
        for i in 0..N {
            let top = a[i] + (b[i] - a[i]) * fx;
            let bottom = c[i] + (d[i] - c[i]) * fx;
            out[i] = top + (bottom - top) * fy;
        }
        out
    }
}

struct Sim {
    /// Velocity in velocity-grid cells a second.
    vel: Grid<2>,
    dye: Grid<3>,
    pressure: Vec<f32>,
    divergence: Vec<f32>,
    curl: Vec<f32>,
    scratch_vel: Grid<2>,
    scratch_dye: Grid<3>,
    scratch_pressure: Vec<f32>,
    /// Seconds until the next splat.
    next_splat: f32,
    /// Which of the palette's colours comes next.
    turn: usize,
}

impl Sim {
    fn new(w: usize, h: usize, dw: usize, dh: usize) -> Self {
        Self {
            vel: Grid::new(w, h),
            dye: Grid::new(dw, dh),
            pressure: vec![0.; w * h],
            divergence: vec![0.; w * h],
            curl: vec![0.; w * h],
            scratch_vel: Grid::new(w, h),
            scratch_dye: Grid::new(dw, dh),
            scratch_pressure: vec![0.; w * h],
            next_splat: 0.4,
            turn: 0,
        }
    }

    /// The palette: the cover's hue with its neighbours and opposite, or
    /// violet, cyan and magenta without a cover.
    fn color(&mut self, rng: &mut Rng, params: Params) -> [f32; 3] {
        self.turn += 1;
        let (hue, sat) = match params.tint {
            Some((h, s)) if s > 0.12 => {
                let offsets = [0., 0.12, -0.14, 0.06, 0.22, -0.06];
                (h + offsets[self.turn % offsets.len()], 0.85)
            }
            _ => {
                let hues = [0.79, 0.5, 0.88, 0.53, 0.75];
                (hues[self.turn % hues.len()], 0.85)
            }
        };
        // Now and then a pale streak, as in marbled paper.
        let pale = self.turn % 7 == 0;
        let sat = if pale { 0.25 } else { sat };
        let hue = (hue + (rng.next() - 0.5) * 0.04).rem_euclid(1.);
        let c = Color::from_hsv(hue, sat, 1.);
        let strength = if pale { 0.6 } else { 1.05 };
        [c.r * strength, c.g * strength, c.b * strength]
    }

    fn random_splat(&mut self, rng: &mut Rng, params: Params) {
        let color = self.color(rng, params);
        let x = 0.1 + rng.next() * 0.8;
        let y = 0.1 + rng.next() * 0.8;
        let angle = rng.next() * std::f32::consts::TAU;
        let speed = self.vel.w as f32 * (2.5 + rng.next() * 2.5);
        self.splat(x, y, angle.cos() * speed, angle.sin() * speed, color, params.aspect);
    }

    /// New ink every so often: more while music plays, never all at once.
    fn auto_splat(&mut self, rng: &mut Rng, params: Params, dt: f32) {
        self.next_splat -= dt;
        if self.next_splat > 0. {
            return;
        }
        self.random_splat(rng, params);
        let (low, span) = if params.playing { (0.3, 0.5) } else { (0.9, 1.1) };
        self.next_splat = low + rng.next() * span;
    }

    /// Pushes ink of `color` at `(x, y)` (0 to 1) with velocity `(dx, dy)`.
    fn splat(&mut self, x: f32, y: f32, dx: f32, dy: f32, color: [f32; 3], aspect: f32) {
        let r2 = SPLAT_RADIUS * SPLAT_RADIUS;
        let add = |w: usize, h: usize, f: &mut dyn FnMut(usize, f32)| {
            for j in 0..h {
                let v = (j as f32 + 0.5) / h as f32 - y;
                for i in 0..w {
                    let u = ((i as f32 + 0.5) / w as f32 - x) * aspect;
                    let g = (-(u * u + v * v) / r2).exp();
                    if g > 0.002 {
                        f(j * w + i, g);
                    }
                }
            }
        };
        let (w, h) = (self.vel.w, self.vel.h);
        let vel = &mut self.vel.data;
        add(w, h, &mut |k, g| {
            vel[k][0] += dx * g;
            vel[k][1] += dy * g;
        });
        let (w, h) = (self.dye.w, self.dye.h);
        let dye = &mut self.dye.data;
        add(w, h, &mut |k, g| {
            for c in 0..3 {
                dye[k][c] = (dye[k][c] + color[c] * g).min(3.);
            }
        });
    }

    fn step(&mut self, dt: f32) {
        let (w, h) = (self.vel.w, self.vel.h);
        let idx = |x: usize, y: usize| y * w + x;
        let clamp_x = |x: isize| x.clamp(0, w as isize - 1) as usize;
        let clamp_y = |y: isize| y.clamp(0, h as isize - 1) as usize;
        // Curl.
        for y in 0..h {
            for x in 0..w {
                let (xi, yi) = (x as isize, y as isize);
                let l = self.vel.at(clamp_x(xi - 1), y)[1];
                let r = self.vel.at(clamp_x(xi + 1), y)[1];
                let t = self.vel.at(x, clamp_y(yi - 1))[0];
                let b = self.vel.at(x, clamp_y(yi + 1))[0];
                self.curl[idx(x, y)] = 0.5 * ((r - l) - (b - t));
            }
        }
        // Vorticity confinement: swirls stay swirls.
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let l = self.curl[idx(x - 1, y)].abs();
                let r = self.curl[idx(x + 1, y)].abs();
                let t = self.curl[idx(x, y - 1)].abs();
                let b = self.curl[idx(x, y + 1)].abs();
                let c = self.curl[idx(x, y)];
                let mut fx = 0.5 * (b - t);
                let mut fy = 0.5 * (r - l);
                let len = (fx * fx + fy * fy).sqrt() + 1e-4;
                fx = fx / len * CURL * c;
                fy = -fy / len * CURL * c;
                let k = idx(x, y);
                self.vel.data[k][0] = (self.vel.data[k][0] + fx * dt).clamp(-1000., 1000.);
                self.vel.data[k][1] = (self.vel.data[k][1] + fy * dt).clamp(-1000., 1000.);
            }
        }
        // Divergence, with walls at the edges.
        for y in 0..h {
            for x in 0..w {
                let (xi, yi) = (x as isize, y as isize);
                let c = self.vel.at(x, y);
                let l = if x == 0 { -c[0] } else { self.vel.at(clamp_x(xi - 1), y)[0] };
                let r = if x == w - 1 { -c[0] } else { self.vel.at(clamp_x(xi + 1), y)[0] };
                let t = if y == 0 { -c[1] } else { self.vel.at(x, clamp_y(yi - 1))[1] };
                let b = if y == h - 1 { -c[1] } else { self.vel.at(x, clamp_y(yi + 1))[1] };
                self.divergence[idx(x, y)] = 0.5 * (r - l + b - t);
            }
        }
        // Pressure.
        for p in &mut self.pressure {
            *p *= PRESSURE_KEEP;
        }
        for _ in 0..PRESSURE_ITERATIONS {
            for y in 0..h {
                for x in 0..w {
                    let (xi, yi) = (x as isize, y as isize);
                    let l = self.pressure[idx(clamp_x(xi - 1), y)];
                    let r = self.pressure[idx(clamp_x(xi + 1), y)];
                    let t = self.pressure[idx(x, clamp_y(yi - 1))];
                    let b = self.pressure[idx(x, clamp_y(yi + 1))];
                    self.scratch_pressure[idx(x, y)] = (l + r + t + b - self.divergence[idx(x, y)]) * 0.25;
                }
            }
            std::mem::swap(&mut self.pressure, &mut self.scratch_pressure);
        }
        // Take away the pressure's gradient: the flow keeps its volume.
        for y in 0..h {
            for x in 0..w {
                let (xi, yi) = (x as isize, y as isize);
                let l = self.pressure[idx(clamp_x(xi - 1), y)];
                let r = self.pressure[idx(clamp_x(xi + 1), y)];
                let t = self.pressure[idx(x, clamp_y(yi - 1))];
                let b = self.pressure[idx(x, clamp_y(yi + 1))];
                let k = idx(x, y);
                self.vel.data[k][0] -= 0.5 * (r - l);
                self.vel.data[k][1] -= 0.5 * (b - t);
            }
        }
        // Move the velocity and the dye along the flow.
        let vel_keep = VELOCITY_KEEP.powf(dt * 60.);
        let dye_keep = DYE_KEEP.powf(dt * 60.);
        let (sx, sy) = (dt / w as f32, dt / h as f32);
        for y in 0..h {
            for x in 0..w {
                let u = (x as f32 + 0.5) / w as f32;
                let v = (y as f32 + 0.5) / h as f32;
                let c = self.vel.at(x, y);
                let back = self.vel.sample(u - c[0] * sx, v - c[1] * sy);
                self.scratch_vel.data[idx(x, y)] = [back[0] * vel_keep, back[1] * vel_keep];
            }
        }
        std::mem::swap(&mut self.vel, &mut self.scratch_vel);
        let (dw, dh) = (self.dye.w, self.dye.h);
        for y in 0..dh {
            let v = (y as f32 + 0.5) / dh as f32;
            for x in 0..dw {
                let u = (x as f32 + 0.5) / dw as f32;
                let c = self.vel.sample(u, v);
                let d = self.dye.sample(u - c[0] * sx, v - c[1] * sy);
                self.scratch_dye.data[y * dw + x] = [d[0] * dye_keep, d[1] * dye_keep, d[2] * dye_keep];
            }
        }
        std::mem::swap(&mut self.dye, &mut self.scratch_dye);
    }

    /// The dye over the dark water, lit from its slopes.
    fn render(&self) -> Vec<u8> {
        let (w, h) = (self.dye.w, self.dye.h);
        let lum = |c: [f32; 3]| c[0].max(c[1]).max(c[2]);
        let mut out = Vec::with_capacity(w * h * 4);
        let texel = 1. / w as f32;
        for y in 0..h {
            for x in 0..w {
                let c = self.dye.at(x, y);
                let l = lum(self.dye.at(x.saturating_sub(1), y));
                let r = lum(self.dye.at((x + 1).min(w - 1), y));
                let t = lum(self.dye.at(x, y.saturating_sub(1)));
                let b = lum(self.dye.at(x, (y + 1).min(h - 1)));
                let (nx, ny, nz) = (r - l, b - t, texel * 18.);
                let len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
                let diffuse = (nz / len + 0.7).clamp(0.7, 1.0);
                for i in 0..3 {
                    let v = BACK[i] + c[i] * diffuse;
                    // A soft shoulder instead of clipping bright ink.
                    let v = v / (1. + v * 0.35);
                    out.push((v.clamp(0., 1.).powf(1. / 1.15) * 255.) as u8);
                }
                out.push(255);
            }
        }
        out
    }
}

#[test]
#[ignore = "writes preview frames to VICETUNE_FLUID_PREVIEW"]
fn fluid_preview() {
    let Some(dir) = std::env::var_os("VICETUNE_FLUID_PREVIEW") else {
        return;
    };
    let params = Params {
        aspect: 1340. / 844.,
        tint: Some((0.8, 0.7)),
        playing: true,
    };
    let mut rng = Rng(12345);
    let h = (DYE_W as f32 / params.aspect).round() as usize;
    let mut sim = Sim::new(SIM_W, (SIM_W as f32 / params.aspect).round() as usize, DYE_W, h);
    for _ in 0..12 {
        sim.random_splat(&mut rng, params);
    }
    let started = Instant::now();
    for n in 1..=300 {
        sim.auto_splat(&mut rng, params, 1. / RATE);
        sim.step(1. / RATE);
        let rgba = sim.render();
        if n % 60 == 0 {
            image::RgbaImage::from_raw(DYE_W as u32, h as u32, rgba)
                .unwrap()
                .save(std::path::Path::new(&dir).join(format!("fluid-{n}.png")))
                .unwrap();
        }
    }
    eprintln!("300 steps in {:?}", started.elapsed());
}
