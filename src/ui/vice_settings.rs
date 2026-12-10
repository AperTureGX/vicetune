//! ViceTune settings: one window for everything ViceTune adds on top of
//! Spotify — the look, the motion, the weather, the radio and its DJs,
//! the rewards, Home and the queue.

use egui::{Align, Layout, RichText, vec2};

use crate::app::App;
use crate::model::Action;
use crate::settings::{Backdrop, DjTalk, InkStyle, Performance, PlayerBarVis, ViceTheme};
use crate::theme::{self, Palette};
use crate::ui::widgets;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    Comfort,
    #[default]
    Look,
    Motion,
    Weather,
    Radio,
    Rewards,
    HomeQueue,
    Connections,
    Extras,
}

impl Tab {
    const ALL: [Self; 9] = [
        Self::Comfort,
        Self::Look,
        Self::Motion,
        Self::Weather,
        Self::Radio,
        Self::Rewards,
        Self::HomeQueue,
        Self::Connections,
        Self::Extras,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Look => "Look",
            Self::Motion => "Motion & beat",
            Self::Weather => "Weather & sky",
            Self::Radio => "Radio & DJs",
            Self::Rewards => "Achievements",
            Self::HomeQueue => "Home & queue",
            Self::Connections => "Discord",
            Self::Comfort => "Comfort",
            Self::Extras => "Sounds & extras",
        }
    }
}

/// One setting: its name and a line on what it does on the left, its
/// control on the right.
fn row(ui: &mut egui::Ui, palette: &Palette, title: &str, about: &str, control: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let text_width = (ui.available_width() - 250.0).max(180.0);
        ui.vertical(|ui| {
            ui.set_width(text_width);
            ui.label(RichText::new(title).strong().color(palette.text));
            ui.label(RichText::new(about).small().color(palette.secondary));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().slider_width = 150.0;
            control(ui);
        });
    });
    ui.add_space(6.0);
    ui.separator();
}

/// A setting whose control is too wide to sit beside its text: the
/// control goes underneath.
fn row_below(ui: &mut egui::Ui, palette: &Palette, title: &str, about: &str, control: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(6.0);
    ui.label(RichText::new(title).strong().color(palette.text));
    ui.label(RichText::new(about).small().color(palette.secondary));
    ui.add_space(4.0);
    ui.horizontal_wrapped(control);
    ui.add_space(6.0);
    ui.separator();
}

fn heading(ui: &mut egui::Ui, palette: &Palette, text: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(text).size(13.0).strong().color(palette.accent));
}

/// A switch; returns whether it changed.
fn toggle(ui: &mut egui::Ui, palette: &Palette, label: &str, on: &mut bool) -> bool {
    widgets::switch(ui, palette, label, on).changed()
}

/// A row of choices; returns the one clicked, if it is a change.
fn choices<T: Copy + PartialEq>(ui: &mut egui::Ui, palette: &Palette, current: T, options: &[(T, &str)]) -> Option<T> {
    // In a right-to-left row the last option goes first.
    let mut chosen = None;
    ui.spacing_mut().item_spacing.x = 4.0;
    let backwards = ui.layout().prefer_right_to_left();
    let ordered: Vec<&(T, &str)> = if backwards { options.iter().rev().collect() } else { options.iter().collect() };
    for (value, label) in ordered {
        let selected = *value == current;
        if theme::soft_button(ui, palette, None, label, selected).clicked() && !selected {
            chosen = Some(*value);
        }
    }
    chosen
}

