//! ViceTune's extras: the shareable "Now playing" card, Vice Wrapped, and
//! the phone remote's QR code. The card and the recap are pictures of
//! themselves: a screenshot of the window, cropped to the card, saved to
//! Pictures and copied to the clipboard.

use egui::{Align2, Color32, Rect, Sense, Stroke, pos2, vec2};

use crate::app::App;
use crate::theme::{self, Icon};
use crate::wrapped::Recap;

use super::vice_vis;

/// A full-window extra.
pub enum ExtraView {
    Share,
    /// The recap, and when it opened: it plays its intro first.
    Wrapped(Recap, std::time::Instant),
}

/// A picture of part of the window, asked for and not yet received.
pub struct Capture {
    pub rect: Rect,
    pub name: String,
    pub asked: bool,
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(Color32::BLACK))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            vice_vis::backdrop(app, ui, rect);
            ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(170));
            // A 4:5 card, the shape Instagram and Discord show whole.
            let top = theme::titlebar_inset(ui.ctx()) + 20.0;
            let available = Rect::from_min_max(pos2(rect.left() + 20.0, rect.top() + top), pos2(rect.right() - 20.0, rect.bottom() - 90.0));
            let height = available.height().min(available.width() * 1.25);
            let card = Rect::from_center_size(available.center(), vec2(height * 0.8, height));
            let name = match app.extra_view {
                Some(ExtraView::Share) => {
                    share_card(app, ui, card);
                    "now-playing"
                }
                Some(ExtraView::Wrapped(ref recap, opened)) => {
                    let recap = recap.clone();
                    let reduced = crate::motion::reduced(ui.ctx());
                    let t = if reduced { INTRO_END } else { opened.elapsed().as_secs_f32() };
                    // A click skips the intro.
                    if t < INTRO_END
                        && ui.input(|input| input.pointer.any_click())
                        && let Some(ExtraView::Wrapped(_, opened)) = &mut app.extra_view
                    {
                        *opened -= std::time::Duration::from_secs_f32(INTRO_END);
                    }
                    if t < INTRO_END {
                        intro(app, ui, rect, card, &recap, t);
                        ui.ctx().request_repaint();
                        return;
                    }
                    wrapped_card(app, ui, card, &recap);
                    "vice-wrapped"
                }
                None => return,
            };
            buttons(app, ui, card, rect, name);
            ui.ctx().request_repaint();
        });
}

fn buttons(app: &mut App, ui: &mut egui::Ui, card: Rect, rect: Rect, name: &str) {
    let palette = app.palette;
    let y = (card.bottom() + 44.0).min(rect.bottom() - 30.0);
    let capturing = app.capture.is_some();
    let mut child = ui.new_child(
        egui::UiBuilder::new().max_rect(Rect::from_center_size(pos2(rect.center().x, y), vec2(420.0, 44.0))),
    );
    child.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let label = if capturing { "Saving…" } else { "Save & copy picture" };
        if theme::pill_button(ui, &palette, label, true).clicked() && !capturing {
            app.capture = Some(Capture { rect: card, name: name.to_owned(), asked: false });
        }
        if theme::soft_button(ui, &palette, Some(Icon::X), "Close", false).clicked() {
            app.extra_view = None;
        }
    });
}

/// Neon frame and backdrop shared by both cards.
fn card_base(app: &mut App, ui: &egui::Ui, card: Rect) -> Color32 {
    let (neon, _) = vice_vis::scene_neon(app);
    let painter = ui.painter().with_clip_rect(card);
    // The scene fills the card, darkened at the bottom for the words.
    vice_vis::backdrop(app, ui, card);
    let fade = egui::Mesh {
        indices: vec![0, 1, 2, 0, 2, 3],
        vertices: vec![
            egui::epaint::Vertex { pos: card.left_top(), uv: egui::epaint::WHITE_UV, color: Color32::from_black_alpha(40) },
            egui::epaint::Vertex { pos: card.right_top(), uv: egui::epaint::WHITE_UV, color: Color32::from_black_alpha(40) },
            egui::epaint::Vertex { pos: card.right_bottom(), uv: egui::epaint::WHITE_UV, color: Color32::from_black_alpha(235) },
            egui::epaint::Vertex { pos: card.left_bottom(), uv: egui::epaint::WHITE_UV, color: Color32::from_black_alpha(235) },
        ],
        texture_id: egui::TextureId::default(),
    };
    painter.add(fade);
    ui.painter().rect_stroke(card, 18.0, Stroke::new(2.0, neon), egui::StrokeKind::Inside);
    neon
}

