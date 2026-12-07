//! Karaoke: the lyrics full screen in big neon letters over the neon
//! scene, the line being sung lighting up from left to right.

use egui::{Align2, Color32, FontId, Rect, Sense, Stroke, pos2, vec2};

use crate::app::App;
use crate::model::{Action, Loadable};
use crate::theme::{self, Icon};

use super::vice_vis;

/// How long a line takes to light up when the next one gives no end.
const LAST_LINE_MS: u32 = 4000;

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(Color32::BLACK))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            vice_vis::backdrop(app, ui, rect);
            // Darken the scene behind the words so they stay readable.
            let painter = ui.painter().with_clip_rect(rect);
            painter.rect_filled(rect, 0.0, Color32::from_black_alpha(120));
            let band = Rect::from_center_size(rect.center(), vec2(rect.width(), rect.height() * 0.62));
            painter.rect_filled(band, 0.0, Color32::from_black_alpha(60));
            words(app, ui, rect);
            chrome(app, ui, rect);
            ui.ctx().request_repaint();
        });
}

fn words(app: &mut App, ui: &egui::Ui, rect: Rect) {
    let painter = ui.painter().with_clip_rect(rect);
    let (neon, glow) = vice_vis::scene_neon(app);
    let Some(now) = app.now_playing() else {
        centred(&painter, rect, "Play a song to sing along", neon);
        return;
    };
    if app.lyrics_uri.as_deref() != Some(now.uri.as_str())
        || matches!(app.lyrics, Loadable::NotLoaded)
    {
        app.request_lyrics();
    }
    let lyrics = match &app.lyrics {
        Loadable::Loaded(Some(lyrics)) if !lyrics.instrumental && !lyrics.lines.is_empty() => {
            lyrics.clone()
        }
        Loadable::Loaded(Some(_)) => return centred(&painter, rect, "♪ Instrumental ♪", neon),
        Loadable::Loaded(None) => return centred(&painter, rect, "No lyrics for this song", neon),
        Loadable::Failed(_) => return centred(&painter, rect, "Couldn't fetch the lyrics", neon),
        Loadable::NotLoaded | Loadable::Loading => return centred(&painter, rect, "Loading lyrics…", neon),
    };
    // The words breathe with the beat: a little bigger, a brighter glow.
    let beat = if now.playing { app.vibe.pulse() } else { 0.0 };
    let size = (rect.width() / 22.0).clamp(30.0, 72.0) * (1.0 + 0.035 * beat);
    let wrap = rect.width() * 0.86;
    let active = lyrics.active_line(now.position_ms);
    if !lyrics.synced {
        // Unsynced words still read as karaoke sheets, a few lines at a time.
        let text: Vec<&str> = lyrics.lines.iter().take(8).map(|line| line.text.as_str()).collect();
        let galley = painter.layout(text.join("\n"), theme::bold(size * 0.6), neon, wrap);
        let at = rect.center() - galley.size() / 2.0;
        painter.galley(at, galley, neon);
        return;
    }
    let current = active.unwrap_or(0);
    let line = &lyrics.lines[current];
    let start = line.at_ms.unwrap_or(0);
    let end = lyrics
        .lines
        .get(current + 1)
        .and_then(|next| next.at_ms)
        .unwrap_or(start + LAST_LINE_MS);
    // Sung across most of the gap to the next line, so a held note at the
    // end does not leave the sweep hanging.
    let sweep = if active.is_none() {
        0.0
    } else {
        let span = ((end.saturating_sub(start)) as f32 * 0.85).max(400.0);
        (now.position_ms.saturating_sub(start) as f32 / span).clamp(0.0, 1.0)
    };

    let centre_y = rect.center().y;
    // The line being sung, big, its sung part lit in neon with a glow.
    let text = if line.text.trim().is_empty() { "♪" } else { line.text.as_str() };
    // A long line shrinks to stay on one line before it wraps.
    let natural = painter
        .layout_no_wrap(text.to_owned(), theme::bold(size), neon)
        .size()
        .x;
    let fitted = if natural > wrap { (size * wrap / natural).max(size * 0.62) } else { size };
    let font = theme::bold(fitted);
    let unlit = Color32::from_rgba_unmultiplied(255, 255, 255, 90);
    let galley = painter.layout(text.to_owned(), font.clone(), unlit, wrap);
    let origin = pos2(rect.center().x - galley.size().x / 2.0, centre_y - galley.size().y / 2.0);
    painter.galley(origin, galley.clone(), unlit);
    let lit_galley = painter.layout(text.to_owned(), font.clone(), neon, wrap);
    let rows = &lit_galley.rows;
    let total: f32 = rows.iter().map(|row| row.rect().width()).sum::<f32>().max(1.0);
    let mut left = sweep * total;
    for row in rows {
        let row_rect = row.rect().translate(origin.to_vec2());
        let width = row_rect.width().min(left.max(0.0));
        left -= row_rect.width();
        if width <= 0.0 {
            break;
        }
        let clip = Rect::from_min_size(
            pos2(row_rect.left() - 20.0, row_rect.top() - 20.0),
            vec2(width + 20.0, row_rect.height() + 40.0),
        );
        let lit = painter.with_clip_rect(clip.intersect(rect));
        // The glow: the words again, softly, around themselves.
        let spread = 3.0 + 3.0 * beat;
        let haze = (50.0 + 80.0 * beat) as u8;
        for (dx, dy, alpha) in [(-spread, 0.0, haze), (spread, 0.0, haze), (0.0, -spread, haze), (0.0, spread, haze), (0.0, 0.0, 255)] {
            let colour = if alpha == 255 {
                glow
            } else {
                Color32::from_rgba_unmultiplied(neon.r(), neon.g(), neon.b(), alpha)
            };
            lit.galley_with_override_text_color(origin + vec2(dx, dy), lit_galley.clone(), colour);
        }
    }
    // A thin neon rule under the line, as long as what has been sung.
    let underline_y = origin.y + galley.size().y + 10.0;
    let rule = galley.size().x * sweep;
    painter.line_segment(
        [pos2(origin.x, underline_y), pos2(origin.x + rule, underline_y)],
        Stroke::new(3.0 + 3.0 * beat, neon),
    );

    // The line before, above and faded; the next two below, coming up.
    let small = theme::bold(size * 0.5);
    let above = origin.y - 24.0;
    if let Some(previous) = current.checked_sub(1).and_then(|index| lyrics.lines.get(index)) {
        if active.is_some() {
            let faded = Color32::from_rgba_unmultiplied(255, 255, 255, 70);
            let galley = painter.layout(previous.text.clone(), small.clone(), faded, wrap);
            painter.galley(pos2(rect.center().x - galley.size().x / 2.0, above - galley.size().y), galley, faded);
        }
    }
    let mut below = underline_y + 28.0;
    let first_next = if active.is_none() { current } else { current + 1 };
    for (offset, next) in lyrics.lines.iter().skip(first_next).take(2).enumerate() {
        let alpha = if offset == 0 { 170 } else { 90 };
        let colour = Color32::from_rgba_unmultiplied(255, 255, 255, alpha);
        let galley = painter.layout(next.text.clone(), small.clone(), colour, wrap);
        let height = galley.size().y;
        painter.galley(pos2(rect.center().x - galley.size().x / 2.0, below), galley, colour);
        below += height + 12.0;
    }
}

