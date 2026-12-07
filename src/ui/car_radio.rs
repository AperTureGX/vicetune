//! ViceTune's car radio mode: a window of its own that looks and behaves
//! like a single-DIN car stereo, whose buttons drive playback.
//!
//! Like the Winamp mini player, the radio is a separate borderless,
//! see-through window: `Action::ToggleCarRadio` closes the current window
//! and the loop in `main` opens the other kind. The view only reads the app
//! and pushes `Action`s; the few car settings it owns (light colour, dimmer
//! and presets) are written to `app.settings` and saved through
//! `Action::SettingsChanged`.
//!
//! Controls, as on the stereo it is modelled on (press / hold):
//! - Knob: an endless encoder. Turn it (scroll or drag) for volume; press it
//!   for play/pause.
//! - SRC: next Spotify Connect device / power off.
//! - DISP: title, artist, album, time, clock, lyrics, spectrum / light colour.
//! - BAND: preset mode (or back out of LIST) / dimmer.
//! - EQ: next equaliser preset / LIST of playlists to pick with the knob.
//! - Track: previous, next / rewind, fast-forward.
//! - 1, 2: previous, next playlist; 3: like; 4: play/pause; 5: shuffle;
//!   6: repeat. Held, each stores a preset; in preset mode a press recalls it.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use egui::ecolor::Hsva;
use egui::epaint::{Mesh, RectShape};
use egui::{
    Align2, Color32, ColorImage, Id, Key, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind,
    TextureHandle, TextureId, TextureOptions, Ui, Vec2, ViewportCommand, pos2, vec2,
};

use crate::app::{App, NowPlaying};
use crate::model::Action;
use crate::player::RepeatMode;
use crate::settings::CarPreset;
use crate::theme::{self, Icon};

/// The head unit's design size; everything below is placed in these units.
const W: f32 = 1000.0;
const H: f32 = 307.0;
/// The radio window's width when first opened, and the range it resizes in.
pub const DEFAULT_WIDTH: f32 = 960.0;
pub const MIN_WIDTH: f32 = 420.0;
pub const MAX_WIDTH: f32 = 2600.0;

/// The radio window's size on screen for a width; the height keeps the
/// head unit's proportions.
pub fn window_size(width: f32) -> Vec2 {
    let width = if width.is_finite() { width.clamp(MIN_WIDTH, MAX_WIDTH) } else { DEFAULT_WIDTH };
    vec2(width.round(), (width * H / W).round())
}

/// Puts the radio window at `width`, keeping its proportions.
fn resize_window(ctx: &egui::Context, width: f32) {
    let size = window_size(width);
    ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(size));
    ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(size));
    ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
}
const HOLD: Duration = Duration::from_millis(650);
const REPEAT: Duration = Duration::from_millis(400);
const COLS: usize = 60;
const ROWS: usize = 7;
const PRESETS: usize = 6;
/// One click of the volume knob, in radians.
const DETENT: f32 = 0.26;

const COLORS: [(&str, [u8; 3]); 7] = [
    ("RED", [255, 38, 38]),
    ("VICE PINK", [255, 46, 136]),
    ("BLUE", [47, 123, 255]),
    ("GREEN", [43, 255, 106]),
    ("AMBER", [255, 160, 24]),
    ("WHITE", [226, 236, 255]),
    ("RAINBOW", [255, 38, 38]),
];
const RAINBOW: usize = 6;
const DIMS: [f32; 3] = [1.0, 0.6, 0.3];

/// Presets 1 to 6 are FM stations; recalling one tunes the dial to it.
/// Each has a name and frequency (and a mood, in `crate::radio`).
const STATIONS: [(&str, f32); 6] = {
    let all = &crate::radio::STATIONS;
    [
        (all[0].name, all[0].freq),
        (all[1].name, all[1].freq),
        (all[2].name, all[2].freq),
        (all[3].name, all[3].freq),
        (all[4].name, all[4].freq),
        (all[5].name, all[5].freq),
    ]
};
/// How long the dial takes to settle on a station; the music starts part
/// of the way through, under the static.
const TUNE: Duration = Duration::from_millis(1100);
const TUNE_PLAY: Duration = Duration::from_millis(550);

/// A dial turning from one station to another.
struct Tuning {
    from: f32,
    to: f32,
    start: Instant,
    /// What the preset plays; none for an empty one.
    uri: Option<String>,
    station: usize,
    label: String,
    played: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Title,
    Artist,
    Album,
    Time,
    Clock,
    Lyrics,
    Spectrum,
}
const MODES: [Mode; 7] = [
    Mode::Title,
    Mode::Artist,
    Mode::Album,
    Mode::Time,
    Mode::Clock,
    Mode::Lyrics,
    Mode::Spectrum,
];
fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Title => "TITLE",
        Mode::Artist => "ARTIST",
        Mode::Album => "ALBUM",
        Mode::Time => "TIME",
        Mode::Clock => "CLOCK",
        Mode::Lyrics => "LYRICS",
        Mode::Spectrum => "SPECTRUM",
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Btn {
    Src,
    Disp,
    Band,
    Eq,
    Prev,
    Next,
    Usb,
    Close,
    Num(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ev {
    Tap,
    Hold,
    Repeat,
}

#[derive(Clone, Copy)]
struct Press {
    btn: Btn,
    start: Instant,
    last: Instant,
    held: bool,
}

/// What the car radio remembers between frames.
pub struct CarState {
    /// The radio window is the open window.
    pub open: bool,
    /// Where the radio window was, for the next time it opens.
    pub geometry: fastframe_shell::window::Geometry,
    /// A resize under way: the width and pointer x where the drag began.
    resizing: Option<(f32, f32)>,
    /// The width last asked of the window, to follow the setting when it
    /// changes elsewhere (ViceTune settings).
    asked_width: Option<f32>,
    power: bool,
    /// When the power-off goodbye ends and the lights go out.
    off_at: Option<Instant>,
    /// When the start-up greeting began.
    boot: Option<Instant>,
    /// Music was playing when the unit was switched off, so switching it
    /// on resumes it, as a car stereo does.
    resume: bool,
    mode: usize,
    pmode: bool,
    /// LIST: playlist names and URIs, and the one shown.
    list: Option<(Vec<(String, String)>, usize)>,
    msg: Option<(String, Instant)>,
    marquee: (String, Instant),
    press: Option<Press>,
    /// The last button that did something, for its legend's brief flash.
    flash: Option<(Btn, Instant)>,
    /// Where the knob is drawn, and where it is easing to after a scroll.
    knob_angle: f32,
    knob_target: f32,
    drag_angle: Option<f32>,
    drag_acc: f32,
    scroll_acc: f32,
    /// The volume step last asked for, so quick turns build on each other
    /// before Spotify reports the new level.
    pending_volume: Option<(u8, Instant)>,
    bars: [f32; 19],
    /// Where the dial is, in MHz, and a turn under way.
    freq: f32,
    tuning: Option<Tuning>,
    /// A message to show once the current one ends.
    queued: Option<(String, u64)>,
}

impl Default for CarState {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            open: false,
            geometry: Default::default(),
            resizing: None,
            asked_width: None,
            power: true,
            off_at: None,
            boot: None,
            resume: false,
            mode: 0,
            pmode: false,
            list: None,
            msg: None,
            marquee: (String::new(), now),
            press: None,
            flash: None,
            knob_angle: 0.0,
            knob_target: 0.0,
            drag_angle: None,
            drag_acc: 0.0,
            scroll_acc: 0.0,
            pending_volume: None,
            bars: [0.0; 19],
            freq: 87.5,
            tuning: None,
            queued: None,
        }
    }
}

impl CarState {
    /// Called as the radio window is asked for: a fresh start-up.
    pub fn switch_on(&mut self) {
        self.open = true;
        self.power_on();
    }

    fn power_on(&mut self) {
        self.power = true;
        self.off_at = None;
        self.list = None;
        self.press = None;
        self.msg = None;
        self.boot = Some(Instant::now());
    }

    fn say(&mut self, text: impl Into<String>, ms: u64) {
        let text = text.into();
        // Long messages scroll, so they stay up long enough to be read.
        let extra = normalize(&text).chars().count().saturating_sub(10) as u64 * 600;
        self.msg = Some((text, Instant::now() + Duration::from_millis(ms + extra)));
        self.boot = None;
    }

    /// Tracks a press on `btn`, turning it into a tap, a hold or a repeat.
    fn track(&mut self, ui: &Ui, rect: Rect, btn: Btn, repeats: bool) -> Option<Ev> {
        let response = ui.interact(rect, Id::new(("vicetune-car", btn)), Sense::click());
        let down = response.is_pointer_button_down_on();
        let now = Instant::now();
        match self.press {
            Some(press) if press.btn == btn => {
                if down {
                    if !press.held && now - press.start >= HOLD {
                        self.press = Some(Press {
                            held: true,
                            last: now,
                            ..press
                        });
                        return Some(Ev::Hold);
                    }
                    if press.held && repeats && now - press.last >= REPEAT {
                        self.press = Some(Press { last: now, ..press });
                        return Some(Ev::Repeat);
                    }
                    None
                } else {
                    self.press = None;
                    (!press.held && (response.hovered() || response.clicked())).then_some(Ev::Tap)
                }
            }
            _ => {
                // A tap so quick that press and release land in one frame.
                if !down && response.clicked() {
                    return Some(Ev::Tap);
                }
                if down && self.press.is_none() {
                    self.press = Some(Press {
                        btn,
                        start: now,
                        last: now,
                        held: false,
                    });
                }
                None
            }
        }
    }

    fn pressed(&self, btn: Btn) -> bool {
        self.press.is_some_and(|press| press.btn == btn)
    }