fn share_card(app: &mut App, ui: &egui::Ui, card: Rect) {
    let neon = card_base(app, ui, card);
    let painter = ui.painter().with_clip_rect(card);
    let unit = card.width() / 100.0;
    painter.text(
        card.left_top() + vec2(6.0 * unit, 6.0 * unit),
        Align2::LEFT_TOP,
        "NOW PLAYING",
        theme::bold(3.6 * unit),
        neon,
    );
    let Some(now) = app.now_playing() else {
        painter.text(card.center(), Align2::CENTER_CENTER, "Nothing playing", theme::bold(6.0 * unit), Color32::WHITE);
        return;
    };
    if let Some(on_air) = &app.on_air {
        let station = &crate::radio::STATIONS[on_air.station];
        painter.text(
            card.right_top() + vec2(-6.0 * unit, 6.0 * unit),
            Align2::RIGHT_TOP,
            format!("ON AIR · {} {:.1}", station.name, station.freq),
            theme::bold(3.2 * unit),
            Color32::WHITE,
        );
    }
    let side = card.width() * 0.68;
    let cover = Rect::from_min_size(pos2(card.center().x - side / 2.0, card.top() + 16.0 * unit), vec2(side, side));
    // A neon glow around the cover.
    for (grow, alpha) in [(10.0, 30), (5.0, 60)] {
        painter.rect_filled(cover.expand(grow * unit / 4.0), 14.0, neon.gamma_multiply(alpha as f32 / 255.0));
    }
    let palette = app.palette;
    let url = app.small_art(&now, side).map(str::to_owned);
    super::widgets::playing_cover(ui, &palette, app.backend.art(), "share-card", url.as_deref(), cover, 12.0);
    let width = card.width() * 0.86;
    let title = painter.layout(now.title.clone(), theme::bold(7.0 * unit), Color32::WHITE, width);
    let mut y = cover.bottom() + 7.0 * unit;
    let title_height = title.size().y;
    painter.galley(pos2(card.center().x - title.size().x / 2.0, y), title, Color32::WHITE);
    y += title_height + 1.5 * unit;
    let artist = painter.layout(now.subtitle.clone(), theme::regular(4.6 * unit), Color32::from_white_alpha(200), width);
    painter.galley(pos2(card.center().x - artist.size().x / 2.0, y), artist, Color32::WHITE);
    brand(&painter, card, neon);
}

fn brand(painter: &egui::Painter, card: Rect, neon: Color32) {
    let unit = card.width() / 100.0;
    painter.text(
        pos2(card.center().x, card.bottom() - 6.0 * unit),
        Align2::CENTER_BOTTOM,
        "ViceTune",
        theme::bold(5.0 * unit),
        neon,
    );
}