pub fn window(app: &mut App, ctx: &egui::Context) {
    if !app.show_vice_settings {
        return;
    }
    let palette = app.palette;
    let tab_id = egui::Id::new("vicetune-settings-tab");
    let mut tab: Tab = ctx.data(|data| data.get_temp(tab_id)).unwrap_or_default();
    let mut open = true;
    let mut changed = false;
    egui::Window::new("ViceTune settings")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(vec2(760.0, 540.0))
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                // The tabs.
                ui.vertical(|ui| {
                    ui.set_width(150.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for each in Tab::ALL {
                        let selected = each == tab;
                        let text = RichText::new(each.label()).color(if selected { app.vibe.neon() } else { palette.text });
                        if ui.add_sized(vec2(150.0, 30.0), egui::Button::selectable(selected, text)).clicked() {
                            tab = each;
                        }
                    }
                    ui.add_space(16.0);
                    if ui
                        .button("Reset to defaults")
                        .on_hover_text("Puts every ViceTune setting back as it was. Your achievements and stations stay.")
                        .clicked()
                    {
                        app.settings.reset_vicetune();
                        app.actions.push(Action::SetViceTheme(app.settings.vice_theme));
                        changed = true;
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(ui.available_width() - 12.0);
                    ui.vertical(|ui| changed |= match tab {
                        Tab::Look => look(app, ui, &palette),
                        Tab::Motion => motion(app, ui, &palette),
                        Tab::Weather => weather(app, ui, &palette),
                        Tab::Radio => radio(app, ui, &palette),
                        Tab::Rewards => rewards(app, ui, &palette),
                        Tab::HomeQueue => home_queue(app, ui, &palette),
                        Tab::Connections => connections(app, ui, &palette),
                        Tab::Comfort => comfort(app, ui, &palette),
                        Tab::Extras => extras(app, ui, &palette),
                    });
                });
            });
        });
    ctx.data_mut(|data| data.insert_temp(tab_id, tab));
    if changed {
        app.actions.push(Action::SettingsChanged);
    }
    if !open {
        app.show_vice_settings = false;
    }
}

fn comfort(app: &mut App, ui: &mut egui::Ui, palette: &Palette) -> bool {
    let mut changed = false;
    heading(ui, palette, "Reading");
    row(ui, palette, "Text and interface size", "Makes everything bigger or smaller. Ctrl and + or − does it too.", |ui| {
        let mut zoom = app.settings.zoom;
        ui.label(format!("{:.0}%", zoom * 100.0));
        if ui.add(egui::Slider::new(&mut zoom, 0.75..=2.0).step_by(0.05).show_value(false)).changed() {
            app.settings.zoom = zoom;
            ui.ctx().set_zoom_factor(zoom);
            changed = true;
        }
    });
    let s = &mut app.settings;
    row(ui, palette, "High contrast", "Solid panels instead of glass, brighter text, firmer edges, and a fainter background.", |ui| {
        changed |= toggle(ui, palette, "High contrast", &mut s.high_contrast);
    });
    heading(ui, palette, "Motion");
    row(ui, palette, "Calm", "Turns off all motion in ViceTune: the moving background, pulses, slides, zooms and scrolling titles. Separate from the Windows setting.", |ui| {
        changed |= toggle(ui, palette, "Calm", &mut s.calm);
    });
    heading(ui, palette, "Keyboard");
    ui.label(
        RichText::new(
            "Press Tab to move between buttons, Enter or Space to press one, and Escape to close a window. \
             A ring shows where you are. Ctrl+I opens This song, Ctrl+F searches.",
        )
        .color(palette.secondary),
    );
    heading(ui, palette, "Power");
    row(ui, palette, "Save power", "The background holds still and the window redraws only when something changes. For laptops on battery and older computers.", |ui| {
        if let Some(choice) = choices(ui, palette, s.performance, &Performance::ALL.map(|mode| (mode, mode.label()))) {
            s.performance = choice;
            changed = true;
        }
    });
    if app.saving_power() {
        ui.label(RichText::new("Saving power now.").small().color(palette.secondary));
    }
    heading(ui, palette, "Getting started");
    row(ui, palette, "Welcome tour", "The short tour of stations, DJs, Jams and settings.", |ui| {
        if ui.button("Show the tour").clicked() {
            app.actions.push(Action::ShowWelcome(true));
        }
    });
    changed
}

