//! Ctrl+K command bar: type to jump to a playlist, album, artist or show in
//! your library, run an action such as shuffle, focus mode or the mini
//! player, start a mood, or search Spotify for what you typed.

use super::*;
use crate::mood::Mood;

/// Rows shown at once.
const ROWS: usize = 8;
const ROW_H: f32 = 46.;

#[derive(Clone, Debug)]
pub enum Command {
    PlayPause,
    Next,
    Previous,
    Shuffle,
    Repeat,
    Like,
    NowPlaying,
    Lyrics,
    Queue,
    Focus,
    Vinyl,
    Fluid,
    MiniPlayer,
    Equalizer,
    Settings,
    Home,
    Library,
    Mood(Mood),
    Open(String),
    Search(String),
}

#[derive(Clone)]
struct Entry {
    title: String,
    detail: String,
    icon: Icon,
    art: Option<(ImageSet, bool)>,
    command: Command,
    score: i32,
}

/// How well `name` matches `query`: higher is better, `None` is no match.
fn score(name: &str, query: &str) -> Option<i32> {
    if query.is_empty() {
        return Some(0);
    }
    let name = name.to_lowercase();
    if name.starts_with(query) {
        return Some(300 - name.len().min(200) as i32);
    }
    if name.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(query)) {
        return Some(200 - name.len().min(150) as i32);
    }
    if name.contains(query) {
        return Some(120 - name.len().min(100) as i32);
    }
    // Every word of the query somewhere in the name.
    let words: Vec<&str> = query.split_whitespace().collect();
    (words.len() > 1 && words.iter().all(|w| name.contains(w))).then_some(60)
}

impl Desk {
    pub fn open_palette(&mut self) {
        self.v.palette = true;
        self.v.palette_query.clear();
        self.v.palette_pick = 0;
        self.v.palette_focus = true;
    }

    pub fn close_palette(&mut self, ctx: &mut Context) {
        self.v.palette = false;
        ctx.set_focus(None);
    }

    fn actions(&self) -> Vec<(String, &'static str, Icon, Command)> {
        let playing = self.audio.is_playing();
        let liked = self
            .audio
            .now_playing
            .as_ref()
            .is_some_and(|t| self.saved(&t.uri));
        let mut list = vec![
            (
                if playing { tr("Pause") } else { tr("Play") }.to_owned(),
                tr("Playback"),
                if playing { Icon::Pause } else { Icon::Play },
                Command::PlayPause,
            ),
            (tr("Next song").into(), tr("Playback"), Icon::Forward, Command::Next),
            (tr("Previous song").into(), tr("Playback"), Icon::Backward, Command::Previous),
            (
                if self.audio.shuffle { tr("Shuffle off") } else { tr("Shuffle on") }.into(),
                tr("Playback"),
                Icon::Shuffle,
                Command::Shuffle,
            ),
            (tr("Repeat").into(), tr("Playback"), Icon::Repeat, Command::Repeat),
            (
                if liked { tr("Remove from Liked Songs") } else { tr("Like this song") }.into(),
                tr("Song"),
                Icon::Heart,
                Command::Like,
            ),
            (tr("Now Playing").into(), tr("View"), Icon::ArrowsOut, Command::NowPlaying),
            (tr("Lyrics").into(), tr("View"), Icon::Lyrics, Command::Lyrics),
            (tr("Queue").into(), tr("View"), Icon::MusicQueue, Command::Queue),
            (
                if self.v.focus { tr("Leave focus mode") } else { tr("Focus mode") }.into(),
                tr("View"),
                Icon::Eye,
                Command::Focus,
            ),
            (
                if self.extra.vinyl { tr("Vinyl view off") } else { tr("Vinyl view on") }.into(),
                tr("View"),
                Icon::Music,
                Command::Vinyl,
            ),
            (
                if self.extra.fluid { tr("Fluid background off") } else { tr("Fluid background on") }.into(),
                tr("Look"),
                Icon::Sparkles,
                Command::Fluid,
            ),
            (tr("Equalizer").into(), tr("Settings"), Icon::Volume, Command::Equalizer),
            (tr("Settings").into(), tr("Go to"), Icon::Gear, Command::Settings),
            (tr("Home").into(), tr("Go to"), Icon::Home, Command::Home),
            (tr("Your Library").into(), tr("Go to"), Icon::Library, Command::Library),
        ];
        if cfg!(windows) {
            list.push((tr("Mini player").into(), tr("View"), Icon::Window, Command::MiniPlayer));
        }
        for mood in Mood::ALL {
            list.push((
                tf("Mood: {mood}", &[("mood", mood.label())]),
                tr("Spotify DJ"),
                mood.icon(),
                Command::Mood(mood),
            ));
        }
        list
    }