    /// 0 to 1: how brightly `btn`'s legend flashes after doing something.
    fn flashing(&self, btn: Btn) -> f32 {
        match self.flash {
            Some((which, at)) if which == btn => (1.0 - at.elapsed().as_secs_f32() / 0.25).max(0.0),
            _ => 0.0,
        }
    }
}

/// Maps the 1000 × 307 design onto the window.
#[derive(Clone, Copy)]
struct Geo {
    origin: Pos2,
    k: f32,
}
impl Geo {
    fn p(self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x * self.k, y * self.k)
    }
    fn r(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.p(x, y), vec2(w * self.k, h * self.k))
    }
    fn s(self, v: f32) -> f32 {
        v * self.k
    }
}

/// The illumination for this frame: colour, rainbow phase, dimmer, power.
#[derive(Clone, Copy)]
struct Look {
    rgb: [u8; 3],
    rainbow: bool,
    phase: f32,
    dim: f32,
    on: bool,
}
impl Look {
    /// The light at design position `x` (the rainbow runs left to right).
    fn at(self, x: f32) -> Color32 {
        self.at_alpha(x, 1.0)
    }
    fn at_alpha(self, x: f32, alpha: f32) -> Color32 {
        let level = if self.on { self.dim } else { 0.06 };
        let [r, g, b] = if self.rainbow {
            let hue = (self.phase + x / W * 0.5).rem_euclid(1.0);
            let color: Color32 = Hsva::new(hue, 0.85, 1.0, 1.0).into();
            [color.r(), color.g(), color.b()]
        } else {
            self.rgb
        };
        let scale = |c: u8| (c as f32 * level).round() as u8;
        Color32::from_rgba_unmultiplied(scale(r), scale(g), scale(b), (alpha.clamp(0.0, 1.0) * 255.0) as u8)
    }
    /// How strong glows are: none when the unit is off.
    fn glow(self) -> f32 {
        if self.on { self.dim } else { 0.0 }
    }
}

/// The two soft textures every surface is shaded with: a vertical fade
/// and a round glow.
#[derive(Clone, Copy)]
struct Tex {
    fade: TextureId,
    glow: TextureId,
}

fn textures(ctx: &egui::Context) -> Tex {
    let id = Id::new("vicetune-car-textures");
    if let Some((fade, glow)) = ctx.data(|data| data.get_temp::<(TextureHandle, TextureHandle)>(id)) {
        return Tex {
            fade: fade.id(),
            glow: glow.id(),
        };
    }
    let mut fade = Vec::with_capacity(64 * 4);
    for y in 0..64 {
        let alpha = (1.0 - y as f32 / 63.0).powf(1.3);
        fade.extend_from_slice(&[255, 255, 255, (alpha * 255.0) as u8]);
    }
    let mut glow = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64 {
        for x in 0..64 {
            let dx = (x as f32 + 0.5) / 32.0 - 1.0;
            let dy = (y as f32 + 0.5) / 32.0 - 1.0;
            let alpha = (-(dx * dx + dy * dy) * 4.0).exp() * (1.0 - (dx * dx + dy * dy)).max(0.0);
            glow.extend_from_slice(&[255, 255, 255, (alpha * 255.0) as u8]);
        }
    }
    let fade = ctx.load_texture(
        "vicetune-car-fade",
        ColorImage::from_rgba_unmultiplied([1, 64], &fade),
        TextureOptions::LINEAR,
    );
    let glow = ctx.load_texture(
        "vicetune-car-glow",
        ColorImage::from_rgba_unmultiplied([64, 64], &glow),
        TextureOptions::LINEAR,
    );
    let tex = Tex {
        fade: fade.id(),
        glow: glow.id(),
    };
    ctx.data_mut(|data| data.insert_temp(id, (fade, glow)));
    tex
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let mut car = std::mem::take(&mut app.car);
    draw(app, &mut car, ui);
    app.car = car;
}

