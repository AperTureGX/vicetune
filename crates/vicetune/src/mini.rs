//! Mini player: the window shrinks to a small strip that stays on top of
//! other windows, with the cover, the song, previous, play/pause and next.
//! The button left of the window controls opens it; the arrows button, or a
//! double click on the strip, goes back to the full window.

use super::*;
use rust_glass::winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use rust_glass::winit::window::WindowLevel;
use std::sync::atomic::{AtomicBool, Ordering};

/// The mini player is showing. The Windows frame hit test reads it: the
/// strip has no resize edges and its title area holds buttons, so the whole
/// window is client area and dragging is done by [`Desk::mini_view`].
pub static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Set by the button in the window's title strip.
static REQUEST: AtomicBool = AtomicBool::new(false);

/// Size of the strip, in points.
const SIZE: (f64, f64) = (400., 104.);
/// The full window's smallest size, as `run_app` opens it.
const FULL_MIN: (f64, f64) = (760., 540.);

/// How the full window was, to put it back.
#[derive(Clone, Copy, Debug)]
pub struct Restore {
    size: PhysicalSize<u32>,
    position: Option<PhysicalPosition<i32>>,
    maximized: bool,
}

/// Asks for the mini player from outside the desk (the title strip button).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn request() {
    REQUEST.store(true, Ordering::Relaxed);
}

impl Desk {
    pub fn mini(&self) -> bool {
        self.v.mini.is_some()
    }

    /// Opens or closes the mini player at the next [`Desk::windows`].
    pub fn toggle_mini(&mut self) {
        self.v.mini_wanted = Some(!self.mini());
    }

    /// Applies a requested change and a drag that started on the strip.
    pub fn apply_mini(&mut self, w: &Window) {
        if REQUEST.swap(false, Ordering::Relaxed) {
            self.v.mini_wanted = Some(true);
        }
        match self.v.mini_wanted.take() {
            Some(true) if self.v.mini.is_none() => self.enter_mini(w),
            Some(false) if self.v.mini.is_some() => self.leave_mini(w),
            _ => {}
        }
        if std::mem::take(&mut self.v.mini_drag) && self.v.mini.is_some() {
            let _ = w.drag_window();
        }
    }

    fn enter_mini(&mut self, w: &Window) {
        if self.v.fullscreen {
            self.v.fullscreen = false;
            chrome::native_frame(w, true);
            w.set_fullscreen(None);
        }
        let restore = Restore {
            size: w.inner_size(),
            position: w.outer_position().ok(),
            maximized: w.is_maximized(),
        };
        if restore.maximized {
            w.set_maximized(false);
        }
        w.set_min_inner_size(Some(LogicalSize::new(SIZE.0 * 0.75, SIZE.1 * 0.85)));
        w.set_resizable(false);
        let _ = w.request_inner_size(LogicalSize::new(SIZE.0, SIZE.1));
        let position = self.v.mini_position.or_else(|| corner(w));
        if let Some(position) = position {
            w.set_outer_position(position);
        }
        w.set_window_level(WindowLevel::AlwaysOnTop);
        ACTIVE.store(true, Ordering::Relaxed);
        self.v.mini = Some(restore);
        w.request_redraw();
    }

    fn leave_mini(&mut self, w: &Window) {
        let Some(restore) = self.v.mini.take() else {
            return;
        };
        self.v.mini_position = w.outer_position().ok();
        ACTIVE.store(false, Ordering::Relaxed);
        w.set_window_level(WindowLevel::Normal);
        w.set_resizable(true);
        w.set_min_inner_size(Some(LogicalSize::new(FULL_MIN.0, FULL_MIN.1)));
        let _ = w.request_inner_size(restore.size);
        if let Some(position) = restore.position {
            w.set_outer_position(position);
        }
        if restore.maximized {
            w.set_maximized(true);
        }
        w.focus_window();
        w.request_redraw();
    }