    /// What the query finds, best first.
    fn palette_entries(&self) -> Vec<Entry> {
        let query = self.v.palette_query.trim().to_lowercase();
        let mut found = Vec::new();
        for (title, detail, icon, command) in self.actions() {
            if let Some(s) = score(&title, &query) {
                // With nothing typed, actions come first in their own order.
                let score = if query.is_empty() { 1000 - found.len() as i32 } else { s + 15 };
                found.push(Entry { title, detail: detail.into(), icon, art: None, command, score });
            }
        }
        if !query.is_empty() {
            for item in self.library().iter() {
                if let Some(s) = score(&item.name, &query) {
                    let kind = match item.kind {
                        LibraryKind::Artist => tr("Artist"),
                        LibraryKind::Album => tr("Album"),
                        LibraryKind::Folder => tr("Folder"),
                        LibraryKind::LikedSongs => tr("Playlist"),
                        LibraryKind::Playlist => tr("Playlist"),
                        _ => tr("In your library"),
                    };
                    found.push(Entry {
                        title: item.name.clone(),
                        detail: if item.subtitle.is_empty() {
                            kind.into()
                        } else {
                            format!("{kind} · {}", item.subtitle)
                        },
                        icon: Icon::Music,
                        art: Some((item.art.clone(), item.kind == LibraryKind::Artist)),
                        command: Command::Open(item.uri.clone()),
                        score: s + 20,
                    });
                }
            }
        }
        found.sort_by(|a, b| b.score.cmp(&a.score));
        found.truncate(ROWS - usize::from(!query.is_empty()));
        if !query.is_empty() {
            let q = self.v.palette_query.trim().to_owned();
            found.push(Entry {
                title: tf("Search Spotify for “{query}”", &[("query", &q)]),
                detail: tr("Songs, artists, albums, podcasts").into(),
                icon: Icon::Search,
                art: None,
                command: Command::Search(q),
                score: 0,
            });
        }
        found
    }

    fn run(&mut self, ctx: &mut Context, command: Command) {
        self.close_palette(ctx);
        match command {
            Command::PlayPause => self.toggle(),
            Command::Next => self.skip(1),
            Command::Previous => self.skip(-1),
            Command::Shuffle => self.toggle_shuffle_active(),
            Command::Repeat => self.cycle_repeat_active(),
            Command::Like => {
                if let Some(t) = self.audio.now_playing.clone() {
                    let saved = self.saved(&t.uri);
                    self.change(ctx, crate::changes::Change::Like(t, !saved));
                }
            }
            Command::NowPlaying => {
                self.v.focus = false;
                self.v.expanded = true;
            }
            Command::Lyrics => {
                self.v.focus = false;
                self.v.pane = Pane::Lyrics;
            }
            Command::Queue => {
                self.v.focus = false;
                self.v.pane = Pane::Queue;
            }
            Command::Focus => self.toggle_focus(),
            Command::Vinyl => {
                self.extra.vinyl ^= true;
                self.save();
            }
            Command::Fluid => {
                self.extra.fluid ^= true;
                self.save();
            }
            Command::MiniPlayer => crate::mini::request(),
            Command::Equalizer | Command::Settings => {
                self.v.focus = false;
                self.go(Route::Settings);
            }
            Command::Home => {
                self.v.focus = false;
                self.go(Route::Home(String::new()));
            }
            Command::Library => {
                self.v.focus = false;
                self.go(Route::library());
            }
            Command::Mood(mood) => self.play_mood(ctx, mood),
            Command::Open(uri) => {
                self.v.focus = false;
                self.v.expanded = false;
                self.open(ctx, &uri);
            }
            Command::Search(q) => {
                self.v.focus = false;
                self.v.expanded = false;
                self.v.query = q.clone();
                self.extra.remember(&q);
                self.go(Route::Search(q));
            }
        }
    }