fn draw(app: &mut App, car: &mut CarState, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    ctx.request_repaint_after(Duration::from_millis(33));
    let tex = textures(&ctx);
    let full = ui.max_rect();
    let k = (full.width() / W).min(full.height() / H);
    let unit = Rect::from_center_size(full.center(), vec2(W * k, H * k));
    let g = Geo {
        origin: unit.min,
        k,
    };
    let time = ctx.input(|input| input.time) as f32;
    if car.off_at.is_some_and(|at| Instant::now() >= at) {
        car.off_at = None;
        car.power = false;
    }
    let color = (app.settings.car_color as usize).min(COLORS.len() - 1);
    let look = Look {
        rgb: COLORS[color].1,
        rainbow: color == RAINBOW,
        phase: time * 0.31,
        dim: DIMS[(app.settings.car_dim as usize).min(DIMS.len() - 1)],
        on: car.power,
    };
    let now = app.now_playing();

    // The chassis takes drags (moving the window); buttons are registered
    // after it, so they sit on top and take their own presses.
    let body = ui.interact(unit, Id::new("vicetune-car-body"), Sense::click_and_drag());
    if body.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }

    let mut events: Vec<(Btn, Ev)> = Vec::new();
    let mut add = |btn: Btn, ev: Option<Ev>| {
        if let Some(ev) = ev {
            events.push((btn, ev));
        }
    };
    add(Btn::Src, car.track(ui, g.r(66.0, 48.0, 118.0, 64.0), Btn::Src, false));
    add(Btn::Disp, car.track(ui, g.r(64.0, 132.0, 54.0, 44.0), Btn::Disp, false));
    add(Btn::Band, car.track(ui, g.r(66.0, 194.0, 118.0, 62.0), Btn::Band, false));
    add(Btn::Eq, car.track(ui, g.r(300.0, 110.0, 98.0, 84.0), Btn::Eq, false));
    add(Btn::Prev, car.track(ui, g.r(236.0, 233.0, 73.0, 26.0), Btn::Prev, true));
    add(Btn::Next, car.track(ui, g.r(309.0, 233.0, 73.0, 26.0), Btn::Next, true));
    add(Btn::Usb, car.track(ui, g.r(869.0, 98.0, 66.0, 102.0), Btn::Usb, false));
    for (index, x) in NUM_X.iter().enumerate() {
        let btn = Btn::Num(index as u8 + 1);
        add(btn, car.track(ui, g.r(x - 27.0, 233.0, 54.0, 26.0), btn, false));
    }
    // The resize grip in the bottom-right corner: drag to make the whole
    // radio bigger or smaller, keeping its shape.
    let grip_rect = g.r(966.0, 273.0, 30.0, 30.0);
    let grip = ui
        .interact(grip_rect, Id::new("vicetune-car-resize"), Sense::drag())
        .on_hover_cursor(egui::CursorIcon::ResizeNwSe);
    if car.resizing.is_none() && car.asked_width != Some(app.settings.car_width) {
        if car.asked_width.is_some() {
            resize_window(&ctx, app.settings.car_width);
        }
        car.asked_width = Some(app.settings.car_width);
    }
    if grip.drag_started() {
        if let Some(pointer) = grip.interact_pointer_pos() {
            car.resizing = Some((app.settings.car_width, pointer.x));
        }
    }
    if let (Some((width, from)), Some(pointer)) = (car.resizing, ctx.pointer_latest_pos()) {
        // The window grows from its top-left corner, so the pointer's x
        // inside it measures the new width directly.
        let wanted = window_size(width + pointer.x - from).x;
        if (wanted - full.width()).abs() >= 1.0 {
            resize_window(&ctx, wanted);
        }
        if grip.drag_stopped() || !ctx.input(|input| input.pointer.primary_down()) {
            car.resizing = None;
            app.settings.car_width = window_size(full.width()).x;
            app.actions.push(Action::SettingsChanged);
        }
    }
    let close_rect = g.r(962.0, 6.0, 30.0, 30.0);
    let show_close = ui.rect_contains_pointer(unit);
    if show_close {
        add(Btn::Close, car.track(ui, close_rect, Btn::Close, false));
    }

    // The knob: an endless encoder. Scroll or drag to turn, press to play
    // or pause. Each detent is one volume step.
    let knob_center = g.p(213.0, 155.0);
    let knob_rect = Rect::from_center_size(knob_center, Vec2::splat(g.s(150.0)));
    let knob = ui.interact(knob_rect, Id::new("vicetune-car-knob"), Sense::click_and_drag());
    let mut turns = 0i32;
    if knob.hovered() {
        car.scroll_acc += ctx.input(|input| {
            input
                .events
                .iter()
                .map(|event| match event {
                    egui::Event::MouseWheel { unit, delta, .. } => match unit {
                        egui::MouseWheelUnit::Point => delta.y,
                        egui::MouseWheelUnit::Line => delta.y * 30.0,
                        egui::MouseWheelUnit::Page => delta.y * 120.0,
                    },
                    _ => 0.0,
                })
                .sum::<f32>()
        });
        while car.scroll_acc >= 30.0 {
            turns += 1;
            car.scroll_acc -= 30.0;
            car.knob_target += DETENT;
        }
        while car.scroll_acc <= -30.0 {
            turns -= 1;
            car.scroll_acc += 30.0;
            car.knob_target -= DETENT;
        }
    }
    if let Some(pointer) = knob.interact_pointer_pos() {
        let angle = (pointer - knob_center).angle();
        if knob.drag_started() || car.drag_angle.is_none() {
            car.drag_angle = Some(angle);
        } else if knob.dragged() {
            let last = car.drag_angle.unwrap_or(angle);
            let mut delta = angle - last;
            if delta > std::f32::consts::PI {
                delta -= std::f32::consts::TAU;
            }
            if delta < -std::f32::consts::PI {
                delta += std::f32::consts::TAU;
            }
            car.drag_angle = Some(angle);
            // The knob follows the hand; volume moves a step per detent.
            car.knob_target += delta;
            car.knob_angle = car.knob_target;
            car.drag_acc += delta;
            while car.drag_acc > DETENT {
                turns += 1;
                car.drag_acc -= DETENT;
            }
            while car.drag_acc < -DETENT {
                turns -= 1;
                car.drag_acc += DETENT;
            }
        }
    } else {
        car.drag_angle = None;
        car.drag_acc = 0.0;
    }
    car.knob_angle += (car.knob_target - car.knob_angle) * 0.35;
    let knob_clicked = knob.clicked();

    // Keys while the radio is showing.
    let keys = ctx.input(|input| {
        let pressed = |key: Key| input.key_pressed(key);
        (
            pressed(Key::Escape),
            pressed(Key::Space) || pressed(Key::Enter),
            pressed(Key::ArrowUp) as i32 - pressed(Key::ArrowDown) as i32,
            pressed(Key::ArrowLeft),
            pressed(Key::ArrowRight),
            [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6]
                .map(|key| input.key_pressed(key)),
        )
    });
    // + and - make the radio bigger or smaller, a tenth at a time.
    let grow = ctx.input(|input| {
        (input.key_pressed(Key::Plus) || input.key_pressed(Key::Equals)) as i32
            - input.key_pressed(Key::Minus) as i32
    });
    if grow != 0 && car.resizing.is_none() {
        let width = window_size(app.settings.car_width * if grow > 0 { 1.1 } else { 1.0 / 1.1 }).x;
        if width != app.settings.car_width {
            app.settings.car_width = width;
            resize_window(&ctx, width);
            app.actions.push(Action::SettingsChanged);
            car.say(format!("SIZE {}%", (width / DEFAULT_WIDTH * 100.0).round()), 900);
        }
    }
    let (escape, space, arrows, left, right, digits) = keys;
    if left {
        events.push((Btn::Prev, Ev::Tap));
    }
    if right {
        events.push((Btn::Next, Ev::Tap));
    }
    for (index, pressed) in digits.iter().enumerate() {
        if *pressed {
            events.push((Btn::Num(index as u8 + 1), Ev::Tap));
        }
    }
    if arrows != 0 {
        car.knob_target += arrows as f32 * DETENT;
    }
    turns += arrows;

    // ---- act ----
    if escape {
        app.actions.push(Action::ToggleCarRadio);
    }
    let anything = knob_clicked || space || turns != 0 || !events.is_empty();
    if !car.power && car.off_at.is_none() && anything {
        // Any control switches a sleeping unit back on.
        if events.iter().any(|(btn, _)| *btn == Btn::Close) {
            app.actions.push(Action::ToggleCarRadio);
        }
        if std::mem::take(&mut car.resume) && !now.as_ref().is_some_and(|now| now.playing) {
            app.actions.push(Action::TogglePlay);
        }
        car.power_on();
    } else if car.off_at.is_none() {
        if knob_clicked || space {
            match &car.list {
                Some((items, index)) => {
                    let (name, uri) = items[*index].clone();
                    play_context(app, uri);
                    car.list = None;
                    car.say(name, 2000);
                }
                None => {
                    let playing = now.as_ref().is_some_and(|now| now.playing);
                    app.actions.push(Action::TogglePlay);
                    car.say(if playing { "PAUSE" } else { "PLAY" }, 800);
                }
            }
        }
        for (btn, ev) in events {
            if ev != Ev::Repeat {
                car.flash = Some((btn, Instant::now()));
            }
            act(app, car, now.as_ref(), btn, ev);
        }
        if turns != 0 {
            turn(app, car, now.as_ref(), turns);
        }
    }
    advance_tuning(app, car);

    // ---- paint ----
    let painter = ui.painter_at(full);
    paint_unit(ui, &painter, tex, g, look, car, now.as_ref());
    paint_display(&painter, tex, g, look, car, app, now.as_ref(), time);
    if show_close {
        let hovered = ui.rect_contains_pointer(close_rect);
        painter.circle_filled(
            close_rect.center(),
            g.s(12.0),
            Color32::from_white_alpha(if hovered { 50 } else { 22 }),
        );
        painter.text(
            close_rect.center(),
            Align2::CENTER_CENTER,
            "✕",
            theme::bold(g.s(12.0)),
            Color32::from_white_alpha(210),
        );
    }
    if show_close || car.resizing.is_some() {
        // Three short diagonal lines, as on a window's corner.
        let hovered = ui.rect_contains_pointer(grip_rect) || car.resizing.is_some();
        let colour = Color32::from_white_alpha(if hovered { 200 } else { 90 });
        let corner = grip_rect.right_bottom() - vec2(g.s(9.0), g.s(9.0));
        for step in 1..=3 {
            let d = g.s(5.0) * step as f32;
            painter.line_segment(
                [corner - vec2(d, 0.0), corner - vec2(0.0, d)],
                Stroke::new(g.s(1.6).max(1.0), colour),
            );
        }
    }
    if car.press.is_some() || ui.rect_contains_pointer(knob_rect) {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

const NUM_X: [f32; 6] = [435.0, 505.0, 584.0, 654.0, 734.0, 803.0];

fn play_context(app: &mut App, uri: String) {
    app.actions.push(Action::PlayContext {
        uri,
        offset_uri: None,
        offset_index: None,
    });
}

/// The playlists to step through: the library's, in its order.
fn library(app: &App) -> Vec<(String, String)> {
    app.library
        .playlists
        .get()
        .map(|playlists| {
            playlists
                .iter()
                .filter(|playlist| !playlist.uri.is_empty())
                .map(|playlist| (playlist.name.clone(), playlist.uri.clone()))
                .collect()
        })
        .unwrap_or_default()
}

fn turn(app: &mut App, car: &mut CarState, now: Option<&NowPlaying>, turns: i32) {
    if let Some((items, index)) = &mut car.list {
        let len = items.len() as i32;
        *index = ((*index as i32 + turns).rem_euclid(len)) as usize;
        return;
    }
    let Some(now) = now else {
        car.say("NO MEDIA", 1000);
        return;
    };
    let base = match car.pending_volume {
        Some((steps, at)) if at.elapsed() < Duration::from_millis(1500) => steps as i32,
        _ => (now.volume_percent as f32 * 35.0 / 100.0).round() as i32,
    };
    let steps = (base + turns).clamp(0, 35) as u8;
    car.pending_volume = Some((steps, Instant::now()));
    app.actions.push(Action::SetVolume(
        (steps as f32 * 100.0 / 35.0).round() as u8,
    ));
    car.say(format!("VOLUME {steps}"), 1100);
}

fn act(app: &mut App, car: &mut CarState, now: Option<&NowPlaying>, btn: Btn, ev: Ev) {
    match (btn, ev) {
        (Btn::Close, Ev::Tap) => app.actions.push(Action::ToggleCarRadio),
        (Btn::Src, Ev::Tap) => {
            app.actions.push(Action::RefreshDevices);
            let devices: Vec<(String, String, bool)> = app
                .devices
                .iter()
                .filter_map(|device| {
                    device
                        .id
                        .clone()
                        .map(|id| (id, device.name.clone(), device.is_active))
                })
                .collect();
            if devices.is_empty() {
                car.say("SPOTIFY", 1400);
            } else {
                let active = devices.iter().position(|device| device.2);
                let next = active.map_or(0, |index| (index + 1) % devices.len());
                let (id, name, _) = devices[next].clone();
                app.actions.push(Action::Transfer(id));
                car.say(name, 2200);
            }
        }
        (Btn::Src, Ev::Hold) => {
            car.list = None;
            car.press = None;
            car.say("GOOD BYE", 1200);
            car.off_at = Some(Instant::now() + Duration::from_millis(1200));
            car.resume = now.is_some_and(|now| now.playing);
            if car.resume {
                app.actions.push(Action::TogglePlay);
            }
        }
        (Btn::Disp, Ev::Tap) => {
            car.mode = (car.mode + 1) % MODES.len();
            car.say(mode_name(MODES[car.mode]), 900);
        }
        (Btn::Disp, Ev::Hold) => {
            let next = (app.settings.car_color as usize + 1) % COLORS.len();
            app.settings.car_color = next as u8;
            app.actions.push(Action::SettingsChanged);
            car.say(COLORS[next].0, 1200);
        }
        (Btn::Band, Ev::Tap) => {
            if car.list.is_some() {
                car.list = None;
                car.say("BACK", 700);
            } else {
                car.pmode = !car.pmode;
                if car.pmode {
                    let (name, freq) = STATIONS
                        .iter()
                        .copied()
                        .find(|(_, freq)| (*freq - car.freq).abs() < 0.05)
                        .unwrap_or(STATIONS[0]);
                    car.say(format!("FM {name} {freq:.1}"), 1400);
                } else {
                    car.say("MEDIA", 1000);
                }
            }
        }
        (Btn::Band, Ev::Hold) => {
            let next = (app.settings.car_dim as usize + 1) % DIMS.len();
            app.settings.car_dim = next as u8;
            app.actions.push(Action::SettingsChanged);
            car.say(["DIMMER OFF", "DIMMER MID", "DIMMER LOW"][next], 1200);
        }
        (Btn::Eq, Ev::Tap) => cycle_eq(app, car),
        (Btn::Eq, Ev::Hold) => {
            let items = library(app);
            if items.is_empty() {
                car.say("NO PLAYLISTS", 1400);
            } else {
                let current = app.playing_context_uri();
                let index = items
                    .iter()
                    .position(|(_, uri)| Some(uri) == current.as_ref())
                    .unwrap_or(0);
                car.list = Some((items, index));
                car.msg = None;
            }
        }
        (Btn::Prev, Ev::Tap) => {
            if car.list.is_some() {
                turn(app, car, now, -1);
            } else {
                app.actions.push(Action::Previous);
            }
        }
        (Btn::Next, Ev::Tap) => {
            if car.list.is_some() {
                turn(app, car, now, 1);
            } else {
                app.actions.push(Action::Next);
            }
        }
        (Btn::Prev, Ev::Hold | Ev::Repeat) => {
            app.actions.push(Action::SeekBy(-10_000));
            car.say("<<", 500);
        }
        (Btn::Next, Ev::Hold | Ev::Repeat) => {
            app.actions.push(Action::SeekBy(10_000));
            car.say(">>", 500);
        }
        (Btn::Usb, Ev::Tap) => car.say("NO DEVICE", 1400),
        (Btn::Num(n), Ev::Hold) => {
            store_preset(app, car, now, n);
            if car.msg.as_ref().is_some_and(|(text, _)| text.ends_with("MEMO")) {
                let (name, freq) = STATIONS[n as usize - 1];
                car.say(format!("{name} {freq:.1} MEMO"), 1500);
            }
        }
        (Btn::Num(n), Ev::Tap) if car.pmode => recall_preset(app, car, n),
        (Btn::Num(1), Ev::Tap) => step_playlist(app, car, -1),
        (Btn::Num(2), Ev::Tap) => step_playlist(app, car, 1),
        (Btn::Num(3), Ev::Tap) => match now {
            Some(now) if !now.is_episode && now.uri.starts_with("spotify:track:") => {
                let saved = app.is_saved(&now.uri).unwrap_or(false);
                app.actions.push(Action::ToggleSaved(now.uri.clone()));
                car.say(if saved { "REMOVED" } else { "♥ LIKED" }, 1300);
            }
            _ => car.say("NO TRACK", 1000),
        },
        (Btn::Num(4), Ev::Tap) => {
            if let Some((items, index)) = &car.list {
                let (name, uri) = items[*index].clone();
                play_context(app, uri);
                car.list = None;
                car.say(name, 2000);
            } else {
                let playing = now.is_some_and(|now| now.playing);
                app.actions.push(Action::TogglePlay);
                car.say(if playing { "PAUSE" } else { "PLAY" }, 800);
            }
        }
        (Btn::Num(5), Ev::Tap) => {
            let on = !now.is_some_and(|now| now.shuffle);
            app.actions.push(Action::ToggleShuffle);
            car.say(if on { "RANDOM ON" } else { "RANDOM OFF" }, 1200);
        }
        (Btn::Num(6), Ev::Tap) => {
            let next = match now.map(|now| now.repeat) {
                Some(RepeatMode::Off) | None => "REPEAT ALL",
                Some(RepeatMode::Context) => "REPEAT ONE",
                Some(RepeatMode::Track) => "REPEAT OFF",
            };
            app.actions.push(Action::CycleRepeat);
            car.say(next, 1200);
        }
        _ => {}
    }
}

/// EQ steps through ViceTune's sound modes, a few classic styles, then off,
/// as a head unit's EQ key does. It shapes the sound of the built-in player
/// on this computer.
const RADIO_EQ: [&str; 9] = [
    "Car Speakers",
    "Bass Boost",
    "Club Night",
    "Rock",
    "Pop",
    "Dance",
    "Live",
    "Classical",
    "Soft",
];

fn cycle_eq(app: &mut App, car: &mut CarState) {
    let presets = crate::eq::PRESETS;
    let index_of = |name: &str| presets.iter().position(|preset| preset.name == name);
    let current = app
        .settings
        .eq_on
        .then(|| {
            RADIO_EQ.iter().position(|name| {
                index_of(name).is_some_and(|index| presets[index].bands_db == app.settings.eq_bands_db)
            })
        })
        .flatten();
    let next = match current {
        None => Some(0),
        Some(step) if step + 1 < RADIO_EQ.len() => Some(step + 1),
        Some(_) => None,
    };
    match next.and_then(|step| index_of(RADIO_EQ[step])) {
        Some(index) => {
            app.actions.push(Action::ApplyEqPreset(index));
            car.say(format!("EQ {}", presets[index].name), 1600);
        }
        None => {
            if app.settings.eq_on {
                app.actions.push(Action::ToggleEq);
            }
            car.say("EQ OFF", 1200);
        }
    }
}

fn step_playlist(app: &mut App, car: &mut CarState, by: i32) {
    let items = library(app);
    if items.is_empty() {
        car.say("NO PLAYLISTS", 1400);
        return;
    }
    let current = app.playing_context_uri();
    let index = match items
        .iter()
        .position(|(_, uri)| Some(uri) == current.as_ref())
    {
        Some(index) => (index as i32 + by).rem_euclid(items.len() as i32) as usize,
        None if by > 0 => 0,
        None => items.len() - 1,
    };
    let (name, uri) = items[index].clone();
    play_context(app, uri);
    car.say(name, 2200);
}

fn store_preset(app: &mut App, car: &mut CarState, now: Option<&NowPlaying>, n: u8) {
    let context = app.playing_context_uri().filter(|uri| !uri.is_empty());
    let preset = match (context, now) {
        (Some(uri), now) => {
            let name = library(app)
                .into_iter()
                .find(|(_, playlist)| *playlist == uri)
                .map(|(name, _)| name)
                .or_else(|| now.map(|now| now.album_name.clone()))
                .unwrap_or_else(|| "PRESET".to_owned());
            Some(CarPreset { uri, name })
        }
        (None, Some(now)) => now.album_id.as_ref().map(|id| CarPreset {
            uri: format!("spotify:album:{id}"),
            name: now.album_name.clone(),
        }),
        (None, None) => None,
    };
    let Some(preset) = preset else {
        car.say("NOTHING TO STORE", 1400);
        return;
    };
    let slot = n as usize - 1;
    let presets = &mut app.settings.car_presets;
    if presets.len() < PRESETS {
        presets.resize(PRESETS, None);
    }
    presets[slot] = Some(preset);
    app.actions.push(Action::SettingsChanged);
    car.say(format!("P{n} MEMO"), 1400);
}

fn recall_preset(app: &mut App, car: &mut CarState, n: u8) {
    let preset = app
        .settings
        .car_presets
        .get(n as usize - 1)
        .cloned()
        .flatten();
    let station = n as usize - 1;
    let (_, freq) = STATIONS[station];
    // The static is real sound when this computer plays; the dial turns
    // either way.
    crate::sink::play_static(TUNE.as_millis() as u32);
    car.msg = None;
    car.queued = None;
    car.tuning = Some(Tuning {
        from: car.freq,
        to: freq,
        start: Instant::now(),
        // An empty preset is the station's own sound: the listener's
        // playlist that matches its mood, or Spotify's.
        label: preset.as_ref().map_or_else(
            || crate::radio::STATIONS[station].mood.to_uppercase(),
            |preset| preset.name.clone(),
        ),
        uri: preset.map(|preset| preset.uri),
        station,
        played: false,
    });
    car.freq = freq;
}

/// Moves a dial turn along: starts the station's music under the static,
/// then names the station and what is on it.
fn advance_tuning(app: &mut App, car: &mut CarState) {
    let Some(tuning) = &mut car.tuning else {
        return;
    };
    let elapsed = tuning.start.elapsed();
    if !tuning.played && elapsed >= TUNE_PLAY {
        tuning.played = true;
        let station = tuning.station;
        match tuning.uri.clone() {
            Some(uri) => {
                play_context(app, uri.clone());
                app.tune_in(station, Some(uri));
            }
            None => app.play_station_mood(station),
        }
    }
    if elapsed >= TUNE {
        let (name, freq) = STATIONS[tuning.station];
        let label = tuning.label.clone();
        car.tuning = None;
        car.say(format!("{name} {freq:.1}"), 1300);
        car.queued = Some((label, 1800));
    }
}

// ---------------------------------------------------------------- shading

fn grey(level: u8) -> Color32 {
    Color32::from_gray(level)
}

fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, (a as f32 * alpha.clamp(0.0, 1.0)) as u8)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()))
}

