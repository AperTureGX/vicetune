//! Music discovery windows: "This song" (why it's playing and its story),
//! smart playlists, and the duplicate cleaner's dialog.

use egui::{Align2, RichText, vec2};

use crate::app::App;
use crate::model::Action;
use crate::smart::SmartPlaylist;
use crate::theme;

pub fn windows(app: &mut App, ctx: &egui::Context) {
    song_info(app, ctx);
    smart_playlists(app, ctx);
    duplicates(app, ctx);
}

fn song_info(app: &mut App, ctx: &egui::Context) {
    if !app.show_song_info {
        return;
    }
    let palette = app.palette;
    let Some(now) = app.now_playing() else {
        app.show_song_info = false;
        return;
    };
    let reasons = app.why_this_song();
    let details = app.song_details(&now.uri).cloned();
    let mut open = true;
    egui::Window::new("This song")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .min_width(460.0).max_width(460.0)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(RichText::new(&now.title).size(20.0).strong().color(palette.text));
            let artists = now.artists.iter().map(|artist| artist.name.as_str()).collect::<Vec<_>>().join(", ");
            ui.label(RichText::new(format!("{artists} · {}", now.album_name)).color(palette.secondary));
            ui.add_space(6.0);
            ui.label(RichText::new("Why it's playing").strong().color(palette.text));
            for reason in &reasons {
                ui.label(RichText::new(format!("•  {reason}")).color(palette.text));
            }
            ui.add_space(6.0);
            ui.label(RichText::new("Song facts").strong().color(palette.text));
            if let Some(track) = &details {
                let release = track.album.as_ref().and_then(|album| album.release_date.clone());
                if let Some(release) = release {
                    ui.label(format!("Released: {release}"));
                }
                let minutes = track.duration_ms / 60_000;
                let seconds = (track.duration_ms / 1000) % 60;
                ui.label(format!("Length: {minutes}:{seconds:02}"));
                if track.explicit {
                    ui.label("Explicit lyrics");
                }
            } else {
                ui.label(RichText::new("Looking up the details…").color(palette.secondary));
            }
            if let Some(bpm) = app.tempos.bpm(&now.uri) {
                ui.label(format!("Tempo: about {bpm:.0} BPM"));
            }
            ui.add_space(6.0);
            ui.separator();
            ui.label(RichText::new("The story").strong().color(palette.text));
            let story = app.song_story.as_ref().filter(|(uri, _)| *uri == now.uri).map(|(_, story)| story.clone());
            match story {
                Some(Ok(text)) => {
                    ui.label(RichText::new(&text).color(palette.text));
                    ui.horizontal(|ui| {
                        if theme::soft_button(ui, &palette, Some(theme::Icon::Headphones), "Let the DJ say it", false).clicked() {
                            app.actions.push(Action::SaySongStory);
                        }
                        if ui.button("Ask again").clicked() {
                            app.actions.push(Action::AskSongStory);
                        }
                    });
                }
                Some(Err(error)) => {
                    ui.colored_label(palette.danger, error);
                    if ui.button("Try again").clicked() {
                        app.actions.push(Action::AskSongStory);
                    }
                }
                None if app.ai_key.is_some() => {
                    ui.label(
                        RichText::new("Claude can tell you why this song fits what you've been playing, a fact or two about it, and similar artists.")
                            .color(palette.secondary),
                    );
                    if theme::soft_button(ui, &palette, Some(theme::Icon::Sparkles), "Tell me its story", true).clicked() {
                        app.actions.push(Action::AskSongStory);
                    }
                }
                None => {
                    ui.label(
                        RichText::new("Add your Claude API key in the Radio DJ window, and the DJ can tell you why a song fits, its story, and similar artists.")
                            .color(palette.secondary),
                    );
                    if ui.button("Open Radio DJ").clicked() {
                        app.actions.push(Action::ShowRadioDj);
                    }
                }
            }
            if app.song_story.is_none() && app.ai_key.is_some() && story_pending(app) {
                ui.horizontal(|ui| {
                    theme::spinner(ui, 14.0, palette.secondary);
                    ui.label(RichText::new("The DJ is thinking…").color(palette.secondary));
                });
            }
        });
    if !open {
        app.show_song_info = false;
    }
}

fn story_pending(app: &App) -> bool {
    app.song_story_waiting()
}