    /// Draws the command bar when it is open.
    pub fn palette(&mut self, ctx: &mut Context) {
        if !self.v.palette {
            return;
        }
        if ctx.input.take_key(Key::Escape) {
            self.close_palette(ctx);
            return;
        }
        let entries = self.palette_entries();
        let count = entries.len();
        if ctx.input.take_key(Key::Down) && count > 0 {
            self.v.palette_pick = (self.v.palette_pick + 1) % count;
        }
        if ctx.input.take_key(Key::Up) && count > 0 {
            self.v.palette_pick = (self.v.palette_pick + count - 1) % count;
        }
        let enter = ctx.input.take_key(Key::Enter);
        self.v.palette_pick = self.v.palette_pick.min(count.saturating_sub(1));

        let s = ctx.screen;
        // A light veil; a click on it closes the bar.
        let veil = Id::new("palette-veil");
        let layer = ctx.layer(veil, Order::Modal);
        let mut ui = Ui::new(ctx, layer, veil, s);
        ui.painter().fill(s, 0., Color::black(0.32));
        let closed = ui.interact(veil, s, Sense::Click).clicked();
        drop(ui);

        let w = (s.width() - 48.).min(600.);
        let h = 64. + ROW_H * count as f32 + 14.;
        let b = rect(s.center().x - w * 0.5, (s.height() * 0.14).max(60.), w, h);
        let pointer = ctx.input.pointer;
        let moved = pointer.is_some() && pointer != self.v.palette_pointer;
        self.v.palette_pointer = pointer;
        let closed = closed && !pointer.is_some_and(|p| b.contains(p));
        let mut chosen = None;
        Panel::new("palette", b)
            .order(Order::Modal)
            .padding(8.)
            .corner(22.)
            .show(ctx, |ui| {
                let field = sub(b, 8., 8., w - 16., 46.);
                let r = ui.in_rect("palette-field", field, |ui| {
                    ui.add(
                        TextEdit::new(&mut self.v.palette_query)
                            .icon(Icon::Search)
                            .hint(tr("Type a playlist, an artist or a command…"))
                            .width(field.width()),
                    )
                });
                if std::mem::take(&mut self.v.palette_focus) || !r.focused {
                    ui.ctx.set_focus(Some(r.id));
                }
                if r.changed {
                    self.v.palette_pick = 0;
                }
                for (i, e) in entries.iter().enumerate() {
                    let row_b = sub(b, 8., 62. + i as f32 * ROW_H, w - 16., ROW_H - 2.);
                    let (hr, hover) = hit(ui, ("palette-row", i), row_b, &e.title);
                    if hr.hovered && moved {
                        self.v.palette_pick = i;
                    }
                    let on = i == self.v.palette_pick;
                    let mut p = ui.painter();
                    if on {
                        p.fill(row_b, 12., accent_color().fade(0.22));
                    } else if hover > 0.01 {
                        p.fill(row_b, 12., Color::white(0.06 * hover));
                    }
                    drop(p);
                    let mark = sub(row_b, 8., 6., 32., 32.);
                    match &e.art {
                        Some((art, round)) => self.cover(ui, mark, art, *round, Icon::Music),
                        None => {
                            ui.painter().fill(mark, 9., Color::white(0.08));
                            ui.painter().icon(mark.center(), 17., e.icon, WHITE);
                        }
                    }
                    let tw = row_b.width() - 60.;
                    text(ui, sub(row_b, 52., 3., tw, 22.), &e.title, 14.5, Weight::Semibold, WHITE);
                    text(ui, sub(row_b, 52., 22., tw, 18.), &e.detail, 12.5, Weight::Regular, MUTED);
                    if hr.clicked() {
                        chosen = Some(e.command.clone());
                    }
                }
            });
        if enter {
            chosen = chosen.or_else(|| entries.get(self.v.palette_pick).map(|e| e.command.clone()));
        }
        if let Some(command) = chosen {
            self.run(ctx, command);
        } else if closed {
            self.close_palette(ctx);
        }
    }
}
