//! Mood button: pick calm, party, focus or workout and ViceTune asks
//! Spotify DJ for songs that fit, drawn from what you love and save.
//! Spotify no longer gives apps the tempo and energy of songs, so the DJ,
//! which knows your taste, does the picking.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Calm,
    Party,
    Focus,
    Workout,
}

impl Mood {
    pub const ALL: [Mood; 4] = [Mood::Calm, Mood::Party, Mood::Focus, Mood::Workout];

    pub fn label(self) -> &'static str {
        match self {
            Mood::Calm => tr("Calm"),
            Mood::Party => tr("Party"),
            Mood::Focus => tr("Focus"),
            Mood::Workout => tr("Workout"),
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Mood::Calm => Icon::Moon,
            Mood::Party => Icon::Sparkles,
            Mood::Focus => Icon::Eye,
            Mood::Workout => Icon::Star,
        }
    }

    /// What ViceTune asks Spotify DJ for.
    fn request(self) -> &'static str {
        match self {
            Mood::Calm => "Calm, mellow songs I love and have saved, soft and slow, to unwind",
            Mood::Party => "Upbeat party songs I love and have saved, high energy and danceable",
            Mood::Focus => "Calm songs I love and have saved to focus to, steady and with few vocals",
            Mood::Workout => "High energy songs I love and have saved for a workout, fast tempo and hard hitting",
        }
    }
}

impl Desk {
    /// Starts a queue for the mood from Spotify DJ.
    pub fn play_mood(&mut self, ctx: &mut Context, mood: Mood) {
        if self.dj_access == Some(false) {
            ctx.toast(
                Some(Icon::Info),
                tr("Moods use Spotify DJ, which isn’t available for this account or region."),
            );
            return;
        }
        self.v.mood = Some(mood);
        self.open_dj();
        self.dj_load(ctx, false, Some(mood.request().to_owned()));
    }

    /// The row of mood buttons on Home.
    pub fn mood_row(&mut self, ui: &mut Ui) {
        let a = row(ui, 40.);
        text(ui, sub(a, 0., 0., 70., 36.), tr("Mood"), 15., Weight::Semibold, MUTED);
        let mut x = a.left() + 64.;
        for mood in Mood::ALL {
            let label = mood.label();
            let w = ui.ctx.measure(label, 14., Weight::Semibold).x + 52.;
            if x + w > a.right() {
                break;
            }
            let b = rect(x, a.top() + 2., w, 34.);
            if pill(ui, ("mood", label), b, label, Some(mood.icon()), self.v.mood == Some(mood)) {
                self.play_mood(ui.ctx, mood);
            }
            x += w + 8.;
        }
    }
}
