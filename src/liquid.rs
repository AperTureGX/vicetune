//! The liquid glass background: ink swirling in dark water, drawn on the
//! graphics card behind the whole window. Its colours come from the
//! playing song's cover. The music stirs it: louder music makes it flow
//! faster, a kick drum gives it a push that eases off like a stirred
//! liquid, and when the music stops it coasts to a standstill. It never
//! brightens or flashes; it only moves. Standing still, it costs nothing.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use eframe::glow::{self, HasContext};
use egui::{Color32, Rect};

/// Ink colours when the cover gives none: magenta, violet, cyan and blue.
const DEFAULT_INK: [[f32; 3]; 4] = [
    [0.86, 0.22, 0.78],
    [0.42, 0.20, 0.92],
    [0.18, 0.78, 0.74],
    [0.20, 0.30, 0.92],
];

/// How long the ink takes to change colour with a new song.
const FADE_SECONDS: f32 = 2.0;

pub struct Liquid {
    ink: [[f32; 3]; 4],
    /// The ink's own clock: how far it has flowed. It runs at `speed`.
    time: f32,
    /// How fast the ink flows now, eased towards what the music asks for.
    speed: f32,
    /// The push from recent kicks, fading like a stirred liquid settling.
    momentum: f32,
    last: Instant,
    program: Arc<Mutex<Option<Program>>>,
}

impl Default for Liquid {
    fn default() -> Self {
        Self {
            ink: DEFAULT_INK,
            // A good-looking moment to start from.
            time: 37.0,
            speed: 0.0,
            momentum: 0.0,
            last: Instant::now(),
            program: Arc::new(Mutex::new(None)),
        }
    }
}

impl Liquid {
    /// Moves the ink on: towards the cover's colours, and along with the
    /// music while `moving`. `energy` is how loud the bass is, 0 to 1;
    /// `kick` is the beat, near 1 on a kick drum.
    pub fn step(&mut self, goal: [[f32; 3]; 4], moving: bool, energy: f32, kick: f32) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.1);
        self.last = now;
        // A kick pushes the ink; the push fades over about a second.
        self.momentum *= (-dt / 0.9).exp();
        let target = if moving {
            self.momentum = self.momentum.max(kick.clamp(0.0, 1.0));
            0.35 + 2.0 * energy.clamp(0.0, 1.0) + 1.3 * self.momentum
        } else {
            0.0
        };
        // Fluid has weight: its speed eases towards the target rather
        // than jumping, faster to speed up than to settle.
        let ease = if target > self.speed { 2.5 } else { 0.8 };
        self.speed += (target - self.speed) * (1.0 - (-dt * ease).exp());
        if self.speed < 0.002 && !moving {
            self.speed = 0.0;
        }
        self.time += dt * self.speed;
        let k = 1.0 - (-dt * 3.0 / FADE_SECONDS).exp();
        for (colour, goal) in self.ink.iter_mut().zip(goal) {
            for (channel, goal) in colour.iter_mut().zip(goal) {
                *channel += (goal - *channel) * k;
            }
        }
    }

    /// Whether the colours are still on their way to a new song's.
    pub fn settled(&self, goal: [[f32; 3]; 4]) -> bool {
        if self.speed > 0.0 {
            return false;
        }
        self.ink
            .iter()
            .flatten()
            .zip(goal.iter().flatten())
            .all(|(a, b)| (a - b).abs() < 0.004)
    }

    /// Paints the ink over `rect` on the graphics card. Where that is not
    /// possible (very old OpenGL) soft glows stand in for it.
    pub fn paint(&self, painter: &egui::Painter, rect: Rect, strength: f32) {
        let ink = self.ink;
        let time = self.time;
        let program = Arc::clone(&self.program);
        let failed = program.lock().ok().is_some_and(|program| matches!(&*program, Some(Program::Failed)));
        if failed {
            fallback(painter, rect, ink, time, strength);
            return;
        }
        let callback = eframe::egui_glow::CallbackFn::new(move |info, painter| {
            let gl = painter.gl();
            let Ok(mut program) = program.lock() else { return };
            let program = program.get_or_insert_with(|| Program::new(gl));
            if let Program::Ready { program, vertices } = program {
                let viewport = info.viewport_in_pixels();
                unsafe {
                    paint(gl, *program, *vertices, Uniforms {
                        size: [viewport.width_px as f32, viewport.height_px as f32],
                        time,
                        strength,
                        ink,
                    });
                }
            }
        });
        painter.add(egui::PaintCallback { rect, callback: Arc::new(callback) });
    }
}