fn centred(painter: &egui::Painter, rect: Rect, text: &str, colour: Color32) {
    painter.text(rect.center(), Align2::CENTER_CENTER, text, theme::bold(40.0), colour);
}

/// The song's name, the time and a few big controls, quiet at the edges.
fn chrome(app: &mut App, ui: &mut egui::Ui, rect: Rect) {
    let (neon, _) = vice_vis::scene_neon(app);
    let painter = ui.painter().with_clip_rect(rect);
    let top = rect.top() + theme::titlebar_inset(ui.ctx()) + 24.0;
    if let Some(now) = app.now_playing() {
        painter.text(
            pos2(rect.left() + 32.0, top),
            Align2::LEFT_TOP,
            &now.title,
            theme::bold(24.0),
            Color32::WHITE,
        );
        painter.text(
            pos2(rect.left() + 32.0, top + 32.0),
            Align2::LEFT_TOP,
            &now.subtitle,
            theme::regular(16.0),
            Color32::from_white_alpha(170),
        );
        // The song's progress along the bottom edge.
        let fraction = if now.duration_ms == 0 {
            0.0
        } else {
            now.position_ms as f32 / now.duration_ms as f32
        };
        let bar = Rect::from_min_size(pos2(rect.left(), rect.bottom() - 4.0), vec2(rect.width(), 4.0));
        painter.rect_filled(bar, 0.0, Color32::from_white_alpha(30));
        painter.rect_filled(
            Rect::from_min_size(bar.min, vec2(bar.width() * fraction.clamp(0.0, 1.0), 4.0)),
            0.0,
            neon,
        );
        painter.text(
            pos2(rect.right() - 32.0, rect.bottom() - 16.0),
            Align2::RIGHT_BOTTOM,
            format!("{} / {}", vice_vis::clock(now.position_ms), vice_vis::clock(now.duration_ms)),
            FontId::monospace(14.0),
            Color32::from_white_alpha(170),
        );
        // Previous, play or pause, next, along the bottom.
        let playing = now.playing;
        let centre = pos2(rect.center().x, rect.bottom() - 52.0);
        for (index, (icon, action)) in [
            (Icon::SkipBackFilled, Action::Previous),
            (if playing { Icon::PauseFilled } else { Icon::PlayFilled }, Action::TogglePlay),
            (Icon::SkipForwardFilled, Action::Next),
        ]
        .into_iter()
        .enumerate()
        {
            let at = centre + vec2((index as f32 - 1.0) * 76.0, 0.0);
            let size = if index == 1 { 56.0 } else { 44.0 };
            let button = Rect::from_center_size(at, vec2(size, size));
            let response = ui.interact(button, ui.id().with(("karaoke-control", index)), Sense::click());
            let fill = if response.hovered() {
                neon.gamma_multiply(0.45)
            } else {
                Color32::from_black_alpha(110)
            };
            painter.circle(at, size / 2.0, fill, Stroke::new(1.5, neon));
            theme::paint_icon(ui, icon, Rect::from_center_size(at, vec2(size * 0.45, size * 0.45)), size * 0.45, Color32::WHITE);
            if response.clicked() {
                app.actions.push(action);
            }
        }
    }
    // Leave karaoke: top right, and Esc.
    let close = Rect::from_center_size(pos2(rect.right() - 40.0, top + 16.0), vec2(36.0, 36.0));
    let response = ui
        .interact(close, ui.id().with("karaoke-close"), Sense::click())
        .on_hover_text("Leave karaoke (Esc)");
    painter.circle_filled(
        close.center(),
        18.0,
        if response.hovered() { neon.gamma_multiply(0.5) } else { Color32::from_black_alpha(110) },
    );
    theme::paint_icon(ui, Icon::Shrink, Rect::from_center_size(close.center(), vec2(18.0, 18.0)), 18.0, Color32::WHITE);
    if response.clicked() {
        app.actions.push(Action::SetKaraoke(false));
    }
    painter.text(
        pos2(rect.right() - 68.0, top + 16.0),
        Align2::RIGHT_CENTER,
        "KARAOKE",
        theme::bold(14.0),
        neon,
    );
}
