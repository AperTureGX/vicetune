//! Sound effects, each optional: a soft click on the player's buttons, a
//! tape rewind when skipping back, and vinyl crackle under old songs. They
//! are made here, not recorded, and mixed into what plays.

use std::f32::consts::TAU;

/// A small random number generator, so the noise is the same each run.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// Spreads a mono clip over `channels`.
fn spread(mono: &[f32], channels: u16) -> Vec<f32> {
    mono.iter()
        .flat_map(|sample| std::iter::repeat_n(*sample, channels.max(1) as usize))
        .collect()
}

/// A short, soft click: a burst of filtered noise with a quick tick.
pub fn click(rate: u32, channels: u16) -> Vec<f32> {
    let length = (rate as f32 * 0.025) as usize;
    let mut noise = Noise(0x9e37_79b9);
    let mut low = 0.0;
    let mono: Vec<f32> = (0..length)
        .map(|n| {
            let t = n as f32 / rate as f32;
            let envelope = (-t * 260.0).exp();
            low += 0.35 * (noise.next() - low);
            (low * 0.5 + (TAU * 2_400.0 * t).sin() * 0.25) * envelope * 0.35
        })
        .collect();
    spread(&mono, channels)
}

/// A tape rewinding: a whirr that rises in pitch and stops with a clunk.
pub fn rewind(rate: u32, channels: u16) -> Vec<f32> {
    let seconds = 0.5;
    let length = (rate as f32 * seconds) as usize;
    let mut noise = Noise(0x1234_5678);
    let mut phase = 0.0f32;
    let mono: Vec<f32> = (0..length)
        .map(|n| {
            let t = n as f32 / rate as f32;
            let progress = t / seconds;
            let pitch = 180.0 + 1_400.0 * progress * progress;
            phase = (phase + pitch / rate as f32).fract();
            let whirr = (phase * 2.0 - 1.0) * 0.12 + noise.next() * 0.05;
            let fade = (progress * 12.0).min(1.0) * (1.0 - progress).powf(0.3);
            let clunk = if progress > 0.94 { noise.next() * (1.0 - progress) * 4.0 } else { 0.0 };
            (whirr * fade + clunk) * 0.6
        })
        .collect();
    spread(&mono, channels)
}

/// Vinyl crackle: soft hiss with pops and the odd scratch, `seconds` long.
pub fn crackle(rate: u32, channels: u16, seconds: f32) -> Vec<f32> {
    let length = (rate as f32 * seconds) as usize;
    let mut noise = Noise(0xdead_beef);
    let mut hiss_low = 0.0;
    let mut pop = 0.0f32;
    let mono: Vec<f32> = (0..length)
        .map(|_| {
            hiss_low += 0.08 * (noise.next() - hiss_low);
            let roll = noise.next();
            if roll > 0.9993 {
                pop = noise.next().signum() * (0.25 + 0.5 * noise.next().abs());
            }
            let sample = hiss_low * 0.02 + pop;
            pop *= 0.82;
            sample * 0.5
        })
        .collect();
    spread(&mono, channels)
}

/// Whether a song from this release date sounds like it came off vinyl:
/// released before 1985.
pub fn from_vinyl_days(release_date: &str) -> bool {
    release_date
        .get(..4)
        .and_then(|year| year.parse::<u32>().ok())
        .is_some_and(|year| year < 1985)
}

/// Plays a click, if the effects mixer is running.
pub fn play_click() {
    if let Some((rate, channels)) = crate::sink::effects_format() {
        crate::sink::play_clip(click(rate, channels));
    }
}

/// Plays a tape rewind.
pub fn play_rewind() {
    if let Some((rate, channels)) = crate::sink::effects_format() {
        crate::sink::play_clip(rewind(rate, channels));
    }
}

/// Plays `seconds` of crackle.
pub fn play_crackle(seconds: f32) {
    if let Some((rate, channels)) = crate::sink::effects_format() {
        crate::sink::play_clip(crackle(rate, channels, seconds));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clips_are_quiet_and_the_right_length() {
        for clip in [click(48_000, 2), rewind(48_000, 2), crackle(48_000, 2, 1.0)] {
            assert!(!clip.is_empty());
            assert!(clip.iter().all(|sample| sample.abs() <= 1.0));
        }
        assert_eq!(crackle(48_000, 2, 1.0).len(), 96_000);
    }

    #[test]
    fn old_records() {
        assert!(from_vinyl_days("1977-05-01"));
        assert!(from_vinyl_days("1969"));
        assert!(!from_vinyl_days("2011-08-12"));
        assert!(!from_vinyl_days(""));
    }
}