/// The ink for a cover's colours, or the default ink without one.
pub fn ink_for(palette: Option<&[[u8; 3]]>) -> [[f32; 3]; 4] {
    palette.and_then(ink_from).unwrap_or(DEFAULT_INK)
}

/// The ink of a colour set unlocked by a listening streak.
pub fn style_ink(style: crate::settings::InkStyle) -> [[f32; 3]; 4] {
    use crate::settings::InkStyle;
    match style {
        InkStyle::Cover => DEFAULT_INK,
        InkStyle::Sunset => [[0.98, 0.42, 0.30], [0.62, 0.18, 0.62], [0.99, 0.72, 0.28], [0.90, 0.25, 0.50]],
        InkStyle::Aurora => [[0.20, 0.90, 0.60], [0.35, 0.25, 0.85], [0.15, 0.75, 0.85], [0.55, 0.95, 0.45]],
        InkStyle::Gold => [[0.98, 0.78, 0.30], [0.70, 0.42, 0.12], [0.99, 0.92, 0.70], [0.85, 0.55, 0.18]],
        InkStyle::Chrome => [[0.85, 0.87, 0.92], [0.42, 0.46, 0.56], [0.70, 0.80, 0.95], [0.60, 0.62, 0.70]],
    }
}

/// Four ink colours from a cover's colours: its most vivid ones, made
/// bright and saturated, the most vivid first. Covers with too little
/// colour keep the default ink.
fn ink_from(palette: &[[u8; 3]]) -> Option<[[f32; 3]; 4]> {
    let mut vivid: Vec<(f32, [f32; 3])> = palette
        .iter()
        .map(|&[r, g, b]| {
            let (h, s, v) = hsv([r, g, b]);
            (s * v.sqrt(), rgb(h, s.max(0.65), 0.95))
        })
        .filter(|(score, _)| *score > 0.1)
        .collect();
    vivid.sort_by(|a, b| b.0.total_cmp(&a.0));
    let first = vivid.first()?.1;
    let pick = |index: usize| vivid.get(index).map_or_else(|| shift(first, index as f32 * 0.09), |(_, colour)| *colour);
    Some([first, pick(1), pick(2), shift(first, -0.12)])
}

/// The same colour, its hue turned a little.
fn shift(colour: [f32; 3], turn: f32) -> [f32; 3] {
    let (h, s, v) = hsv(colour.map(|c| (c * 255.0) as u8));
    rgb((h + turn).rem_euclid(1.0), s, v)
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
    (h, if max == 0.0 { 0.0 } else { delta / max }, max)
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

/// Where the graphics card cannot run the ink: a few soft glows in the
/// ink's colours, drawn by egui.
fn fallback(painter: &egui::Painter, rect: Rect, ink: [[f32; 3]; 4], time: f32, strength: f32) {
    painter.rect_filled(rect, 0.0, Color32::from_rgb(5, 5, 9));
    let spots = [(0.30, 0.42, 0.34), (0.22, 0.70, 0.26), (0.62, 0.30, 0.20), (0.75, 0.75, 0.18)];
    for ((x, y, r), colour) in spots.into_iter().zip(ink) {
        let wander = egui::vec2((time * 0.11 + x * 9.0).sin(), (time * 0.083 + y * 7.0).cos()) * 0.04;
        let centre = rect.lerp_inside(egui::vec2(x, y) + wander);
        let radius = rect.height().max(rect.width() * 0.6) * r;
        let [cr, cg, cb] = colour.map(|c| (c * 255.0) as u8);
        let steps = 24;
        for step in 0..steps {
            let t = step as f32 / steps as f32;
            let alpha = (0.035 * strength * (1.0 - t)).min(1.0);
            painter.circle_filled(
                centre,
                radius * (1.0 - t),
                Color32::from_rgba_unmultiplied(cr, cg, cb, (alpha * 255.0) as u8),
            );
        }
    }
}

enum Program {
    Ready {
        program: glow::Program,
        vertices: glow::VertexArray,
    },
    Failed,
}

struct Uniforms {
    size: [f32; 2],
    time: f32,
    strength: f32,
    ink: [[f32; 3]; 4],
}

const VERTEX: &str = r"
const vec2 corners[4] = vec2[4](vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0), vec2(1.0, 1.0));
out vec2 v_uv;
void main() {
    vec2 corner = corners[gl_VertexID];
    v_uv = corner * 0.5 + 0.5;
    gl_Position = vec4(corner, 0.0, 1.0);
}
";

