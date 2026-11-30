//! Dashboard: a full-screen layout for a car PC or a tablet, with a big
//! cover, big type and buttons large enough to hit while the car moves.

use egui::{Align2, Color32, Rect, Sense, Stroke, pos2, vec2};

use crate::app::App;
use crate::model::Action;
use crate::player::RepeatMode;
use crate::theme::{self, Icon};

use super::vice_vis;

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(Color32::BLACK))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            vice_vis::backdrop(app, ui, rect);
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_black_alpha(150));
            layout(app, ui, rect);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        });
}

/// A big round button; returns whether it was pressed.
fn big_button(
    ui: &mut egui::Ui,
    neon: Color32,
    centre: egui::Pos2,
    size: f32,
    icon: Icon,
    lit: bool,
    label: &str,
) -> bool {
    let rect = Rect::from_center_size(centre, vec2(size, size));
    let response = ui
        .interact(rect, ui.id().with(("dashboard", label)), Sense::click())
        .on_hover_text(label);
    let pressed = response.is_pointer_button_down_on();
    let fill = if pressed {
        neon.gamma_multiply(0.7)
    } else if lit {
        neon.gamma_multiply(0.35)
    } else if response.hovered() {
        Color32::from_white_alpha(40)
    } else {
        Color32::from_black_alpha(130)
    };
    let painter = ui.painter();
    painter.circle(centre, size / 2.0, fill, Stroke::new(2.0, if lit { neon } else { Color32::from_white_alpha(90) }));
    let icon_size = size * 0.42;
    theme::paint_icon(ui, icon, Rect::from_center_size(centre, vec2(icon_size, icon_size)), icon_size, Color32::WHITE);
    response.clicked()
}

