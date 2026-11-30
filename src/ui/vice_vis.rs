//! ViceTune's neon scenes for the player bar's visualizer: Vice Sunset,
//! Neon Skyline, Ocean Drive and Neon Signs, all in one sunset palette of
//! hot pink, orange, gold, cyan and violet.
//!
//! Like the spectrum and the waveform, each scene reads the bar's analyser
//! (the post-equalizer, pre-volume sound of this computer), so the music
//! drives it and the volume never does. Without sound the scene rests where
//! it is: still there, just not moving.

use egui::epaint::Mesh;
use egui::{Color32, Id, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

const PINK: Color32 = Color32::from_rgb(255, 46, 136);
const HOT_PINK: Color32 = Color32::from_rgb(255, 92, 170);
const ORANGE: Color32 = Color32::from_rgb(255, 122, 58);
const GOLD: Color32 = Color32::from_rgb(255, 205, 96);
const CYAN: Color32 = Color32::from_rgb(45, 226, 230);
const VIOLET: Color32 = Color32::from_rgb(138, 92, 255);
const NIGHT: Color32 = Color32::from_rgb(26, 8, 52);
const DUSK: Color32 = Color32::from_rgb(70, 16, 92);
const INK: Color32 = Color32::from_rgb(14, 5, 26);

/// What a scene moves with this frame.
pub struct Audio<'a> {
    /// Spectrum bands from bass to treble, 0 to 1.
    pub levels: &'a [f32],
    /// Where each band's peak hangs, 0 to 1.
    pub peaks: &'a [f32],
    /// The waveform, -1 to 1 (empty when a scene does not use it).
    pub wave: &'a [f32],
    /// Seconds, for gentle idle motion.
    pub time: f32,
    /// How far the scene has travelled: it runs faster with louder music
    /// and stands still in silence.
    pub travel: f32,
    pub bass: f32,
    pub energy: f32,
}

impl<'a> Audio<'a> {
    pub fn new(ctx: &egui::Context, levels: &'a [f32], peaks: &'a [f32], wave: &'a [f32], sounding: bool) -> Self {
        let time = ctx.input(|input| input.time) as f32;
        let bass = average(levels, 0.0, 0.12);
        let energy = average(levels, 0.0, 1.0);
        // Travel accumulates frame to frame, so a louder song speeds the
        // scene up without making it jump.
        let id = Id::new("vicetune-vice-vis-travel");
        let travel = ctx.data_mut(|data| {
            let (travel, last) = data.get_temp::<(f32, f32)>(id).unwrap_or((0.0, time));
            let dt = (time - last).clamp(0.0, 0.1);
            let speed = if sounding { 0.18 + energy * 1.4 + bass * 0.8 } else { 0.0 };
            let travel = (travel + dt * speed).rem_euclid(1000.0);
            data.insert_temp(id, (travel, time));
            travel
        });
        Self {
            levels,
            peaks,
            wave,
            time,
            travel,
            bass,
            energy,
        }
    }

    /// The level of the band under `t` (0 at the bass end, 1 at the treble).
    fn level_at(&self, t: f32) -> f32 {
        if self.levels.is_empty() {
            return 0.0;
        }
        let index = (t.clamp(0.0, 1.0) * (self.levels.len() - 1) as f32).round() as usize;
        self.levels[index]
    }
}

fn average(levels: &[f32], from: f32, to: f32) -> f32 {
    if levels.is_empty() {
        return 0.0;
    }
    let len = levels.len() as f32;
    let start = (from * len) as usize;
    let end = ((to * len) as usize).max(start + 1).min(levels.len());
    levels[start..end].iter().sum::<f32>() / (end - start) as f32
}

/// `colour` at `alpha` (0 to 1), scaled by the scene's strength.
fn fade(colour: Color32, alpha: f32) -> Color32 {
    let [r, g, b, _] = colour.to_array();
    Color32::from_rgba_unmultiplied(r, g, b, (alpha.clamp(0.0, 1.0) * 255.0) as u8)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()))
}