/// A rounded rectangle shaded from `top` to `bottom`.
fn shaded(painter: &Painter, tex: Tex, rect: Rect, radius: f32, top: Color32, bottom: Color32) {
    painter.rect_filled(rect, radius, bottom);
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.add(RectShape::filled(rect, radius, top).with_texture(tex.fade, uv));
}

/// Light fading upward from the bottom edge (uv flipped).
fn shaded_up(painter: &Painter, tex: Tex, rect: Rect, radius: f32, color: Color32) {
    let uv = Rect::from_min_max(pos2(0.0, 1.0), pos2(1.0, 0.0));
    painter.add(RectShape::filled(rect, radius, color).with_texture(tex.fade, uv));
}

/// A soft round glow, `radius` to where it fades out.
fn glow(painter: &Painter, tex: Tex, center: Pos2, size: Vec2, color: Color32) {
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(tex.glow, Rect::from_center_size(center, size), uv, color);
}

/// A quadrilateral shaded top to bottom (the slanted keys).
fn shaded_quad(painter: &Painter, points: [Pos2; 4], top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(points[0], top);
    mesh.colored_vertex(points[1], top);
    mesh.colored_vertex(points[2], bottom);
    mesh.colored_vertex(points[3], bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// Backlit printing: the legend with its light bleeding around it.
fn lit_text(
    painter: &Painter,
    tex: Tex,
    g: Geo,
    look: Look,
    (x, y): (f32, f32),
    label: &str,
    size: f32,
    boost: f32,
) {
    let color = look.at(x);
    let strength = look.glow() * (0.32 + boost * 0.5);
    if strength > 0.0 {
        let width = g.s(size * 0.62 * label.chars().count() as f32 + size * 1.4);
        glow(painter, tex, g.p(x, y), vec2(width, g.s(size * 2.6)), with_alpha(look.at(x), strength));
    }
    let color = if boost > 0.0 { mix(color, Color32::WHITE, boost * 0.45) } else { color };
    painter.text(g.p(x, y), Align2::CENTER_CENTER, label, theme::bold(g.s(size)), color);
}

/// Silver screen-printed lettering on the plastic.
fn print(painter: &Painter, g: Geo, x: f32, y: f32, label: &str, size: f32) {
    painter.text(g.p(x, y + 0.6), Align2::CENTER_CENTER, label, theme::bold(g.s(size)), grey(0));
    painter.text(g.p(x, y), Align2::CENTER_CENTER, label, theme::bold(g.s(size)), grey(178));
}

/// A raised plastic key: shadow, shaded body, a lit top edge; pressed, it
/// sinks and darkens.
fn key(painter: &Painter, tex: Tex, g: Geo, rect: Rect, radius: f32, pressed: bool) -> Rect {
    let r = g.s(radius);
    painter.rect_filled(rect.translate(vec2(0.0, g.s(2.5))).expand(g.s(1.0)), r, Color32::from_black_alpha(170));
    let rect = if pressed { rect.translate(vec2(0.0, g.s(1.6))) } else { rect };
    painter.rect_filled(rect.expand(g.s(1.2)), r + g.s(1.0), grey(4));
    let (top, bottom) = if pressed { (grey(30), grey(16)) } else { (grey(52), grey(20)) };
    shaded(painter, tex, rect, r, top, bottom);
    if !pressed {
        painter.line_segment(
            [rect.left_top() + vec2(r, g.s(0.8)), rect.right_top() + vec2(-r, g.s(0.8))],
            Stroke::new(g.s(1.0), Color32::from_white_alpha(46)),
        );
    }
    rect
}

/// A slanted key, as along the bottom row.
fn slanted_key(painter: &Painter, g: Geo, x: f32, y: f32, w: f32, h: f32, pressed: bool) -> Pos2 {
    let lean = h * 0.45;
    let dy = if pressed { 1.6 } else { 0.0 };
    let corners = |dx: f32, dy: f32| {
        [
            g.p(x + lean + dx, y + dy),
            g.p(x + w + dx, y + dy),
            g.p(x + w - lean + dx, y + h + dy),
            g.p(x + dx, y + h + dy),
        ]
    };
    painter.add(Shape::convex_polygon(corners(0.0, 2.8).to_vec(), Color32::from_black_alpha(170), Stroke::NONE));
    painter.add(Shape::convex_polygon(corners(0.0, dy).to_vec(), grey(4), Stroke::new(g.s(2.2), grey(4))));
    let (top, bottom) = if pressed { (grey(28), grey(15)) } else { (grey(50), grey(19)) };
    shaded_quad(painter, corners(0.0, dy), top, bottom);
    if !pressed {
        let [a, b, ..] = corners(0.0, dy);
        painter.line_segment(
            [a + vec2(g.s(2.0), g.s(0.8)), b + vec2(-g.s(2.0), g.s(0.8))],
            Stroke::new(g.s(1.0), Color32::from_white_alpha(42)),
        );
    }
    g.p(x + w / 2.0, y + h / 2.0 + dy)
}

// ---------------------------------------------------------------- the unit

fn paint_unit(ui: &Ui, painter: &Painter, tex: Tex, g: Geo, look: Look, car: &CarState, now: Option<&NowPlaying>) {
    // Chassis: moulded black plastic with a soft top light.
    let unit = g.r(0.0, 0.0, W, H);
    let radius = g.s(14.0);
    shaded(painter, tex, unit, radius, grey(40), grey(9));
    painter.rect_stroke(unit, radius, Stroke::new(g.s(1.2), Color32::from_white_alpha(18)), StrokeKind::Inside);

    // The detachable faceplate: gloss piano black in a recess.
    let face = g.r(45.0, 31.0, 905.0, 256.0);
    painter.rect_filled(face.expand(g.s(4.0)), g.s(20.0), grey(3));
    shaded(painter, tex, face, g.s(16.0), grey(30), grey(7));
    shaded_up(painter, tex, face, g.s(16.0), Color32::from_white_alpha(10));
    painter.rect_stroke(face, g.s(16.0), Stroke::new(g.s(1.0), Color32::from_white_alpha(30)), StrokeKind::Inside);
    // A sheen across the gloss.
    painter.add(Shape::convex_polygon(
        vec![g.p(250.0, 33.0), g.p(470.0, 33.0), g.p(380.0, 285.0), g.p(300.0, 285.0)],
        Color32::from_white_alpha(5),
        Stroke::NONE,
    ));
    // The brushed strip along the top.
    shaded(painter, tex, g.r(236.0, 49.0, 682.0, 15.0), g.s(5.0), grey(64), grey(26));
    painter.rect_stroke(g.r(236.0, 49.0, 682.0, 15.0), g.s(5.0), Stroke::new(g.s(1.0), grey(8)), StrokeKind::Outside);

    // SRC
    let src = key(painter, tex, g, g.r(66.0, 48.0, 118.0, 64.0), 9.0, car.pressed(Btn::Src));
    let bar_y = src.min.y + g.s(10.0);
    let bar = Rect::from_min_size(pos2(src.min.x + g.s(15.0), bar_y), vec2(g.s(66.0), g.s(4.0)));
    glow(painter, tex, bar.center(), bar.size() * vec2(1.5, 5.0), with_alpha(look.at(110.0), look.glow() * 0.5));
    painter.rect_filled(bar, g.s(2.0), look.at(110.0));
    let dy = (src.min.y - g.p(0.0, 48.0).y) / g.k;
    lit_text(painter, tex, g, look, (110.0, 82.0 + dy), "SRC", 21.0, car.flashing(Btn::Src));
    print(painter, g, 110.0, 101.0 + dy, "↔OFF", 9.0);

    // DISP (the phone key)
    let disp = key(painter, tex, g, g.r(64.0, 132.0, 54.0, 44.0), 7.0, car.pressed(Btn::Disp));
    let dy = (disp.min.y - g.p(0.0, 132.0).y) / g.k;
    let phone = look.at(91.0);
    let boost = car.flashing(Btn::Disp);
    glow(painter, tex, g.p(91.0, 152.0 + dy), vec2(g.s(46.0), g.s(22.0)), with_alpha(phone, look.glow() * (0.35 + boost * 0.4)));
    painter.line_segment([g.p(82.0, 150.0 + dy), g.p(100.0, 150.0 + dy)], Stroke::new(g.s(4.5), phone));
    painter.circle_filled(g.p(82.0, 153.5 + dy), g.s(3.4), phone);
    painter.circle_filled(g.p(100.0, 153.5 + dy), g.s(3.4), phone);
    print(painter, g, 91.0, 167.0 + dy, "↔DISP", 8.0);

    // BAND / back
    let band = key(painter, tex, g, g.r(66.0, 194.0, 118.0, 62.0), 9.0, car.pressed(Btn::Band));
    let dy = (band.min.y - g.p(0.0, 194.0).y) / g.k;
    print(painter, g, 108.0, 205.0 + dy, "BAND /", 8.5);
    print(painter, g, 108.0, 216.0 + dy, "↔DIMMER", 8.5);
    let back = look.at(110.0);
    let boost = car.flashing(Btn::Band);
    glow(painter, tex, g.p(108.0, 231.0 + dy), vec2(g.s(50.0), g.s(22.0)), with_alpha(back, look.glow() * (0.35 + boost * 0.4)));
    let stroke = Stroke::new(g.s(2.8), back);
    painter.line_segment([g.p(96.0, 229.0 + dy), g.p(118.0, 229.0 + dy)], stroke);
    painter.line_segment([g.p(96.0, 229.0 + dy), g.p(102.0, 224.0 + dy)], stroke);
    painter.line_segment([g.p(96.0, 229.0 + dy), g.p(102.0, 234.0 + dy)], stroke);
    painter.line_segment([g.p(118.0, 229.0 + dy), g.p(118.0, 237.0 + dy)], stroke);
    let bar = g.r(82.0, 244.0 + dy, 72.0, 4.0);
    glow(painter, tex, bar.center(), bar.size() * vec2(1.5, 5.0), with_alpha(look.at(115.0), look.glow() * 0.5));
    painter.rect_filled(bar, g.s(2.0), look.at(115.0));

    // EQ: a backlit translucent capsule, partly under the knob.
    let pressed = car.pressed(Btn::Eq);
    let eq = g.r(268.0, 110.0, 130.0, 84.0).translate(vec2(0.0, if pressed { g.s(1.5) } else { 0.0 }));
    painter.rect_filled(g.r(262.0, 104.0, 142.0, 96.0), g.s(48.0), grey(3));
    glow(painter, tex, eq.center(), eq.size() * vec2(1.5, 1.9), with_alpha(look.at(333.0), look.glow() * 0.45));
    let lit = look.at(333.0);
    let boost = car.flashing(Btn::Eq);
    let lit = if boost > 0.0 { mix(lit, Color32::WHITE, boost * 0.35) } else { lit };
    shaded(painter, tex, eq, g.s(42.0), mix(lit, Color32::WHITE, 0.25), mix(lit, Color32::BLACK, 0.35));
    // Glass on top of the light.
    shaded(painter, tex, eq.shrink2(vec2(g.s(10.0), g.s(6.0))).translate(vec2(0.0, -g.s(4.0))), g.s(34.0), Color32::from_white_alpha(70), Color32::TRANSPARENT);
    painter.rect_stroke(eq, g.s(42.0), Stroke::new(g.s(1.5), Color32::from_black_alpha(160)), StrokeKind::Inside);
    painter.text(g.p(347.0, 153.0), Align2::CENTER_CENTER, "EQ", theme::bold(g.s(20.0)), Color32::from_black_alpha(200));
    for (index, height) in [5.0, 8.0, 11.0, 14.0, 9.0].iter().enumerate() {
        let x = 364.0 + index as f32 * 4.0;
        painter.rect_filled(g.r(x, 160.0 - height, 2.6, *height), 0.0, Color32::from_black_alpha(190));
    }
    print(painter, g, 333.0, 100.0, "↔LIST", 9.0);

    paint_knob(painter, tex, g, look, car);

    // MIC, logo, Bluetooth lamp
    painter.circle_filled(g.p(309.0, 75.0), g.s(4.2), grey(0));
    painter.circle_stroke(g.p(309.0, 75.0), g.s(4.2), Stroke::new(g.s(1.0), grey(70)));
    painter.text(g.p(317.0, 75.0), Align2::LEFT_CENTER, "MIC", theme::bold(g.s(9.0)), grey(178));
    let logo = theme::bold(g.s(26.0));
    painter.text(g.p(506.0, 82.0), Align2::CENTER_CENTER, "ViceTune", logo.clone(), grey(0));
    painter.text(g.p(505.0, 80.5), Align2::CENTER_CENTER, "ViceTune", logo, grey(214));
    let remote = now.is_some_and(|now| !now.local);
    let bt = if remote && car.power { Color32::from_rgb(150, 170, 255) } else { grey(96) };
    if remote && car.power {
        glow(painter, tex, g.p(855.0, 79.0), vec2(g.s(30.0), g.s(24.0)), Color32::from_rgba_unmultiplied(90, 120, 255, 80));
    }
    painter.text(g.p(855.0, 79.0), Align2::CENTER_CENTER, "BT", theme::bold(g.s(10.0)), bt);

    // USB port under its rubber flap
    let usb = g.r(869.0, 98.0, 66.0, 102.0);
    painter.rect_filled(usb.expand(g.s(2.0)), g.s(5.0), grey(2));
    shaded(painter, tex, usb, g.s(4.0), grey(38), grey(14));
    painter.rect_stroke(usb, g.s(4.0), Stroke::new(g.s(1.0), Color32::from_white_alpha(26)), StrokeKind::Inside);
    painter.rect_filled(g.r(879.0, 107.0, 40.0, 84.0), g.s(3.0), grey(9));
    print(painter, g, 899.0, 149.0, "USB", 9.0);
    print(painter, g, 902.0, 226.0, "VT-S1BT", 9.5);

    // The lit legends and lines above the bottom keys
    lit_text(painter, tex, g, look, (314.0, 214.0), "TRACK", 9.5, 0.0);
    rule(painter, tex, g, look, 291.0, 96.0);
    icon(ui, g, Icon::ChevronUp, 447.0, 213.0, 14.0, look.at(447.0));
    icon(ui, g, Icon::ChevronDown, 516.0, 213.0, 14.0, look.at(516.0));
    rule(painter, tex, g, look, 426.0, 112.0);
    icon(ui, g, Icon::PlayFilled, 657.0, 213.0, 10.0, look.at(657.0));
    icon(ui, g, Icon::PauseFilled, 670.0, 213.0, 10.0, look.at(670.0));
    rule(painter, tex, g, look, 577.0, 110.0);
    icon(ui, g, Icon::Shuffle, 746.0, 213.0, 13.0, look.at(746.0));
    icon(ui, g, Icon::Repeat, 816.0, 213.0, 13.0, look.at(816.0));
    rule(painter, tex, g, look, 725.0, 111.0);

    // Track key: two slanted halves
    for (index, (btn, glyph)) in [(Btn::Prev, Icon::SkipBackFilled), (Btn::Next, Icon::SkipForwardFilled)]
        .into_iter()
        .enumerate()
    {
        let x = 236.0 + index as f32 * 73.0;
        let center = slanted_key(painter, g, x, 233.0, 72.0, 26.0, car.pressed(btn));
        let boost = car.flashing(btn);
        glow(painter, tex, center, vec2(g.s(40.0), g.s(24.0)), with_alpha(look.at(x + 36.0), look.glow() * (0.3 + boost * 0.5)));
        let rect = Rect::from_center_size(center, Vec2::splat(g.s(13.0)));
        glyph.image(look.at(x + 36.0), g.s(13.0)).paint_at(ui, rect);
    }
    // Keys 1 to 6
    for (index, x) in NUM_X.iter().enumerate() {
        let btn = Btn::Num(index as u8 + 1);
        let center = slanted_key(painter, g, x - 27.0, 233.0, 54.0, 26.0, car.pressed(btn));
        let label = (index + 1).to_string();
        let boost = car.flashing(btn);
        let color = look.at(*x);
        glow(painter, tex, center, vec2(g.s(34.0), g.s(30.0)), with_alpha(color, look.glow() * (0.3 + boost * 0.5)));
        let color = if boost > 0.0 { mix(color, Color32::WHITE, boost * 0.45) } else { color };
        painter.text(center + vec2(g.s(1.0), 0.0), Align2::CENTER_CENTER, label, theme::bold(g.s(16.0)), color);
    }
}

fn rule(painter: &Painter, tex: Tex, g: Geo, look: Look, x: f32, w: f32) {
    let line = g.r(x, 221.0, w, 1.4);
    glow(painter, tex, line.center(), vec2(line.width() * 1.15, g.s(10.0)), with_alpha(look.at(x + w / 2.0), look.glow() * 0.35));
    painter.rect_filled(line, 0.0, look.at(x + w / 2.0));
}

fn icon(ui: &Ui, g: Geo, glyph: Icon, x: f32, y: f32, size: f32, color: Color32) {
    let rect = Rect::from_center_size(g.p(x, y), Vec2::splat(g.s(size)));
    glyph.image(color, g.s(size)).paint_at(ui, rect);
}

/// The volume knob: a bezel, the light pipe ring, and a brushed aluminium
/// cap with a knurled grip that turns with every detent.
fn paint_knob(painter: &Painter, tex: Tex, g: Geo, look: Look, car: &CarState) {
    let center = g.p(213.0, 155.0);
    let angle = car.knob_angle;
    // Bezel and its shadow on the faceplate
    painter.circle_filled(center + vec2(0.0, g.s(3.0)), g.s(92.0), Color32::from_black_alpha(160));
    painter.circle_filled(center, g.s(90.0), grey(6));
    painter.circle_stroke(center, g.s(89.0), Stroke::new(g.s(1.5), Color32::from_white_alpha(22)));
    painter.circle_stroke(center, g.s(80.0), Stroke::new(g.s(10.0), grey(14)));
    // The light pipe
    let ring = look.at(213.0);
    glow(painter, tex, center, Vec2::splat(g.s(205.0)), with_alpha(ring, look.glow() * 0.55));
    painter.circle_filled(center, g.s(66.0), grey(4));
    painter.circle_stroke(center, g.s(72.0), Stroke::new(g.s(6.5), ring));
    painter.circle_stroke(center, g.s(72.0), Stroke::new(g.s(2.0), with_alpha(mix(ring, Color32::WHITE, 0.55), look.glow())));
    // The cap: brushed aluminium, a fan whose shade depends on the angle,
    // so its highlights stay put while the grip turns under them.
    let cap = g.s(61.0);
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, grey(62));
    let steps = 96;
    for step in 0..=steps {
        let a = step as f32 / steps as f32 * std::f32::consts::TAU;
        let light = 0.5 + 0.5 * (2.0 * a - 0.9).cos();
        let shade = (28.0 + 60.0 * light * light) as u8;
        mesh.colored_vertex(center + vec2(a.cos(), a.sin()) * cap, grey(shade));
    }
    for step in 0..steps {
        mesh.add_triangle(0, step + 1, step + 2);
    }
    painter.add(Shape::mesh(mesh));
    // Knurled grip around the rim, turning with the knob
    let ridges = 60;
    for ridge in 0..ridges {
        let a = angle + ridge as f32 / ridges as f32 * std::f32::consts::TAU;
        let dir = vec2(a.cos(), a.sin());
        let light = 0.5 + 0.5 * (2.0 * a - 0.9).cos();
        let color = if ridge % 2 == 0 { grey((18.0 + 30.0 * light) as u8) } else { grey((40.0 + 70.0 * light) as u8) };
        painter.line_segment([center + dir * (cap - g.s(7.0)), center + dir * cap], Stroke::new(g.s(2.2), color));
    }
    painter.circle_stroke(center, cap, Stroke::new(g.s(1.2), grey(10)));
    painter.circle_stroke(center, cap - g.s(7.5), Stroke::new(g.s(1.0), Color32::from_black_alpha(120)));
    // Concentric machining on the face
    for ring_index in 0..7 {
        let r = g.s(8.0 + ring_index as f32 * 6.5);
        painter.circle_stroke(center, r, Stroke::new(g.s(0.6), Color32::from_black_alpha(36)));
    }
    painter.circle_filled(center, g.s(7.0), grey(38));
    painter.circle_stroke(center, g.s(7.0), Stroke::new(g.s(1.0), Color32::from_black_alpha(100)));
    // The pointer dimple, lit
    let mark = angle - std::f32::consts::FRAC_PI_2;
    let dot = center + vec2(mark.cos(), mark.sin()) * g.s(44.0);
    glow(painter, tex, dot, Vec2::splat(g.s(16.0)), with_alpha(look.at(213.0), look.glow() * 0.7));
    painter.circle_filled(dot, g.s(2.8), look.at(213.0));
}

// ---------------------------------------------------------------- display

#[allow(clippy::too_many_arguments)]
fn paint_display(
    painter: &Painter,
    tex: Tex,
    g: Geo,
    look: Look,
    car: &mut CarState,
    app: &mut App,
    now: Option<&NowPlaying>,
    time: f32,
) {
    let rect = g.r(454.0, 95.0, 361.0, 90.0);
    // Recessed into the faceplate: a dark lip above, a light one below.
    painter.rect_filled(rect.expand(g.s(4.0)), g.s(8.0), grey(2));
    painter.line_segment(
        [rect.left_bottom() + vec2(g.s(4.0), g.s(4.0)), rect.right_bottom() + vec2(-g.s(4.0), g.s(4.0))],
        Stroke::new(g.s(1.0), Color32::from_white_alpha(30)),
    );
    shaded(painter, tex, rect, g.s(5.0), Color32::from_rgb(10, 12, 16), Color32::from_rgb(3, 4, 6));

    let awake = car.power || car.off_at.is_some();
    let dim = look.dim;
    // Indicators along the top.
    let indicator = |on: bool| {
        if on && awake {
            Color32::from_rgba_unmultiplied(236, 242, 255, (240.0 * dim) as u8)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 12)
        }
    };
    let eq_on = app.settings.eq_on;
    let shuffle = now.is_some_and(|now| now.shuffle);
    let repeat = now.map_or(RepeatMode::Off, |now| now.repeat);
    let playing = now.is_some_and(|now| now.playing);
    for (x, label, on) in [
        (468.0, "P.CH", car.pmode),
        (500.0, "LIST", car.list.is_some()),
        (529.0, "EQ", eq_on),
        (551.0, "▶", playing),
        (683.0, "FM", car.pmode || car.tuning.is_some()),
        (705.0, "RDM", shuffle),
        (737.0, if repeat == RepeatMode::Track { "RPT 1" } else { "RPT" }, repeat != RepeatMode::Off),
        (776.0, "SPTFY", true),
    ] {
        painter.text(g.p(x, 104.0), Align2::LEFT_CENTER, label, theme::bold(g.s(7.5)), indicator(on));
    }
    // The temperature outside, as car stereos show it.
    if awake && app.settings.car_temperature && let Some(weather) = &app.weather.now {
        painter.text(g.p(640.0, 104.0), Align2::CENTER_CENTER, weather.temperature_text(), theme::bold(g.s(7.5)), indicator(true));
    }

    // The dot matrix: ghost cells always faintly visible, lit dots with bloom.
    let (grid, brightness) = frame(car, app, now, time);
    let pitch = (g.s(361.0) * 0.94 / COLS as f32).min(g.s(90.0) * 0.64 / ROWS as f32);
    let origin = pos2(
        rect.center().x - pitch * COLS as f32 / 2.0 + pitch / 2.0,
        rect.min.y + rect.height() * 0.6 - pitch * ROWS as f32 / 2.0 + pitch / 2.0,
    );
    let radius = pitch * 0.37;
    // The dots flare on the beat.
    let beat = if playing { app.vibe.pulse() } else { 0.0 };
    let level = (dim * brightness * (0.85 + 0.15 * beat)).min(1.0);
    let ghost = Color32::from_rgba_unmultiplied(170, 190, 220, 14);
    let on = Color32::from_rgba_unmultiplied(238, 244, 255, (255.0 * level) as u8);
    let bloom = Color32::from_rgba_unmultiplied(190, 215, 255, ((70.0 + 90.0 * beat) * level) as u8);
    for (x, column) in grid.iter().enumerate() {
        for (y, &dot) in column.iter().enumerate() {
            let center = origin + vec2(x as f32 * pitch, y as f32 * pitch);
            if dot {
                glow(painter, tex, center, Vec2::splat(pitch * 2.6), bloom);
            }
        }
    }
    for (x, column) in grid.iter().enumerate() {
        for (y, &dot) in column.iter().enumerate() {
            let center = origin + vec2(x as f32 * pitch, y as f32 * pitch);
            painter.circle_filled(center, radius, if dot { on } else { ghost });
        }
    }

    // Glass: a soft reflection across the top half, and the edge of the pane.
    painter.add(Shape::convex_polygon(
        vec![
            rect.left_top() + vec2(g.s(2.0), g.s(2.0)),
            rect.right_top() + vec2(-g.s(2.0), g.s(2.0)),
            rect.right_top() + vec2(-g.s(2.0), g.s(18.0)),
            rect.left_top() + vec2(g.s(2.0), g.s(40.0)),
        ],
        Color32::from_white_alpha(7),
        Stroke::NONE,
    ));
    painter.rect_stroke(rect, g.s(5.0), Stroke::new(g.s(1.0), Color32::from_white_alpha(14)), StrokeKind::Inside);
}

