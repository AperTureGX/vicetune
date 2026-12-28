//! Vinyl view: the song plays on a record. The cover is the label and turns
//! with the record at 33⅓ rpm; the record spins up when music starts and
//! slows to a stop when it pauses. The tonearm rests on the record while a
//! song plays, moving inwards as the song goes on, and swings off when
//! nothing plays.

use super::*;
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, Mutex};

/// Turns a second at full speed: 33⅓ revolutions a minute.
const SPEED: f32 = 33.333 / 60. * TAU;
/// Side of the label picture, in pixels.
const LABEL: u32 = 224;

/// The record's state, kept from frame to frame.
#[derive(Default)]
pub struct Vinyl {
    angle: f32,
    /// 0 still, 1 full speed.
    speed: f32,
    /// Where the arm is: 0 resting beside the record, 1 on it.
    arm: f32,
    last: Option<f64>,
    /// The cover the label shows, as square RGBA pixels.
    source: Option<(String, Arc<image::RgbaImage>)>,
    /// Covers being fetched, by URL.
    fetching: Option<String>,
    fetched: Arc<Mutex<Option<(String, image::RgbaImage)>>>,
    image: Option<ImageId>,
    /// The angle the label picture was last turned to, and for which cover.
    drawn: Option<(f32, String)>,
}

impl Vinyl {
    /// Fetches and decodes the cover for the label on a worker thread.
    fn want(&mut self, url: &str) {
        if let Ok(mut slot) = self.fetched.lock() {
            if let Some((u, img)) = slot.take() {
                self.source = Some((u, Arc::new(img)));
            }
        }
        if self.source.as_ref().is_some_and(|(u, _)| u == url) || self.fetching.as_deref() == Some(url) {
            return;
        }
        self.fetching = Some(url.to_owned());
        let url = url.to_owned();
        let slot = self.fetched.clone();
        std::thread::spawn(move || {
            let picture = reqwest::blocking::Client::builder()
                .timeout(std::time::Duration::from_secs(10))
                .build()
                .ok()
                .and_then(|c| c.get(&url).send().ok())
                .and_then(|r| r.error_for_status().ok())
                .and_then(|r| r.bytes().ok())
                .and_then(|b| image::load_from_memory(&b).ok())
                .map(|img| {
                    image::imageops::resize(
                        &img.to_rgba8(),
                        LABEL,
                        LABEL,
                        image::imageops::FilterType::Triangle,
                    )
                });
            if let (Some(picture), Ok(mut slot)) = (picture, slot.lock()) {
                *slot = Some((url, picture));
            }
        });
    }

    /// The label picture turned by `angle`, cut to a circle.
    fn turned(source: &image::RgbaImage, angle: f32) -> Vec<u8> {
        let n = LABEL as usize;
        let mut out = vec![0u8; n * n * 4];
        let (s, c) = angle.sin_cos();
        let mid = (n as f32 - 1.) * 0.5;
        let radius = mid + 0.5;
        let raw = source.as_raw();
        for y in 0..n {
            let dy = y as f32 - mid;
            for x in 0..n {
                let dx = x as f32 - mid;
                let d = (dx * dx + dy * dy).sqrt();
                if d > radius {
                    continue;
                }
                // Turn back to find where this pixel comes from.
                let sx = (c * dx + s * dy + mid).clamp(0., n as f32 - 1.001);
                let sy = (-s * dx + c * dy + mid).clamp(0., n as f32 - 1.001);
                let (x0, y0) = (sx as usize, sy as usize);
                let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
                let at = |x: usize, y: usize, k: usize| raw[(y * n + x) * 4 + k] as f32;
                let o = (y * n + x) * 4;
                for k in 0..3 {
                    let top = at(x0, y0, k) * (1. - fx) + at(x0 + 1, y0, k) * fx;
                    let bottom = at(x0, y0 + 1, k) * (1. - fx) + at(x0 + 1, y0 + 1, k) * fx;
                    out[o + k] = (top * (1. - fy) + bottom * fy) as u8;
                }
                // A soft edge instead of jagged pixels.
                out[o + 3] = ((radius - d).clamp(0., 1.) * 255.) as u8;
            }
        }
        out
    }
}

