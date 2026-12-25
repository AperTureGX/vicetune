//! The look of ViceTune's glass, from Settings > Appearance: its colour,
//! how strongly it is coloured and how frosted it is.

use super::*;

/// [`Extras::glass_color`] that follows the cover of the song that plays.
pub const GLASS_COVER: u32 = 0xff00_0000;
/// How frosted the glass is unless changed: the look ViceTune ships with.
pub const DEFAULT_FROST: f32 = 0.22;
pub const DEFAULT_STRENGTH: f32 = 0.45;

/// The colours offered, after "Clear" and "Cover".
pub const SWATCHES: [(u32, &str); 8] = [
    (0x8f7bff, "Violet"),
    (0x4d8dff, "Blue"),
    (0x35d0e0, "Cyan"),
    (0x3ddc97, "Mint"),
    (0xff5fa8, "Pink"),
    (0xff4d5e, "Red"),
    (0xffa63d, "Amber"),
    (0xf4f2ff, "White"),
];

impl Desk {
    /// Sets the glass of this frame from the settings. A custom CSS theme
    /// that sets its own glass opacity keeps it.
    pub fn apply_glass(&mut self, ctx: &mut Context) {
        let custom = css::active();
        if custom.glass_tint.is_none() && custom.glass_opacity.is_none() {
            ctx.theme.glass_tint = self.extra.glass_frost.unwrap_or(DEFAULT_FROST).clamp(0., 1.);
        }
        let color = match self.extra.glass_color {
            Some(GLASS_COVER) => self
                .audio
                .now_playing
                .as_ref()
                .and_then(|t| t.color.or_else(|| self.art.color(&t.art))),
            other => other,
        };
        let strength = self.extra.glass_strength.unwrap_or(DEFAULT_STRENGTH).clamp(0., 1.);
        let tint = color.map(|c| Color::hex(c).alpha(0.08 + strength * 0.5));
        for (material, preset) in [
            (&mut ctx.theme.regular, Material::REGULAR),
            (&mut ctx.theme.thick, Material::THICK),
        ] {
            material.tint = tint.or(preset.tint);
            material.tint_follow = if tint.is_some() { 0.45 } else { preset.tint_follow };
        }
    }

    /// The glass settings: colour swatches, colour strength and frost.
    pub(crate) fn glass_settings(&mut self, ui: &mut Ui) {
        let a = self.setting(ui, tr("Glass colour"));
        let n = SWATCHES.len() + 2;
        let size = 26f32.min(a.width() / n as f32 - 4.);
        let gap = (a.width() - size * n as f32) / (n as f32 - 1.).max(1.);
        let choices = std::iter::once((None, tr("Clear")))
            .chain(std::iter::once((Some(GLASS_COVER), tr("Cover"))))
            .chain(SWATCHES.iter().map(|&(c, name)| (Some(c), tr(name))));
        let mut picked = None;
        for (i, (value, name)) in choices.enumerate() {
            let b = rect(
                a.left() + i as f32 * (size + gap),
                a.center().y - size * 0.5,
                size,
                size,
            );
            let (r, hover) = hit(ui, &format!("glass-{i}"), b, name);
            let on = self.extra.glass_color == value;
            let mut p = ui.painter();
            match value {
                None => {
                    p.fill(b, Corner::Capsule, Color::white(0.10 + hover * 0.06));
                    p.stroke(b.shrink(5.), Corner::Capsule, 1.5, Color::white(0.55));
                }
                Some(GLASS_COVER) => {
                    p.gradient(b, Corner::Capsule, Color::hex(0xff5fa8), Color::hex(0x4d8dff), vec2(1., 1.));
                    p.icon(b.center(), size * 0.55, Icon::Music, WHITE);
                }
                Some(c) => p.fill(b, Corner::Capsule, Color::hex(c).alpha(0.85 + hover * 0.15)),
            }
            if on {
                p.stroke(b.expand(3.), Corner::Capsule, 2., WHITE);
            }
            if r.clicked() {
                picked = Some(value);
            }
        }
        if let Some(value) = picked {
            self.extra.glass_color = value;
            self.save();
        }
        if self.extra.glass_color.is_some() {
            let mut v = self.extra.glass_strength.unwrap_or(DEFAULT_STRENGTH);
            if self.glass_slider(ui, tr("Colour strength"), &mut v) {
                self.extra.glass_strength = Some(v);
            }
        }
        let mut v = 1. - self.extra.glass_frost.unwrap_or(DEFAULT_FROST);
        if self.glass_slider(ui, tr("See-through"), &mut v) {
            self.extra.glass_frost = Some(1. - v);
        }
        // Saved once the slider is let go.
        if !std::mem::take(&mut self.v.glass_held) && self.v.glass_unsaved {
            self.v.glass_unsaved = false;
            self.save();
        }
        para(
            ui,
            tr("See-through runs from frosted on the left to clear glass on the right. The colour follows the cover when you pick the note."),
        );
    }

    /// A settings row with a slider from 0 to 1.
    fn glass_slider(&mut self, ui: &mut Ui, label: &str, value: &mut f32) -> bool {
        let a = self.setting(ui, label);
        let r = ui.in_rect(label, a, |ui| {
            ui.add(
                Slider::new(value, 0.0..=1.)
                    .width(a.width())
                    .scale(0.76)
                    .step(0.01)
                    .tint(accent_color()),
            )
        });
        if r.changed() {
            self.v.glass_unsaved = true;
        }
        self.v.glass_held |= r.held;
        r.changed()
    }
}