/// The sunset palette across `t`: pink, orange, gold, cyan, violet.
fn neon(t: f32) -> Color32 {
    const STOPS: [Color32; 5] = [PINK, ORANGE, GOLD, CYAN, VIOLET];
    let t = t.clamp(0.0, 1.0) * (STOPS.len() - 1) as f32;
    let index = (t.floor() as usize).min(STOPS.len() - 2);
    mix(STOPS[index], STOPS[index + 1], t - index as f32)
}

/// A rectangle shaded from `top` to `bottom`.
fn shaded(mesh: &mut Mesh, rect: Rect, top: Color32, bottom: Color32) {
    let base = mesh.vertices.len() as u32;
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(base, base + 1, base + 2);
    mesh.add_triangle(base, base + 2, base + 3);
}

/// A small stable pseudo-random number in 0..1 for `seed`.
fn hash(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x & 0xFFFF) as f32 / 65535.0
}

/// A neon line: a wide faint glow under a bright core.
fn neon_line(painter: &Painter, points: Vec<Pos2>, colour: Color32, width: f32, alpha: f32) {
    for (scale, layer) in [(5.0, 0.10), (2.4, 0.22), (1.0, 1.0)] {
        painter.add(Shape::line(points.clone(), Stroke::new(width * scale, fade(colour, alpha * layer))));
    }
}

// ---------------------------------------------------------------- Vice Sunset

/// A striped sun over a neon grid running to the horizon, between palms.
pub fn sunset(painter: &Painter, rect: Rect, audio: &Audio, strength: f32) {
    let s = strength;
    let horizon = rect.top() + rect.height() * 0.6;
    let mut mesh = Mesh::default();
    // Sky: night overhead to a hot glow on the horizon.
    let sky_mid = rect.top() + rect.height() * 0.32;
    shaded(&mut mesh, Rect::from_x_y_ranges(rect.x_range(), rect.top()..=sky_mid), fade(NIGHT, 0.30 * s), fade(DUSK, 0.28 * s));
    shaded(&mut mesh, Rect::from_x_y_ranges(rect.x_range(), sky_mid..=horizon), fade(DUSK, 0.28 * s), fade(PINK, 0.26 * s));
    // Ground: dark violet, darker towards us.
    shaded(&mut mesh, Rect::from_x_y_ranges(rect.x_range(), horizon..=rect.bottom()), fade(DUSK, 0.40 * s), fade(INK, 0.45 * s));

    // The sun, sliced by bands that drift down; it swells with the bass.
    let cx = rect.center().x;
    let radius = rect.height() * (0.52 + audio.bass * 0.14);
    let top = horizon - radius;
    let rows = (horizon - top).ceil().max(1.0) as usize;
    for row in 0..rows {
        let y = top + row as f32;
        let dy = horizon - y;
        let half = (radius * radius - (radius - (y - top)).powi(2)).max(0.0).sqrt();
        if half < 0.5 {
            continue;
        }
        let depth = 1.0 - dy / radius; // 0 at the top of the sun, 1 at the horizon
        // The slices: gaps that widen towards the horizon.
        if depth > 0.42 {
            let period = 7.0;
            let gap = (depth - 0.42) / 0.58 * period * 0.62;
            let phase = (y - horizon + audio.travel * 14.0).rem_euclid(period);
            if phase < gap {
                continue;
            }
        }
        let colour = mix(GOLD, PINK, depth.powf(0.9));
        shaded(&mut mesh, Rect::from_x_y_ranges(cx - half..=cx + half, y..=y + 1.0), fade(colour, 0.50 * s), fade(colour, 0.50 * s));
    }
    painter.add(Shape::mesh(mesh));
    // The sun's haze
    for (scale, alpha) in [(1.9, 0.05), (1.45, 0.07), (1.15, 0.08)] {
        painter.circle_filled(pos2(cx, horizon), radius * scale, fade(HOT_PINK, alpha * s * (0.7 + audio.bass * 0.6)));
    }
    // Hide the haze below the horizon behind the ground again.
    painter.rect_filled(Rect::from_x_y_ranges(rect.x_range(), horizon..=rect.bottom()), 0.0, fade(INK, 0.25 * s));

    // The grid: lines rushing towards us, and rays from the vanishing point.
    let depth = rect.bottom() - horizon;
    let lines = 9;
    for line in 0..lines {
        let t = ((line as f32 + audio.travel * 3.0) / lines as f32).rem_euclid(1.0);
        let y = horizon + depth * t.powf(2.2);
        let alpha = (0.12 + 0.5 * t) * (0.7 + audio.energy * 0.6);
        painter.hline(rect.x_range(), y, Stroke::new(1.0 + t, fade(CYAN, alpha * s)));
    }
    let rays = 26;
    for ray in -rays..=rays {
        let spread = ray as f32 / rays as f32;
        let bottom_x = cx + spread * rect.width() * 1.4;
        let top_x = cx + spread * rect.width() * 0.08;
        painter.line_segment([pos2(top_x, horizon), pos2(bottom_x, rect.bottom())], Stroke::new(1.0, fade(CYAN, 0.30 * s)));
    }
    painter.hline(rect.x_range(), horizon, Stroke::new(1.5, fade(HOT_PINK, 0.65 * s)));

    // Palms at either end, swaying with the bass.
    let sway = (audio.time * 1.1).sin() * 0.05 + audio.bass * 0.12;
    palm(painter, pos2(rect.left() + rect.width() * 0.05, rect.bottom()), rect.height() * 0.95, sway, s);
    palm(painter, pos2(rect.left() + rect.width() * 0.13, rect.bottom()), rect.height() * 0.7, sway * 0.8, s);
    palm(painter, pos2(rect.right() - rect.width() * 0.06, rect.bottom()), rect.height() * 1.0, -sway, s);
    palm(painter, pos2(rect.right() - rect.width() * 0.15, rect.bottom()), rect.height() * 0.65, -sway * 0.8, s);
}

