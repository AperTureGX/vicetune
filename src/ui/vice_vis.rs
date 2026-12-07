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

/// A soft round glow: `inner` at the centre fading through `mid` to nothing
/// at the edge of an ellipse of radii `rx` and `ry`.
fn radial(painter: &Painter, center: Pos2, rx: f32, ry: f32, inner: Color32, mid: Color32) {
    let mut mesh = Mesh::default();
    let steps = 48u32;
    mesh.colored_vertex(center, inner);
    for step in 0..steps {
        let a = step as f32 / steps as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(center + vec2(a.cos() * rx * 0.45, a.sin() * ry * 0.45), mid);
    }
    for step in 0..steps {
        let a = step as f32 / steps as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(center + vec2(a.cos() * rx, a.sin() * ry), Color32::TRANSPARENT);
    }
    for step in 0..steps {
        let next = (step + 1) % steps;
        mesh.add_triangle(0, 1 + step, 1 + next);
        let (a, b) = (1 + step, 1 + next);
        let (c, d) = (1 + steps + step, 1 + steps + next);
        mesh.add_triangle(a, c, d);
        mesh.add_triangle(a, d, b);
    }
    painter.add(Shape::mesh(mesh));
}

/// A vertical run of colour stops (`(position from 0 to 1, colour)`).
fn stops(mesh: &mut Mesh, rect: Rect, stops: &[(f32, Color32)]) {
    for pair in stops.windows(2) {
        let (t0, c0) = pair[0];
        let (t1, c1) = pair[1];
        let y0 = rect.top() + rect.height() * t0;
        let y1 = rect.top() + rect.height() * t1;
        shaded(mesh, Rect::from_x_y_ranges(rect.x_range(), y0..=y1), c0, c1);
    }
}