fn layout(app: &mut App, ui: &mut egui::Ui, rect: Rect) {
    let (neon, _) = vice_vis::scene_neon(app);
    let painter = ui.painter().clone();
    let pad = (rect.width().min(rect.height()) * 0.04).clamp(16.0, 48.0);
    let top = rect.top() + theme::titlebar_inset(ui.ctx()) + pad;
    let inner = Rect::from_min_max(pos2(rect.left() + pad, top), pos2(rect.right() - pad, rect.bottom() - pad));
    // The time, as on a car's head unit, and the brand.
    let hour_minute = jiff::Zoned::now().strftime("%H:%M").to_string();
    painter.text(inner.left_top(), Align2::LEFT_TOP, hour_minute, theme::bold(44.0), Color32::WHITE);
    painter.text(
        inner.left_top() + vec2(0.0, 52.0),
        Align2::LEFT_TOP,
        "VICETUNE DASHBOARD",
        theme::bold(13.0),
        neon,
    );
    let button = (inner.height() * 0.16).clamp(64.0, 132.0);
    // Leave, top right.
    if big_button(ui, neon, pos2(inner.right() - 32.0, inner.top() + 32.0), 64.0, Icon::Shrink, false, "Leave dashboard (Esc)") {
        app.actions.push(Action::SetDashboard(false));
    }

    let Some(now) = app.now_playing() else {
        painter.text(rect.center(), Align2::CENTER_CENTER, "Nothing playing", theme::bold(42.0), Color32::WHITE);
        return;
    };
    // The middle: the cover, and beside it the song in big type.
    let controls_height = button * 2.0 + pad * 1.5;
    let middle = Rect::from_min_max(pos2(inner.left(), inner.top() + 96.0), pos2(inner.right(), inner.bottom() - controls_height));
    let cover_side = middle.height().min(middle.width() * 0.4).max(80.0);
    let cover = Rect::from_min_size(pos2(middle.left(), middle.center().y - cover_side / 2.0), vec2(cover_side, cover_side));
    let palette = app.palette;
    super::widgets::playing_cover(ui, &palette, app.backend.art(), "dashboard", app.small_art(&now, cover_side), cover, 14.0);
    let text_left = cover.right() + pad * 1.2;
    let text_width = (middle.right() - text_left).max(120.0);
    let title_size = (text_width / 14.0).clamp(28.0, 64.0);
    let title = painter.layout(now.title.clone(), theme::bold(title_size), Color32::WHITE, text_width);
    let artist = painter.layout(now.subtitle.clone(), theme::regular(title_size * 0.55), Color32::from_white_alpha(190), text_width);
    let block = title.size().y + 10.0 + artist.size().y + 40.0 + 70.0;
    let mut y = middle.center().y - block / 2.0;
    let title_height = title.size().y;
    painter.galley(pos2(text_left, y), title, Color32::WHITE);
    y += title_height + 10.0;
    let artist_height = artist.size().y;
    painter.galley(pos2(text_left, y), artist, Color32::WHITE);
    y += artist_height + 40.0;
    // A thick progress bar to touch and seek.
    let bar = Rect::from_min_size(pos2(text_left, y), vec2(text_width, 14.0));
    let touch = bar.expand2(vec2(0.0, 18.0));
    let response = ui.interact(touch, ui.id().with("dashboard-seek"), Sense::click());
    let fraction = if now.duration_ms == 0 { 0.0 } else { (now.position_ms as f32 / now.duration_ms as f32).clamp(0.0, 1.0) };
    painter.rect_filled(bar, 7.0, Color32::from_white_alpha(45));
    painter.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * fraction, bar.height())), 7.0, neon);
    painter.circle_filled(pos2(bar.left() + bar.width() * fraction, bar.center().y), 13.0, Color32::WHITE);
    if response.clicked() && now.duration_ms > 0 {
        if let Some(pointer) = response.interact_pointer_pos() {
            let at = ((pointer.x - bar.left()) / bar.width()).clamp(0.0, 1.0);
            app.actions.push(Action::Seek((at * now.duration_ms as f32) as u32));
        }
    }
    let times = theme::medium(20.0);
    painter.text(pos2(bar.left(), bar.bottom() + 16.0), Align2::LEFT_TOP, vice_vis::clock(now.position_ms), times.clone(), Color32::from_white_alpha(200));
    painter.text(pos2(bar.right(), bar.bottom() + 16.0), Align2::RIGHT_TOP, vice_vis::clock(now.duration_ms), times, Color32::from_white_alpha(200));

    // The transport, extra large.
    let row1 = inner.bottom() - button * 1.5 - pad * 0.5;
    let gap = button * 1.35;
    let saved = app.is_saved(&now.uri).unwrap_or(false);
    let transport = [
        (Icon::Shuffle, now.shuffle, Action::ToggleShuffle, "Shuffle"),
        (Icon::SkipBackFilled, false, Action::Previous, "Previous"),
        (if now.playing { Icon::PauseFilled } else { Icon::PlayFilled }, true, Action::TogglePlay, "Play or pause"),
        (Icon::SkipForwardFilled, false, Action::Next, "Next"),
        (
            if now.repeat == RepeatMode::Track { Icon::Repeat1 } else { Icon::Repeat },
            now.repeat != RepeatMode::Off,
            Action::CycleRepeat,
            "Repeat",
        ),
    ];
    for (index, (icon, lit, action, label)) in transport.into_iter().enumerate() {
        let x = inner.center().x + (index as f32 - 2.0) * gap;
        let size = if index == 2 { button * 1.15 } else { button };
        if big_button(ui, neon, pos2(x, row1), size, icon, lit, label) {
            app.actions.push(action);
        }
    }
    // Volume, like, karaoke and the car radio, a row lower and smaller.
    let row2 = inner.bottom() - button * 0.35;
    let small = button * 0.62;
    let gap2 = small * 1.5;
    let extras = [
        (Icon::Volume1, false, Some(Action::VolumeBy(-10)), "Volume down"),
        (Icon::Volume2, false, Some(Action::VolumeBy(10)), "Volume up"),
        (if saved { Icon::HeartFilled } else { Icon::Heart }, saved, (!now.is_episode).then(|| Action::ToggleSaved(now.uri.clone())), "Like"),
        (Icon::Mic, false, Some(Action::SetKaraoke(true)), "Karaoke"),
        (Icon::Car, false, Some(Action::ToggleCarRadio), "Car radio"),
    ];
    for (index, (icon, lit, action, label)) in extras.into_iter().enumerate() {
        let x = inner.center().x + (index as f32 - 2.0) * gap2;
        if big_button(ui, neon, pos2(x, row2), small, icon, lit, label) {
            if let Some(action) = action {
                app.actions.push(action);
            }
        }
    }
    painter.text(
        pos2(inner.center().x - 2.5 * gap2 - small * 0.5, row2),
        Align2::RIGHT_CENTER,
        format!("VOL {}", now.volume_percent),
        theme::bold(18.0),
        Color32::from_white_alpha(200),
    );
}