fn extras(app: &mut App, ui: &mut egui::Ui, palette: &Palette) -> bool {
    let mut changed = false;
    let s = &mut app.settings;
    heading(ui, palette, "Sound effects");
    row(ui, palette, "Button clicks", "A soft click when you play, pause or skip.", |ui| {
        changed |= toggle(ui, palette, "Button clicks", &mut s.sfx_clicks);
    });
    row(ui, palette, "Tape rewind", "A tape rewinding when you go back a song.", |ui| {
        changed |= toggle(ui, palette, "Tape rewind", &mut s.sfx_rewind);
    });
    row(ui, palette, "Vinyl crackle", "Soft crackle under songs from before 1985, while they play here.", |ui| {
        changed |= toggle(ui, palette, "Vinyl crackle", &mut s.sfx_crackle);
    });
    heading(ui, palette, "Seasons");
    let season = crate::season::Season::now().map(|season| format!(" It's {} now.", season.label())).unwrap_or_default();
    let about = format!("Snow and red and green at Christmas, fireworks at midnight on New Year's Eve, embers at Halloween, warm colours in summer.{season}");
    row(ui, palette, "Seasonal looks", &about, |ui| {
        changed |= toggle(ui, palette, "Seasonal looks", &mut s.seasonal);
    });
    heading(ui, palette, "Desktop bubble");
    let mut bubble = s.bubble;
    row(ui, palette, "Floating now playing", "A small window that stays on top with the song, controls and the ink. Drag it anywhere; double-click it for the big window.", |ui| {
        if toggle(ui, palette, "Desktop bubble", &mut bubble) {
            app.actions.push(Action::SetBubble(bubble));
        }
    });
    if app.autostart.is_some_and(|state| state != fastframe_autostart::State::Unsupported) {
        use fastframe_autostart::Start;
        heading(ui, palette, "Start with Windows");
        let current = app.start_with_computer();
        row(ui, palette, "Open ViceTune when you sign in", "In the tray: ready in the background, without a window, so music is a click away.", |ui| {
            let options = [(None, "Off"), (Some(Start::Window), "With the window"), (Some(Start::Hidden), "In the tray")];
            if let Some(choice) = choices(ui, palette, current, &options) {
                if choice == Some(Start::Hidden) && !app.settings.keep_playing_in_background {
                    app.settings.keep_playing_in_background = true;
                    changed = true;
                }
                app.actions.push(Action::SetStartWithComputer(choice));
            }
        });
    }
    heading(ui, palette, "Backup");
    row(ui, palette, "Back up ViceTune", "Saves your settings, achievements, stations, smart playlists and measured tempos to a file, to bring to another computer. Passwords aren't included.", |ui| {
        if ui.button("Restore…").clicked() {
            app.actions.push(Action::RestoreSettings);
        }
        if ui.button("Save backup…").clicked() {
            app.actions.push(Action::BackupSettings);
        }
    });
    changed
}

fn look(app: &mut App, ui: &mut egui::Ui, palette: &Palette) -> bool {
    let mut changed = false;
    let s = &mut app.settings;
    heading(ui, palette, "Colours");
    row(ui, palette, "Neon from the cover", "The glow, the player bar's edge, the scenes and the visualizer take the playing cover's colour.", |ui| {
        changed |= toggle(ui, palette, "Neon from the cover", &mut s.neon_from_cover);
    });
    row(ui, palette, "Accent from the cover", "Buttons and highlights on the pages use the cover's colour too.", |ui| {
        changed |= toggle(ui, palette, "Accent from the cover", &mut s.accent_from_art);
    });
    let mut theme_choice = None;
    row_below(ui, palette, "ViceTune colours", "Recolour the whole app as a neon scene. Time of day: Ocean by day, Sunset in the evening, Night after dark.", |ui| {
        theme_choice = choices(
            ui,
            palette,
            s.vice_theme,
            &ViceTheme::ALL.map(|mode| (mode, mode.label())),
        );
    });
    if let Some(mode) = theme_choice {
        app.actions.push(Action::SetViceTheme(mode));
    }
    let s = &mut app.settings;
    heading(ui, palette, "Liquid glass");
    row(ui, palette, "Liquid glass", "Panels, cards and the player bar turn to dark see-through glass, with white pill buttons.", |ui| {
        changed |= toggle(ui, palette, "Liquid glass", &mut s.glass);
    });
    row(ui, palette, "Background", "Liquid: ink swirling in the playing cover's colours. Cover: the cover itself, softened. Plain: no background.", |ui| {
        if let Some(background) = choices(ui, palette, s.background, &Backdrop::ALL.map(|b| (b, b.label()))) {
            s.background = background;
            changed = true;
        }
    });
    let streak = app.streak();
    let mut ink_choice = None;
    row_below(
        ui,
        palette,
        "Ink colours",
        &format!("The cover's colours, or a set unlocked by listening days in a row. Your streak: {streak} {}.", if streak == 1 { "day" } else { "days" }),
        |ui| {
            for style in InkStyle::ALL {
                let needed = style.streak_needed();
                let unlocked = streak >= needed || app.settings.ink_style == style;
                let label = if unlocked { style.label().to_owned() } else { format!("{} · {needed} days", style.label()) };
                let selected = app.settings.ink_style == style;
                let response = ui.add_enabled(unlocked, egui::Button::selectable(selected, label));
                if response.clicked() && !selected {
                    ink_choice = Some(style);
                }
            }
        },
    );
    if let Some(style) = ink_choice {
        app.settings.ink_style = style;
        changed = true;
    }
    let s = &mut app.settings;
    row(ui, palette, "How much it shows", "Lower keeps the pages calm; higher lets the background shine through.", |ui| {
        changed |= ui
            .add_enabled(s.background != Backdrop::Plain, egui::Slider::new(&mut s.backdrop_strength, 0.25..=2.0).show_value(false))
            .changed();
    });
    heading(ui, palette, "Player bar");
    let mut vis = None;
    row(ui, palette, "Visualizer", "What moves behind the player bar's controls while a song plays here. With liquid glass on, only Spectrum and Waveform show, so the bar stays see-through.", |ui| {
        egui::ComboBox::from_id_salt("vicetune-settings-vis")
            .selected_text(s.player_bar_vis.label())
            .show_ui(ui, |ui| {
                for mode in PlayerBarVis::ALL {
                    if ui.selectable_label(s.player_bar_vis == mode, mode.label()).clicked() && s.player_bar_vis != mode {
                        vis = Some(mode);
                    }
                }
            });
    });
    if let Some(mode) = vis {
        app.settings.player_bar_vis = mode;
        changed = true;
    }
    changed
}

