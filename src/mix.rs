//! DJ transitions: how one song hands over to the next. A transition is
//! chosen between two rows of a playlist (like Spotify's mixes) and played
//! by the sink, which gathers the end of one song and the start of the next
//! and blends them here.
//!
//! Every style plays all of both songs: the next song can come in part way
//! through the overlap (`enters`), and then the rest of it follows on.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transition {
    /// Picks Blend or Fade by the songs' tempos.
    Auto,
    Fade,
    Rise,
    Blend,
    Wave,
    Melt,
    Slam,
    Dissolve,
    Surge,
    Afterglow,
    /// Straight from one song into the next.
    None,
}

impl Transition {
    pub const ALL: [Self; 11] = [
        Self::Auto,
        Self::Fade,
        Self::Rise,
        Self::Blend,
        Self::Wave,
        Self::Melt,
        Self::Slam,
        Self::Dissolve,
        Self::Surge,
        Self::Afterglow,
        Self::None,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Fade => "Fade",
            Self::Rise => "Rise",
            Self::Blend => "Blend",
            Self::Wave => "Wave",
            Self::Melt => "Melt",
            Self::Slam => "Slam",
            Self::Dissolve => "Dissolve",
            Self::Surge => "Surge",
            Self::Afterglow => "Afterglow",
            Self::None => "No transition",
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            Self::Auto => "Blends songs with a similar tempo, fades the rest",
            Self::Fade => "A simple crossfade",
            Self::Rise => "The first song thins out as the next rises",
            Self::Blend => "A long, smooth mix",
            Self::Wave => "Swells back and forth on the beat",
            Self::Melt => "The first song melts into a muffled haze",
            Self::Slam => "A hard cut on the last beat",
            Self::Dissolve => "The first song dissolves into echoes",
            Self::Surge => "The next song surges in as its sound opens up",
            Self::Afterglow => "The first song lingers, warm, under the next",
            Self::None => "Straight into the next song",
        }
    }

    /// How long the overlap lasts, in bars of four beats.
    fn bars(self) -> f32 {
        match self {
            Self::Slam => 1.0,
            Self::Fade | Self::Melt | Self::Dissolve | Self::Surge => 4.0,
            Self::Auto | Self::Rise | Self::Blend | Self::Wave | Self::Afterglow => 8.0,
            Self::None => 0.0,
        }
    }

    /// Where in the overlap the next song comes in, 0 to 1.
    fn enters(self) -> f32 {
        match self {
            Self::Slam => 0.75,
            Self::Melt => 0.2,
            Self::Afterglow => 0.15,
            _ => 0.0,
        }
    }

    /// The style Auto plays, from the tempos it knows.
    pub fn resolve(self, from_bpm: Option<f32>, to_bpm: Option<f32>) -> Self {
        if self != Self::Auto {
            return self;
        }
        match (from_bpm, to_bpm) {
            (Some(a), Some(b)) if (a / b - 1.0).abs() > 0.06 && (a / b / 2.0 - 1.0).abs() > 0.06 && (a / b * 2.0 - 1.0).abs() > 0.06 => {
                Self::Fade
            }
            _ => Self::Blend,
        }
    }

    /// The overlap's length for a song at `bpm` (120 when unknown), kept
    /// between a second and fourteen.
    pub fn length(self, bpm: Option<f32>) -> std::time::Duration {
        let bpm = bpm.filter(|bpm| (60.0..=200.0).contains(bpm)).unwrap_or(120.0);
        let seconds = self.bars() * 4.0 * 60.0 / bpm;
        if seconds <= 0.0 {
            return std::time::Duration::ZERO;
        }
        std::time::Duration::from_secs_f32(seconds.clamp(1.0, 14.0))
    }
}

/// A one-pole filter per channel whose cutoff can move every frame.
struct Sweep {
    low: Vec<f32>,
    previous_in: Vec<f32>,
    high: Vec<f32>,
}

impl Sweep {
    fn new(channels: usize) -> Self {
        Self { low: vec![0.0; channels], previous_in: vec![0.0; channels], high: vec![0.0; channels] }
    }

    fn low_pass(&mut self, channel: usize, sample: f32, cutoff: f32, rate: f32) -> f32 {
        let a = 1.0 - (-std::f32::consts::TAU * cutoff / rate).exp();
        self.low[channel] += a * (sample - self.low[channel]);
        self.low[channel]
    }

