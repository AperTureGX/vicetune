//! Works out a song's tempo from its sound while it plays here: the jumps in
//! loudness (onsets) every few milliseconds, then the beat length at which
//! that pattern best repeats. Spotify no longer gives apps tempo data, so
//! ViceTune listens for itself and remembers each song's BPM.

/// Frames per analysis step; about 11 ms at 44.1 kHz.
const HOP: usize = 512;
/// How much of the song to listen to before deciding.
pub const LISTEN_SECONDS: f32 = 30.0;
/// Tempos considered, in BPM.
const SLOWEST: f32 = 70.0;
const FASTEST: f32 = 180.0;

/// Listens to one song.
pub struct Listener {
    rate: u32,
    channels: usize,
    /// The current step's running sums.
    gathered: usize,
    low_energy: f32,
    energy: f32,
    low: f32,
    previous: f32,
    /// Onset strength, one value per step.
    onsets: Vec<f32>,
}

impl Listener {
    pub fn new(rate: u32, channels: usize) -> Self {
        Self {
            rate,
            channels: channels.max(1),
            gathered: 0,
            low_energy: 0.0,
            energy: 0.0,
            low: 0.0,
            previous: 0.0,
            onsets: Vec::new(),
        }
    }

    /// Seconds heard so far.
    pub fn heard(&self) -> f32 {
        self.onsets.len() as f32 * HOP as f32 / self.rate as f32
    }

    /// Takes interleaved samples as they play.
    pub fn hear(&mut self, samples: &[f32]) {
        // A low pass near 150 Hz, so kick drums count double.
        let a = 1.0 - (-std::f32::consts::TAU * 150.0 / self.rate as f32).exp();
        for frame in samples.chunks_exact(self.channels) {
            let mono = frame.iter().sum::<f32>() / self.channels as f32;
            self.low += a * (mono - self.low);
            self.energy += mono * mono;
            self.low_energy += self.low * self.low;
            self.gathered += 1;
            if self.gathered == HOP {
                let level = (1e-9 + self.energy + 2.0 * self.low_energy).ln();
                self.onsets.push((level - self.previous).max(0.0));
                self.previous = level;
                self.gathered = 0;
                self.energy = 0.0;
                self.low_energy = 0.0;
            }
        }
    }

    /// The tempo, once enough is heard and the beat is clear.
    pub fn tempo(&self) -> Option<f32> {
        estimate(&self.onsets, self.rate as f32 / HOP as f32)
    }
}