fn smart_playlists(app: &mut App, ctx: &egui::Context) {
    if !app.show_smart {
        return;
    }
    let palette = app.palette;
    let mut open = true;
    let mut changed = false;
    egui::Window::new("Smart playlists")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .min_width(560.0).max_width(560.0)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(
                    "Rules that pick songs from your Liked Songs. Tempo comes from ViceTune listening while songs play here, \
                     so a tempo rule only finds songs you've played in ViceTune.",
                )
                .small()
                .color(palette.secondary),
            );
            ui.add_space(4.0);
            let mut remove = None;
            egui::ScrollArea::vertical().max_height(440.0).auto_shrink([false, true]).show(ui, |ui| {
                for index in 0..app.settings.smart_playlists.len() {
                    let id = egui::Id::new(("vicetune-smart", index));
                    let rule = &mut app.settings.smart_playlists[index];
                    egui::Frame::group(ui.style()).corner_radius(10.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            changed |= ui.add(egui::TextEdit::singleline(&mut rule.name).desired_width(220.0)).changed();
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("Delete").clicked() {
                                    remove = Some(index);
                                }
                                if ui.button("Save to Spotify").on_hover_text("Saves the songs as a new playlist").clicked() {
                                    app.actions.push(Action::SaveSmartPlaylist(index));
                                }
                                if theme::soft_button(ui, &palette, Some(theme::Icon::PlayFilled), "Play", true).clicked() {
                                    app.actions.push(Action::PlaySmartPlaylist(index));
                                }
                            });
                        });
                        ui.label(RichText::new(rule.describe()).small().color(palette.secondary));
                        egui::CollapsingHeader::new("Rules").id_salt(id).show(ui, |ui| {
                            changed |= rules(ui, rule);
                        });
                    });
                    ui.add_space(4.0);
                }
            });
            if let Some(index) = remove {
                app.settings.smart_playlists.remove(index);
                changed = true;
            }
            ui.horizontal(|ui| {
                if ui.button("New smart playlist").clicked() {
                    app.settings.smart_playlists.push(SmartPlaylist::default());
                    changed = true;
                }
                if ui.button("Add examples").clicked() {
                    app.settings.smart_playlists.extend(examples());
                    changed = true;
                }
            });
        });
    if changed {
        app.mark_settings_dirty();
    }
    if !open {
        app.show_smart = false;
    }
}

/// A few rules to start from.
fn examples() -> Vec<SmartPlaylist> {
    vec![
        SmartPlaylist {
            name: "Fast and forgotten".into(),
            min_bpm: Some(120.0),
            unplayed_days: Some(30),
            ..SmartPlaylist::default()
        },
        SmartPlaylist {
            name: "Slow evenings".into(),
            max_bpm: Some(95.0),
            ..SmartPlaylist::default()
        },
        SmartPlaylist {
            name: "New in my likes".into(),
            liked_within_days: Some(30),
            shuffle: false,
            ..SmartPlaylist::default()
        },
    ]
}

/// The rule's settings; returns whether any changed.
fn rules(ui: &mut egui::Ui, rule: &mut SmartPlaylist) -> bool {
    let mut changed = false;
    let mut optional = |ui: &mut egui::Ui, label: &str, value: &mut Option<f32>, range: std::ops::RangeInclusive<f32>, start: f32, suffix: &str| {
        ui.horizontal(|ui| {
            let mut on = value.is_some();
            if ui.checkbox(&mut on, label).changed() {
                *value = on.then_some(start);
                changed = true;
            }
            if let Some(number) = value {
                changed |= ui.add(egui::Slider::new(number, range).suffix(suffix).integer()).changed();
            }
        });
    };
    optional(ui, "Faster than", &mut rule.min_bpm, 60.0..=200.0, 120.0, " BPM");
    optional(ui, "Slower than", &mut rule.max_bpm, 60.0..=200.0, 100.0, " BPM");
    let mut days = |ui: &mut egui::Ui, label: &str, value: &mut Option<u32>, start: u32| {
        ui.horizontal(|ui| {
            let mut on = value.is_some();
            if ui.checkbox(&mut on, label).changed() {
                *value = on.then_some(start);
                changed = true;
            }
            if let Some(number) = value {
                changed |= ui.add(egui::Slider::new(number, 1..=1095).suffix(" days").logarithmic(true)).changed();
            }
        });
    };
    days(ui, "Not played in", &mut rule.unplayed_days, 30);
    days(ui, "Liked in the last", &mut rule.liked_within_days, 30);
    days(ui, "Liked more than", &mut rule.liked_before_days, 365);
    ui.horizontal(|ui| {
        ui.label("Artist name has");
        changed |= ui.add(egui::TextEdit::singleline(&mut rule.artist).hint_text("any artist").desired_width(160.0)).changed();
    });
    ui.horizontal(|ui| {
        ui.label("At most");
        changed |= ui.add(egui::Slider::new(&mut rule.limit, 10..=500).suffix(" songs")).changed();
        changed |= ui.checkbox(&mut rule.shuffle, "Shuffled").changed();
    });
    changed
}

fn duplicates(app: &mut App, ctx: &egui::Context) {
    let Some((playlist_id, found)) = app.duplicates.clone() else { return };
    let palette = app.palette;
    let extra: usize = found.iter().map(|duplicate| duplicate.extra_rows.len()).sum();
    let mut open = true;
    egui::Window::new("Duplicates")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .min_width(440.0).max_width(440.0)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(format!(
                    "{} {} in this playlist more than once. Removing keeps the first copy of each.",
                    found.len(),
                    if found.len() == 1 { "song is" } else { "songs are" }
                ))
                .color(palette.text),
            );
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for duplicate in &found {
                    ui.label(format!(
                        "{} — {}  ({} extra)",
                        duplicate.name,
                        duplicate.artist,
                        duplicate.extra_rows.len()
                    ));
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let label = format!("Remove {extra} extra {}", if extra == 1 { "copy" } else { "copies" });
                if ui.button(RichText::new(label).color(palette.danger)).clicked() {
                    let rows = found.iter().flat_map(|duplicate| duplicate.extra_rows.clone()).collect();
                    app.actions.push(Action::RemoveDuplicates { playlist_id: playlist_id.clone(), rows });
                }
                if ui.button("Keep them").clicked() {
                    app.duplicates = None;
                }
            });
        });
    if !open {
        app.duplicates = None;
    }
}
