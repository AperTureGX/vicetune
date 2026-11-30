//! ViceTune's car radio mode: the window becomes a single-DIN car stereo
//! whose buttons drive playback.
//!
//! The view fills the main window (no sidebar, no title bar) and keeps the
//! head unit's 1000 × 307 proportions. Like every view it only reads the app
//! and pushes `Action`s; the few car settings it owns (light colour, dimmer
//! and presets) are written to `app.settings` and saved through
//! `Action::SettingsChanged`.
//!
//! Controls, as on the stereo it is modelled on (press / hold):
//! - Knob: turn (scroll or drag) for volume, press for play/pause.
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
use egui::{
    Align2, Color32, Id, Key, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
    Vec2, ViewportCommand, pos2, vec2,
};

use crate::app::{App, NowPlaying};
use crate::model::Action;
use crate::player::RepeatMode;
use crate::settings::CarPreset;
use crate::theme::{self, Icon};

/// The head unit's design size; everything below is placed in these units.
const W: f32 = 1000.0;
const H: f32 = 307.0;
const HOLD: Duration = Duration::from_millis(650);
const REPEAT: Duration = Duration::from_millis(450);
const COLS: usize = 60;
const ROWS: usize = 7;
const PRESETS: usize = 6;

const COLORS: [(&str, [u8; 3]); 7] = [
    ("RED", [255, 42, 42]),
    ("VICE PINK", [255, 46, 136]),
    ("BLUE", [47, 123, 255]),
    ("GREEN", [43, 255, 106]),
    ("AMBER", [255, 171, 31]),
    ("WHITE", [232, 240, 255]),
    ("RAINBOW", [255, 42, 42]),
];
const RAINBOW: usize = 6;
const DIMS: [f32; 3] = [1.0, 0.62, 0.32];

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
    pub open: bool,
    power: bool,
    mode: usize,
    pmode: bool,
    /// LIST: playlist names and URIs, and the one shown.
    list: Option<(Vec<(String, String)>, usize)>,
    msg: Option<(String, Instant)>,
    marquee: (String, Instant),
    press: Option<Press>,
    knob_angle: f32,
    drag_angle: Option<f32>,
    drag_acc: f32,
    scroll_acc: f32,
    /// The volume step last asked for, so quick turns build on each other
    /// before Spotify reports the new level.
    pending_volume: Option<(u8, Instant)>,
    saved_size: Option<Vec2>,
    bars: [f32; 19],
}

impl Default for CarState {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            open: false,
            power: true,
            mode: 0,
            pmode: false,
            list: None,
            msg: None,
            marquee: (String::new(), now),
            press: None,
            knob_angle: 0.0,
            drag_angle: None,
            drag_acc: 0.0,
            scroll_acc: 0.0,
            pending_volume: None,
            saved_size: None,
            bars: [0.0; 19],
        }
    }
}

