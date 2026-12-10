//! The desktop bubble: a small floating window, always on top, with the
//! playing song, its cover, play controls and the ink swirling behind.
//! Drag it anywhere; it remembers where it was left.

use egui::{Align2, Color32, Rect, Sense, Stroke, ViewportBuilder, ViewportCommand, ViewportId, pos2, vec2};

use crate::app::App;
use crate::model::Action;
use crate::theme::{self, Icon};

const SIZE: egui::Vec2 = vec2(340.0, 96.0);

pub fn show(app: &mut App, ctx: &egui::Context) {
    if !app.settings.bubble {
        return;
    }
    let mut builder = ViewportBuilder::default()
        .with_title("ViceTune")
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_always_on_top()
        .with_taskbar(false)
        .with_inner_size(SIZE);
    if let Some([x, y]) = app.settings.bubble_at {
        builder = builder.with_position(pos2(x, y));
    }
    ctx.show_viewport_immediate(ViewportId::from_hash_of("vicetune-bubble"), builder, |ui, _class| {
        draw(app, ui);
    });
}

fn draw(app: &mut App, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let rect = Rect::from_min_size(pos2(0.0, 0.0), SIZE);
    let painter = ui.painter().clone();
    let now = app.now_playing();
    // The ink, as soft glows of its colours drifting about the bubble.
    let ink = app.ink_goal(app.now_playing_palette());
    painter.rect_filled(rect, 26.0, Color32::from_rgba_unmultiplied(8, 8, 14, 235));
    let time = ctx.input(|input| input.time) as f32;
    let still = crate::motion::reduced(&ctx) || app.saving_power() || !now.as_ref().is_some_and(|now| now.playing);
    let t = if still { 0.0 } else { time };
    for (index, colour) in ink.iter().enumerate() {
        let phase = index as f32 * 1.7;
        let centre = pos2(
            rect.left() + rect.width() * (0.25 + 0.5 * (0.5 + 0.5 * (t * 0.23 + phase).sin())),
            rect.center().y + rect.height() * 0.25 * (t * 0.31 + phase).cos(),
        );
        let [r, g, b] = colour.map(|c| (c * 255.0) as u8);
        for step in 0..14 {
            let k = step as f32 / 14.0;
            painter.circle_filled(
                centre,
                60.0 * (1.0 - k),
                Color32::from_rgba_unmultiplied(r, g, b, (14.0 * (1.0 - k)) as u8),
            );
        }
    }
    painter.rect_stroke(rect.shrink(0.5), 26.0, Stroke::new(1.0, Color32::from_white_alpha(40)), egui::StrokeKind::Inside);

    // Dragging anywhere but the buttons moves it.
    let drag = ui.interact(rect, egui::Id::new("vicetune-bubble-drag"), Sense::click_and_drag());
    if drag.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if drag.drag_stopped() || drag.double_clicked() {
        if let Some(outer) = ctx.input(|input| input.viewport().outer_rect) {
            app.settings.bubble_at = Some([outer.left(), outer.top()]);
            app.mark_settings_dirty();
        }
    }
    if drag.double_clicked() {
        // Back to the big window.
        app.actions.push(Action::ShowWindow);
    }

    let cover = Rect::from_min_size(pos2(14.0, 14.0), vec2(68.0, 68.0));
    match &now {
        Some(now) => {
            super::widgets::playing_cover(
                ui,
                &app.palette,
                app.backend.art(),
                "bubble",
                app.small_art(now, cover.width()),
                cover,
                14.0,
            );
            let text = rect.left() + 96.0;
            let width = rect.width() - 96.0 - 110.0;
            let title = painter.layout(now.title.clone(), theme::bold(14.0), Color32::WHITE, width);
            painter.galley(pos2(text, 26.0), title, Color32::WHITE);
            let artist = now.artists.iter().map(|artist| artist.name.as_str()).collect::<Vec<_>>().join(", ");
            let artist = painter.layout(artist, theme::regular(12.0), Color32::from_gray(190), width);
            painter.galley(pos2(text, 50.0), artist, Color32::from_gray(190));
            let buttons = [
                (Icon::SkipBackFilled, Action::Previous, "Previous"),
                (if now.playing { Icon::PauseFilled } else { Icon::PlayFilled }, Action::TogglePlay, if now.playing { "Pause" } else { "Play" }),
                (Icon::SkipForwardFilled, Action::Next, "Next"),
            ];
            for (index, (icon, action, label)) in buttons.into_iter().enumerate() {
                let centre = pos2(rect.right() - 96.0 + index as f32 * 34.0, rect.center().y);
                let hit = Rect::from_center_size(centre, vec2(30.0, 30.0));
                let response = ui.interact(hit, egui::Id::new(("vicetune-bubble-button", index)), Sense::click());
                let response = response.on_hover_text(label);
                if response.hovered() {
                    painter.circle_filled(centre, 15.0, Color32::from_white_alpha(30));
                }
                icon.image(Color32::WHITE, 18.0).paint_at(ui, Rect::from_center_size(centre, vec2(18.0, 18.0)));
                if response.clicked() {
                    app.actions.push(action);
                }
            }
        }
        None => {
            painter.text(rect.center(), Align2::CENTER_CENTER, "Nothing playing", theme::medium(14.0), Color32::from_gray(200));
        }
    }
    // A close button in the corner when the pointer is over it.
    if ui.rect_contains_pointer(rect) {
        let centre = pos2(rect.right() - 14.0, 13.0);
        let response = ui.interact(Rect::from_center_size(centre, vec2(18.0, 18.0)), egui::Id::new("vicetune-bubble-close"), Sense::click());
        painter.text(centre, Align2::CENTER_CENTER, "×", theme::bold(14.0), Color32::from_gray(if response.hovered() { 255 } else { 170 }));
        if response.on_hover_text("Close the bubble").clicked() {
            app.actions.push(Action::SetBubble(false));
        }
    }
    if !still {
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
}
