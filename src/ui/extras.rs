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
    Wrapped(Recap),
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
                Some(ExtraView::Wrapped(ref recap)) => {
                    let recap = recap.clone();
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
