//! Focus mode: everything but the music goes away. The cover, the song and
//! a few controls on the left, the lyrics large and calm on the right, and
//! an optional 25-minute focus timer that pauses the music when it is done.

use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

/// Set by the button in the window's title strip.
static REQUEST: AtomicBool = AtomicBool::new(false);

/// Asks for focus mode from outside the desk (the title strip button).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn request() {
    REQUEST.store(true, Ordering::Relaxed);
}

/// Length of a focus session, in seconds.
const SESSION: f64 = 25. * 60.;

impl Desk {
    pub fn focusing(&mut self) -> bool {
        if REQUEST.swap(false, Ordering::Relaxed) {
            self.toggle_focus();
        }
        self.v.focus
    }

    pub fn toggle_focus(&mut self) {
        self.v.focus ^= true;
        if self.v.focus {
            self.v.pane = Pane::None;
            self.v.expanded = false;
            self.v.menu = None;
        }
    }

    /// Ends a finished focus session: the music pauses and a note says so.
    fn focus_timer(&mut self, ctx: &mut Context) {
        let Some(end) = self.v.focus_until else { return };
        if ctx.time >= end {
            self.v.focus_until = None;
            if self.audio.is_playing() {
                self.toggle();
            }
            ctx.toast(Some(Icon::Check), tr("Focus session done. Time for a break."));
        } else {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    /// Draws focus mode over the whole window.
    pub fn focus_view(&mut self, ctx: &mut Context, g: ImageId) {
        self.focus_timer(ctx);
        // The keys of focus mode, unless the command bar has them.
        if self.v.palette {
        } else if ctx.input.take_key(Key::Escape) {
            self.v.focus = false;
            return;
        } else if ctx.input.take_key(Key::Space) {
            self.toggle();
        }
        let command = |ctx: &mut Context, k: Key| {
            let keys = &mut ctx.input.keys;
            let count = keys.len();
            keys.retain(|(key, m)| !(*key == k && m.command));
            keys.len() != count
        };
        if !self.v.palette {
            if command(ctx, Key::Left) {
                self.skip(-1)
            }
            if command(ctx, Key::Right) {
                self.skip(1)
            }
            if command(ctx, Key::Char('k')) {
                self.open_palette();
            }
        }

        let a = ctx.screen;
        let audio = self.audio.clone();
        let track = audio.now_playing.clone();
        let color = track
            .as_ref()
            .and_then(|t| t.color.or_else(|| self.art.color(&t.art)));
        let art = track.as_ref().map(|t| t.art.clone()).unwrap_or_default();
        self.art.wallpaper(
            ctx,
            Some(&art).filter(|a| !a.sources.is_empty() && !self.extra.plain),
            g,
            color.unwrap_or(0x9a60ac),
        );
        self.fluid_background(ctx, color);
        let id = Id::new("focus");
        let layer = ctx.layer(id, Order::Content);
        let mut ui = Ui::new(ctx, layer, id, a);
        // Calmer than the rest of the app: a darker veil over the backdrop.
        ui.painter().fill(a, 0., Color::black(0.28));

        let w = a.width();
        let h = a.height();
        let left_w = (w * 0.38).clamp(240., 520.);
        let pad = (w * 0.05).clamp(24., 72.);
        let side = (left_w - pad * 0.6).min(h * 0.5).max(120.);
        let col = rect(pad, 0., left_w - pad * 0.4, h);
        let top = (h - side - 210.).max(40.) * 0.5;
        let cover = rect(col.center().x - side * 0.5, top, side, side);
        if let Some(t) = &track {
            if self.extra.vinyl {
                self.vinyl(&mut ui, cover, t, &audio);
            } else {
                self.cover_tilt(&mut ui, cover, &t.art, Icon::Music);
            }
        } else {
            self.cover(&mut ui, cover, &art, false, Icon::Music);
        }
        let ty = cover.bottom() + 26.;
        let (title, artist) = match &track {
            Some(t) => (t.title.as_str(), t.artist_names.as_str()),
            None => (tr("Nothing playing"), ""),
        };
        let tw = col.width();
        center(&mut ui, rect(col.left(), ty, tw, 32.), title, 23., Weight::Bold, WHITE);
        center(&mut ui, rect(col.left(), ty + 32., tw, 24.), artist, 16., Weight::Regular, MUTED);
        let cy = ty + 92.;
        let cx = col.center().x;
        if icon(&mut ui, "focus-prev", rect(cx - 84., cy - 20., 40., 40.), Icon::Backward, tr("Previous"), false) {
            self.skip(-1)
        }
        if play(
            &mut ui,
            "focus-play",
            rect(cx - 26., cy - 26., 52., 52.),
            audio.is_playing(),
            audio.audio_loading || self.v.pending_play.is_some(),
        ) {
            self.toggle()
        }
        if icon(&mut ui, "focus-next", rect(cx + 44., cy - 20., 40., 40.), Icon::Forward, tr("Next"), false) {
            self.skip(1)
        }
        // The focus timer.
        let tb = rect(cx - 95., cy + 44., 190., 38.);
        let now = ui.ctx.time;
        match self.v.focus_until {
            Some(end) => {
                let left = (end - now).max(0.);
                let label = format!("{:02}:{:02}", (left / 60.) as u32, (left % 60.) as u32);
                let done = (1. - left / SESSION).clamp(0., 1.) as f32;
                let ring = vec2(tb.left() + 19., tb.center().y);
                if pill(&mut ui, "focus-timer", tb, &label, None, true) {
                    self.v.focus_until = None;
                }
                let mut p = ui.painter();
                p.arc(ring, 9., 2.5, 0., std::f32::consts::TAU, Color::white(0.18), Color::white(0.18));
                p.arc(ring, 9., 2.5, -std::f32::consts::FRAC_PI_2, done * std::f32::consts::TAU, ACCENT, ACCENT);
            }
            None => {
                if pill(&mut ui, "focus-timer", tb, tr("25 min focus"), Some(Icon::Clock), false) {
                    self.v.focus_until = Some(now + SESSION);
                    if !self.audio.is_playing() && self.audio.now_playing.is_some() {
                        self.toggle();
                    }
                }
            }
        }
        // Leave focus mode.
        if icon(
            &mut ui,
            "focus-leave",
            rect(w - 64., 44., 40., 40.),
            Icon::ArrowsIn,
            tr("Leave focus mode (Esc)"),
            false,
        ) {
            self.v.focus = false;
        }
        // The lyrics, large and calm.
        let lyrics = rect(left_w + pad * 0.5, 40., (w - left_w - pad * 1.5).max(100.), h - 80.);
        if let Some(t) = &track {
            if w - left_w > 320. {
                let opacity = ui.opacity;
                ui.clip = lyrics;
                self.verse(&mut ui, lyrics, t, audio.position_ms, true, false);
                ui.opacity = opacity;
            }
        }
        ui.ctx.request_repaint_after(Duration::from_millis(250));
    }
}