/// A palm silhouette: a leaning trunk and drooping fronds.
fn palm(painter: &Painter, foot: Pos2, height: f32, sway: f32, s: f32) {
    let colour = fade(INK, 0.92 * s.min(1.0));
    let lean = if sway >= 0.0 { 1.0 } else { -1.0 };
    let crown = foot + vec2(lean * height * 0.16 + sway * height * 0.3, -height);
    let segments = 10;
    let trunk: Vec<Pos2> = (0..=segments)
        .map(|i| {
            let t = i as f32 / segments as f32;
            let bow = (t * std::f32::consts::PI).sin() * height * 0.05 * lean;
            foot + (crown - foot) * t + vec2(bow, 0.0)
        })
        .collect();
    for pair in trunk.windows(2) {
        let t = (pair[0].y - foot.y).abs() / height;
        painter.line_segment([pair[0], pair[1]], Stroke::new(height * (0.055 - t * 0.025), colour));
    }
    // Fronds fan out from the crown and droop at the tips.
    let fronds = [-2.6, -2.15, -1.7, -1.35, -0.95, -0.5, -0.1];
    for (index, base) in fronds.iter().enumerate() {
        let angle = base + sway * 1.6 + (index as f32 * 1.7 + sway * 10.0).sin() * 0.03;
        let length = height * (0.42 + 0.08 * ((index % 3) as f32));
        let dir = vec2(angle.cos(), angle.sin());
        let points: Vec<Pos2> = (0..=8)
            .map(|i| {
                let t = i as f32 / 8.0;
                crown + dir * length * t + vec2(0.0, length * 0.55 * t * t)
            })
            .collect();
        for (i, pair) in points.windows(2).enumerate() {
            let width = height * 0.05 * (1.0 - i as f32 / 8.0) + 0.8;
            painter.line_segment([pair[0], pair[1]], Stroke::new(width, colour));
        }
    }
    painter.circle_filled(crown, height * 0.035, colour);
}

