//! What makes ViceTune feel alive: a neon colour taken from the playing
//! song's cover, fading into the next song's, and a pulse on the beat,
//! measured from the bass of the sound actually playing.

use std::time::Instant;

use egui::Color32;

/// How long the neon takes to fade to a new song's colour.
const FADE_SECONDS: f32 = 1.4;

pub struct Vibe {
    /// The neon now, and the one it is fading to.
    neon: [f32; 3],
    target: Option<[f32; 3]>,
    last: Instant,
    /// The beat: a smoothed bass level, its slow average, and the pulse
    /// that jumps on a kick and fades.
    bass: f32,
    average: f32,
    pulse: f32,
    low: f32,
    /// How hard the pulse is felt, from the settings: 0 still, 1 normal, 2 hard.
    pub strength: f32,
}

impl Default for Vibe {
    fn default() -> Self {
        Self {
            neon: [1.0, 0.17, 0.84],
            target: None,
            last: Instant::now(),
            bass: 0.0,
            average: 0.0,
            pulse: 0.0,
            low: 0.0,
            strength: 1.0,
        }
    }
}

impl Vibe {
    /// Moves the colour and the beat on by one frame: `palette` is the
    /// cover's colours (the accent first), `samples` the newest sound.
    pub fn step(&mut self, palette: Option<&[[u8; 3]]>, samples: &[f32], rate: f32) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.1);
        self.last = now;
        self.target = palette.and_then(neon_from);
        let goal = self.target.unwrap_or([1.0, 0.17, 0.84]);
        let k = 1.0 - (-dt * 3.0 / FADE_SECONDS).exp();
        for (channel, goal) in self.neon.iter_mut().zip(goal) {
            *channel += (goal - *channel) * k;
        }
        // The bass: a low pass near 140 Hz, its level over the window.
        if samples.is_empty() {
            self.pulse *= (-dt * 6.0).exp();
            self.bass = 0.0;
            return;
        }
        let a = 1.0 - (-std::f32::consts::TAU * 140.0 / rate.max(1.0)).exp();
        let mut energy = 0.0;
        for sample in samples {
            self.low += a * (sample - self.low);
            energy += self.low * self.low;
        }
        let level = (energy / samples.len() as f32).sqrt();
        self.bass = level;
        // A kick is the bass jumping well over its recent average.
        self.average += (level - self.average) * (1.0 - (-dt * 1.5).exp());
        let over = (level / self.average.max(1e-4) - 1.15).max(0.0);
        let hit = (over * 1.6).min(1.0);
        self.pulse = (self.pulse * (-dt * 7.0).exp()).max(hit);
    }

    /// How loud the bass is lately, 0 to 1, slow and smooth: for things
    /// that should follow the music without flickering.
    pub fn energy(&self) -> f32 {
        (self.average * 4.0 * self.strength).clamp(0.0, 1.0)
    }

    /// The neon colour now.
    pub fn neon(&self) -> Color32 {
        let [r, g, b] = self.neon.map(|channel| (channel.clamp(0.0, 1.0) * 255.0) as u8);
        Color32::from_rgb(r, g, b)
    }

    /// The beat, 0 between kicks and near 1 on one.
    pub fn pulse(&self) -> f32 {
        (self.pulse * self.strength).clamp(0.0, 1.0)
    }

    /// Whether the colour came from the cover (rather than ViceTune pink).
    pub fn from_cover(&self) -> bool {
        self.target.is_some()
    }
}

/// The cover's most vivid colour, pushed to neon: full brightness, strong
/// saturation, the hue kept. Greys and browns give none.
fn neon_from(palette: &[[u8; 3]]) -> Option<[f32; 3]> {
    let best = palette
        .iter()
        .map(|&[r, g, b]| {
            let (h, s, v) = hsv([r, g, b]);
            (h, s, v, s * v.sqrt())
        })
        .max_by(|a, b| a.3.total_cmp(&b.3))?;
    let (h, s, _, vivid) = best;
    if vivid < 0.12 {
        return None;
    }
    Some(rgb(h, s.max(0.78), 1.0))
}

fn hsv([r, g, b]: [u8; 3]) -> (f32, f32, f32) {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let h = if delta == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    } / 6.0;
    let s = if max == 0.0 { 0.0 } else { delta / max };
    (h, s, max)
}

fn rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - f * s), v * (1.0 - (1.0 - f) * s));
    match i as i32 % 6 {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blue_cover_gives_a_neon_blue() {
        let neon = neon_from(&[[40, 40, 40], [20, 60, 140]]).unwrap();
        assert!(neon[2] > 0.99 && neon[0] < 0.3, "{neon:?}");
    }

    #[test]
    fn a_grey_cover_keeps_vicetune_pink() {
        assert_eq!(neon_from(&[[90, 90, 90], [30, 30, 30]]), None);
    }

    #[test]
    fn a_kick_pulses_and_fades() {
        let mut vibe = Vibe::default();
        let quiet: Vec<f32> = (0..1024).map(|n| (n as f32 * 0.3).sin() * 0.02).collect();
        for _ in 0..30 {
            vibe.step(None, &quiet, 44_100.0);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let kick: Vec<f32> = (0..1024).map(|n| (std::f32::consts::TAU * 55.0 * n as f32 / 44_100.0).sin() * 0.9).collect();
        vibe.step(None, &kick, 44_100.0);
        assert!(vibe.pulse() > 0.5, "{}", vibe.pulse());
        std::thread::sleep(std::time::Duration::from_millis(60));
        vibe.step(None, &[], 44_100.0);
        assert!(vibe.pulse() < 0.9);
    }
}
