//! The player at the top, as Apple Music has it: the play controls on the
//! left, the song in a display in the middle (cover, title, artist, and the
//! time running along its bottom edge), and volume, lyrics, queue and
//! devices on the right. Clicking the cover opens the full-screen player.

use egui::{Align, Align2, Layout, Rect, Sense, Stroke, UiBuilder, pos2, vec2};

use crate::app::App;
use crate::i18n::gettext;
use crate::model::Action;
use crate::player::RepeatMode;
use crate::theme::{self, Icon};
use crate::ui::widgets::{self, SliderEvent};
use crate::util;

pub const HEIGHT: f32 = 76.0;

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
    let palette = app.palette;
    let now = app.now_playing();
    let inner = rect.shrink2(vec2(widgets::PAGE_PADDING, 10.0));
    let display_width = (inner.width() * 0.46).clamp(300.0, 640.0);
    let display = Rect::from_center_size(inner.center(), vec2(display_width, inner.height()));
    let left = Rect::from_min_max(inner.min, pos2(display.left() - 12.0, inner.bottom()));
    let right = Rect::from_min_max(pos2(display.right() + 12.0, inner.top()), inner.max);

    // The play controls.
    let mut controls = ui.new_child(UiBuilder::new().max_rect(left).layout(Layout::left_to_right(Align::Center)));
    controls.spacing_mut().item_spacing.x = 6.0;
    let enabled = now.as_ref().is_some_and(|now| now.can_control) || app.is_connected();
    let playing = now.as_ref().is_some_and(|now| now.playing);
    let shuffle = now.as_ref().map_or_else(|| app.playing_context_shuffle(), |now| now.shuffle);
    let repeat = now.as_ref().map(|now| now.repeat).unwrap_or_default();
    let dim = if enabled { palette.secondary } else { palette.dim };
    let lit = |on: bool| if on { palette.accent } else { dim };
    if theme::icon_button(&mut controls, Icon::Shuffle, 16.0, lit(shuffle), palette.text, &gettext(app.locale, "Shuffle")).clicked() {
        app.actions.push(Action::ToggleShuffle);
    }
    if theme::icon_button(&mut controls, Icon::SkipBackFilled, 20.0, palette.text, palette.text, &gettext(app.locale, "Previous")).clicked() {
        app.actions.push(Action::Previous);
    }
    let play_label = if playing { gettext(app.locale, "Pause") } else { gettext(app.locale, "Play") };
    if theme::icon_button(
        &mut controls,
        if playing { Icon::PauseFilled } else { Icon::PlayFilled },
        28.0,
        palette.text,
        palette.text,
        &play_label,
    )
    .clicked()
    {
        app.actions.push(Action::TogglePlay);
    }
    if theme::icon_button(&mut controls, Icon::SkipForwardFilled, 20.0, palette.text, palette.text, &gettext(app.locale, "Next")).clicked() {
        app.actions.push(Action::Next);
    }
    let (repeat_icon, repeat_on) = match repeat {
        RepeatMode::Off => (Icon::Repeat, false),
        RepeatMode::Context => (Icon::Repeat, true),
        RepeatMode::Track => (Icon::Repeat1, true),
    };
    if theme::icon_button(&mut controls, repeat_icon, 16.0, lit(repeat_on), palette.text, &gettext(app.locale, "Repeat")).clicked() {
        app.actions.push(Action::CycleRepeat);
    }

    display_panel(app, ui, display, now.as_ref());

    // Volume, lyrics, queue, devices.
    let mut extras = ui.new_child(UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)));
    extras.spacing_mut().item_spacing.x = 4.0;
    let queue_on = app.show_queue_panel;
    if theme::icon_button(&mut extras, Icon::ListMusic, 18.0, lit(queue_on), palette.text, &gettext(app.locale, "Queue")).clicked() {
        app.actions.push(Action::ToggleQueuePanel);
    }
    let lyrics_on = app.show_lyrics_panel;
    if theme::icon_button(&mut extras, Icon::Mic, 18.0, lit(lyrics_on), palette.text, &gettext(app.locale, "Lyrics")).clicked() {
        app.actions.push(Action::ToggleLyricsPanel);
    }
    let remote = now.as_ref().is_some_and(|now| !now.local);
    if theme::icon_button(&mut extras, Icon::Speaker, 18.0, lit(remote), palette.text, &gettext(app.locale, "Devices")).clicked() {
        app.actions.push(Action::ToggleDevicesPopup);
    }
    if extras.available_width() > 110.0 {
        let volume = now.as_ref().map_or(0, |now| now.volume_percent);
        let shown = app.volume_preview.map_or(volume, |preview| (preview * 100.0).round() as u8);
        extras.add_space(4.0);
        let width = (extras.available_width() - 36.0).clamp(50.0, 120.0);
        match widgets::thin_slider(
            &mut extras,
            &palette,
            egui::Id::new("top-player-volume"),
            &gettext(app.locale, "Volume"),
            f32::from(shown) / 100.0,
            width,
            Some(0.05),
        ) {
            SliderEvent::Dragging(value) => app.volume_preview = Some(value),
            SliderEvent::Committed(value) => {
                app.volume_preview = None;
                app.actions.push(Action::SetVolume((value * 100.0).round() as u8));
            }
            SliderEvent::None => {}
        }
        let icon = match shown {
            0 => Icon::VolumeX,
            1..=50 => Icon::Volume1,
            _ => Icon::Volume2,
        };
        if theme::icon_button(&mut extras, icon, 16.0, palette.secondary, palette.text, &gettext(app.locale, "Mute")).clicked() {
            app.actions.push(Action::ToggleMute);
        }
    }
    // A hairline under the bar, as Apple Music's toolbar has.
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, palette.outline));
}