// ---------------------------------------------------------------- Neon Skyline

/// A night skyline whose towers rise with the music, windows lighting up
/// with the loudness, mirrored in rippling water.
pub fn skyline(painter: &Painter, rect: Rect, audio: &Audio, strength: f32) {
    let s = strength;
    let waterline = rect.top() + rect.height() * 0.74;
    let mut mesh = Mesh::default();
    shaded(&mut mesh, Rect::from_x_y_ranges(rect.x_range(), rect.top()..=waterline), fade(NIGHT, 0.32 * s), fade(VIOLET, 0.22 * s));
    shaded(&mut mesh, Rect::from_x_y_ranges(rect.x_range(), waterline..=rect.bottom()), fade(DUSK, 0.30 * s), fade(INK, 0.42 * s));

    // Towers: stable widths and heights per position, lifted by their band.
    let sky = waterline - rect.top();
    let mut towers = Vec::new();
    let mut x = rect.left() - 6.0;
    let mut index = 0u32;
    while x < rect.right() {
        let width = 16.0 + hash(index * 3 + 1) * 26.0;
        let base = 0.22 + hash(index * 3 + 2) * 0.42;
        let t = ((x + width / 2.0 - rect.left()) / rect.width()).clamp(0.0, 1.0);
        let lift = audio.level_at(t);
        let height = (sky * (base + lift * 0.45)).min(sky - 2.0);
        towers.push((x, width, height, index, t, lift));
        x += width + 2.0 + hash(index * 3 + 3) * 4.0;
        index += 1;
    }
    for &(x, width, height, index, t, lift) in &towers {
        let body = Rect::from_min_max(pos2(x, waterline - height), pos2(x + width, waterline));
        shaded(&mut mesh, body, fade(INK, 0.88 * s.min(1.0)), fade(Color32::from_rgb(22, 10, 40), 0.88 * s.min(1.0)));
        // Reflection
        let mirrored = Rect::from_min_max(pos2(x, waterline), pos2(x + width, waterline + height * 0.55));
        shaded(&mut mesh, mirrored, fade(neon(t), 0.10 * s), fade(neon(t), 0.0));
        // Windows: more of them lit as the music gets louder; a few
        // change every half second.
        let flicker = (audio.time * 2.0) as u32;
        let threshold = 0.82 - lift * 0.55;
        let mut wy = waterline - height + 4.0;
        let mut row = 0u32;
        while wy < waterline - 3.0 {
            let mut wx = x + 3.0;
            let mut column = 0u32;
            while wx + 2.0 < x + width - 2.0 {
                let seed = index * 7919 + row * 131 + column * 17 + if hash(index + row) > 0.8 { flicker } else { 0 };
                if hash(seed) > threshold {
                    let warm = if hash(seed + 5) > 0.5 { GOLD } else { HOT_PINK };
                    let lit = Rect::from_min_size(pos2(wx, wy), vec2(2.0, 2.0));
                    shaded(&mut mesh, lit, fade(warm, 0.55 * s), fade(warm, 0.55 * s));
                }
                wx += 5.0;
                column += 1;
            }
            wy += 5.0;
            row += 1;
        }
    }
    painter.add(Shape::mesh(mesh));
    // Neon trim along the roofs, brighter with each tower's band.
    for &(x, width, height, _, t, lift) in &towers {
        let y = waterline - height;
        let colour = neon(t);
        painter.line_segment([pos2(x, y), pos2(x + width, y)], Stroke::new(3.5, fade(colour, (0.10 + lift * 0.25) * s)));
        painter.line_segment([pos2(x, y), pos2(x + width, y)], Stroke::new(1.2, fade(colour, (0.45 + lift * 0.55) * s)));
    }
    // Ripples on the water
    for line in 0..5 {
        let y = waterline + 3.0 + line as f32 * (rect.bottom() - waterline) / 5.0;
        let offset = (audio.time * 1.6 + line as f32).sin() * 12.0;
        let mut dash = rect.left() + offset - 40.0;
        while dash < rect.right() {
            let length = 10.0 + hash(line * 97 + dash as u32) * 26.0;
            painter.line_segment([pos2(dash, y), pos2(dash + length, y)], Stroke::new(1.0, fade(CYAN, 0.16 * s)));
            dash += length + 18.0;
        }
    }
    painter.hline(rect.x_range(), waterline, Stroke::new(1.0, fade(HOT_PINK, 0.5 * s)));
}

