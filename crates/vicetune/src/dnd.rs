//! Dragging songs: pick up a song from any song list and drop it on a
//! playlist in the sidebar to add it there, or on the queue (its button in
//! the player bar, or the open queue) to play it after the queue.

use super::*;
use crate::changes::Change;

/// Movement in points before a press on a song turns into a drag.
const SLOP: f32 = 7.;

/// A song being carried.
#[derive(Clone)]
pub struct SongDrag(pub Track);

impl Desk {
    /// Lets the song row `b` (with response `r`) be picked up. Returns true
    /// while this row's song is being carried, when a release on it is a
    /// drop rather than a click.
    pub fn drag_song(&mut self, ui: &mut Ui, r: &Response, b: Rect, t: &Track) -> bool {
        let carried = ui.ctx.dragged_id() == Some(r.id);
        if carried || t.uri.is_empty() {
            return carried;
        }
        if r.held && ui.ctx.dragged_id().is_none() {
            if let Some(p) = r.pointer {
                let from = ui.ctx.input.press_origin;
                if (p - from).length() > SLOP {
                    let size = vec2(b.width().min(300.), 52.);
                    let grab = vec2((from.x - b.left()).clamp(0., size.x), size.y * 0.5);
                    ui.ctx.start_drag(r.id, Box::new(SongDrag(t.clone())), grab, size);
                    return true;
                }
            }
        }
        false
    }

    /// A drop target: lights up while a song is over it and gives the song
    /// when it is let go there.
    pub fn song_target(&mut self, ui: &mut Ui, b: Rect, corner: f32) -> Option<Track> {
        let over = ui.ctx.drag_over::<SongDrag>(b);
        let id = ui.make_id(("song-target", b.min.x as i32, b.min.y as i32));
        let t = ui.ctx.animate_bool(id, over, Tuning::SNAP);
        if t > 0.005 {
            let c = accent_color();
            let mut p = ui.painter();
            p.fill(b, corner, c.alpha(0.16 * t));
            p.stroke(b, corner, 1.5, c.alpha(0.75 * t));
        }
        ui.ctx.take_drop::<SongDrag>(b).map(|SongDrag(t)| t)
    }

    /// Adds a dropped song to a playlist.
    pub fn drop_on_playlist(&mut self, ctx: &mut Context, playlist: &str, name: &str, t: Track) {
        if t.uri.starts_with("spotify:local:") {
            ctx.toast(Some(Icon::Info), tr("Local files can’t be added to Spotify playlists."));
            return;
        }
        self.change(ctx, Change::Add(playlist.to_owned(), t));
        ctx.toast(Some(Icon::Check), &tf("Added to {name}", &[("name", name)]));
    }

    /// Adds a dropped song to the queue.
    pub fn drop_on_queue(&mut self, ctx: &mut Context, t: Track) {
        if self.track_blocked(&t) {
            ctx.toast(Some(Icon::Warning), tr("This artist is blocked."));
        } else {
            self.queue_track_active(&t, false);
            ctx.toast(Some(Icon::Queue), tr("Added to queue"));
        }
    }

    /// The carried song under the pointer: cover, title and artist on a
    /// small glass plate.
    pub fn drag_plate(&mut self, ctx: &mut Context) {
        let Some(SongDrag(t)) = ctx.dragged::<SongDrag>() else {
            return;
        };
        let Some(b) = ctx.drag_rect() else { return };
        ctx.request_repaint();
        let id = Id::new("song-drag-plate");
        Panel::new(id, b)
            .order(Order::Tooltip)
            .padding(0.)
            .corner(14.)
            .show(ctx, |ui| {
                self.cover(ui, sub(b, 6., 6., 40., 40.), &t.art, false, Icon::Music);
                let w = b.width() - 60.;
                text(ui, sub(b, 54., 6., w, 22.), &t.title, 14., Weight::Semibold, WHITE);
                text(ui, sub(b, 54., 26., w, 20.), &t.artist_names, 12.5, Weight::Regular, MUTED);
            });
    }
}