fn wrapped_card(app: &mut App, ui: &egui::Ui, card: Rect, recap: &Recap) {
    let neon = card_base(app, ui, card);
    let painter = ui.painter().with_clip_rect(card);
    let unit = card.width() / 100.0;
    let x = card.left() + 7.0 * unit;
    let mut y = card.top() + 8.0 * unit;
    // The banner: a mission-complete screen for the week.
    painter.text(pos2(card.center().x, y), Align2::CENTER_TOP, "VICE WRAPPED", theme::bold(4.0 * unit), Color32::WHITE);
    painter.text(pos2(card.right() - 5.0 * unit, card.top() + 4.0 * unit), Align2::RIGHT_TOP, "ViceTune", theme::bold(3.0 * unit), neon);
    y += 7.0 * unit;
    for (offset, colour) in [(0.5, neon.gamma_multiply(0.6)), (0.0, Color32::WHITE)] {
        painter.text(
            pos2(card.center().x + offset * unit, y + offset * unit),
            Align2::CENTER_TOP,
            "WEEK COMPLETE",
            theme::bold(9.5 * unit),
            colour,
        );
    }
    y += 13.0 * unit;
    painter.text(pos2(card.center().x, y), Align2::CENTER_TOP, recap.rank(), theme::bold(4.6 * unit), neon);
    y += 9.0 * unit;
    let hours = recap.minutes / 60;
    let stats = [
        (format!("{}h {}m", hours, recap.minutes % 60), "LISTENED"),
        (recap.plays.to_string(), "SONGS PLAYED"),
        (recap.different_artists.to_string(), "ARTISTS"),
        (format!("{} {}", recap.streak, if recap.streak == 1 { "day" } else { "days" }), "STREAK"),
    ];
    let column = (card.width() - 14.0 * unit) / 4.0;
    for (index, (value, label)) in stats.iter().enumerate() {
        let cx = x + column * (index as f32 + 0.5);
        painter.text(pos2(cx, y), Align2::CENTER_TOP, value, theme::bold(5.4 * unit), Color32::WHITE);
        painter.text(pos2(cx, y + 7.2 * unit), Align2::CENTER_TOP, *label, theme::bold(2.4 * unit), Color32::from_white_alpha(170));
    }
    y += 15.0 * unit;
    painter.line_segment([pos2(x, y), pos2(card.right() - 7.0 * unit, y)], Stroke::new(1.0, neon.gamma_multiply(0.6)));
    y += 4.0 * unit;
    if recap.plays == 0 {
        painter.text(
            pos2(card.center().x, y + 10.0 * unit),
            Align2::CENTER_TOP,
            "Play some music on ViceTune this week\nand your recap shows up here.",
            theme::regular(4.0 * unit),
            Color32::from_white_alpha(210),
        );
        return;
    }
    painter.text(pos2(x, y), Align2::LEFT_TOP, "TOP SONGS", theme::bold(3.0 * unit), neon);
    y += 5.5 * unit;
    let palette = app.palette;
    let row = 9.0 * unit;
    for (index, (song, artist, count, art)) in recap.top_tracks.iter().enumerate() {
        let cover = Rect::from_min_size(pos2(x, y), vec2(row - 1.5 * unit, row - 1.5 * unit));
        super::widgets::playing_cover(ui, &palette, app.backend.art(), &format!("wrapped-{index}"), art.as_deref(), cover, 4.0);
        let text_x = cover.right() + 3.0 * unit;
        let width = card.right() - 7.0 * unit - text_x - 10.0 * unit;
        // Long names are cut short with an ellipsis to fit the row.
        let mut text = song.clone();
        let mut song = painter.layout_no_wrap(text.clone(), theme::bold(3.6 * unit), Color32::WHITE);
        while song.size().x > width && text.chars().count() > 4 {
            let keep = text.chars().count() - 2;
            text = text.chars().take(keep).collect::<String>().trim_end().to_owned();
            song = painter.layout_no_wrap(format!("{text}…"), theme::bold(3.6 * unit), Color32::WHITE);
        }
        painter.galley(pos2(text_x, y), song, Color32::WHITE);
        painter.text(pos2(text_x, y + 4.4 * unit), Align2::LEFT_TOP, artist, theme::regular(2.9 * unit), Color32::from_white_alpha(170));
        painter.text(
            pos2(card.right() - 7.0 * unit, y + 2.2 * unit),
            Align2::RIGHT_TOP,
            format!("{count}×"),
            theme::bold(3.4 * unit),
            neon,
        );
        y += row;
    }
    y += 1.5 * unit;
    let artists: Vec<String> = recap.top_artists.iter().take(3).map(|(name, _)| name.clone()).collect();
    if !artists.is_empty() {
        painter.text(pos2(x, y), Align2::LEFT_TOP, "TOP ARTISTS", theme::bold(3.0 * unit), neon);
        y += 5.0 * unit;
        let line = painter.layout(artists.join("  ·  "), theme::bold(3.8 * unit), Color32::WHITE, card.width() - 14.0 * unit);
        painter.galley(pos2(x, y), line, Color32::WHITE);
        y += 7.0 * unit;
    }
    let mut extra = Vec::new();
    if let Some(day) = &recap.best_day {
        extra.push(format!("Biggest day: {day}"));
    }
    if let Some(hour) = recap.peak_hour {
        extra.push(format!("Prime time: {}", crate::wrapped::hour_label(hour)));
    }
    painter.text(pos2(x, y), Align2::LEFT_TOP, extra.join("   ·   "), theme::regular(3.0 * unit), Color32::from_white_alpha(190));
}

// ------------------------------------------------------------ the intro
//
// The same timeline as docs/wrapped-intro.css: on a dark #222 stage a
// triangle, a green circle and a grey square pop in at the centre, orbit,
// gather, and the square grows into the Vice Wrapped card while the circle
// bursts into a neon ring and the night scene comes up behind.

/// Seconds the intro lasts; the card's words fade in over its last part.
pub const INTRO_END: f32 = 2.9;
const APPEAR: f32 = 0.45;
const ORBIT_END: f32 = 1.35;
const GATHER_END: f32 = 1.7;
const GROW_END: f32 = 2.3;

const STAGE: Color32 = Color32::from_rgb(0x22, 0x22, 0x22);
const SQUARE_TOP: Color32 = Color32::from_rgb(0x30, 0x30, 0x30);
const SQUARE_BOTTOM: Color32 = Color32::from_rgb(0x75, 0x75, 0x75);
const CIRCLE: Color32 = Color32::from_rgb(0x1c, 0xd9, 0x9d);
const TRIANGLE: Color32 = Color32::from_rgb(0xf5, 0xf5, 0xf5);

fn phase(t: f32, from: f32, to: f32) -> f32 {
    ((t - from) / (to - from)).clamp(0.0, 1.0)
}

fn ease_out_back(x: f32) -> f32 {
    let (c1, c3) = (1.70158, 2.70158);
    1.0 + c3 * (x - 1.0).powi(3) + c1 * (x - 1.0).powi(2)
}

fn ease_in_out(x: f32) -> f32 {
    if x < 0.5 { 4.0 * x * x * x } else { 1.0 - (-2.0 * x + 2.0).powi(3) / 2.0 }
}