type Grid = [[bool; ROWS]; COLS];

/// A small stable pseudo-random number in 0..1.
fn noise(seed: u32) -> f32 {
    let mut x = seed ^ 0x9E37_79B9;
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x & 0xFFFF) as f32 / 65535.0
}

/// What the dots show this frame, and how bright (the clock of a sleeping
/// unit glows faintly).
fn frame(car: &mut CarState, app: &mut App, now: Option<&NowPlaying>, time: f32) -> (Grid, f32) {
    let mut grid = [[false; ROWS]; COLS];
    if !car.power && car.off_at.is_none() {
        let clock = jiff::Zoned::now().strftime("%H:%M").to_string();
        place(&mut grid, &clock, car, true);
        return (grid, 0.28);
    }
    if let Some(tuning) = &car.tuning {
        // The dial sweeping, with a little overshoot as it settles, and
        // flecks of noise that fade as the station comes in.
        let t = (tuning.start.elapsed().as_secs_f32() / TUNE.as_secs_f32()).min(1.0);
        let ease = 1.0 - (1.0 - t).powi(3);
        let wobble = (t * 18.0).sin() * 0.25 * (1.0 - t);
        let freq = tuning.from + (tuning.to - tuning.from) * ease + wobble;
        place(&mut grid, &format!("FM {freq:5.1}"), car, true);
        let seed = (time * 30.0) as u32;
        for (x, column) in grid.iter_mut().enumerate() {
            for (y, dot) in column.iter_mut().enumerate() {
                let noise = noise(seed.wrapping_mul(2654435761) ^ (x as u32 * 977 + y as u32 * 131));
                if noise < 0.14 * (1.0 - t) {
                    *dot = !*dot;
                }
            }
        }
        return (grid, 1.0);
    }
    let mut message = match &car.msg {
        Some((text, until)) if Instant::now() < *until => Some(text.clone()),
        _ => {
            car.msg = None;
            None
        }
    };
    if message.is_none() {
        if let Some((text, ms)) = car.queued.take() {
            car.say(text.clone(), ms);
            message = Some(text);
        }
    }
    let greeting = match car.boot {
        Some(at) if at.elapsed() < Duration::from_millis(900) => Some("HELLO".to_owned()),
        Some(at) if at.elapsed() < Duration::from_millis(1900) => Some("SPOTIFY".to_owned()),
        _ => {
            car.boot = None;
            None
        }
    };
    let mode = MODES[car.mode];
    let text = message.or(greeting);
    if text.is_none() && car.list.is_none() && mode == Mode::Spectrum {
        spectrum(car, app, now, time, &mut grid);
        return (grid, 1.0);
    }
    let text = text.unwrap_or_else(|| current_text(car, app, now, mode));
    place(&mut grid, &text, car, false);
    (grid, 1.0)
}