fn motion(app: &mut App, ui: &mut egui::Ui, palette: &Palette) -> bool {
    let mut changed = false;
    let s = &mut app.settings;
    if crate::motion::reduced(ui.ctx()) {
        ui.label(RichText::new("Windows is set to reduce animations, so ViceTune keeps still whatever you choose here.").color(palette.secondary));
    }
    heading(ui, palette, "The beat");
    row(ui, palette, "Beat strength", "How hard the play button, neon edges, car radio, station tiles and the background pulse. All the way left: still.", |ui| {
        let label = match s.beat_strength {
            x if x <= 0.01 => "Off".to_owned(),
            x => format!("{:.0}%", x * 100.0),
        };
        ui.label(label);
        changed |= ui.add(egui::Slider::new(&mut s.beat_strength, 0.0..=2.0).show_value(false)).changed();
    });
    row(ui, palette, "Background moves", "The ink swirls, or the cover drifts, while music plays, and swells on the beat.", |ui| {
        changed |= toggle(ui, palette, "Background moves", &mut s.backdrop_motion);
    });
    heading(ui, palette, "Smooth motion");
    row(ui, palette, "Pages slide in", "A new page slides in from the side instead of appearing at once.", |ui| {
        changed |= toggle(ui, palette, "Pages slide in", &mut s.page_slide);
    });
    row(ui, palette, "Covers zoom in", "When a song starts, its cover in the player bar zooms in gently.", |ui| {
        changed |= toggle(ui, palette, "Covers zoom in", &mut s.cover_zoom);
    });
    row(ui, palette, "Scrolling titles", "A title too long for the player bar scrolls like a radio display.", |ui| {
        changed |= toggle(ui, palette, "Scrolling titles", &mut s.title_marquee);
    });
    changed
}