/// A golden-hour beach: a sky running from indigo to gold, lit clouds, the
/// sun sinking into the sea with its glitter path on the water, a far-off
/// skyline, and palm silhouettes. The sun's glow breathes with the bass,
/// the glitter on the water follows the spectrum, and the palms sway.
pub fn sunset(painter: &Painter, rect: Rect, audio: &Audio, strength: f32) {
    let s = strength;
    let h = rect.height();
    let horizon = rect.top() + h * 0.62;
    let sun_x = rect.left() + rect.width() * 0.62;
    let sky_rect = Rect::from_x_y_ranges(rect.x_range(), rect.top()..=horizon);
    let sea_rect = Rect::from_x_y_ranges(rect.x_range(), horizon..=rect.bottom());

    // The sky, in the colours of the last minutes of daylight.
    let mut mesh = Mesh::default();
    stops(
        &mut mesh,
        sky_rect,
        &[
            (0.0, fade(Color32::from_rgb(22, 14, 58), 0.55 * s)),
            (0.35, fade(Color32::from_rgb(78, 34, 110), 0.50 * s)),
            (0.62, fade(Color32::from_rgb(176, 58, 122), 0.48 * s)),
            (0.84, fade(Color32::from_rgb(240, 106, 74), 0.46 * s)),
            (1.0, fade(Color32::from_rgb(255, 178, 92), 0.50 * s)),
        ],
    );
    // The sea, reflecting the sky but darker, deepening towards us.
    stops(
        &mut mesh,
        sea_rect,
        &[
            (0.0, fade(Color32::from_rgb(150, 62, 96), 0.50 * s)),
            (0.25, fade(Color32::from_rgb(70, 30, 86), 0.52 * s)),
            (1.0, fade(Color32::from_rgb(12, 8, 30), 0.62 * s)),
        ],
    );
    painter.add(Shape::mesh(mesh));

    // The sun's glow over the sky, swelling a little with the bass.
    let breath = 1.0 + audio.bass * 0.35;
    radial(painter, pos2(sun_x, horizon), h * 2.4 * breath, h * 0.95 * breath, fade(Color32::from_rgb(255, 150, 80), 0.30 * s), fade(Color32::from_rgb(255, 110, 90), 0.12 * s));
    radial(painter, pos2(sun_x, horizon), h * 0.75 * breath, h * 0.55 * breath, fade(Color32::from_rgb(255, 214, 140), 0.45 * s), fade(Color32::from_rgb(255, 160, 90), 0.22 * s));

    // Clouds: long thin streaks, lit from below, drifting slowly.
    let drift = audio.time * 3.0;
    for cloud in 0..7u32 {
        let y = rect.top() + h * (0.12 + hash(cloud * 11) * 0.38);
        let length = rect.width() * (0.10 + hash(cloud * 13) * 0.16);
        let x = rect.left() + ((hash(cloud * 17) * rect.width() * 1.3 + drift * (0.5 + hash(cloud) * 0.8)) % (rect.width() * 1.3)) - rect.width() * 0.15;
        let near = 1.0 - ((x - sun_x).abs() / rect.width()).min(1.0);
        let lit = mix(Color32::from_rgb(150, 70, 140), Color32::from_rgb(255, 170, 120), near);
        radial(painter, pos2(x, y), length, h * (0.035 + hash(cloud * 19) * 0.03), fade(lit, 0.38 * s), fade(lit, 0.20 * s));
        radial(painter, pos2(x + length * 0.2, y - h * 0.02), length * 0.6, h * 0.025, fade(Color32::from_rgb(60, 30, 80), 0.20 * s), fade(Color32::from_rgb(60, 30, 80), 0.08 * s));
    }

    // The sun itself, half set: a bright core with a warm rim.
    let radius = h * 0.2;
    let mut disk = Mesh::default();
    let steps = 40;
    disk.colored_vertex(pos2(sun_x, horizon - radius * 0.2), fade(Color32::from_rgb(255, 246, 214), 0.90 * s.min(1.1)));
    for step in 0..=steps {
        let a = std::f32::consts::PI + step as f32 / steps as f32 * std::f32::consts::PI;
        disk.colored_vertex(pos2(sun_x + a.cos() * radius, horizon + a.sin() * radius), fade(Color32::from_rgb(255, 150, 70), 0.85 * s.min(1.1)));
    }
    for step in 0..steps as u32 {
        disk.add_triangle(0, 1 + step, 2 + step);
    }
    painter.add(Shape::mesh(disk));

    // A far-off skyline on the horizon, its windows twinkling.
    let city_left = rect.left() + rect.width() * 0.2;
    let city_right = rect.left() + rect.width() * 0.46;
    let mut x = city_left;
    let mut index = 0u32;
    let mut city = Mesh::default();
    let skyline = fade(Color32::from_rgb(38, 18, 54), 0.85 * s.min(1.1));
    while x < city_right {
        let width = 4.0 + hash(index * 5 + 1) * 9.0;
        let height = h * (0.04 + hash(index * 5 + 2) * 0.14 * (1.0 - ((x - (city_left + city_right) / 2.0).abs() / (city_right - city_left))));
        shaded(&mut city, Rect::from_min_max(pos2(x, horizon - height), pos2(x + width, horizon)), skyline, skyline);
        // Some towers step in near the top; a few carry a spire.
        if hash(index * 5 + 3) > 0.6 {
            let step = height * (0.12 + hash(index * 5 + 4) * 0.2);
            shaded(&mut city, Rect::from_min_max(pos2(x + width * 0.25, horizon - height - step), pos2(x + width * 0.75, horizon - height)), skyline, skyline);
            if hash(index * 5 + 6) > 0.5 {
                let top = horizon - height - step;
                shaded(&mut city, Rect::from_min_max(pos2(x + width * 0.5 - 0.5, top - h * 0.05), pos2(x + width * 0.5 + 0.5, top)), skyline, skyline);
            }
        }
        let windows = (height / 3.0) as u32;
        for row in 0..windows {
            let seed = index * 97 + row * 7 + (audio.time * 0.7) as u32 * (hash(index + row) > 0.85) as u32;
            if hash(seed) > 0.72 - audio.energy * 0.2 {
                let y = horizon - height + 1.5 + row as f32 * 3.0;
                shaded(&mut city, Rect::from_min_size(pos2(x + 1.0 + hash(seed + 1) * (width - 2.5), y), vec2(1.0, 1.0)), fade(GOLD, 0.7 * s), fade(GOLD, 0.7 * s));
            }
        }
        x += width + 0.5;
        index += 1;
    }
    painter.add(Shape::mesh(city));

    // The glitter path: the sun's light broken on the waves, wider and
    // brighter where the music is, row by row towards us.
    let rows = 14;
    for row in 0..rows {
        let t = row as f32 / rows as f32;
        let y = horizon + 1.5 + (rect.bottom() - horizon - 2.0) * t.powf(1.4);
        let level = audio.level_at(t * 0.6);
        let spread = radius * (0.9 + t * 2.4) * (0.75 + level * 0.9);
        let dashes = 3 + (t * 6.0) as u32;
        for dash in 0..dashes {
            let seed = row as u32 * 131 + dash * 17 + (audio.travel * 9.0) as u32;
            let offset = (hash(seed) * 2.0 - 1.0) * spread;
            let length = (3.0 + hash(seed + 3) * 10.0) * (1.0 + t);
            let warm = mix(Color32::from_rgb(255, 236, 190), Color32::from_rgb(255, 140, 80), t);
            let alpha = (0.35 + level * 0.5) * (1.0 - (offset.abs() / spread.max(1.0)) * 0.7) * s;
            painter.line_segment([pos2(sun_x + offset - length / 2.0, y), pos2(sun_x + offset + length / 2.0, y)], Stroke::new(1.0 + t * 0.8, fade(warm, alpha)));
        }
    }
    // Swell lines across the water, catching the sky's colour.
    for line in 0..6 {
        let t = (line as f32 + (audio.travel * 0.8).fract()) / 6.0;
        let y = horizon + (rect.bottom() - horizon) * t.powf(1.6);
        let mut x = rect.left() - 30.0 + ((line * 53) % 40) as f32;
        while x < rect.right() {
            let length = 18.0 + hash(line as u32 * 7 + x as u32) * 50.0;
            painter.line_segment([pos2(x, y), pos2(x + length, y)], Stroke::new(1.0, fade(Color32::from_rgb(255, 120, 150), 0.10 * s * (1.0 - t * 0.5))));
            x += length + 30.0;
        }
    }
    painter.hline(rect.x_range(), horizon, Stroke::new(1.0, fade(Color32::from_rgb(255, 196, 140), 0.45 * s)));

    // Palms at either end, swaying with the bass.
    let sway = (audio.time * 0.9).sin() * 0.035 + audio.bass * 0.09;
    palm(painter, pos2(rect.left() + rect.width() * 0.035, rect.bottom() + 2.0), h * 0.86, sway, 1.0, s);
    palm(painter, pos2(rect.left() + rect.width() * 0.105, rect.bottom() + 2.0), h * 0.66, sway * 0.85, -0.6, s);
    palm(painter, pos2(rect.right() - rect.width() * 0.04, rect.bottom() + 2.0), h * 0.9, -sway, -1.0, s);
    palm(painter, pos2(rect.right() - rect.width() * 0.12, rect.bottom() + 2.0), h * 0.62, -sway * 0.85, 0.5, s);
}

