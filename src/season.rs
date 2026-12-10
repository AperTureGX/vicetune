//! Seasonal looks: the ink and the scenes dress up for Christmas, New
//! Year's Eve (fireworks at midnight), Halloween and summer, by the
//! computer's own date and time.

use egui::{Color32, Painter, Rect, Stroke, pos2, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Season {
    Christmas,
    NewYear,
    Halloween,
    Summer,
}

impl Season {
    /// The season at a local date and time, if any.
    pub fn at(local: &jiff::civil::DateTime) -> Option<Self> {
        let (month, day, hour) = (local.month(), local.day(), local.hour());
        match (month, day) {
            (12, 31) if hour >= 20 => Some(Self::NewYear),
            (1, 1) if hour < 3 => Some(Self::NewYear),
            (12, 18..=27) => Some(Self::Christmas),
            (10, 24..=31) => Some(Self::Halloween),
            (6, 21..) | (7, _) | (8, _) => Some(Self::Summer),
            _ => None,
        }
    }

    pub fn now() -> Option<Self> {
        Self::at(&jiff::Zoned::now().datetime())
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Christmas => "Christmas",
            Self::NewYear => "New Year's Eve",
            Self::Halloween => "Halloween",
            Self::Summer => "Summer",
        }
    }

    /// The ink's colours for the season.
    pub fn ink(self) -> [[f32; 3]; 4] {
        match self {
            Self::Christmas => [[0.86, 0.12, 0.18], [0.08, 0.55, 0.28], [0.95, 0.78, 0.30], [0.75, 0.10, 0.20]],
            Self::NewYear => [[0.95, 0.80, 0.35], [0.45, 0.25, 0.90], [0.85, 0.85, 0.95], [0.20, 0.30, 0.90]],
            Self::Halloween => [[0.98, 0.45, 0.08], [0.45, 0.12, 0.65], [0.65, 0.90, 0.15], [0.80, 0.25, 0.05]],
            Self::Summer => [[0.98, 0.55, 0.25], [0.10, 0.75, 0.80], [0.98, 0.85, 0.30], [0.95, 0.30, 0.45]],
        }
    }
}

fn hash(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9e37_79b9) ^ 0x85eb_ca6b;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    (x & 0xffff) as f32 / 65_535.0
}

/// Draws the season over the background: snow for Christmas, fireworks on
/// New Year's Eve (most of all around midnight), embers at Halloween.
/// Returns whether it moves, so frames keep coming.
pub fn overlay(painter: &Painter, rect: Rect, season: Season, time: f32, minutes_to_midnight: f32) -> bool {
    match season {
        Season::Christmas => {
            let count = (rect.width() * rect.height() / 9_000.0).clamp(40.0, 260.0) as u32;
            for i in 0..count {
                let speed = 0.02 + 0.03 * hash(i * 3 + 1);
                let y = (hash(i * 3 + 2) + time * speed).fract();
                let sway = (time * 0.7 + i as f32).sin() * 0.012;
                let x = (hash(i * 3 + 3) + sway).rem_euclid(1.0);
                let r = 1.0 + 2.2 * hash(i * 7);
                painter.circle_filled(
                    pos2(rect.left() + x * rect.width(), rect.top() + y * rect.height()),
                    r,
                    Color32::from_white_alpha((70.0 + 90.0 * hash(i * 5)) as u8),
                );
            }
            true
        }
        Season::NewYear => {
            // A burst every so often, many at once around midnight.
            let busy = if minutes_to_midnight.abs() < 10.0 { 6 } else { 2 };
            let period = 2.6;
            for slot in 0..busy {
                let shift = slot as f32 * period / busy as f32;
                let cycle = ((time + shift) / period).floor();
                let age = (time + shift) / period - cycle;
                let seed = cycle as u32 * 31 + slot * 7;
                let centre = pos2(
                    rect.left() + rect.width() * (0.15 + 0.7 * hash(seed)),
                    rect.top() + rect.height() * (0.12 + 0.35 * hash(seed + 1)),
                );
                let hue = hash(seed + 2);
                let colour = egui::ecolor::Hsva::new(hue, 0.7, 1.0, 1.0);
                let colour: Color32 = colour.into();
                let radius = rect.height() * (0.10 + 0.08 * hash(seed + 3)) * (1.0 - (1.0 - age).powi(3));
                let fade = (1.0 - age).powf(1.5);
                let sparks = 28;
                for spark in 0..sparks {
                    let angle = std::f32::consts::TAU * spark as f32 / sparks as f32 + hash(seed + spark);
                    let fall = vec2(0.0, age * age * rect.height() * 0.05);
                    let at = centre + vec2(angle.cos(), angle.sin()) * radius + fall;
                    let tail = centre + vec2(angle.cos(), angle.sin()) * radius * 0.82 + fall;
                    painter.line_segment([tail, at], Stroke::new(1.6, colour.gamma_multiply(fade)));
                }
            }
            true
        }
        Season::Halloween => {
            for i in 0..50u32 {
                let speed = 0.015 + 0.02 * hash(i + 9);
                let y = 1.0 - (hash(i + 3) + time * speed).fract();
                let x = (hash(i + 5) + (time * 0.4 + i as f32).sin() * 0.01).rem_euclid(1.0);
                let glow = 0.5 + 0.5 * (time * 3.0 + i as f32).sin();
                painter.circle_filled(
                    pos2(rect.left() + x * rect.width(), rect.top() + y * rect.height()),
                    1.5 + glow,
                    Color32::from_rgba_unmultiplied(255, 140, 40, (60.0 + 120.0 * glow) as u8),
                );
            }
            true
        }
        Season::Summer => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Option<Season> {
        Season::at(&text.parse().unwrap())
    }

    #[test]
    fn the_calendar() {
        assert_eq!(at("2026-12-24T18:00"), Some(Season::Christmas));
        assert_eq!(at("2026-12-31T23:30"), Some(Season::NewYear));
        assert_eq!(at("2027-01-01T00:30"), Some(Season::NewYear));
        assert_eq!(at("2027-01-01T12:00"), None);
        assert_eq!(at("2026-10-31T21:00"), Some(Season::Halloween));
        assert_eq!(at("2026-07-14T12:00"), Some(Season::Summer));
        assert_eq!(at("2026-12-10T12:00"), None);
    }
}