impl CarState {
    /// Turns the window into the radio: radio-sized, without a frame.
    pub fn enter(&mut self, ctx: &egui::Context, native_frame: bool) {
        self.saved_size = ctx.input(|input| input.viewport().inner_rect.map(|rect| rect.size()));
        self.open = true;
        self.power = true;
        self.list = None;
        self.say("VICETUNE", 1300);
        let width = ctx
            .input(|input| input.viewport().monitor_size)
            .map_or(W, |monitor| (monitor.x - 40.0).min(W))
            .max(420.0);
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(400.0, 400.0 * H / W)));
        if native_frame {
            ctx.send_viewport_cmd(ViewportCommand::Decorations(false));
        }
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(
            width,
            (width * H / W).round(),
        )));
    }

    /// Gives the window back its frame, minimum and size.
    pub fn leave(&mut self, ctx: &egui::Context, native_frame: bool) {
        self.open = false;
        self.list = None;
        self.press = None;
        if native_frame {
            ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
        }
        // The main view sends its own minimum again once it differs.
        ctx.data_mut(|data| data.remove::<f32>(Id::new("main-min-width")));
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(Vec2::from(
            crate::window::MAIN_MIN_SIZE,
        )));
        if let Some(size) = self.saved_size.take() {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        }
    }

    fn say(&mut self, text: impl Into<String>, ms: u64) {
        let text = text.into();
        // Long messages scroll, so they stay up long enough to be read.
        let extra = normalize(&text).chars().count().saturating_sub(10) as u64 * 600;
        self.msg = Some((text, Instant::now() + Duration::from_millis(ms + extra)));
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
        let level = if self.on { self.dim } else { 0.07 };
        let [r, g, b] = if self.rainbow {
            let hue = (self.phase + x / W * 0.5).rem_euclid(1.0);
            let color: Color32 = Hsva::new(hue, 0.85, 1.0, 1.0).into();
            [color.r(), color.g(), color.b()]
        } else {
            self.rgb
        };
        let scale = |c: u8| (c as f32 * level).round() as u8;
        Color32::from_rgba_unmultiplied(scale(r), scale(g), scale(b), (alpha * 255.0) as u8)
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let mut car = std::mem::take(&mut app.car);
    car.open = true;
    draw(app, &mut car, ui);
    app.car = car;
}