    fn high_pass(&mut self, channel: usize, sample: f32, cutoff: f32, rate: f32) -> f32 {
        let rc = 1.0 / (std::f32::consts::TAU * cutoff);
        let a = rc / (rc + 1.0 / rate);
        let out = a * (self.high[channel] + sample - self.previous_in[channel]);
        self.previous_in[channel] = sample;
        self.high[channel] = out;
        out
    }
}

/// An exponential sweep between two frequencies.
fn sweep(from: f32, to: f32, t: f32) -> f32 {
    from * (to / from).powf(t.clamp(0.0, 1.0))
}

/// Blends the end of one song into the start of the next. `samples` holds
/// the last `tail_frames` of the first song, then the start of the next
/// (at least as much again). Returns what to play: the tail with the next
/// song mixed in, then the rest of the next song.
pub fn blend(
    samples: &[f32],
    tail_frames: usize,
    channels: usize,
    rate: u32,
    style: Transition,
    bpm: Option<f32>,
) -> Vec<f32> {
    let channels = channels.max(1);
    let overlap = (tail_frames * channels).min(samples.len());
    let (tail, head) = samples.split_at(overlap);
    let frames = overlap / channels;
    if frames == 0 {
        return head.to_vec();
    }
    let rate_f = rate as f32;
    let enters = ((frames as f32 * style.enters()) as usize).min(frames);
    let beats_in_overlap = style.bars() * 4.0;
    let beat_frames = (rate_f * 60.0 / bpm.unwrap_or(120.0)) as usize;
    let mut a_filter = Sweep::new(channels);
    let mut b_filter = Sweep::new(channels);
    // Dissolve's echo of the first song: a beat-and-a-half delay line.
    let delay = (beat_frames * 3 / 4).max(1);
    let mut echo = vec![0.0f32; delay * channels];
    let mut echo_at = 0usize;
    let mut out = Vec::with_capacity(enters * channels + head.len());
    for frame in 0..frames {
        let t = frame as f32 / frames as f32;
        // Where the overlap is once the next song has come in.
        let in_b = frame >= enters;
        let u = if in_b { (frame - enters) as f32 / (frames - enters).max(1) as f32 } else { 0.0 };
        let (mut ga, gb) = gains(style, t, u, in_b, frame - enters.min(frame), rate_f, beats_in_overlap);
        for channel in 0..channels {
            let a_raw = tail[frame * channels + channel];
            let b_raw = if in_b { head.get((frame - enters) * channels + channel).copied().unwrap_or(0.0) } else { 0.0 };
            let a = match style {
                Self_::Rise => a_filter.high_pass(channel, a_raw, sweep(20.0, 2500.0, t), rate_f),
                Self_::Melt => a_filter.low_pass(channel, a_raw, sweep(18_000.0, 250.0, t), rate_f),
                Self_::Afterglow => a_filter.low_pass(channel, a_raw, sweep(9000.0, 1200.0, t), rate_f),
                Self_::Dissolve => {
                    let index = echo_at * channels + channel;
                    let wet = echo[index];
                    echo[index] = a_raw * (1.0 - t) + wet * 0.55;
                    let dry = a_raw * (1.0 - t).powi(2);
                    ga = 1.0;
                    dry + wet * 0.6 * (1.0 - t * 0.7)
                }
                _ => a_raw,
            };
            let b = match style {
                Self_::Surge => b_filter.low_pass(channel, b_raw, sweep(250.0, 18_000.0, u), rate_f),
                _ => b_raw,
            };
            // No hard clip: an equal-power blend runs a touch over full
            // scale for a moment, which the output's own headroom absorbs.
            out.push(a * ga + b * gb);
        }
        echo_at = (echo_at + 1) % delay;
    }
    // The rest of the next song, as it is.
    let used = (frames - enters) * channels;
    out.extend_from_slice(head.get(used..).unwrap_or_default());
    out
}

// A short alias so the match arms above read as the styles.
use Transition as Self_;