fn rotate(point: egui::Vec2, angle: f32) -> egui::Vec2 {
    let (sin, cos) = angle.sin_cos();
    vec2(point.x * cos - point.y * sin, point.x * sin + point.y * cos)
}

/// The square: a rotated box with the top-to-bottom grey gradient.
fn square(painter: &egui::Painter, centre: egui::Pos2, size: egui::Vec2, angle: f32, top: Color32, bottom: Color32) {
    let half = size / 2.0;
    let corners = [vec2(-half.x, -half.y), vec2(half.x, -half.y), vec2(half.x, half.y), vec2(-half.x, half.y)];
    let colours = [top, top, bottom, bottom];
    let mut mesh = egui::Mesh::default();
    for (corner, colour) in corners.iter().zip(colours) {
        mesh.colored_vertex(centre + rotate(*corner, angle), colour);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

fn triangle(painter: &egui::Painter, centre: egui::Pos2, size: f32, angle: f32, colour: Color32) {
    let half = size / 2.0;
    // polygon(50% 0%, 0% 100%, 100% 100%)
    let points = [vec2(0.0, -half), vec2(-half, half), vec2(half, half)]
        .map(|point| centre + rotate(point, angle))
        .to_vec();
    painter.add(egui::Shape::convex_polygon(points, colour, Stroke::NONE));
}

fn intro(app: &mut App, ui: &mut egui::Ui, rect: Rect, card: Rect, recap: &Recap, t: f32) {
    let (neon, _) = vice_vis::scene_neon(app);
    let painter = ui.painter().with_clip_rect(rect);
    let centre = rect.center();
    let size = 50.0 * (rect.height() / 800.0).clamp(1.0, 1.6);
    // The stage, then the night scene fading up behind as the card grows.
    let scene = phase(t, GATHER_END, GROW_END);
    if scene > 0.0 {
        vice_vis::backdrop(app, ui, rect);
        painter.rect_filled(rect, 0.0, Color32::from_black_alpha(170));
    }
    painter.rect_filled(rect, 0.0, STAGE.gamma_multiply(1.0 - ease_in_out(scene)));

    // Pop in, one after another: triangle, circle, square.
    let pop = |delay: f32| ease_out_back(phase(t, delay, APPEAR + delay)).max(0.0);
    // Orbit: the three circle the centre, a third of a turn apart.
    let orbit = ease_in_out(phase(t, APPEAR, ORBIT_END));
    let gather = ease_in_out(phase(t, ORBIT_END, GATHER_END));
    let radius = size * 1.8 * (orbit * 4.0).min(1.0) * (1.0 - gather);
    let spin = orbit * std::f32::consts::TAU;
    let place = |offset: f32| centre + rotate(vec2(0.0, -radius), spin + offset);
    let grow = ease_in_out(phase(t, GATHER_END, GROW_END));

    // The circle: behind the square, swelling as they gather, then bursting
    // into a neon ring that fades.
    let circle_colour = lerp_colour(CIRCLE, neon, gather);
    if grow < 1.0 {
        let circle_size = size * pop(0.08) * (1.0 + gather * 1.2);
        if grow == 0.0 {
            painter.circle_filled(place(std::f32::consts::TAU / 3.0), circle_size / 2.0, circle_colour);
        } else {
            let ring = circle_size / 2.0 + grow * rect.width() * 0.6;
            painter.circle_stroke(centre, ring, Stroke::new(6.0 * (1.0 - grow) + 1.0, circle_colour.gamma_multiply(1.0 - grow)));
        }
    }
    // The triangle: spinning against the orbit, folding away as they gather.
    let triangle_size = size * pop(0.0) * (1.0 - gather);
    if triangle_size > 0.5 {
        triangle(&painter, place(-std::f32::consts::TAU / 3.0), triangle_size, -spin * 2.0, TRIANGLE);
    }
    // The square, in front: spins a half turn, then grows into the card.
    let square_angle = spin / 2.0 * (1.0 - gather) + gather * std::f32::consts::FRAC_PI_4 * (1.0 - grow).powi(4);
    let start = Rect::from_center_size(place(0.0), vec2(size, size) * pop(0.16));
    let grown = lerp_rect(start, card, grow);
    let top = lerp_colour(SQUARE_TOP, Color32::from_rgb(0x2a, 0x10, 0x3c), grow);
    let bottom = lerp_colour(SQUARE_BOTTOM, Color32::from_rgb(0x12, 0x08, 0x1c), grow);
    if grow < 1.0 {
        square(&painter, grown.center(), grown.size(), square_angle, top, bottom);
    }
    if grow > 0.6 {
        let grow = (grow - 0.6) / 0.4;
        ui.painter().rect_stroke(grown, 18.0 * grow, Stroke::new(2.0, neon.gamma_multiply(grow)), egui::StrokeKind::Inside);
    }
    // The card itself fades in over the grown square.
    let reveal = phase(t, GROW_END - 0.15, INTRO_END);
    if reveal > 0.0 {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        child.multiply_opacity(ease_in_out(reveal));
        wrapped_card(app, &child, card, recap);
    }
}

fn lerp_colour(from: Color32, to: Color32, t: f32) -> Color32 {
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(mix(from.r(), to.r()), mix(from.g(), to.g()), mix(from.b(), to.b()), mix(from.a(), to.a()))
}

fn lerp_rect(from: Rect, to: Rect, t: f32) -> Rect {
    Rect::from_min_max(from.min.lerp(to.min, t), from.max.lerp(to.max, t))
}

/// The phone remote's window: its QR code, its address and its switch.
pub fn remote_window(app: &mut App, ctx: &egui::Context) {
    if !app.show_remote {
        return;
    }
    let palette = app.palette;
    let mut open = true;
    egui::Window::new("Phone remote")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .default_width(340.0)
        .show(ctx, |ui| {
            ui.label("Scan the code with your phone's camera to get a big remote for ViceTune. Your phone needs to be on the same Wi-Fi.");
            ui.add_space(8.0);
            let mut on = app.settings.remote_enabled;
            if ui.checkbox(&mut on, "Phone remote on").changed() {
                app.settings.remote_enabled = on;
                app.remote_error = None;
                app.actions.push(crate::model::Action::SettingsChanged);
            }
            ui.add_space(8.0);
            if let Some(error) = &app.remote_error {
                ui.colored_label(palette.danger, format!("The remote couldn't start: {error}"));
            }
            if let Some((url, qr, qr_width)) = app
                .phone_remote
                .as_ref()
                .map(|remote| (remote.url.clone(), remote.qr.clone(), remote.qr_width))
            {
                let side = 260.0;
                let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(rect, 8.0, Color32::WHITE);
                let quiet = 3.0;
                let cells = qr_width as f32 + quiet * 2.0;
                let cell = side / cells;
                for (index, dark) in qr.iter().enumerate() {
                    if *dark {
                        let (row, column) = (index / qr_width, index % qr_width);
                        let at = rect.min + vec2((column as f32 + quiet) * cell, (row as f32 + quiet) * cell);
                        painter.rect_filled(Rect::from_min_size(at, vec2(cell + 0.3, cell + 0.3)), 0.0, Color32::BLACK);
                    }
                }
                ui.add_space(6.0);
                ui.label(egui::RichText::new(&url).monospace().size(12.0));
                ui.horizontal(|ui| {
                    if ui.button("Copy link").clicked() {
                        ui.ctx().copy_text(url.clone());
                    }
                    if ui.button("New link").on_hover_text("Phones with the old link can no longer control ViceTune").clicked() {
                        app.settings.remote_token = crate::remote::new_token();
                        app.phone_remote = None;
                        app.actions.push(crate::model::Action::SettingsChanged);
                    }
                });
                ui.add_space(4.0);
                ui.small("Windows may ask to allow ViceTune on private networks the first time. Allow it so your phone can connect.");
            }
        });
    if !open {
        app.show_remote = false;
    }
}

/// The Radio DJ window: the six station hosts (each can be heard), how
/// often they talk, and the AI DJ: Claude writing the host's line about the
/// next song, spoken on this computer in the host's own voice.
pub fn radio_dj_window(app: &mut App, ctx: &egui::Context) {
    use crate::dj::{AiStatus, EngineStatus};
    if !app.show_radio_dj {
        return;
    }
    let palette = app.palette;
    let cache = app.dirs.cache.clone();
    let mut open = true;
    egui::Window::new("Radio DJ")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .default_width(460.0)
        .show(ctx, |ui| {
            ui.label("Every FM station on the car radio has its own host. They talk between songs, welcome you when you tune in, and know what time it is.");
            ui.add_space(8.0);
            let manifest = crate::dj::manifest(&cache);
            egui::Grid::new("radio-dj-hosts").num_columns(3).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
                for (index, station) in crate::radio::STATIONS.iter().enumerate() {
                    ui.label(egui::RichText::new(format!("{} {:.1}", station.name, station.freq)).strong());
                    let voice = manifest
                        .as_ref()
                        .and_then(|manifest| manifest.stations.iter().find(|voice| voice.station == station.name).cloned());
                    match &voice {
                        Some(voice) => ui.label(&voice.dj),
                        None => {
                            ctx.request_repaint_after(std::time::Duration::from_millis(500));
                            ui.label(egui::RichText::new("Loading…").color(palette.secondary))
                        }
                    };
                    let hear = ui.add_enabled(voice.is_some(), egui::Button::new("▶ Hear"));
                    if hear.clicked()
                        && let Some(voice) = &voice
                    {
                        let roll = (std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_or(0, |since| since.subsec_nanos()))
                            >> 4;
                        let hour = crate::util::local_hour();
                        let moment = if roll % 2 == 0 { crate::dj::Moment::TuneIn } else { crate::dj::Moment::BetweenSongs };
                        let line = crate::dj::pick(voice, &cache, moment, hour, &app.dj_recent, roll).cloned();
                        let spoke = line.as_ref().is_some_and(|line| {
                            crate::dj::speak_line(&cache, voice, line, index, crate::radio::is_night(hour))
                        });
                        if !spoke {
                            app.toast("Play something on this computer first, and give the lines a moment to download.".to_owned());
                        }
                    }
                    ui.end_row();
                }
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label("The hosts talk:");
                for talk in crate::settings::DjTalk::ALL {
                    if ui.selectable_label(app.settings.dj_talk == talk, talk.label()).clicked() {
                        app.settings.dj_talk = talk;
                        app.mark_settings_dirty();
                    }
                }
            });
            ui.separator();
            ui.label(egui::RichText::new("AI DJ").strong().size(16.0));
            ui.label("Claude writes what the host says about the song coming up, in the host's own style, and the host's own voice says it over the song's intro.");
            ui.add_space(6.0);
            let mut ai = app.settings.ai_dj;
            if ui.checkbox(&mut ai, "AI DJ on").changed() {
                app.settings.ai_dj = ai;
                app.mark_settings_dirty();
            }
            ui.add_space(6.0);
            // 1. The Anthropic API key.
            ui.label(egui::RichText::new("1. Your Anthropic API key").strong());
            if app.ai_key.is_some() {
                ui.horizontal(|ui| {
                    ui.colored_label(palette.accent, if cfg!(windows) { "✓ Key saved, protected for your Windows user." } else { "✓ Key saved." });
                    if ui.button("Remove").clicked() {
                        crate::dj::forget_key(&app.dirs.state);
                        app.ai_key = None;
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut app.ai_key_input).password(true).hint_text("sk-ant-…").desired_width(260.0));
                    let key = app.ai_key_input.trim().to_owned();
                    if ui.add_enabled(key.starts_with("sk-ant-"), egui::Button::new("Save")).clicked() {
                        match crate::dj::save_key(&app.dirs.state, &key) {
                            Ok(()) => {
                                app.ai_key = Some(key);
                                app.ai_key_input.clear();
                            }
                            Err(error) => app.toast(format!("Couldn't save the key: {error}")),
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.small("Get one at");
                    ui.hyperlink_to(egui::RichText::new("console.anthropic.com").small(), "https://console.anthropic.com/settings/keys");
                    ui.small("(each line costs a tiny fraction of a cent).");
                });
            }
            ui.add_space(6.0);
            // 2. The voice program and the hosts' voices.
            ui.label(egui::RichText::new("2. The hosts' voices on this computer").strong());
            match crate::dj::engine_status(&cache) {
                EngineStatus::Ready => {
                    ui.horizontal(|ui| {
                        ui.colored_label(palette.accent, "✓ Ready. Lines are spoken here, offline.");
                        if ui.small_button("Remove").clicked() {
                            crate::dj::remove_engine(&cache);
                        }
                    });
                }
                EngineStatus::Downloading(label, progress) => {
                    ui.add(egui::ProgressBar::new(progress).text(label));
                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                }
                EngineStatus::Failed(error) => {
                    ui.colored_label(palette.danger, error);
                    if ui.button("Try again").clicked() {
                        crate::dj::install_engine(&cache);
                    }
                }
                EngineStatus::Unsupported => {
                    ui.colored_label(palette.secondary, "Not available on this computer yet.");
                }
                EngineStatus::Missing | EngineStatus::Unknown => {
                    ui.label("A one-time download of about 155 MB: the voice program and the hosts' voices.");
                    if ui.button("Download the voices").clicked() {
                        crate::dj::install_engine(&cache);
                    }
                }
            }
            ui.add_space(6.0);
            // 3. Try it.
            ui.label(egui::RichText::new("3. Try it").strong());
            let station = app.on_air.as_ref().map_or(0, |on_air| on_air.station);
            let voice = crate::dj::voice_for(&cache, station);
            let song = app.now_playing().filter(|now| !now.is_episode).map(|now| crate::dj::Song {
                uri: now.uri.clone(),
                title: now.title.clone(),
                artist: now.subtitle.clone(),
                album: now.album_name.clone(),
                year: None,
            });
            let ready = app.ai_key.is_some()
                && crate::dj::engine_status(&cache) == EngineStatus::Ready
                && voice.is_some()
                && song.is_some();
            let host = voice.as_ref().map_or("the host".to_owned(), |voice| voice.dj.clone());
            if ui
                .add_enabled(ready, egui::Button::new(format!("Hear {host} introduce this song")))
                .on_disabled_hover_text("Save a key, download the voices, and play a song on this computer.")
                .clicked()
                && let (Some(key), Some(voice), Some(song)) = (app.ai_key.clone(), voice, song)
            {
                let notes = if app.settings.dj_memory {
                    crate::dj::listener_notes(app.plays.plays(), &song.artist, jiff::Timestamp::now(), app.weather.now.as_ref())
                } else {
                    Vec::new()
                };
                crate::dj::test_ai(&cache, &key, &voice, crate::util::local_hour(), song, notes);
            }
            match crate::dj::ai_status() {
                AiStatus::Writing(song) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(format!("Writing and voicing a line for {song}…"));
                    });
                    ctx.request_repaint_after(std::time::Duration::from_millis(300));
                }
                AiStatus::Ready(text) => {
                    ui.label(egui::RichText::new(format!("Ready for the next song: \u{201c}{text}\u{201d}")).italics());
                }
                AiStatus::Failed(error) => {
                    ui.colored_label(palette.danger, error);
                }
                AiStatus::Idle => {}
            }
            if let Some((dj, text)) = crate::dj::last_spoken() {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(format!("{dj}: \u{201c}{text}\u{201d}")).small().color(palette.secondary));
            }
            ui.add_space(10.0);
            ui.separator();
            ui.label(egui::RichText::new("Weather outside").strong());
            ui.label("Your town's weather in the neon scenes (rain, snow, fog, storms), the temperature on the car radio, and the DJs can mention it.");
            ui.horizontal(|ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(&mut app.weather_input)
                        .hint_text("Your town, e.g. Miami")
                        .desired_width(200.0),
                );
                let enter = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                if ui.button("Save").clicked() || enter {
                    app.settings.weather_city = app.weather_input.trim().to_owned();
                    app.mark_settings_dirty();
                }
                let mut fahrenheit = app.settings.weather_fahrenheit;
                if ui.selectable_label(!fahrenheit, "°C").clicked() {
                    fahrenheit = false;
                }
                if ui.selectable_label(fahrenheit, "°F").clicked() {
                    fahrenheit = true;
                }
                if fahrenheit != app.settings.weather_fahrenheit {
                    app.settings.weather_fahrenheit = fahrenheit;
                    app.mark_settings_dirty();
                }
            });
            if let Some(now) = &app.weather.now {
                ui.label(egui::RichText::new(format!("{}: {}, {}", now.place, now.temperature_text(), now.sky.label())).color(palette.secondary));
            } else if let Some(error) = &app.weather.error {
                ui.colored_label(palette.danger, error);
            } else if !app.settings.weather_city.is_empty() {
                ui.label(egui::RichText::new("Checking the weather…").color(palette.secondary));
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
        });
    if !open {
        app.show_radio_dj = false;
    }
}