/// A palm silhouette: a ringed, curving trunk and a crown of arching fronds,
/// each a stem with leaflets hanging from both sides.
fn palm(painter: &Painter, foot: Pos2, height: f32, sway: f32, lean: f32, s: f32) {
    let colour = fade(Color32::from_rgb(10, 4, 18), 0.95 * s.min(1.05));
    let crown = foot + vec2(lean * height * 0.22 + sway * height * 0.35, -height);
    // Trunk: a gentle S-curve, thick at the foot, with ring marks.
    let segments = 16;
    let trunk: Vec<Pos2> = (0..=segments)
        .map(|i| {
            let t = i as f32 / segments as f32;
            let bow = (t * std::f32::consts::PI).sin() * height * 0.07 * lean.signum();
            let base = foot + (crown - foot) * t;
            base + vec2(bow * (1.0 - t * 0.5), 0.0)
        })
        .collect();
    for (i, pair) in trunk.windows(2).enumerate() {
        let t = i as f32 / segments as f32;
        let width = height * (0.05 - t * 0.022);
        painter.line_segment([pair[0], pair[1]], Stroke::new(width, colour));
        if i % 2 == 0 {
            let across = (pair[1] - pair[0]).normalized().rot90() * width * 0.55;
            painter.line_segment([pair[0] - across, pair[0] + across], Stroke::new(0.8, fade(Color32::from_rgb(40, 18, 40), 0.6 * s)));
        }
    }
    // Fronds
    let fronds: [(f32, f32); 9] = [(-3.0, 0.95), (-2.6, 1.05), (-2.2, 0.9), (-1.85, 0.8), (-1.5, 0.55), (-1.15, 0.8), (-0.8, 0.9), (-0.45, 1.05), (-0.05, 0.95)];
    for (index, (base, reach)) in fronds.iter().enumerate() {
        let flutter = (sway * 9.0 + index as f32 * 1.3).sin() * 0.04;
        let angle = base + sway * 1.4 + flutter;
        let length = height * 0.5 * reach;
        let dir = vec2(angle.cos(), angle.sin());
        let droop = length * 0.65;
        let point = |t: f32| crown + dir * length * t + vec2(0.0, droop * t * t);
        let steps = 14;
        let mut previous = point(0.0);
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            let here = point(t);
            painter.line_segment([previous, here], Stroke::new((height * 0.018 * (1.0 - t)).max(0.7), colour));
            // Leaflets on both sides, longest mid-frond, hanging down.
            if step > 1 {
                let along = (here - previous).normalized();
                let side = along.rot90();
                let leaf = height * 0.13 * (t * std::f32::consts::PI).sin() + 1.0;
                for sign in [-1.0f32, 1.0] {
                    let tip = here + (side * sign * 0.75 + along * 0.35 + vec2(0.0, 0.85)).normalized() * leaf;
                    painter.line_segment([here, tip], Stroke::new(1.1, colour));
                }
            }
            previous = here;
        }
    }
    painter.circle_filled(crown, height * 0.03, colour);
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