// ---------------------------------------------------------------- Ocean Drive

/// A sun setting into the sea, with neon waves traced by the music's own
/// waveform and sparkles on the crests.
pub fn ocean(painter: &Painter, rect: Rect, audio: &Audio, strength: f32) {
    let s = strength;
    let horizon = rect.top() + rect.height() * 0.42;
    let mut mesh = Mesh::default();
    shaded(&mut mesh, Rect::from_x_y_ranges(rect.x_range(), rect.top()..=horizon), fade(VIOLET, 0.24 * s), fade(ORANGE, 0.30 * s));
    shaded(&mut mesh, Rect::from_x_y_ranges(rect.x_range(), horizon..=rect.bottom()), fade(Color32::from_rgb(20, 40, 110), 0.36 * s), fade(INK, 0.45 * s));
    painter.add(Shape::mesh(mesh));
    // The setting sun, two thirds of the way along, and its path on the sea.
    let sun_x = rect.left() + rect.width() * 0.68;
    let radius = rect.height() * (0.24 + audio.bass * 0.06);
    for (scale, alpha) in [(2.6, 0.05), (1.7, 0.08), (1.0, 0.45)] {
        painter.circle_filled(pos2(sun_x, horizon), radius * scale, fade(GOLD, alpha * s));
    }
    painter.rect_filled(Rect::from_x_y_ranges(rect.x_range(), horizon..=rect.bottom()), 0.0, fade(Color32::from_rgb(20, 40, 110), 0.22 * s));
    for streak in 0..7 {
        let y = horizon + 3.0 + streak as f32 * (rect.bottom() - horizon) / 7.0;
        let half = radius * (1.1 - streak as f32 * 0.09) * (0.8 + (audio.time * 2.0 + streak as f32).sin() * 0.2);
        painter.line_segment([pos2(sun_x - half, y), pos2(sun_x + half, y)], Stroke::new(1.6, fade(GOLD, 0.35 * s)));
    }
    painter.hline(rect.x_range(), horizon, Stroke::new(1.2, fade(HOT_PINK, 0.6 * s)));

    // Three waves, each a neon line shaped by the waveform and a slow swell.
    let points = 160;
    let layers = [(0.30, CYAN, 1.0), (0.55, PINK, 0.8), (0.80, VIOLET, 0.6)];
    for (layer, (depth, colour, scale)) in layers.into_iter().enumerate() {
        let base = horizon + (rect.bottom() - horizon) * depth;
        let swell_height = (rect.bottom() - horizon) * 0.12;
        let line: Vec<Pos2> = (0..=points)
            .map(|i| {
                let t = i as f32 / points as f32;
                let x = rect.left() + t * rect.width();
                let sample = if audio.wave.is_empty() {
                    0.0
                } else {
                    let at = ((t * (audio.wave.len() - 1) as f32) as usize + layer * 17) % audio.wave.len();
                    audio.wave[at]
                };
                let swell = (t * 9.0 + audio.travel * 6.0 + layer as f32).sin() * swell_height;
                pos2(x, base + swell + sample * swell_height * 2.6 * scale)
            })
            .collect();
        // Sparkles where the crest is highest.
        for (i, point) in line.iter().enumerate().step_by(7) {
            let twinkle = hash(i as u32 * 31 + layer as u32 + (audio.time * 6.0) as u32);
            if twinkle > 0.86 - audio.energy * 0.3 {
                painter.circle_filled(*point - vec2(0.0, 2.5), 1.2, fade(Color32::WHITE, 0.6 * s * twinkle));
            }
        }
        neon_line(painter, line, colour, 1.3, 0.75 * s * (0.6 + audio.energy * 0.6));
    }
}

