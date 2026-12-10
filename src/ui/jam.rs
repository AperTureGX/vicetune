//! The Jam window: start a Spotify Jam, invite friends with a link or a QR
//! code their Spotify app opens, see who's in, join a friend's Jam, leave
//! or end it.

use egui::{Align2, Color32, Rect, RichText, Sense, vec2};

use crate::app::App;
use crate::model::Action;
use crate::theme::{self, Icon};

pub fn window(app: &mut App, ctx: &egui::Context) {
    if !app.show_jam {
        return;
    }
    let palette = app.palette;
    let mut open = true;
    egui::Window::new("Jam")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .fixed_size(vec2(440.0, 0.0))
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            match app.jam.clone() {
                None => start(app, ui),
                Some(jam) => in_jam(app, ui, &jam),
            }
            if let Some(error) = &app.jam_error {
                ui.colored_label(palette.danger, error);
            }
            if app.jam_busy {
                ui.horizontal(|ui| {
                    theme::spinner(ui, 14.0, palette.secondary);
                    ui.label(RichText::new("Talking to Spotify…").color(palette.secondary));
                });
            }
        });
    if !open {
        app.show_jam = false;
    }
}

fn start(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    ui.label(RichText::new("Listen together").size(22.0).strong().color(palette.text));
    ui.label(
        RichText::new(
            "Start a Jam and friends join from their own Spotify app, on any phone or computer. \
             Everyone can add songs to the queue, and the music plays here.",
        )
        .color(palette.secondary),
    );
    ui.add_space(4.0);
    let free = app.is_free_account();
    if free {
        ui.label(
            RichText::new("You're on Spotify Free. Hosting a Jam needs Premium, but you can join a friend's Jam below.")
                .color(Color32::from_rgb(52, 211, 129)),
        );
    }
    let start = ui.add_enabled(
        !app.jam_busy && !free,
        egui::Button::new(RichText::new("Start a Jam").strong().color(palette.on_accent))
            .fill(palette.accent)
            .corner_radius(20.0)
            .min_size(vec2(160.0, 38.0)),
    );
    if start.clicked() {
        app.actions.push(Action::StartJam);
    }
    ui.add_space(10.0);
    ui.separator();
    ui.label(RichText::new("Join a friend's Jam").strong().color(palette.text));
    ui.label(RichText::new("Paste the invite link they shared from Spotify.").small().color(palette.secondary));
    ui.horizontal(|ui| {
        let field = ui.add(
            egui::TextEdit::singleline(&mut app.jam_input)
                .hint_text("https://open.spotify.com/socialsession/…")
                .desired_width(300.0),
        );
        let token = crate::jam::token_from_link(&app.jam_input);
        let enter = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        let join = ui.add_enabled(token.is_some() && !app.jam_busy, egui::Button::new("Join"));
        if (join.clicked() || enter)
            && let Some(token) = token
        {
            app.jam_input.clear();
            app.actions.push(Action::JoinJam(token));
        }
    });
    if !app.jam_input.trim().is_empty() && crate::jam::token_from_link(&app.jam_input).is_none() {
        ui.label(RichText::new("That isn't a Jam invite link.").small().color(palette.warning));
    }
    ui.add_space(2.0);
    ui.label(
        RichText::new("Starting a Jam needs Spotify Premium. Friends can join with any account.")
            .small()
            .color(palette.dim),
    );
}

fn in_jam(app: &mut App, ui: &mut egui::Ui, jam: &crate::jam::Jam) {
    let palette = app.palette;
    let title = if jam.host {
        "Your Jam".to_owned()
    } else {
        format!("{}'s Jam", jam.host_name().unwrap_or("A friend"))
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(22.0).strong().color(palette.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // A live dot, as the Spotify apps show a running Jam.
            let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 4.0, Color32::from_rgb(52, 211, 129));
            ui.label(RichText::new("LIVE").small().strong().color(Color32::from_rgb(52, 211, 129)));
        });
    });
    let link = jam.invite_link();
    if !jam.token.is_empty() {
        ui.horizontal_top(|ui| {
            qr_code(ui, &link, 150.0);
            ui.vertical(|ui| {
                ui.label(RichText::new("Invite friends").strong().color(palette.text));
                ui.label(
                    RichText::new("They scan the code with their phone's camera, or open the link. It opens in Spotify.")
                        .small()
                        .color(palette.secondary),
                );
                if theme::soft_button(ui, &palette, Some(Icon::Copy), "Copy invite link", true).clicked() {
                    ui.ctx().copy_text(link.clone());
                    app.toast("Invite link copied.");
                }
                ui.label(RichText::new(&link).small().monospace().color(palette.dim));
            });
        });
    }
    ui.separator();
    ui.label(RichText::new(format!("Listening ({})", jam.members.len())).strong().color(palette.text));
    for member in &jam.members {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
            avatar(ui, rect, &member.name, app.vibe.neon());
            ui.label(RichText::new(&member.name).color(palette.text));
            if member.host {
                ui.label(RichText::new("Host").small().color(palette.secondary));
            }
        });
    }
    if jam.members.is_empty() {
        ui.label(RichText::new("Waiting for friends to join…").color(palette.secondary));
    }
    ui.add_space(6.0);
    let (label, about) = if jam.host {
        ("End Jam", "Ends the Jam for everyone.")
    } else {
        ("Leave Jam", "The Jam goes on without you.")
    };
    ui.horizontal(|ui| {
        if ui
            .add_enabled(!app.jam_busy, egui::Button::new(RichText::new(label).color(palette.danger)))
            .on_hover_text(about)
            .clicked()
        {
            app.actions.push(Action::LeaveJam);
        }
    });
}

/// A round badge with someone's first letter.
fn avatar(ui: &egui::Ui, rect: Rect, name: &str, colour: Color32) {
    let painter = ui.painter();
    painter.circle_filled(rect.center(), rect.width() / 2.0, colour.gamma_multiply(0.35));
    painter.circle_stroke(rect.center(), rect.width() / 2.0, egui::Stroke::new(1.0, colour.gamma_multiply(0.8)));
    let letter: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    painter.text(rect.center(), Align2::CENTER_CENTER, letter, theme::bold(13.0), Color32::WHITE);
}

/// The invite as a QR code on a white card, so phone cameras read it.
fn qr_code(ui: &mut egui::Ui, link: &str, side: f32) {
    let id = egui::Id::new(("vicetune-jam-qr", link));
    let code = ui
        .ctx()
        .data(|data| data.get_temp::<std::sync::Arc<(Vec<bool>, usize)>>(id))
        .or_else(|| {
            let code = std::sync::Arc::new(crate::jam::qr(link)?);
            ui.ctx().data_mut(|data| data.insert_temp(id, std::sync::Arc::clone(&code)));
            Some(code)
        });
    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 10.0, Color32::WHITE);
    let Some(code) = code else { return };
    let (modules, width) = (&code.0, code.1);
    let quiet = 2.0;
    let cell = side / (width as f32 + quiet * 2.0);
    for (index, dark) in modules.iter().enumerate() {
        if *dark {
            let (row, column) = (index / width, index % width);
            let at = rect.min + vec2((column as f32 + quiet) * cell, (row as f32 + quiet) * cell);
            painter.rect_filled(Rect::from_min_size(at, vec2(cell + 0.3, cell + 0.3)), 0.0, Color32::BLACK);
        }
    }
}