fn weather(app: &mut App, ui: &mut egui::Ui, palette: &Palette) -> bool {
    let mut changed = false;
    heading(ui, palette, "Your weather");
    row(ui, palette, "Town", "Whose weather the scenes show. ViceTune asks Open-Meteo every 20 minutes, and only once a town is set.", |ui| {
        if ui.button("Save").clicked() {
            app.settings.weather_city = app.weather_input.trim().to_owned();
            changed = true;
        }
        let field = ui.add(egui::TextEdit::singleline(&mut app.weather_input).hint_text("e.g. Miami").desired_width(150.0));
        if field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            app.settings.weather_city = app.weather_input.trim().to_owned();
            changed = true;
        }
    });
    if let Some(now) = &app.weather.now {
        ui.label(RichText::new(format!("Now in {}: {}, {}", now.place, now.temperature_text(), now.sky.label())).color(palette.secondary));
    } else if let Some(error) = &app.weather.error {
        ui.colored_label(palette.danger, error);
    }
    let s = &mut app.settings;
    row(ui, palette, "Units", "Celsius or Fahrenheit.", |ui| {
        if let Some(fahrenheit) = choices(ui, palette, s.weather_fahrenheit, &[(false, "°C"), (true, "°F")]) {
            s.weather_fahrenheit = fahrenheit;
            changed = true;
        }
    });
    heading(ui, palette, "In the scenes");
    row(ui, palette, "Weather in the scenes", "Rain, snow, fog and storms in the neon scenes when it does where you are.", |ui| {
        changed |= toggle(ui, palette, "Weather in the scenes", &mut s.weather_scenes);
    });
    row(ui, palette, "Real time of day", "The sky darkens at night and lifts by day.", |ui| {
        changed |= toggle(ui, palette, "Real time of day", &mut s.real_sky);
    });
    row(ui, palette, "The moon", "At night, the moon in tonight's real phase.", |ui| {
        changed |= toggle(ui, palette, "The moon", &mut s.show_moon);
    });
    row(ui, palette, "Temperature on the car radio", "The car radio's display shows the temperature outside.", |ui| {
        changed |= toggle(ui, palette, "Temperature on the car radio", &mut s.car_temperature);
    });
    changed
}

fn radio(app: &mut App, ui: &mut egui::Ui, palette: &Palette) -> bool {
    let mut changed = false;
    let s = &mut app.settings;
    heading(ui, palette, "The DJs");
    row_below(ui, palette, "How often the DJ talks", "Between songs on a ViceTune station.", |ui| {
        if let Some(talk) = choices(ui, palette, s.dj_talk, &DjTalk::ALL.map(|talk| (talk, talk.label()))) {
            s.dj_talk = talk;
            changed = true;
        }
    });
    row(ui, palette, "AI DJ", "Claude writes a fresh line about the next song. Your API key and the voices are set up in the Radio DJ window.", |ui| {
        if ui.button("Open Radio DJ").clicked() {
            app.actions.push(Action::ShowRadioDj);
        }
        changed |= toggle(ui, palette, "AI DJ", &mut s.ai_dj);
    });
    row(ui, palette, "DJs know your music", "The AI DJ hears what you've played tonight, artists on repeat, your week's top artist, when you're back after a break, and the weather.", |ui| {
        changed |= toggle(ui, palette, "DJs know your music", &mut s.dj_memory);
    });
    heading(ui, palette, "Mixing");
    row_below(ui, palette, "Crossfade", "Blend each song into the next like a DJ. The stations always blend.", |ui| {
        let options = [(0u8, "Off"), (3, "3 s"), (6, "6 s"), (9, "9 s"), (12, "12 s")];
        if let Some(secs) = choices(ui, palette, s.crossfade_secs, &options) {
            s.crossfade_secs = secs;
            changed = true;
        }
    });
    heading(ui, palette, "Car radio");
    row(ui, palette, "Size", "How wide the car radio is. You can also drag its corner.", |ui| {
        let mut width = s.car_width;
        let range = crate::ui::car_radio::MIN_WIDTH..=crate::ui::car_radio::MAX_WIDTH;
        if ui.add(egui::Slider::new(&mut width, range).suffix(" px").step_by(10.0)).changed() {
            s.car_width = crate::ui::car_radio::window_size(width).x;
            changed = true;
        }
    });
    changed
}

fn rewards(app: &mut App, ui: &mut egui::Ui, palette: &Palette) -> bool {
    let mut changed = false;
    let have = app.settings.achievements.len();
    let s = &mut app.settings;
    heading(ui, palette, "Achievements");
    ui.label(RichText::new(format!("{have} of {} unlocked.", crate::achievements::ALL.len())).color(palette.secondary));
    row(ui, palette, "Popups", "A neon popup when you unlock one. Off: they still unlock, quietly.", |ui| {
        changed |= toggle(ui, palette, "Popups", &mut s.achievement_popups);
    });
    row(ui, palette, "Popup sound", "A burst of radio static with the popup.", |ui| {
        changed |= toggle(ui, palette, "Popup sound", &mut s.achievement_sound);
    });
    row(ui, palette, "See them all", "Your achievements, and hints for the ones still locked.", |ui| {
        if ui.button("Show achievements").clicked() {
            app.actions.push(Action::ShowAchievements);
        }
    });
    let confirm_id = egui::Id::new("vicetune-settings-reset-achievements");
    let asked = ui.ctx().data(|data| data.get_temp::<bool>(confirm_id)).unwrap_or(false);
    row(ui, palette, "Start over", "Lock every achievement again and forget the stations and days counted. This can't be undone.", |ui| {
        if asked {
            if ui.button(RichText::new("Yes, lock them all").color(palette.danger)).clicked() {
                app.settings.achievements.clear();
                app.settings.tally = Default::default();
                ui.ctx().data_mut(|data| data.insert_temp(confirm_id, false));
                changed = true;
            }
            if ui.button("Cancel").clicked() {
                ui.ctx().data_mut(|data| data.insert_temp(confirm_id, false));
            }
        } else if ui.add_enabled(have > 0, egui::Button::new("Reset achievements")).clicked() {
            ui.ctx().data_mut(|data| data.insert_temp(confirm_id, true));
        }
    });
    changed
}