/// The two songs' volumes at overlap position `t` (and `u` since the next
/// song came in).
fn gains(style: Transition, t: f32, u: f32, in_b: bool, since_b: usize, rate: f32, beats: f32) -> (f32, f32) {
    let quarter = std::f32::consts::FRAC_PI_2;
    match style {
        Transition::Fade => (1.0 - t, t),
        Transition::Wave => {
            // Swells that trade places on every beat.
            let pulse = (std::f32::consts::PI * beats * t).sin().powi(2);
            ((1.0 - t) * (1.0 - 0.35 * pulse), t * (0.65 + 0.35 * pulse))
        }
        Transition::Slam => {
            // The first song cut, the next in at full, on the last beat.
            if !in_b {
                (1.0, 0.0)
            } else {
                let ms = since_b as f32 / rate * 1000.0;
                ((1.0 - ms / 30.0).max(0.0), (ms / 5.0).min(1.0))
            }
        }
        Transition::Surge => (1.0 - t * t, u.sqrt()),
        Transition::Melt | Transition::Afterglow => {
            let a = if style == Transition::Afterglow { (1.0 - t).sqrt() * (1.0 - t * 0.2) } else { (t * quarter).cos() };
            (a, if in_b { (u * quarter).sin() } else { 0.0 })
        }
        Transition::Dissolve => (1.0, t * t),
        Transition::None => (if t < 0.5 { 1.0 } else { 0.0 }, if t < 0.5 { 0.0 } else { 1.0 }),
        Transition::Auto | Transition::Blend | Transition::Rise => ((t * quarter).cos(), (t * quarter).sin()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(frames: usize, value: f32) -> Vec<f32> {
        vec![value; frames * 2]
    }

    #[test]
    fn every_style_plays_all_of_the_next_song() {
        for style in Transition::ALL {
            if style == Transition::None {
                continue;
            }
            let rate = 8000;
            let tail = 4000;
            let mut samples = tone(tail, 0.5);
            // The next song, marked by a rising ramp so its order shows.
            samples.extend((0..tail * 4).map(|n| (n / 2) as f32 / (tail * 2) as f32 * 0.5));
            let out = blend(&samples, tail, 2, rate, style, Some(120.0));
            let enters = (tail as f32 * style.enters()) as usize;
            // The overlap, then the rest of the next song: none of it lost.
            assert_eq!(out.len(), (tail + tail * 2 - (tail - enters)) * 2, "{style:?}");
            assert!(out.iter().all(|sample| sample.abs() <= 1.0), "{style:?} stays in range for half-scale songs");
            // The last sample is the next song's own last sample.
            assert!((out[out.len() - 1] - samples[samples.len() - 1]).abs() < 1e-6, "{style:?}");
        }
    }

    #[test]
    fn fade_crosses_halfway_in_the_middle() {
        let mut samples = tone(100, 1.0);
        samples.extend(tone(100, 0.0));
        let out = blend(&samples, 100, 2, 8000, Transition::Fade, None);
        assert!((out[0] - 1.0).abs() < 1e-6);
        assert!((out[100] - 0.5).abs() < 0.02);
    }

    #[test]
    fn slam_keeps_the_first_song_until_its_last_beat() {
        let mut samples = tone(8000, 0.8);
        samples.extend(tone(8000, 0.2));
        let out = blend(&samples, 8000, 2, 8000, Transition::Slam, Some(120.0));
        assert!((out[2 * 5000] - 0.8).abs() < 1e-6, "still the first song");
        assert!((out[out.len() - 2] - 0.2).abs() < 1e-6, "then the next");
    }

    #[test]
    fn lengths_follow_the_tempo_in_bars() {
        assert_eq!(Transition::Fade.length(Some(120.0)).as_secs_f32(), 8.0);
        assert_eq!(Transition::Slam.length(Some(120.0)).as_secs_f32(), 2.0);
        assert_eq!(Transition::Blend.length(Some(60.0)).as_secs_f32(), 14.0, "capped");
        assert!(Transition::None.length(None).is_zero());
    }

    #[test]
    fn auto_blends_similar_tempos_and_fades_others() {
        assert_eq!(Transition::Auto.resolve(Some(120.0), Some(124.0)), Transition::Blend);
        assert_eq!(Transition::Auto.resolve(Some(120.0), Some(61.0)), Transition::Blend, "half time");
        assert_eq!(Transition::Auto.resolve(Some(120.0), Some(150.0)), Transition::Fade);
        assert_eq!(Transition::Auto.resolve(None, Some(150.0)), Transition::Blend);
        assert_eq!(Transition::Rise.resolve(Some(1.0), Some(2.0)), Transition::Rise);
    }
}