/// The tempo whose beat best repeats in `onsets` (steps per second `rate`),
/// leaning toward the 90 to 150 BPM most music is felt at.
fn estimate(onsets: &[f32], rate: f32) -> Option<f32> {
    if onsets.len() < (rate * 8.0) as usize {
        return None;
    }
    // Remove the average so silence and loudness do not count as beats.
    let mean = onsets.iter().sum::<f32>() / onsets.len() as f32;
    let centred: Vec<f32> = onsets.iter().map(|value| value - mean).collect();
    let energy: f32 = centred.iter().map(|value| value * value).sum();
    if energy <= 1e-9 {
        return None;
    }
    // Smoothed a little, so a beat between two steps still lines up.
    let smooth: Vec<f32> = (0..centred.len())
        .map(|n| {
            let at = |k: isize| centred.get((n as isize + k).max(0) as usize).copied().unwrap_or(0.0);
            0.25 * at(-1) + 0.5 * at(0) + 0.25 * at(1)
        })
        .collect();
    // How well the pattern matches itself a fractional `lag` steps later.
    let correlation = |lag: f32| -> f32 {
        let whole = lag.floor() as usize;
        let part = lag - whole as f32;
        if whole + 1 >= smooth.len() {
            return 0.0;
        }
        let mut sum = 0.0;
        for n in 0..smooth.len() - whole - 1 {
            let later = smooth[n + whole] * (1.0 - part) + smooth[n + whole + 1] * part;
            sum += smooth[n] * later;
        }
        sum / energy
    };
    let mut best: Option<(f32, f32)> = None;
    let mut bpm = SLOWEST;
    while bpm <= FASTEST {
        let lag = rate * 60.0 / bpm;
        // A beat also repeats at twice and four times its length.
        let score = correlation(lag) + 0.5 * correlation(lag * 2.0) + 0.25 * correlation(lag * 4.0);
        let lean = (-((bpm / 120.0).log2().powi(2)) / (2.0 * 0.5f32.powi(2))).exp();
        let weighted = score * (0.5 + 0.5 * lean);
        if best.is_none_or(|(_, top)| weighted > top) {
            best = Some((bpm, weighted));
        }
        bpm += 0.25;
    }
    let (bpm, score) = best?;
    if score < 0.05 {
        return None;
    }
    Some((bpm * 10.0).round() / 10.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A drum loop: a kick on every beat and a hat on every off-beat.
    fn loop_at(bpm: f32, rate: u32, seconds: f32) -> Vec<f32> {
        let frames = (rate as f32 * seconds) as usize;
        let beat = rate as f32 * 60.0 / bpm;
        let mut seed = 7u32;
        (0..frames)
            .flat_map(|n| {
                let into_beat = (n as f32 % beat) / rate as f32;
                let into_half = ((n as f32 + beat / 2.0) % beat) / rate as f32;
                let kick = (std::f32::consts::TAU * 55.0 * into_beat).sin() * (-into_beat * 30.0).exp();
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let noise = seed as f32 / u32::MAX as f32 - 0.5;
                let hat = noise * (-into_half * 200.0).exp() * 0.3;
                let sample = (kick * 0.8 + hat) * 0.7;
                [sample, sample]
            })
            .collect()
    }

    #[test]
    fn hears_the_tempo_of_a_drum_loop() {
        for bpm in [96.0, 113.0, 124.0, 140.0] {
            let mut listener = Listener::new(22_050, 2);
            for chunk in loop_at(bpm, 22_050, 20.0).chunks(4096) {
                listener.hear(chunk);
            }
            let heard = listener.tempo().expect("a clear beat");
            assert!((heard - bpm).abs() < 2.0, "{bpm} heard as {heard}");
        }
    }

    #[test]
    fn silence_has_no_tempo() {
        let mut listener = Listener::new(22_050, 2);
        listener.hear(&vec![0.0; 22_050 * 2 * 12]);
        assert_eq!(listener.tempo(), None);
    }

    #[test]
    fn too_little_heard_has_no_tempo_yet() {
        let mut listener = Listener::new(22_050, 2);
        listener.hear(&loop_at(120.0, 22_050, 3.0));
        assert!(listener.heard() < 4.0);
        assert_eq!(listener.tempo(), None);
    }
}

/// The tempos heard so far, kept in the cache between runs.
#[derive(Default)]
pub struct Memory {
    pub dirs: Option<std::path::PathBuf>,
    tempos: std::collections::HashMap<String, f32>,
}

impl Memory {
    fn file(cache: &std::path::Path) -> std::path::PathBuf {
        cache.join("tempos.json")
    }

    pub fn load(&mut self, cache: &std::path::Path) {
        self.tempos = std::fs::read(Self::file(cache))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        self.dirs = Some(cache.to_path_buf());
    }

    /// Whether the song has been listened to, beat found or not.
    pub fn known(&self, uri: &str) -> bool {
        self.tempos.contains_key(uri)
    }

    /// The song's tempo, when its beat was clear.
    pub fn bpm(&self, uri: &str) -> Option<f32> {
        self.tempos.get(uri).copied().filter(|bpm| *bpm > 0.0)
    }

    /// All the tempos, for a backup.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(&self.tempos).unwrap_or_default()
    }

    /// Adds the tempos from a backup to those known, and saves them.
    pub fn merge_json(&mut self, value: &serde_json::Value) {
        let Ok(tempos) = serde_json::from_value::<std::collections::HashMap<String, f32>>(value.clone()) else {
            return;
        };
        self.collect(tempos.into_iter().collect());
    }

    /// Keeps tempos just heard, and writes them to the cache.
    pub fn collect(&mut self, heard: Vec<(String, f32)>) {
        if heard.is_empty() {
            return;
        }
        for (uri, bpm) in heard {
            if !uri.is_empty() {
                self.tempos.insert(uri, bpm);
            }
        }
        if let Some(cache) = &self.dirs
            && let Ok(bytes) = serde_json::to_vec(&self.tempos)
        {
            let _ = std::fs::create_dir_all(cache);
            let _ = std::fs::write(Self::file(cache), bytes);
        }
    }
}