/// The neon popup for a newly unlocked achievement, at the top of the
/// window for a few seconds, and the list of them all.
pub fn achievements(app: &mut App, ctx: &egui::Context) {
    const SHOWN: f32 = 4.5;
    if app.achievement_shown.is_none_or(|(_, at)| at.elapsed().as_secs_f32() > SHOWN)
        && let Some(next) = app.achievement_popups.pop_front()
    {
        if app.settings.achievement_popups {
            app.achievement_shown = Some((next, std::time::Instant::now()));
            if app.settings.achievement_sound {
                crate::sink::play_static(250);
            }
        }
    }
    if let Some((id, at)) = app.achievement_shown {
        let age = at.elapsed().as_secs_f32();
        if age > SHOWN {
            app.achievement_shown = None;
        } else if let Some(achievement) = crate::achievements::find(id) {
            ctx.request_repaint();
            // Slides down, holds, and slides back up.
            let shown = (age / 0.35).min(1.0).min((SHOWN - age) / 0.35);
            let eased = 1.0 - (1.0 - shown).powi(3);
            let neon = app.vibe.neon();
            let screen = ctx.content_rect();
            egui::Area::new(egui::Id::new("vicetune-achievement"))
                .order(egui::Order::Foreground)
                .interactable(false)
                .fixed_pos(pos2(screen.center().x - 170.0, screen.top() - 80.0 + 110.0 * eased))
                .show(ctx, |ui| {
                    let rect = egui::Rect::from_min_size(ui.cursor().min, vec2(340.0, 64.0));
                    ui.allocate_rect(rect, egui::Sense::hover());
                    let painter = ui.painter();
                    let flicker = 0.75 + 0.25 * ((age * 23.0).sin() * (age * 7.0).sin()).abs().max(if age > 0.6 { 1.0 } else { 0.0 });
                    for (grow, alpha) in [(10.0, 0.08), (6.0, 0.14), (3.0, 0.25)] {
                        painter.rect_stroke(rect.expand(grow), 16.0, egui::Stroke::new(2.0, neon.gamma_multiply(alpha * flicker)), egui::StrokeKind::Outside);
                    }
                    painter.rect_filled(rect, 12.0, egui::Color32::from_rgba_unmultiplied(12, 6, 24, 235));
                    painter.rect_stroke(rect, 12.0, egui::Stroke::new(2.0, neon.gamma_multiply(flicker)), egui::StrokeKind::Inside);
                    painter.text(rect.left_center() + vec2(30.0, 0.0), Align2::CENTER_CENTER, "★", egui::FontId::proportional(28.0), neon);
                    painter.text(rect.left_top() + vec2(56.0, 12.0), Align2::LEFT_TOP, "ACHIEVEMENT UNLOCKED", theme::bold(10.0), neon.gamma_multiply(0.9));
                    painter.text(rect.left_top() + vec2(56.0, 26.0), Align2::LEFT_TOP, achievement.name, theme::bold(17.0), egui::Color32::WHITE);
                    painter.text(rect.left_top() + vec2(56.0, 46.0), Align2::LEFT_TOP, achievement.done, egui::FontId::proportional(11.0), egui::Color32::from_gray(190));
                });
        }
    }
    if !app.show_achievements {
        return;
    }
    let palette = app.palette;
    let mut open = true;
    egui::Window::new("Achievements")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .default_width(420.0)
        .show(ctx, |ui| {
            let total = crate::achievements::ALL.len();
            let have = crate::achievements::ALL.iter().filter(|a| app.settings.achievements.contains_key(a.id)).count();
            ui.label(egui::RichText::new(format!("{have} of {total} unlocked")).strong());
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                for achievement in crate::achievements::ALL {
                    let unlocked = app.settings.achievements.get(achievement.id);
                    ui.horizontal(|ui| {
                        let star = if unlocked.is_some() { app.vibe.neon() } else { palette.outline };
                        ui.label(egui::RichText::new("★").size(20.0).color(star));
                        ui.vertical(|ui| match unlocked {
                            Some(&at) => {
                                ui.label(egui::RichText::new(achievement.name).strong());
                                let when = jiff::Timestamp::from_second(at)
                                    .map(|at| at.to_zoned(jiff::tz::TimeZone::system()).strftime("%-d %b %Y").to_string())
                                    .unwrap_or_default();
                                ui.label(egui::RichText::new(format!("{} {when}", achievement.done)).small().color(palette.secondary));
                            }
                            None => {
                                ui.label(egui::RichText::new(if achievement.hint.is_some() { achievement.name } else { "???" }).color(palette.secondary));
                                ui.label(egui::RichText::new(achievement.hint.unwrap_or("A secret. Keep listening.")).small().color(palette.secondary));
                            }
                        });
                    });
                    ui.add_space(4.0);
                }
            });
        });
    if !open {
        app.show_achievements = false;
    }
}