fn home_queue(app: &mut App, ui: &mut egui::Ui, palette: &Palette) -> bool {
    let mut changed = false;
    let s = &mut app.settings;
    heading(ui, palette, "Home");
    row(ui, palette, "For you", "Continue where you left off, and Your Vice Wrapped is ready, at the top of Home.", |ui| {
        changed |= toggle(ui, palette, "For you", &mut s.home_for_you);
    });
    row(ui, palette, "Your stations", "The six ViceTune stations on Home, the one on air first.", |ui| {
        changed |= toggle(ui, palette, "Your stations", &mut s.home_stations);
    });
    heading(ui, palette, "Queue");
    row(ui, palette, "Endless queue", "When the queue runs low, songs like the one playing join it.", |ui| {
        changed |= toggle(ui, palette, "Endless queue", &mut s.endless);
    });
    row(ui, palette, "Songs added at a time", "How many songs the endless queue adds when it runs low.", |ui| {
        let options = [(5u8, "5"), (10, "10"), (20, "20"), (30, "30")];
        if let Some(count) = choices(ui, palette, s.endless_count, &options) {
            s.endless_count = count;
            changed = true;
        }
    });
    row(ui, palette, "Mood", "Calmer or more energetic songs from Endless. With a Claude key the DJ judges each song; without one, ViceTune goes by the tempos it has measured. The dial is in the queue too.", |ui| {
        ui.label(match s.mood {
            m if m < -0.15 => "Calmer",
            m if m > 0.15 => "More energy",
            _ => "As it comes",
        });
        changed |= ui.add(egui::Slider::new(&mut s.mood, -1.0..=1.0).show_value(false)).changed();
    });
    heading(ui, palette, "Discover");
    row(ui, palette, "Rediscover", "Plays songs you liked over a year ago and haven't played in three months.", |ui| {
        if ui.button("Play Rediscover").clicked() {
            app.actions.push(Action::PlayRediscover);
        }
    });
    row(ui, palette, "Smart playlists", "Rules that pick songs from your Liked Songs: tempo, not played lately, when you liked them, artist.", |ui| {
        if ui.button("Open smart playlists").clicked() {
            app.actions.push(Action::ShowSmartPlaylists);
        }
    });
    changed
}

fn connections(app: &mut App, ui: &mut egui::Ui, palette: &Palette) -> bool {
    let mut changed = false;
    let s = &mut app.settings;
    heading(ui, palette, "Discord");
    row(ui, palette, "Discord status", "Show \"Listening to\" the playing song on your Discord profile while Discord is open.", |ui| {
        changed |= toggle(ui, palette, "Discord status", &mut s.discord_status);
    });
    changed
}

#[cfg(test)]
mod tests {
    use crate::settings::Backdrop;

    #[test]
    fn reset_puts_the_extras_back_and_keeps_achievements() {
        let mut settings = crate::settings::Settings::default();
        settings.beat_strength = 0.0;
        settings.background = Backdrop::Plain;
        settings.endless_count = 30;
        settings.weather_city = "Miami".into();
        crate::achievements::unlock(&mut settings.achievements, "on_air");
        settings.reset_vicetune();
        assert_eq!(settings.beat_strength, 1.0);
        assert_eq!(settings.background, Backdrop::Liquid);
        assert_eq!(settings.endless_count, 10);
        assert_eq!(settings.weather_city, "Miami");
        assert!(settings.achievements.contains_key("on_air"));
    }
}
