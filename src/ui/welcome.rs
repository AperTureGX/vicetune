//! The welcome tour, shown once after the first sign-in: the stations,
//! the DJs, Jams, and where everything is. It can be opened again from
//! ViceTune settings.

use egui::{Align2, Color32, RichText, Sense, vec2};

use crate::app::App;
use crate::model::Action;
use crate::theme::{self, Icon};

struct Step {
    icon: Icon,
    title: &'static str,
    text: &'static str,
    /// A button that tries it, and what it does.
    try_it: Option<(&'static str, fn(&mut App))>,
}

const STEPS: &[Step] = &[
    Step {
        icon: Icon::Radio,
        title: "Welcome to ViceTune",
        text: "Your Spotify, with a radio in it. Everything you know from Spotify is here — your library, search, playlists — plus stations with DJs, \
               a car radio, Jams with friends, and a look that moves with your music. Here's a quick tour.",
        try_it: None,
    },
    Step {
        icon: Icon::Car,
        title: "Six radio stations",
        text: "VICE, NEON, PALM, OCEAN, SUNSET and NIGHT each have their own sound. Tune in from Home or the car radio, and the station \
               plays songs that fit it, from your library and Spotify, blending one into the next like a DJ.",
        try_it: Some(("Tune in to VICE 101.5", |app| app.start_station(0))),
    },
    Step {
        icon: Icon::Headphones,
        title: "DJs that talk",
        text: "Every station has a DJ who talks between songs. Add a Claude API key in the Radio DJ window and the DJ writes fresh lines \
               about the next song, remembers what you've been playing, and can tell you any song's story.",
        try_it: Some(("Open Radio DJ", |app| app.actions.push(Action::ShowRadioDj))),
    },
    Step {
        icon: Icon::Users,
        title: "Listen together",
        text: "Start a Jam and friends join from their own Spotify app with a link or a QR code. Everyone adds songs, and the music \
               plays here. Find it below the devices list, or under the car button.",
        try_it: Some(("Open Jam", |app| app.actions.push(Action::ShowJam))),
    },
    Step {
        icon: Icon::Settings,
        title: "Make it yours",
        text: "The car button at the top holds all of ViceTune's extras. ViceTune settings has the look, the motion, text size, \
               high contrast, a calm mode, power saving, sounds and more.",
        try_it: Some(("Open ViceTune settings", |app| app.actions.push(Action::ShowViceSettings))),
    },
];

pub fn window(app: &mut App, ctx: &egui::Context) {
    if !app.show_welcome {
        return;
    }
    let palette = app.palette;
    let step_id = egui::Id::new("vicetune-welcome-step");
    let mut step: usize = ctx.data(|data| data.get_temp(step_id)).unwrap_or(0).min(STEPS.len() - 1);
    let mut close = false;
    egui::Window::new("Welcome")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .fixed_size(vec2(480.0, 0.0))
        .show(ctx, |ui| {
            let current = &STEPS[step];
            ui.set_width(450.0);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 22.0, app.vibe.neon().gamma_multiply(0.25));
                current.icon.image(Color32::WHITE, 22.0).paint_at(ui, egui::Rect::from_center_size(rect.center(), vec2(22.0, 22.0)));
                ui.label(RichText::new(current.title).size(22.0).strong().color(palette.text));
            });
            ui.add_space(6.0);
            ui.add(egui::Label::new(RichText::new(current.text).size(14.0).color(palette.secondary)).wrap());
            ui.add_space(8.0);
            if let Some((label, action)) = current.try_it
                && theme::soft_button(ui, &palette, None, label, false).clicked()
            {
                action(app);
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                // Where you are in the tour.
                for index in 0..STEPS.len() {
                    let (dot, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                    let colour = if index == step { palette.text } else { palette.outline };
                    ui.painter().circle_filled(dot.center(), if index == step { 4.0 } else { 3.0 }, colour);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let last = step + 1 == STEPS.len();
                    let next = egui::Button::new(
                        RichText::new(if last { "Start listening" } else { "Next" }).strong().color(palette.on_accent),
                    )
                    .fill(palette.accent)
                    .corner_radius(18.0)
                    .min_size(vec2(110.0, 34.0));
                    let next = ui.add(next);
                    if next.clicked() {
                        if last {
                            close = true;
                        } else {
                            step += 1;
                        }
                    }
                    if step > 0 && ui.button("Back").clicked() {
                        step -= 1;
                    }
                    if !last && ui.button("Skip tour").clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(4.0);
        });
    if ui_escape(ctx) {
        close = true;
    }
    ctx.data_mut(|data| data.insert_temp(step_id, if close { 0 } else { step }));
    if close {
        app.actions.push(Action::ShowWelcome(false));
    }
}

fn ui_escape(ctx: &egui::Context) -> bool {
    ctx.input(|input| input.key_pressed(egui::Key::Escape))
}