/// The neon scene for a full-window view (karaoke, dashboard): the one
/// matching the ViceTune colours, else the player bar's own scene, else the
/// sunset. Returns whether it is still moving.
pub fn backdrop(app: &mut crate::app::App, ui: &egui::Ui, rect: Rect) -> bool {
    use crate::settings::PlayerBarVis;
    use crate::vis;
    let now = app.now_playing();
    let sounding = app.visualizer_sounding(now.as_ref());
    let scene = app.vice_theme_now().scene().unwrap_or(match app.settings.player_bar_vis {
        mode @ (PlayerBarVis::ViceSunset
        | PlayerBarVis::NeonSkyline
        | PlayerBarVis::OceanDrive
        | PlayerBarVis::NeonSigns) => mode,
        _ => PlayerBarVis::ViceSunset,
    });
    let samples = if sounding {
        app.winamp.tap.window(vis::WIDE_SAMPLES, app.visualizer_lag())
    } else {
        Vec::new()
    };
    let levels = app.player_bar_analyser.step(&samples, std::time::Instant::now());
    let peaks = app.player_bar_analyser.peaks();
    let trace = if sounding && scene == PlayerBarVis::OceanDrive {
        let count = 240;
        let wave = app
            .winamp
            .tap
            .window(count * vis::SCOPE_STEP, app.visualizer_lag());
        vis::scope_line(&wave, count)
    } else {
        Vec::new()
    };
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 0.0, INK);
    let audio = Audio::new(ui.ctx(), &levels, &peaks, &trace, sounding);
    let strength = 1.35;
    match scene {
        PlayerBarVis::NeonSkyline => skyline(&painter, rect, &audio, strength),
        PlayerBarVis::OceanDrive => ocean(&painter, rect, &audio, strength),
        PlayerBarVis::NeonSigns => signs(&painter, rect, &audio, strength),
        _ => sunset(&painter, rect, &audio, strength),
    }
    wash(&painter, rect, app.vibe.neon(), if sounding { app.vibe.pulse() } else { 0.0 });
    let weather = app.weather.now.clone();
    let weather = weather.filter(|_| app.settings.weather_scenes);
    let sky = Atmosphere { real_sky: app.settings.real_sky, moon: app.settings.show_moon };
    let falling = atmosphere(&painter, rect, weather.as_ref(), audio.time, sky);
    sounding || falling || !app.player_bar_analyser.settled()
}