/// Domain-warped noise, the way ink curls in water: noise bends the
/// coordinates of more noise, twice over. A plume mask keeps the ink in a
/// tall cloud left of centre, on near-black water.
const FRAGMENT: &str = r"
precision highp float;
in vec2 v_uv;
out vec4 out_color;
uniform vec2 u_size;
uniform float u_time;
uniform float u_strength;
uniform vec3 u_ink0;
uniform vec3 u_ink1;
uniform vec3 u_ink2;
uniform vec3 u_ink3;

float hash(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x),
               mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

float fbm(vec2 p) {
    float value = 0.0;
    float amplitude = 0.5;
    mat2 turn = mat2(1.6, 1.2, -1.2, 1.6);
    for (int i = 0; i < 6; i++) {
        value += amplitude * noise(p);
        p = turn * p;
        amplitude *= 0.5;
    }
    return value;
}

vec3 puff(vec2 p, vec2 at, float radius, vec3 colour, float amount) {
    float d = length(p - at) / radius;
    return colour * exp(-d * d) * amount;
}

void main() {
    float aspect = u_size.x / u_size.y;
    vec2 p = (v_uv * u_size - 0.5 * u_size) / u_size.y;
    float t = u_time * 0.05;

    // The plume drifts about the water, and a slow eddy turns it, both
    // carried along by the flow, so the music moves it around.
    vec2 centre = vec2(-0.12 * aspect, 0.05)
        + vec2(sin(u_time * 0.11) * 0.10 + sin(u_time * 0.047) * 0.07, cos(u_time * 0.083) * 0.07);
    vec2 rel = p - centre;
    float eddy = (0.6 * sin(u_time * 0.06) + 0.3 * sin(u_time * 0.023)) * exp(-dot(rel, rel) * 1.4);
    rel = mat2(cos(eddy), sin(eddy), -sin(eddy), cos(eddy)) * rel;
    p = centre + rel;

    vec2 base = p * 1.3 + vec2(0.0, -0.04 * u_time);
    vec2 q = vec2(fbm(base + vec2(0.0, t)), fbm(base + vec2(5.2, 1.3 - t)));
    vec2 r = vec2(fbm(base + 4.0 * q + vec2(1.7 + 0.15 * t, 9.2)),
                  fbm(base + 4.0 * q + vec2(8.3 - 0.126 * t, 2.8)));
    float f = fbm(base + 4.5 * r);
    // Finer curls along the edges, as ink marbles.
    f += 0.18 * (fbm(base * 3.1 + 7.0 * r) - 0.5);

    // The plume: a tall cloud left of centre, its edge broken up by the
    // ink itself.
    float d = length((p - centre) * vec2(1.3, 0.66));
    float plume = 1.0 - smoothstep(0.12, 0.78, d + 0.55 * (q.x - 0.5) + 0.45 * (f - 0.5));

    vec3 colour = mix(u_ink1, u_ink0, smoothstep(0.25, 0.75, f));
    colour = mix(colour, u_ink2, smoothstep(0.5, 0.68, q.y) * smoothstep(0.3, 0.6, f) * 0.95);
    colour = mix(colour, u_ink3, smoothstep(0.52, 0.72, r.x) * 0.8);
    float density = smoothstep(0.40, 0.56, f) * 0.85 + 0.15 * smoothstep(0.3, 0.5, f);
    colour *= density;
    // Where the ink is thickest it turns milky, as it does in water.
    float milk = smoothstep(0.58, 0.78, f);
    colour += vec3(0.9, 0.87, 0.97) * milk * milk * 0.8;

    // A few faint glows drifting in the dark around it.
    vec3 glow = puff(p, vec2(-0.48 * aspect, 0.0), 0.14, u_ink0, 0.35)
              + puff(p, vec2(0.42 * aspect, -0.12), 0.22, u_ink3, 0.18)
              + puff(p, vec2(-0.1 * aspect, -0.42), 0.26, u_ink3, 0.15);
    glow *= 0.6 + 0.8 * fbm(p * 3.0 + vec2(t, 0.0));

    vec3 water = vec3(0.020, 0.020, 0.035);
    float amount = plume * u_strength * 0.75;
    out_color = vec4(water + colour * amount + glow * u_strength, 1.0);
}
";