/// Puts `text` on the dots: centred if it fits, scrolling otherwise.
fn place(grid: &mut Grid, text: &str, car: &mut CarState, still: bool) {
    if text != car.marquee.0 {
        car.marquee = (text.to_owned(), Instant::now());
    }
    let columns = text_columns(text);
    let used = columns.len().saturating_sub(1);
    if used <= COLS || still {
        let offset = COLS.saturating_sub(used) / 2;
        for (index, column) in columns.into_iter().enumerate() {
            if offset + index < COLS {
                grid[offset + index] = column;
            }
        }
    } else {
        let gap = 18;
        let total = columns.len() + gap;
        let elapsed = car.marquee.1.elapsed().as_secs_f32() - 1.4;
        let shift = (elapsed.max(0.0) * 11.0) as usize % total;
        for (x, slot) in grid.iter_mut().enumerate() {
            let index = (x + shift) % total;
            if index < columns.len() {
                *slot = columns[index];
            }
        }
    }
}

fn current_text(car: &CarState, app: &mut App, now: Option<&NowPlaying>, mode: Mode) -> String {
    if let Some((items, index)) = &car.list {
        return items[*index].0.clone();
    }
    let Some(now) = now else {
        return "NO MEDIA".to_owned();
    };
    let artists = || {
        now.artists
            .iter()
            .map(|artist| artist.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    match mode {
        Mode::Title => now.title.clone(),
        Mode::Artist => {
            let names = artists();
            if names.is_empty() { now.subtitle.clone() } else { names }
        }
        Mode::Album => now.album_name.clone(),
        Mode::Time => {
            let clock = |ms: u32| format!("{}:{:02}", ms / 60_000, ms / 1000 % 60);
            let state = if now.playing { '▶' } else { '‖' };
            format!("{state} {}  {}", clock(now.position_ms), clock(now.duration_ms))
        }
        Mode::Clock => jiff::Zoned::now().strftime("%H:%M").to_string(),
        Mode::Lyrics => {
            app.request_lyrics();
            match app.lyrics.get() {
                Some(Some(lyrics)) if lyrics.synced => lyrics
                    .active_line(now.position_ms)
                    .and_then(|index| lyrics.lines.get(index))
                    .map(|line| if line.text.trim().is_empty() { "♪".to_owned() } else { line.text.clone() })
                    .unwrap_or_else(|| "♪".to_owned()),
                Some(Some(lyrics)) if lyrics.instrumental => "♪ INSTRUMENTAL ♪".to_owned(),
                Some(Some(_)) => "LYRICS NOT SYNCED".to_owned(),
                Some(None) => "♪ NO LYRICS ♪".to_owned(),
                None => "LOADING".to_owned(),
            }
        }
        Mode::Spectrum => "SPECTRUM".to_owned(),
    }
}

/// The real spectrum of what this computer plays; a gentle animation when
/// the music comes from another device, whose sound never reaches us.
fn spectrum(car: &mut CarState, app: &mut App, now: Option<&NowPlaying>, time: f32, grid: &mut Grid) {
    let sounding = app.visualizer_sounding(now);
    let playing = now.is_some_and(|now| now.playing);
    let targets: Vec<f32> = if sounding {
        let samples = app
            .winamp
            .tap
            .window(crate::vis::FFT_SAMPLES, app.visualizer_lag());
        let bars = app.winamp.analyser.step(&samples, Instant::now());
        bars.iter().map(|bar| bar.height as f32 / 15.0 * 7.2).collect()
    } else {
        (0..car.bars.len())
            .map(|index| {
                if !playing {
                    return 0.0;
                }
                let i = index as f32;
                let wave = ((time * 5.9 + i * 1.7).sin() * 0.5 + 0.5) * ((time * 2.4 + i * 0.6).sin() * 0.35 + 0.65);
                wave * 7.2 * (1.0 - (i - 7.0).abs() / 28.0)
            })
            .collect()
    };
    for (index, target) in targets.iter().enumerate().take(car.bars.len()) {
        let bar = &mut car.bars[index];
        let ease = if *target > *bar { 0.6 } else { 0.25 };
        *bar += (target - *bar) * ease;
        let height = (bar.round() as usize).min(ROWS);
        let x = 1 + index * 3;
        for column in grid.iter_mut().skip(x).take(2) {
            for row in 0..height {
                column[ROWS - 1 - row] = true;
            }
        }
    }
}

// ---------------------------------------------------------------- 5x7 font

const FONT_SRC: &[(char, &str)] = &[
    ('A', "01110,10001,10001,11111,10001,10001,10001"),
    ('B', "11110,10001,10001,11110,10001,10001,11110"),
    ('C', "01110,10001,10000,10000,10000,10001,01110"),
    ('D', "11100,10010,10001,10001,10001,10010,11100"),
    ('E', "11111,10000,10000,11110,10000,10000,11111"),
    ('F', "11111,10000,10000,11110,10000,10000,10000"),
    ('G', "01110,10001,10000,10111,10001,10001,01111"),
    ('H', "10001,10001,10001,11111,10001,10001,10001"),
    ('I', "01110,00100,00100,00100,00100,00100,01110"),
    ('J', "00111,00010,00010,00010,00010,10010,01100"),
    ('K', "10001,10010,10100,11000,10100,10010,10001"),
    ('L', "10000,10000,10000,10000,10000,10000,11111"),
    ('M', "10001,11011,10101,10101,10001,10001,10001"),
    ('N', "10001,10001,11001,10101,10011,10001,10001"),
    ('O', "01110,10001,10001,10001,10001,10001,01110"),
    ('P', "11110,10001,10001,11110,10000,10000,10000"),
    ('Q', "01110,10001,10001,10001,10101,10010,01101"),
    ('R', "11110,10001,10001,11110,10100,10010,10001"),
    ('S', "01111,10000,10000,01110,00001,00001,11110"),
    ('T', "11111,00100,00100,00100,00100,00100,00100"),
    ('U', "10001,10001,10001,10001,10001,10001,01110"),
    ('V', "10001,10001,10001,10001,10001,01010,00100"),
    ('W', "10001,10001,10001,10101,10101,10101,01010"),
    ('X', "10001,10001,01010,00100,01010,10001,10001"),
    ('Y', "10001,10001,01010,00100,00100,00100,00100"),
    ('Z', "11111,00001,00010,00100,01000,10000,11111"),
    ('0', "01110,10001,10011,10101,11001,10001,01110"),
    ('1', "00100,01100,00100,00100,00100,00100,01110"),
    ('2', "01110,10001,00001,00010,00100,01000,11111"),
    ('3', "11111,00010,00100,00010,00001,10001,01110"),
    ('4', "00010,00110,01010,10010,11111,00010,00010"),
    ('5', "11111,10000,11110,00001,00001,10001,01110"),
    ('6', "00110,01000,10000,11110,10001,10001,01110"),
    ('7', "11111,00001,00010,00100,01000,01000,01000"),
    ('8', "01110,10001,10001,01110,10001,10001,01110"),
    ('9', "01110,10001,10001,01111,00001,00010,01100"),
    (' ', "00000,00000,00000,00000,00000,00000,00000"),
    ('.', "00000,00000,00000,00000,00000,01100,01100"),
    (',', "00000,00000,00000,00000,01100,00100,01000"),
    ('\'', "01100,00100,01000,00000,00000,00000,00000"),
    ('"', "01010,01010,01010,00000,00000,00000,00000"),
    ('!', "00100,00100,00100,00100,00100,00000,00100"),
    ('?', "01110,10001,00001,00010,00100,00000,00100"),
    ('-', "00000,00000,00000,11111,00000,00000,00000"),
    (':', "00000,01100,01100,00000,01100,01100,00000"),
    ('/', "00000,00001,00010,00100,01000,10000,00000"),
    ('&', "01100,10010,10100,01000,10101,10010,01101"),
    ('(', "00010,00100,01000,01000,01000,00100,00010"),
    (')', "01000,00100,00010,00010,00010,00100,01000"),
    ('+', "00000,00100,00100,11111,00100,00100,00000"),
    ('#', "01010,01010,11111,01010,11111,01010,01010"),
    ('<', "00010,00100,01000,10000,01000,00100,00010"),
    ('>', "01000,00100,00010,00001,00010,00100,01000"),
    ('=', "00000,00000,11111,00000,11111,00000,00000"),
    ('_', "00000,00000,00000,00000,00000,00000,11111"),
    ('*', "00000,00100,10101,01110,10101,00100,00000"),
    ('%', "11000,11001,00010,00100,01000,10011,00011"),
    ('$', "00100,01111,10100,01110,00101,11110,00100"),
    ('♥', "00000,01010,11111,11111,01110,00100,00000"),
    ('♪', "00110,00101,00100,00100,01100,11100,01100"),
    ('Æ', "01111,10100,10100,11110,10100,10100,10111"),
    ('Ø', "01111,10011,10101,10101,10101,11001,11110"),
    ('Å', "00100,00000,01110,10001,11111,10001,10001"),
    ('▶', "01000,01100,01110,01111,01110,01100,01000"),
    ('‖', "11011,11011,11011,11011,11011,11011,11011"),
];

fn font() -> &'static HashMap<char, [[bool; 5]; 7]> {
    static FONT: OnceLock<HashMap<char, [[bool; 5]; 7]>> = OnceLock::new();
    FONT.get_or_init(|| {
        FONT_SRC
            .iter()
            .map(|(ch, rows)| {
                let mut glyph = [[false; 5]; 7];
                for (y, row) in rows.split(',').enumerate().take(7) {
                    for (x, bit) in row.chars().enumerate().take(5) {
                        glyph[y][x] = bit == '1';
                    }
                }
                (*ch, glyph)
            })
            .collect()
    })
}

/// Folds accents away (keeping Æ, Ø and Å, which the font has) and turns
/// anything else the font lacks into '?'.
fn normalize(text: &str) -> String {
    let font = font();
    text.chars()
        .flat_map(|c| c.to_uppercase())
        .map(|c| {
            let folded = match c {
                'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Ā' | 'Ą' => 'A',
                'Ç' | 'Ć' | 'Č' => 'C',
                'Ď' | 'Đ' => 'D',
                'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ę' | 'Ě' => 'E',
                'Ğ' => 'G',
                'Ì' | 'Í' | 'Î' | 'Ï' | 'İ' => 'I',
                'Ł' => 'L',
                'Ñ' | 'Ń' | 'Ň' => 'N',
                'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ő' => 'O',
                'Ř' => 'R',
                'Ś' | 'Š' | 'Ş' => 'S',
                'Ť' => 'T',
                'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ů' | 'Ű' => 'U',
                'Ý' | 'Ÿ' => 'Y',
                'Ź' | 'Ż' | 'Ž' => 'Z',
                '’' | '‘' | '`' => '\'',
                '“' | '”' => '"',
                '–' | '—' => '-',
                '•' => '-',
                other => other,
            };
            if font.contains_key(&folded) { folded } else { '?' }
        })
        .collect()
}

/// The text as dot columns, a blank column after each letter.
fn text_columns(text: &str) -> Vec<[bool; ROWS]> {
    let font = font();
    let mut columns = Vec::new();
    for ch in normalize(text).chars() {
        let glyph = font[&ch];
        for x in 0..5 {
            let mut column = [false; ROWS];
            for (y, row) in glyph.iter().enumerate() {
                column[y] = row[x];
            }
            columns.push(column);
        }
        columns.push([false; ROWS]);
    }
    columns
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_is_five_by_seven() {
        for (ch, rows) in FONT_SRC {
            let rows: Vec<&str> = rows.split(',').collect();
            assert_eq!(rows.len(), 7, "{ch}");
            assert!(rows.iter().all(|row| row.len() == 5), "{ch}");
        }
    }

    #[test]
    fn text_folds_to_the_font() {
        assert_eq!(normalize("Café Æble"), "CAFE ÆBLE");
        assert_eq!(normalize("日本"), "??");
        assert_eq!(text_columns("AB").len(), 12);
    }
}

#[cfg(test)]
mod station_tests {
    use super::*;

    #[test]
    fn the_radio_resizes_in_proportion_and_within_limits() {
        let size = window_size(1300.0);
        assert_eq!(size.x, 1300.0);
        assert!((size.y - 1300.0 * H / W).abs() < 1.0);
        assert_eq!(window_size(10.0).x, MIN_WIDTH);
        assert_eq!(window_size(99_999.0).x, MAX_WIDTH);
        assert_eq!(window_size(f32::NAN).x, DEFAULT_WIDTH);
        let old: crate::settings::Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.car_width, DEFAULT_WIDTH);
    }

    #[test]
    fn six_stations_on_the_fm_band() {
        assert_eq!(STATIONS.len(), PRESETS);
        for (name, freq) in STATIONS {
            assert!((87.5..=108.0).contains(&freq), "{name}");
            assert_eq!(normalize(name), name, "{name} fits the display font");
        }
    }
}