/// The display in the middle: the song, with its time along the bottom.
fn display_panel(app: &mut App, ui: &mut egui::Ui, rect: Rect, now: Option<&crate::app::NowPlaying>) {
    let palette = app.palette;
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 10.0, palette.surface);
    painter.rect_stroke(rect, 10.0, Stroke::new(1.0, palette.outline), egui::StrokeKind::Inside);
    let Some(now) = now else {
        painter.text(rect.center(), Align2::CENTER_CENTER, "♪", theme::bold(22.0), palette.dim);
        return;
    };
    // The cover: a click opens the full-screen player.
    let cover = Rect::from_min_size(rect.min, vec2(rect.height(), rect.height()));
    widgets::playing_cover(ui, &palette, app.backend.art(), "top-player", app.small_art(now, cover.width()), cover, 10.0);
    let cover_response = ui
        .interact(cover, egui::Id::new("top-player-cover"), Sense::click())
        .on_hover_text(gettext(app.locale, "Full-screen player"));
    if cover_response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if cover_response.clicked() {
        app.actions.push(Action::SetLyricsFullscreen(true));
    }
    // The title and the artist and album, centred in what is left.
    let text = Rect::from_min_max(pos2(cover.right() + 10.0, rect.top()), pos2(rect.right() - 34.0, rect.bottom() - 6.0));
    let title = painter.layout_no_wrap(now.title.clone(), theme::medium(13.5), palette.text);
    let artists = now.artists.iter().map(|artist| artist.name.as_str()).collect::<Vec<_>>().join(", ");
    let line = if now.album_name.is_empty() { artists } else { format!("{artists} — {}", now.album_name) };
    let subtitle = painter.layout_no_wrap(line, theme::regular(12.0), palette.secondary);
    let clip = painter.with_clip_rect(text);
    let place = |width: f32| text.center().x - width.min(text.width()) / 2.0;
    clip.galley(pos2(place(title.size().x), text.center().y - title.size().y), title, palette.text);
    clip.galley(pos2(place(subtitle.size().x), text.center().y + 1.0), subtitle, palette.secondary);
    // The heart, on the right.
    let heart = Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y - 2.0), vec2(24.0, 24.0));
    let saved = app.is_saved(&now.uri).unwrap_or(false);
    let mut heart_ui = ui.new_child(UiBuilder::new().max_rect(heart));
    let label = if saved { gettext(app.locale, "Remove from Liked Songs") } else { gettext(app.locale, "Save to Liked Songs") };
    if theme::icon_button(
        &mut heart_ui,
        if saved { Icon::HeartFilled } else { Icon::Heart },
        15.0,
        if saved { palette.accent } else { palette.secondary },
        palette.text,
        &label,
    )
    .clicked()
    {
        app.actions.push(Action::ToggleSaved(now.uri.clone()));
    }
    // The time, as a thin line along the bottom edge; hover shows the
    // times, a click or drag seeks.
    let duration = now.duration_ms;
    let position = match app.seek_preview {
        Some(fraction) => (fraction * duration as f32) as u32,
        None => now.position_ms,
    };
    let fraction = if duration > 0 { position as f32 / duration as f32 } else { 0.0 };
    let track = Rect::from_min_max(pos2(cover.right(), rect.bottom() - 4.0), pos2(rect.right() - 1.0, rect.bottom() - 1.0));
    let hit = track.expand2(vec2(0.0, 6.0));
    let response = ui.interact(hit, egui::Id::new("top-player-seek"), Sense::click_and_drag());
    response.widget_info(|| egui::WidgetInfo::slider(now.can_control, f64::from(fraction * 100.0), "Playback position (%)"));
    let hot = response.hovered() || response.dragged();
    let bar = if hot { track.expand2(vec2(0.0, 1.0)) } else { track };
    painter.rect_filled(bar, 2.0, palette.outline);
    let filled = Rect::from_min_max(bar.min, pos2(bar.left() + bar.width() * fraction.clamp(0.0, 1.0), bar.max.y));
    painter.rect_filled(filled, 2.0, if hot { palette.accent } else { palette.secondary });
    if hot {
        painter.text(pos2(cover.right() + 8.0, rect.bottom() - 10.0), Align2::LEFT_BOTTOM, util::format_duration_ms(position), theme::regular(10.5), palette.secondary);
        painter.text(pos2(rect.right() - 8.0, rect.bottom() - 10.0), Align2::RIGHT_BOTTOM, util::format_duration_ms(duration), theme::regular(10.5), palette.secondary);
    }
    if now.can_control && duration > 0 {
        let at = |pointer: egui::Pos2| ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
        if response.dragged()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            app.seek_preview = Some(at(pointer));
        }
        if (response.drag_stopped() || response.clicked())
            && let Some(pointer) = response.interact_pointer_pos()
        {
            app.seek_preview = None;
            app.actions.push(Action::Seek((at(pointer) * duration as f32) as u32));
        }
    }
}