impl Program {
    fn new(gl: &glow::Context) -> Self {
        let version = eframe::egui_glow::ShaderVersion::get(gl);
        if !version.is_new_shader_interface() {
            log::info!("liquid background: {version:?} is too old for the ink shader; using glows");
            return Self::Failed;
        }
        unsafe {
            let Ok(program) = gl.create_program() else { return Self::Failed };
            let mut shaders = Vec::new();
            for (kind, source) in [(glow::VERTEX_SHADER, VERTEX), (glow::FRAGMENT_SHADER, FRAGMENT)] {
                let Ok(shader) = gl.create_shader(kind) else { return Self::Failed };
                // Desktop GLSL has no precision qualifiers before 1.30's
                // compatibility rules allow them; ES needs them.
                let source = if version.is_embedded() {
                    source.to_owned()
                } else {
                    source.replace("precision highp float;", "")
                };
                gl.shader_source(shader, &format!("{}\n{source}", version.version_declaration()));
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    log::warn!("liquid background: shader: {}", gl.get_shader_info_log(shader));
                    return Self::Failed;
                }
                gl.attach_shader(program, shader);
                shaders.push(shader);
            }
            gl.link_program(program);
            let linked = gl.get_program_link_status(program);
            for shader in shaders {
                gl.detach_shader(program, shader);
                gl.delete_shader(shader);
            }
            if !linked {
                log::warn!("liquid background: link: {}", gl.get_program_info_log(program));
                return Self::Failed;
            }
            let Ok(vertices) = gl.create_vertex_array() else { return Self::Failed };
            Self::Ready { program, vertices }
        }
    }
}

unsafe fn paint(gl: &glow::Context, program: glow::Program, vertices: glow::VertexArray, uniforms: Uniforms) {
    unsafe {
        gl.disable(glow::BLEND);
        gl.use_program(Some(program));
        let at = |name: &str| gl.get_uniform_location(program, name);
        gl.uniform_2_f32(at("u_size").as_ref(), uniforms.size[0], uniforms.size[1]);
        gl.uniform_1_f32(at("u_time").as_ref(), uniforms.time);
        gl.uniform_1_f32(at("u_strength").as_ref(), uniforms.strength);
        for (index, colour) in uniforms.ink.iter().enumerate() {
            gl.uniform_3_f32(at(&format!("u_ink{index}")).as_ref(), colour[0], colour[1], colour[2]);
        }
        gl.bind_vertex_array(Some(vertices));
        gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
        gl.bind_vertex_array(None);
        gl.enable(glow::BLEND);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colourful_cover_gives_its_own_ink() {
        let ink = ink_from(&[[200, 30, 40], [30, 30, 30], [20, 160, 60]]).unwrap();
        assert!(ink[0][0] > 0.9 && ink[0][1] < 0.4, "{ink:?}");
    }

    #[test]
    fn a_grey_cover_keeps_the_default_ink() {
        assert_eq!(ink_from(&[[100, 100, 100], [20, 20, 20]]), None);
    }

    #[test]
    fn the_ink_holds_still_while_nothing_plays() {
        let mut liquid = Liquid::default();
        let before = liquid.time;
        std::thread::sleep(std::time::Duration::from_millis(5));
        liquid.step(DEFAULT_INK, false, 0.0, 0.0);
        assert_eq!(liquid.time, before);
        for _ in 0..5 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            liquid.step(DEFAULT_INK, true, 0.0, 0.0);
        }
        assert!(liquid.time > before);
    }

    #[test]
    fn loud_music_flows_faster_and_a_stop_coasts_to_rest() {
        let run = |energy: f32| {
            let mut liquid = Liquid::default();
            for _ in 0..20 {
                std::thread::sleep(std::time::Duration::from_millis(5));
                liquid.step(DEFAULT_INK, true, energy, 0.0);
            }
            liquid
        };
        let quiet = run(0.0);
        let mut loud = run(1.0);
        assert!(loud.speed > quiet.speed * 2.0, "{} vs {}", loud.speed, quiet.speed);
        // Stopping eases off rather than freezing at once.
        std::thread::sleep(std::time::Duration::from_millis(20));
        let before = loud.speed;
        loud.step(DEFAULT_INK, false, 0.0, 0.0);
        assert!(loud.speed > 0.0 && loud.speed < before);
    }
}