    /// Draws the strip in place of the full interface.
    pub fn mini_view(&mut self, ctx: &mut Context, g: ImageId) {
        let a = ctx.screen;
        let w = a.width();
        let h = a.height();
        let audio = self.audio.clone();
        let track = audio.now_playing.clone();
        let art = track.as_ref().map(|t| t.art.clone()).unwrap_or_default();
        let color = track
            .as_ref()
            .and_then(|t| t.color.or_else(|| self.art.color(&t.art)))
            .unwrap_or(0x9a60ac);
        self.art.wallpaper(
            ctx,
            Some(&art).filter(|a| !a.sources.is_empty() && !self.extra.plain),
            g,
            color,
        );
        let id = Id::new("mini");
        let layer = ctx.layer(id, Order::Bar);
        let mut ui = Ui::new(ctx, layer, id, a);
        let controls = 176.;
        // The cover and the song move the window; a double click goes back.
        let grip = ui.interact(
            ui.make_id("mini-grip"),
            rect(0., 0., (w - controls).max(0.), h),
            Sense::Click,
        );
        if grip.double_clicked {
            self.v.mini_wanted = Some(false);
        } else if grip.pressed {
            self.v.mini_drag = true;
        }
        let side = (h - 28.).clamp(40., 76.);
        let cover = rect(14., (h - side) * 0.5, side, side);
        let fallback = if track.is_some() {
            Icon::Music
        } else {
            Icon::Heart
        };
        if track.as_ref().is_some_and(|t| t.narration.is_some()) {
            dj::artwork(&mut ui, cover, &audio);
        } else {
            self.cover(&mut ui, cover, &art, false, fallback);
        }
        let tx = cover.right() + 12.;
        let tw = (w - controls - tx - 6.).max(0.);
        let (title, artist) = match &track {
            Some(t) => (t.title.as_str(), t.artist_names.as_str()),
            None => (tr("ViceTune"), tr("Nothing playing")),
        };
        text(&mut ui, rect(tx, h * 0.5 - 25., tw, 24.), title, 15., Weight::Semibold, WHITE);
        text(&mut ui, rect(tx, h * 0.5 + 1., tw, 22.), artist, 13., Weight::Regular, MUTED);
        let cy = h * 0.5;
        let x = w - controls;
        if icon(&mut ui, "mini-prev", rect(x + 6., cy - 19., 38., 38.), Icon::Backward, tr("Previous"), false) {
            self.skip(-1)
        }
        if play(
            &mut ui,
            "mini-play",
            rect(x + 48., cy - 22., 44., 44.),
            audio.is_playing(),
            audio.audio_loading || self.v.pending_play.is_some(),
        ) {
            self.toggle()
        }
        if icon(&mut ui, "mini-next", rect(x + 96., cy - 19., 38., 38.), Icon::Forward, tr("Next"), false) {
            self.skip(1)
        }
        if icon(
            &mut ui,
            "mini-leave",
            rect(x + 140., cy - 15., 30., 30.),
            Icon::ArrowsOut,
            tr("Back to the full window"),
            false,
        ) {
            self.v.mini_wanted = Some(false);
        }
        // How far into the song, as a thin line along the bottom.
        let duration = if audio.duration_ms > 0 {
            audio.duration_ms
        } else {
            track.as_ref().map_or(0, |t| t.duration_ms)
        };
        if duration > 0 {
            let done = (audio.position_ms as f32 / duration as f32).clamp(0., 1.);
            let mut p = ui.painter();
            p.fill(rect(0., h - 3., w, 3.), 0., Color::white(0.12));
            p.fill(rect(0., h - 3., w * done, 3.), 0., ACCENT);
        }
    }
}

/// The lower right corner of the screen the window is on, above the task bar.
fn corner(w: &Window) -> Option<PhysicalPosition<i32>> {
    let monitor = w.current_monitor()?;
    let scale = monitor.scale_factor();
    let origin = monitor.position();
    let screen = monitor.size();
    let width = (SIZE.0 * scale) as i32;
    let height = (SIZE.1 * scale) as i32;
    let x = origin.x + screen.width as i32 - width - (24. * scale) as i32;
    let y = origin.y + screen.height as i32 - height - (72. * scale) as i32;
    Some(PhysicalPosition::new(x.max(origin.x), y.max(origin.y)))
}