/// The world outside on top of a scene: the sky darkening with the real
/// time of day, the moon in its real phase at night, and rain, snow, fog
/// or a storm when that is the weather where you are. Returns whether
/// something is falling, so the frames keep coming.
/// Which parts of the sky to draw, from the settings.
#[derive(Clone, Copy)]
pub struct Atmosphere {
    pub real_sky: bool,
    pub moon: bool,
}

pub fn atmosphere(
    painter: &Painter,
    rect: Rect,
    weather: Option<&crate::weather::Now>,
    time: f32,
    options: Atmosphere,
) -> bool {
    use crate::weather::{Sky, darkness, moon_phase};
    let local = jiff::Zoned::now();
    let hour = local.hour() as f32 + local.minute() as f32 / 60.0;
    let dark = darkness(hour);
    if !options.real_sky && !options.moon && weather.is_none() {
        return false;
    }
    let h = rect.height();
    // Night: a deep blue settles over the sky; day lifts it a little.
    if !options.real_sky {
    } else if dark > 0.0 {
        let mut mesh = Mesh::default();
        shaded(&mut mesh, rect, fade(Color32::from_rgb(4, 6, 24), 0.55 * dark), fade(Color32::from_rgb(4, 6, 24), 0.15 * dark));
        painter.add(mesh);
    } else {
        let mut mesh = Mesh::default();
        let horizon = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + h * 0.5));
        shaded(&mut mesh, horizon, Color32::from_rgba_premultiplied(30, 45, 70, 0), Color32::TRANSPARENT);
        painter.add(mesh);
    }
    let sky = weather.map(|now| now.sky);
    let overcast = matches!(sky, Some(Sky::Cloudy | Sky::Fog | Sky::Rain | Sky::Storm | Sky::Snow | Sky::Drizzle));
    // The moon, in tonight's phase, when the sky is dark and clear enough.
    if options.moon && dark > 0.35 && !matches!(sky, Some(Sky::Rain | Sky::Storm | Sky::Fog)) {
        let seconds = jiff::Timestamp::now().as_second() as f64;
        let (lit, waxing) = moon_phase(seconds);
        let alpha = (dark - 0.35) / 0.65 * if overcast { 0.45 } else { 1.0 };
        let r = (h * 0.075).clamp(6.0, 40.0);
        let c = pos2(rect.left() + rect.width() * 0.82, rect.top() + h * 0.17);
        radial(painter, c, r * 3.2, r * 3.2, fade(Color32::from_rgb(200, 210, 255), 0.18 * alpha), fade(Color32::from_rgb(150, 160, 255), 0.05 * alpha));
        painter.circle_filled(c, r, fade(Color32::from_rgb(40, 44, 70), 0.85 * alpha));
        // The lit part: the disc between the limb and the terminator, an
        // ellipse whose width follows the phase.
        let steps = 40;
        let mut points = Vec::with_capacity(steps * 2);
        let side = if waxing { 1.0 } else { -1.0 };
        for i in 0..=steps {
            let a = std::f32::consts::PI * (i as f32 / steps as f32) - std::f32::consts::FRAC_PI_2;
            points.push(c + vec2(side * r * a.cos(), r * a.sin()));
        }
        let terminator = 1.0 - 2.0 * lit;
        for i in (0..=steps).rev() {
            let a = std::f32::consts::PI * (i as f32 / steps as f32) - std::f32::consts::FRAC_PI_2;
            points.push(c + vec2(side * r * a.cos() * terminator, r * a.sin()));
        }
        if lit > 0.02 {
            // A crescent is not convex, so it is filled as a fan of thin strips.
            let mut mesh = Mesh::default();
            let colour = fade(Color32::from_rgb(240, 238, 255), alpha);
            for i in 0..=steps {
                mesh.colored_vertex(points[i], colour);
                mesh.colored_vertex(points[2 * steps + 1 - i], colour);
            }
            for i in 0..steps as u32 {
                let k = i * 2;
                mesh.add_triangle(k, k + 1, k + 2);
                mesh.add_triangle(k + 1, k + 3, k + 2);
            }
            painter.add(mesh);
        }
    }
    let Some(sky) = sky else { return false };
    if matches!(sky, Sky::Fog | Sky::Cloudy) {
        let mut mesh = Mesh::default();
        let k = if sky == Sky::Fog { 0.45 } else { 0.18 };
        shaded(&mut mesh, rect, fade(Color32::from_rgb(120, 110, 150), k), fade(Color32::from_rgb(160, 140, 180), k * 0.6));
        painter.add(mesh);
    }
    let amount = sky.falling();
    if amount == 0.0 {
        return false;
    }
    let count = (rect.width() * rect.height() / 1500.0 * amount).clamp(30.0, 1200.0) as u32;
    if sky == Sky::Snow {
        for i in 0..count {
            let speed = 0.04 + 0.05 * hash(i * 7 + 1);
            let y = (hash(i * 7 + 2) + time * speed).fract();
            let x = (hash(i * 7 + 3) + (time * 0.6 + i as f32).sin() * 0.01).rem_euclid(1.0);
            let r = 0.8 + 1.8 * hash(i * 7 + 4);
            painter.circle_filled(pos2(rect.left() + x * rect.width(), rect.top() + y * h), r, fade(Color32::WHITE, 0.55));
        }
    } else {
        let slant = 0.18;
        let length = (h * 0.06).clamp(6.0, 26.0);
        let colour = fade(Color32::from_rgb(185, 205, 255), 0.38 + 0.22 * amount);
        for i in 0..count {
            let speed = 0.55 + 0.45 * hash(i * 5 + 1);
            let y = (hash(i * 5 + 2) + time * speed).fract();
            let x = (hash(i * 5 + 3) - y * slant * h / rect.width()).rem_euclid(1.0);
            let top = pos2(rect.left() + x * rect.width(), rect.top() + y * (h + length) - length);
            painter.line_segment([top, top + vec2(-length * slant, length)], Stroke::new(1.4, colour));
        }
        if sky == Sky::Storm {
            // Now and then the whole sky lights up.
            let flash = ((time * 0.37).sin() * (time * 1.9).sin()).max(0.0);
            if flash > 0.85 {
                painter.rect_filled(rect, 0.0, fade(Color32::from_rgb(200, 210, 255), (flash - 0.85) * 2.0));
            }
        }
    }
    true
}