/// Asks for the screenshot a capture needs, and saves it when it comes.
pub fn handle_capture(app: &mut App, ctx: &egui::Context) {
    let Some(capture) = &mut app.capture else {
        return;
    };
    if !capture.asked {
        capture.asked = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        ctx.request_repaint();
        return;
    }
    let image = ctx.input(|input| {
        input.events.iter().find_map(|event| match event {
            egui::Event::Screenshot { image, .. } => Some(image.clone()),
            _ => None,
        })
    });
    let Some(image) = image else {
        ctx.request_repaint();
        return;
    };
    let capture = app.capture.take().expect("checked above");
    let picture = image.region(&capture.rect, Some(ctx.pixels_per_point()));
    ctx.copy_image(picture.clone());
    match save_png(&picture, &capture.name) {
        Ok(path) => app.toast(format!("Copied, and saved to {}", path.display())),
        Err(error) => app.toast(format!("Copied to the clipboard. Couldn't save the picture: {error}")),
    }
}

fn save_png(picture: &egui::ColorImage, name: &str) -> std::io::Result<std::path::PathBuf> {
    let folder = directories::UserDirs::new()
        .and_then(|dirs| dirs.picture_dir().map(std::path::Path::to_path_buf))
        .or_else(|| directories::UserDirs::new().map(|dirs| dirs.home_dir().to_path_buf()))
        .ok_or_else(|| std::io::Error::other("no Pictures folder"))?
        .join("ViceTune");
    std::fs::create_dir_all(&folder)?;
    let stamp = jiff::Zoned::now().strftime("%Y-%m-%d %H.%M.%S");
    let path = folder.join(format!("{name} {stamp}.png"));
    let [width, height] = picture.size;
    let bytes: Vec<u8> = picture.pixels.iter().flat_map(|pixel| pixel.to_srgba_unmultiplied()).collect();
    image::save_buffer(&path, &bytes, width as u32, height as u32, image::ColorType::Rgba8)
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    Ok(path)
}