fn draw(app: &mut App, car: &mut CarState, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    ctx.request_repaint_after(Duration::from_millis(33));
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, Color32::BLACK);
    let k = (full.width() / W).min(full.height() / H);
    let unit = Rect::from_center_size(full.center(), vec2(W * k, H * k));
    let g = Geo {
        origin: unit.min,
        k,
    };
    let time = ctx.input(|input| input.time) as f32;
    let color = (app.settings.car_color as usize).min(COLORS.len() - 1);
    let look = Look {
        rgb: COLORS[color].1,
        rainbow: color == RAINBOW,
        phase: time * 0.31,
        dim: DIMS[(app.settings.car_dim as usize).min(DIMS.len() - 1)],
        on: car.power,
    };
    let now = app.now_playing();

    // The body takes drags (moving the window); buttons are registered after
    // it, so they sit on top and take their own presses.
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
    add(Btn::Src, car.track(ui, g.r(68.0, 49.0, 116.0, 63.0), Btn::Src, false));
    add(Btn::Disp, car.track(ui, g.r(65.0, 134.0, 52.0, 42.0), Btn::Disp, false));
    add(Btn::Band, car.track(ui, g.r(68.0, 194.0, 116.0, 60.0), Btn::Band, false));
    add(Btn::Eq, car.track(ui, g.r(300.0, 110.0, 96.0, 82.0), Btn::Eq, false));
    add(Btn::Prev, car.track(ui, g.r(236.0, 233.0, 73.0, 25.0), Btn::Prev, true));
    add(Btn::Next, car.track(ui, g.r(309.0, 233.0, 73.0, 25.0), Btn::Next, true));
    add(Btn::Usb, car.track(ui, g.r(869.0, 98.0, 66.0, 102.0), Btn::Usb, false));
    for (index, x) in NUM_X.iter().enumerate() {
        let btn = Btn::Num(index as u8 + 1);
        add(btn, car.track(ui, g.r(x - 26.0, 233.0, 52.0, 25.0), btn, false));
    }
    let close_rect = g.r(958.0, 8.0, 32.0, 32.0);
    let show_close = ui.rect_contains_pointer(unit);
    if show_close {
        add(Btn::Close, car.track(ui, close_rect, Btn::Close, false));
    }

    // The knob: scroll or drag to turn, press to play or pause.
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
        }
        while car.scroll_acc <= -30.0 {
            turns -= 1;
            car.scroll_acc += 30.0;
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
            car.drag_acc += delta;
            while car.drag_acc > 0.22 {
                turns += 1;
                car.drag_acc -= 0.22;
            }
            while car.drag_acc < -0.22 {
                turns -= 1;
                car.drag_acc += 0.22;
            }
        }
    } else {
        car.drag_angle = None;
        car.drag_acc = 0.0;
    }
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
    turns += arrows;

    // ---- act ----
    if escape {
        app.actions.push(Action::ToggleCarRadio);
    }
    if !car.power && (knob_clicked || space || turns != 0 || !events.is_empty()) {
        car.power = true;
        car.say("VICETUNE", 1300);
        events.clear();
        turns = 0;
    } else {
        if knob_clicked || space {
            match &car.list {
                Some((items, index)) => {
                    let (name, uri) = items[*index].clone();
                    play_context(app, uri);
                    car.list = None;
                    car.say(name, 2000);
                }
                None => app.actions.push(Action::TogglePlay),
            }
        }
        for (btn, ev) in events {
            act(app, car, now.as_ref(), btn, ev);
        }
    }
    if turns != 0 {
        car.knob_angle += turns as f32 * 0.2;
        turn(app, car, now.as_ref(), turns);
    }

    // ---- paint ----
    let painter = ui.painter_at(full);
    paint_unit(ui, &painter, g, look, car, app, now.as_ref());
    paint_display(&painter, g, look, car, app, now.as_ref(), time);
    if show_close {
        let hovered = ui.rect_contains_pointer(close_rect);
        painter.circle_filled(
            close_rect.center(),
            g.s(13.0),
            Color32::from_white_alpha(if hovered { 60 } else { 28 }),
        );
        painter.text(
            close_rect.center(),
            Align2::CENTER_CENTER,
            "✕",
            theme::bold(g.s(13.0)),
            Color32::from_white_alpha(220),
        );
    }
    let hover_button = car.press.is_some() || ui.rect_contains_pointer(knob_rect);
    if hover_button {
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
    car.say(format!("VOL {steps}"), 1100);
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
                car.say("NO DEVICE", 1400);
            } else {
                let active = devices.iter().position(|device| device.2);
                let next = active.map_or(0, |index| (index + 1) % devices.len());
                let (id, name, _) = devices[next].clone();
                app.actions.push(Action::Transfer(id));
                car.say(format!("SRC {name}"), 2200);
            }
        }
        (Btn::Src, Ev::Hold) => {
            car.power = false;
            car.list = None;
            if now.is_some_and(|now| now.playing) {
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
                car.say(if car.pmode { "PRESET MODE" } else { "MEDIA MODE" }, 1200);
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
            car.say("<< 10 S", 600);
        }
        (Btn::Next, Ev::Hold | Ev::Repeat) => {
            app.actions.push(Action::SeekBy(10_000));
            car.say(">> 10 S", 600);
        }
        (Btn::Usb, Ev::Tap) => car.say("NO USB DEVICE", 1400),
        (Btn::Num(n), Ev::Hold) => store_preset(app, car, now, n),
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
                app.actions.push(Action::TogglePlay);
            }
        }
        (Btn::Num(5), Ev::Tap) => {
            let on = !now.is_some_and(|now| now.shuffle);
            app.actions.push(Action::ToggleShuffle);
            car.say(if on { "SHUFFLE ON" } else { "SHUFFLE OFF" }, 1200);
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

/// EQ steps through Winamp's presets, then off. It shapes the sound of the
/// built-in player on this computer.
fn cycle_eq(app: &mut App, car: &mut CarState) {
    let presets = &crate::eq::PRESETS[..crate::eq::WINAMP_PRESET_COUNT];
    let current = app
        .settings
        .eq_on
        .then(|| {
            presets
                .iter()
                .position(|preset| preset.bands_db == app.settings.eq_bands_db)
        })
        .flatten();
    // Flat (index 0) is the same as off, so the cycle skips it.
    let next = match current {
        None | Some(0) => Some(1),
        Some(index) if index + 1 < presets.len() => Some(index + 1),
        Some(_) => None,
    };
    match next {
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
    car.say(format!("P{n} STORED"), 1400);
}

fn recall_preset(app: &mut App, car: &mut CarState, n: u8) {
    let preset = app
        .settings
        .car_presets
        .get(n as usize - 1)
        .cloned()
        .flatten();
    match preset {
        Some(preset) => {
            play_context(app, preset.uri);
            car.say(format!("P{n} {}", preset.name), 2200);
        }
        None => car.say(format!("P{n} EMPTY"), 1200),
    }
}

// ---------------------------------------------------------------- painting

fn dark(level: u8) -> Color32 {
    Color32::from_gray(level)
}

fn paint_unit(
    ui: &Ui,
    painter: &egui::Painter,
    g: Geo,
    look: Look,
    car: &CarState,
    app: &App,
    now: Option<&NowPlaying>,
) {
    let unit = g.r(0.0, 0.0, W, H);
    let radius = g.s(22.0);
    painter.rect_filled(unit, radius, dark(13));
    // A soft highlight along the top edge, like moulded plastic.
    painter.rect_stroke(unit, radius, Stroke::new(g.s(1.5), dark(30)), StrokeKind::Inside);
    // The faceplate.
    let face = g.r(45.0, 31.0, 905.0, 256.0);
    painter.rect_filled(face, g.s(16.0), dark(10));
    painter.rect_stroke(face, g.s(16.0), Stroke::new(g.s(1.2), dark(42)), StrokeKind::Inside);
    painter.rect_filled(g.r(236.0, 50.0, 680.0, 14.0), g.s(5.0), dark(34));

    // SRC
    button_body(painter, g, g.r(68.0, 49.0, 116.0, 63.0), car.pressed(Btn::Src), 8.0);
    painter.rect_filled(g.r(82.0, 58.0, 62.0, 4.0), g.s(2.0), look.at(110.0));
    text(painter, g, 108.0, 82.0, "SRC", 22.0, look.at(108.0));
    text(painter, g, 108.0, 101.0, "↔OFF", 9.5, dark(160));
    // DISP (the phone button)
    button_body(painter, g, g.r(65.0, 134.0, 52.0, 42.0), car.pressed(Btn::Disp), 6.0);
    let phone = look.at(91.0);
    painter.line_segment([g.p(82.0, 151.0), g.p(100.0, 151.0)], Stroke::new(g.s(5.0), phone));
    painter.circle_filled(g.p(82.0, 154.0), g.s(3.5), phone);
    painter.circle_filled(g.p(100.0, 154.0), g.s(3.5), phone);
    text(painter, g, 91.0, 167.0, "↔DISP", 8.5, dark(160));
    // BAND / back
    button_body(painter, g, g.r(68.0, 194.0, 116.0, 60.0), car.pressed(Btn::Band), 8.0);
    text(painter, g, 108.0, 206.0, "BAND /", 9.0, dark(170));
    text(painter, g, 108.0, 217.0, "↔DIMMER", 9.0, dark(170));
    let back = look.at(110.0);
    let stroke = Stroke::new(g.s(3.0), back);
    painter.line_segment([g.p(96.0, 230.0), g.p(120.0, 230.0)], stroke);
    painter.line_segment([g.p(96.0, 230.0), g.p(102.0, 225.0)], stroke);
    painter.line_segment([g.p(96.0, 230.0), g.p(102.0, 235.0)], stroke);
    painter.line_segment([g.p(120.0, 230.0), g.p(120.0, 238.0)], stroke);
    painter.rect_filled(g.r(82.0, 244.0, 70.0, 4.0), g.s(2.0), look.at(115.0));

    // EQ capsule, partly under the knob.
    let eq = g.r(268.0, 110.0, 128.0, 82.0);
    painter.rect_filled(eq.expand(g.s(4.0)), g.s(45.0), dark(6));
    let pressed = car.pressed(Btn::Eq);
    painter.rect_filled(eq, g.s(41.0), look.at_alpha(330.0, if pressed { 1.0 } else { 0.92 }));
    painter.rect_filled(eq.shrink(g.s(6.0)).translate(vec2(0.0, -g.s(4.0))), g.s(35.0), Color32::from_white_alpha(18));
    text(painter, g, 345.0, 151.0, "EQ", 20.0, Color32::from_black_alpha(200));
    for (index, height) in [5.0, 8.0, 11.0, 14.0, 9.0].iter().enumerate() {
        let x = 362.0 + index as f32 * 4.0;
        painter.rect_filled(g.r(x, 158.0 - height, 2.6, *height), 0.0, Color32::from_black_alpha(190));
    }
    text(painter, g, 333.0, 103.0, "↔LIST", 9.5, dark(185));

    // Knob
    let center = g.p(213.0, 155.0);
    painter.circle_filled(center, g.s(90.0), dark(5));
    painter.circle_stroke(center, g.s(88.0), Stroke::new(g.s(2.0), dark(30)));
    for (width, alpha) in [(14.0, 0.10), (9.0, 0.22), (5.5, 1.0)] {
        painter.circle_stroke(center, g.s(72.0), Stroke::new(g.s(width), look.at_alpha(213.0, alpha)));
    }
    painter.circle_filled(center, g.s(60.0), dark(8));
    for (index, shade) in [17u8, 14, 19, 13, 16].iter().enumerate() {
        painter.circle_stroke(center, g.s(56.0 - index as f32 * 9.0), Stroke::new(g.s(4.0), dark(*shade)));
    }
    // Brushed highlights that turn with the knob.
    for spoke in 0..4 {
        let angle = car.knob_angle + spoke as f32 * std::f32::consts::FRAC_PI_2;
        let dir = vec2(angle.cos(), angle.sin());
        painter.line_segment(
            [center + dir * g.s(14.0), center + dir * g.s(54.0)],
            Stroke::new(g.s(3.0), Color32::from_white_alpha(10)),
        );
    }
    let volume = now.map_or(0.0, |now| now.volume_percent as f32 / 100.0);
    let mark = (-135.0f32 + volume * 270.0 - 90.0).to_radians();
    painter.circle_filled(center + vec2(mark.cos(), mark.sin()) * g.s(50.0), g.s(2.8), look.at(213.0));

    // MIC, logo, Bluetooth lamp
    painter.circle_filled(g.p(309.0, 75.0), g.s(4.0), dark(0));
    painter.circle_stroke(g.p(309.0, 75.0), g.s(4.0), Stroke::new(g.s(1.0), dark(60)));
    painter.text(g.p(316.0, 75.0), Align2::LEFT_CENTER, "MIC", theme::bold(g.s(9.5)), dark(190));
    painter.text(g.p(505.0, 81.0), Align2::CENTER_CENTER, "ViceTune", theme::bold(g.s(25.0)), dark(205));
    let remote = now.is_some_and(|now| !now.local);
    let bt = if remote && car.power { Color32::from_rgb(170, 185, 255) } else { dark(110) };
    painter.text(g.p(855.0, 79.0), Align2::CENTER_CENTER, "BT", theme::bold(g.s(10.0)), bt);

    // USB slot and model
    let usb = g.r(869.0, 98.0, 66.0, 102.0);
    painter.rect_filled(usb, g.s(3.0), dark(16));
    painter.rect_stroke(usb, g.s(3.0), Stroke::new(g.s(1.2), dark(44)), StrokeKind::Inside);
    painter.rect_filled(g.r(878.0, 106.0, 42.0, 86.0), g.s(2.0), dark(3));
    text(painter, g, 902.0, 226.0, "VT-S1BT", 10.0, dark(200));

    // Labels and the lit lines above the bottom row
    painter.text(g.p(296.0, 215.0), Align2::LEFT_CENTER, "TRACK", theme::bold(g.s(10.0)), look.at(300.0));
    rule(painter, g, look, 291.0, 96.0);
    icon(ui, g, Icon::ChevronUp, 447.0, 214.0, 14.0, look.at(447.0));
    icon(ui, g, Icon::ChevronDown, 516.0, 214.0, 14.0, look.at(516.0));
    rule(painter, g, look, 426.0, 112.0);
    icon(ui, g, Icon::PlayFilled, 657.0, 214.0, 10.0, look.at(657.0));
    icon(ui, g, Icon::PauseFilled, 670.0, 214.0, 10.0, look.at(670.0));
    rule(painter, g, look, 577.0, 110.0);
    icon(ui, g, Icon::Shuffle, 746.0, 214.0, 13.0, look.at(746.0));
    icon(ui, g, Icon::Repeat, 816.0, 214.0, 13.0, look.at(816.0));
    rule(painter, g, look, 725.0, 111.0);

    // Track button: two skewed halves
    for (index, (btn, glyph)) in [(Btn::Prev, Icon::SkipBackFilled), (Btn::Next, Icon::SkipForwardFilled)]
        .into_iter()
        .enumerate()
    {
        let x = 236.0 + index as f32 * 73.0;
        skewed(painter, g, x, 233.0, 72.0, 25.0, car.pressed(btn));
        icon(ui, g, glyph, x + 38.0, 245.5, 13.0, look.at(x + 36.0));
    }
    // Buttons 1 to 6
    for (index, x) in NUM_X.iter().enumerate() {
        let btn = Btn::Num(index as u8 + 1);
        skewed(painter, g, x - 26.0, 233.0, 52.0, 25.0, car.pressed(btn));
        text(painter, g, *x + 2.0, 245.5, &(index + 1).to_string(), 17.0, look.at(*x));
    }
    let _ = app;
}

fn rule(painter: &egui::Painter, g: Geo, look: Look, x: f32, w: f32) {
    painter.rect_filled(g.r(x, 221.0, w, 1.4), 0.0, look.at(x + w / 2.0));
    painter.rect_filled(g.r(x, 220.0, w, 3.4), 0.0, look.at_alpha(x + w / 2.0, 0.15));
}

fn text(painter: &egui::Painter, g: Geo, x: f32, y: f32, label: &str, size: f32, color: Color32) {
    painter.text(g.p(x, y), Align2::CENTER_CENTER, label, theme::bold(g.s(size)), color);
}

fn icon(ui: &Ui, g: Geo, glyph: Icon, x: f32, y: f32, size: f32, color: Color32) {
    let rect = Rect::from_center_size(g.p(x, y), Vec2::splat(g.s(size)));
    glyph.image(color, g.s(size)).paint_at(ui, rect);
}

fn button_body(painter: &egui::Painter, g: Geo, rect: Rect, pressed: bool, radius: f32) {
    let rect = if pressed { rect.translate(vec2(0.0, g.s(1.0))) } else { rect };
    painter.rect_filled(rect.expand(g.s(1.0)), g.s(radius + 1.0), dark(0));
    painter.rect_filled(rect, g.s(radius), dark(if pressed { 46 } else { 30 }));
    painter.rect_filled(
        Rect::from_min_size(rect.min, vec2(rect.width(), rect.height() * 0.45)),
        g.s(radius),
        dark(if pressed { 52 } else { 36 }),
    );
}

fn skewed(painter: &egui::Painter, g: Geo, x: f32, y: f32, w: f32, h: f32, pressed: bool) {
    let lean = h * 0.45;
    let dy = if pressed { 1.0 } else { 0.0 };
    let points = vec![
        g.p(x + lean, y + dy),
        g.p(x + w, y + dy),
        g.p(x + w - lean, y + h + dy),
        g.p(x, y + h + dy),
    ];
    painter.add(Shape::convex_polygon(
        points,
        dark(if pressed { 48 } else { 30 }),
        Stroke::new(g.s(1.0), dark(0)),
    ));
}

// ---------------------------------------------------------------- display

fn paint_display(
    painter: &egui::Painter,
    g: Geo,
    look: Look,
    car: &mut CarState,
    app: &mut App,
    now: Option<&NowPlaying>,
    time: f32,
) {
    let rect = g.r(454.0, 95.0, 361.0, 90.0);
    painter.rect_filled(rect, g.s(5.0), dark(4));
    painter.rect_stroke(rect, g.s(5.0), Stroke::new(g.s(1.0), dark(28)), StrokeKind::Inside);

    // Indicators along the top.
    let lit = |on: bool| {
        if on && car.power {
            Color32::from_rgba_unmultiplied(240, 244, 255, (235.0 * look.dim) as u8)
        } else {
            Color32::from_white_alpha(16)
        }
    };
    let eq_on = app.settings.eq_on;
    let shuffle = now.is_some_and(|now| now.shuffle);
    let repeat = now.map_or(RepeatMode::Off, |now| now.repeat);
    for (x, label, on) in [
        (468.0, "P-CH", car.pmode),
        (500.0, "LIST", car.list.is_some()),
        (530.0, "EQ", eq_on),
        (742.0, "SHUF", shuffle),
        (774.0, if repeat == RepeatMode::Track { "RPT1" } else { "RPT" }, repeat != RepeatMode::Off),
    ] {
        painter.text(g.p(x, 104.0), Align2::LEFT_CENTER, label, theme::bold(g.s(8.0)), lit(on));
    }

    // The dot matrix.
    let grid = frame(car, app, now, time);
    let pitch = (g.s(361.0) * 0.94 / COLS as f32).min(g.s(90.0) * 0.62 / ROWS as f32);
    let origin = pos2(
        rect.center().x - pitch * COLS as f32 / 2.0 + pitch / 2.0,
        rect.min.y + rect.height() * 0.6 - pitch * ROWS as f32 / 2.0 + pitch / 2.0,
    );
    let radius = pitch * 0.36;
    let ghost = Color32::from_white_alpha(11);
    let on = Color32::from_rgba_unmultiplied(246, 248, 255, (255.0 * look.dim) as u8);
    let glow = Color32::from_rgba_unmultiplied(255, 255, 255, (40.0 * look.dim) as u8);
    for (x, column) in grid.iter().enumerate() {
        for (y, &dot) in column.iter().enumerate() {
            let center = origin + vec2(x as f32 * pitch, y as f32 * pitch);
            if dot {
                painter.circle_filled(center, radius * 1.7, glow);
                painter.circle_filled(center, radius, on);
            } else {
                painter.circle_filled(center, radius, ghost);
            }
        }
    }
}

type Grid = [[bool; ROWS]; COLS];

fn frame(car: &mut CarState, app: &mut App, now: Option<&NowPlaying>, time: f32) -> Grid {
    let mut grid = [[false; ROWS]; COLS];
    if !car.power {
        return grid;
    }
    let message = match &car.msg {
        Some((text, until)) if Instant::now() < *until => Some(text.clone()),
        _ => {
            car.msg = None;
            None
        }
    };
    let mode = MODES[car.mode];
    if message.is_none() && car.list.is_none() && mode == Mode::Spectrum {
        spectrum(car, app, now, time, &mut grid);
        return grid;
    }
    let text = message.unwrap_or_else(|| current_text(car, app, now, mode));
    if text != car.marquee.0 {
        car.marquee = (text.clone(), Instant::now());
    }
    let columns = text_columns(&text);
    let used = columns.len().saturating_sub(1);
    if used <= COLS {
        let offset = (COLS - used) / 2;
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
    grid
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
            format!("{} {state} {}", clock(now.position_ms), clock(now.duration_ms))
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