impl Desk {
    /// Draws the record filling the square `a`.
    pub fn vinyl(&mut self, ui: &mut Ui, a: Rect, song: &Track, audio: &PlayerState) {
        let now = ui.ctx.time;
        let still = self.extra.reduce;
        let playing = audio.is_playing();
        let v = &mut self.v.vinyl;
        let dt = v.last.map_or(0., |last| (now - last).clamp(0., 0.1) as f32);
        v.last = Some(now);
        // Spins up in about a second, runs down in about two.
        let target = if playing { 1. } else { 0. };
        let rate = if playing { 1.4 } else { 0.55 };
        v.speed += (target - v.speed).clamp(-rate * dt, rate * dt);
        let arm_target = if audio.now_playing.is_some() && (playing || v.speed > 0.05) { 1. } else { 0. };
        v.arm += (arm_target - v.arm).clamp(-1.2 * dt, 1.2 * dt);
        if !still {
            v.angle = (v.angle + v.speed * SPEED * dt) % TAU;
        }
        if v.speed > 0.001 || (v.arm - arm_target).abs() > 0.001 {
            ui.ctx.request_repaint();
        }

        let side = a.width().min(a.height());
        let disc = Rect::from_center_size(a.center(), vec2(side, side));
        let c = disc.center();
        let r = side * 0.5;
        let mut p = ui.painter();
        p.shadow(disc.translate(vec2(0., 14.)), Corner::Capsule, 40., Color::black(0.45));
        p.fill(disc, Corner::Capsule, Color::hex(0x0c0c10));
        // Grooves: fine rings, a little lighter in bands like tracks.
        let mut ring = r * 0.36;
        let mut n = 0;
        while ring < r * 0.965 {
            let band = (n / 9) % 2 == 0;
            let alpha = if band { 0.045 } else { 0.028 };
            p.arc(c, ring, 0.8, 0., TAU, Color::white(alpha), Color::white(alpha));
            ring += (r * 0.012).max(1.6);
            n += 1;
        }
        p.arc(c, r * 0.985, 2.5, 0., TAU, Color::white(0.08), Color::white(0.08));
        // Light on the grooves stays put while the record turns under it.
        for (start, alpha) in [(-PI * 0.30, 0.10), (PI * 0.70, 0.07)] {
            for k in 0..6 {
                let rr = r * (0.48 + k as f32 * 0.085);
                p.arc(
                    c,
                    rr,
                    r * 0.07,
                    start,
                    PI * 0.26,
                    Color::white(0.),
                    Color::white(alpha * (1. - k as f32 * 0.1)),
                );
                p.arc(
                    c,
                    rr,
                    r * 0.07,
                    start + PI * 0.26,
                    PI * 0.26,
                    Color::white(alpha * (1. - k as f32 * 0.1)),
                    Color::white(0.),
                );
            }
        }
        drop(p);

        // The label: the cover, turning with the record.
        let label = Rect::from_center_size(c, vec2(r * 0.66, r * 0.66));
        let url = song.art.pick(300).filter(|u| u.starts_with("https://"));
        let v = &mut self.v.vinyl;
        if let Some(url) = &url {
            v.want(url);
        }
        let ready = v
            .source
            .clone()
            .filter(|(u, _)| url.as_deref() == Some(u.as_str()));
        if let Some((u, source)) = ready {
            let step = v
                .drawn
                .as_ref()
                .is_none_or(|(angle, drawn)| drawn != &u || (angle - v.angle).abs() > 0.004);
            if step {
                let pixels = Vinyl::turned(&source, v.angle);
                v.image = Some(ui.ctx.stream_image(v.image, LABEL, LABEL, pixels));
                v.drawn = Some((v.angle, u));
            }
            if let Some(id) = v.image {
                ui.painter()
                    .image(label, Corner::Capsule, id, rect(0., 0., 1., 1.), Color::white(1.));
            }
        } else {
            self.cover(ui, label, &song.art, true, Icon::Music);
        }
        let mut p = ui.painter();
        p.arc(c, r * 0.33, 1.5, 0., TAU, Color::black(0.35), Color::black(0.35));
        // The spindle.
        p.fill(Rect::from_center_size(c, vec2(r * 0.05, r * 0.05)), Corner::Capsule, Color::hex(0xd8d8de));
        p.fill(Rect::from_center_size(c, vec2(r * 0.022, r * 0.022)), Corner::Capsule, Color::hex(0x55555c));

        // The tonearm, from its pivot beyond the top right of the record.
        let v = &self.v.vinyl;
        let pivot = c + vec2(r * 1.02, -r * 0.86);
        let progress = if audio.duration_ms > 0 {
            (audio.position_ms as f32 / audio.duration_ms as f32).clamp(0., 1.)
        } else {
            0.
        };
        // Resting beside the record, or on the grooves from the edge inwards.
        let on = 0.92 - progress * 0.36;
        let rest = c + vec2(r * 1.12, r * 0.25);
        let groove_at = |radius: f32| {
            // The point on a ring of that radius closest to the arm's path.
            let towards = (c + vec2(r * 0.25, -r * 0.05)) - c;
            let dir = towards / towards.length().max(1.);
            c + dir * radius * r
        };
        let target = groove_at(on);
        let t = v.arm * v.arm * (3. - 2. * v.arm);
        let needle = rest + (target - rest) * t;
        let elbow = pivot + (needle - pivot) * 0.72 + vec2(-r * 0.05, r * 0.02);
        p.shadow(
            Rect::from_center_size(pivot + vec2(0., 6.), vec2(r * 0.2, r * 0.2)),
            Corner::Capsule,
            16.,
            Color::black(0.4),
        );
        p.line(pivot + vec2(4., 8.), elbow + vec2(4., 8.), r * 0.035, Color::black(0.3));
        p.line(pivot, elbow, r * 0.03, Color::hex(0xcfd0d6));
        p.line(elbow, needle, r * 0.026, Color::hex(0xbfc0c7));
        let head = Rect::from_center_size(needle, vec2(r * 0.09, r * 0.06));
        p.fill(head, 3., Color::hex(0x2a2a30));
        p.stroke(head, 3., 1., Color::white(0.25));
        p.fill(
            Rect::from_center_size(pivot, vec2(r * 0.16, r * 0.16)),
            Corner::Capsule,
            Color::hex(0x3a3a42),
        );
        p.fill(
            Rect::from_center_size(pivot, vec2(r * 0.08, r * 0.08)),
            Corner::Capsule,
            Color::hex(0xcfd0d6),
        );
    }
}