/// A glow of the cover's colour rising from the bottom of a scene, added
/// to the light (not painted over it), brighter on the beat.
pub fn wash(painter: &egui::Painter, rect: Rect, neon: Color32, pulse: f32) {
    let strength = 0.14 + 0.22 * pulse;
    let add = |k: f32| {
        Color32::from_rgba_premultiplied(
            (neon.r() as f32 * k) as u8,
            (neon.g() as f32 * k) as u8,
            (neon.b() as f32 * k) as u8,
            0,
        )
    };
    let mid = rect.top() + rect.height() * 0.45;
    let mut mesh = egui::Mesh::default();
    let corners = [
        (pos2(rect.left(), mid), add(0.0)),
        (pos2(rect.right(), mid), add(0.0)),
        (rect.right_bottom(), add(strength)),
        (rect.left_bottom(), add(strength)),
    ];
    for (at, colour) in corners {
        mesh.colored_vertex(at, colour);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

/// The scene's neon colour for text over it.
pub fn scene_neon(app: &crate::app::App) -> (Color32, Color32) {
    use crate::settings::ViceTheme;
    // The cover's own colour, unless a ViceTune colour scheme is chosen.
    if app.vibe.from_cover() && app.vice_theme_now() == ViceTheme::Off {
        let neon = app.vibe.neon();
        return (neon, neon.lerp_to_gamma(Color32::WHITE, 0.45));
    }
    match app.vice_theme_now() {
        ViceTheme::Ocean => (CYAN, Color32::from_rgb(120, 255, 240)),
        ViceTheme::Sunset => (ORANGE, GOLD),
        _ => (HOT_PINK, Color32::from_rgb(255, 150, 240)),
    }
}

/// Minutes and seconds.
pub fn clock(ms: u32) -> String {
    let seconds = ms / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