// ---------------------------------------------------------------- Neon Signs

/// The spectrum as neon tubes, swept through the sunset palette, with
/// their reflection on a wet street below.
pub fn signs(painter: &Painter, rect: Rect, audio: &Audio, strength: f32) {
    let s = strength;
    let street = rect.top() + rect.height() * 0.8;
    let mut mesh = Mesh::default();
    shaded(&mut mesh, Rect::from_x_y_ranges(rect.x_range(), rect.top()..=street), fade(INK, 0.20 * s), fade(NIGHT, 0.32 * s));
    shaded(&mut mesh, Rect::from_x_y_ranges(rect.x_range(), street..=rect.bottom()), fade(NIGHT, 0.38 * s), fade(INK, 0.45 * s));
    painter.add(Shape::mesh(mesh));

    let tubes = 36usize;
    let gap = 5.0;
    let width = ((rect.width() - gap * (tubes as f32 + 1.0)) / tubes as f32).max(2.0);
    let reach = street - rect.top() - 6.0;
    for tube in 0..tubes {
        let from = tube as f32 / tubes as f32;
        let to = (tube + 1) as f32 / tubes as f32;
        let level = average(audio.levels, from, to);
        let peak = average(audio.peaks, from, to);
        let colour = neon(from);
        let left = rect.left() + gap + tube as f32 * (width + gap);
        let height = (level * reach).max(3.0);
        let bar = Rect::from_min_max(pos2(left, street - height), pos2(left + width, street));
        let radius = (width / 2.0).min(4.0);
        // A tube: faint inside, glowing outline, bright core line.
        painter.rect_filled(bar, radius, fade(colour, 0.07 * s));
        painter.rect_stroke(bar.expand(2.0), radius + 2.0, Stroke::new(4.0, fade(colour, 0.10 * s)), egui::StrokeKind::Middle);
        painter.rect_stroke(bar, radius, Stroke::new(1.4, fade(colour, (0.55 + level * 0.45) * s)), egui::StrokeKind::Middle);
        // Its reflection, broken by the wet street.
        let echo = (height * 0.45).min(rect.bottom() - street - 1.0);
        let mut y = street + 2.0;
        while y < street + echo {
            painter.line_segment([pos2(left, y), pos2(left + width, y)], Stroke::new(1.0, fade(colour, 0.18 * s * (1.0 - (y - street) / echo.max(1.0)))));
            y += 3.0;
        }
        // The peak: a small sign hanging above.
        let cap = peak * reach;
        if cap > 4.0 {
            let y = street - cap - 4.0;
            painter.line_segment([pos2(left + 1.0, y), pos2(left + width - 1.0, y)], Stroke::new(2.0, fade(mix(colour, Color32::WHITE, 0.4), 0.85 * s)));
        }
    }
    painter.hline(rect.x_range(), street, Stroke::new(1.0, fade(HOT_PINK, 0.35 * s)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_runs_from_pink_to_violet() {
        assert_eq!(neon(0.0), PINK);
        assert_eq!(neon(1.0), VIOLET);
    }

    #[test]
    fn hash_is_stable_and_in_range() {
        for seed in 0..1000 {
            let value = hash(seed);
            assert!((0.0..=1.0).contains(&value));
            assert_eq!(value, hash(seed));
        }
    }

    #[test]
    fn average_reads_the_asked_range() {
        let levels = [1.0, 1.0, 0.0, 0.0];
        assert_eq!(average(&levels, 0.0, 0.5), 1.0);
        assert_eq!(average(&levels, 0.5, 1.0), 0.0);
        assert_eq!(average(&[], 0.0, 1.0), 0.0);
    }
}
