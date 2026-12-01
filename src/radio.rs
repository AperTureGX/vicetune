//! ViceTune's FM stations: what each one plays, the station that is on air,
//! and the idents between songs ("You're listening to VICE 101.5") over a
//! short synth jingle, with the music ducked underneath like a radio DJ.
//!
//! The voice is the computer's own text to speech (Windows' built-in voices,
//! macOS `say`, `espeak-ng` on Linux), written once to the cache and then
//! filtered to sound like it comes over the air. Without a voice the jingle
//! plays alone.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// A station on the dial.
pub struct Station {
    pub name: &'static str,
    pub freq: f32,
    /// What it plays, as words for a playlist search on Spotify.
    pub mood: &'static str,
    /// Words that mark a playlist in the listener's library as this
    /// station's sound; the library's own is played before Spotify's.
    pub keywords: &'static [&'static str],
}

pub const STATIONS: [Station; 6] = [
    Station {
        name: "VICE",
        freq: 101.5,
        mood: "synthwave",
        keywords: &["synthwave", "retrowave", "outrun", "vice", "synth"],
    },
    Station {
        name: "NEON",
        freq: 94.3,
        mood: "club hits",
        keywords: &["club", "dance", "party", "edm", "house"],
    },
    Station {
        name: "PALM",
        freq: 88.7,
        mood: "chill vibes",
        keywords: &["chill", "lofi", "lo-fi", "relax", "calm"],
    },
    Station {
        name: "OCEAN",
        freq: 106.1,
        mood: "summer hits",
        keywords: &["summer", "beach", "sun", "tropical"],
    },
    Station {
        name: "SUNSET",
        freq: 92.5,
        mood: "80s hits",
        keywords: &["80s", "sunset", "throwback", "golden", "classic"],
    },
    Station {
        name: "NIGHT",
        freq: 99.9,
        mood: "night drive",
        keywords: &["night", "drive", "late", "midnight", "dark"],
    },
];

/// The playlist in the library that sounds like `station`, if any: the
/// first whose name has one of its words.
pub fn library_match<'a>(
    station: &Station,
    playlists: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Option<String> {
    playlists.into_iter().find_map(|(uri, name)| {
        let name = name.to_lowercase();
        station
            .keywords
            .iter()
            .any(|word| name.contains(word))
            .then(|| uri.to_owned())
    })
}

/// The station tuned in, while it is what plays.
#[derive(Clone, Debug)]
pub struct OnAir {
    pub station: usize,
    /// The playlist or album it plays, once known.
    pub context: Option<String>,
    pub since: Instant,
    /// The song last seen, and how many songs have changed since tuning in.
    pub track: Option<String>,
    pub changes: u32,
    /// When to say the station's name next, if a voice is due.
    pub ident_at: Option<Instant>,
}

impl OnAir {
    pub fn new(station: usize, context: Option<String>) -> Self {
        Self {
            station,
            context,
            since: Instant::now(),
            track: None,
            changes: 0,
            // Once the static clears and the music has come in.
            ident_at: Some(Instant::now() + Duration::from_millis(2600)),
        }
    }

    /// A new song: the DJ talks over every `every`th change (none for 0).
    pub fn track_changed(&mut self, uri: &str, every: u32) {
        if self.track.as_deref() == Some(uri) {
            return;
        }
        if self.track.is_some() {
            self.changes += 1;
            if every > 0 && self.changes % every == 0 {
                self.ident_at = Some(Instant::now() + Duration::from_millis(900));
            }
        }
        self.track = Some(uri.to_owned());
    }

    /// Whether the DJ will talk at the next song change.
    pub fn talks_next(&self, every: u32) -> bool {
        every > 0 && (self.changes + 1) % every == 0
    }
}

/// Night-time idents run from nine in the evening to six in the morning.
pub fn is_night(hour: u8) -> bool {
    !(6..21).contains(&hour)
}

/// What the voice says, by station and the time of day.
pub fn ident_text(station: usize, night: bool, variant: u32) -> String {
    let Station { name, freq, .. } = STATIONS[station];
    let spoken = format!("{} {}", spoken_name(name), spoken_freq(freq));
    if night {
        match variant % 3 {
            0 => format!("Late night on {spoken}."),
            1 => format!("Still with you after dark. This is {spoken}."),
            _ => format!("The city never sleeps. {spoken}."),
        }
    } else {
        match variant % 3 {
            0 => format!("You're listening to {spoken}."),
            1 => format!("Keep it locked. {spoken}."),
            _ => format!("This is {spoken}. Turn it up."),
        }
    }
}

fn spoken_name(name: &str) -> String {
    // "VICE" read as a word, not spelled out.
    let mut chars = name.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars.flat_map(char::to_lowercase)).collect()
    })
}

fn spoken_freq(freq: f32) -> String {
    let whole = freq.trunc() as u32;
    let tenth = ((freq.fract() * 10.0).round() as u32) % 10;
    format!("{whole} point {tenth}")
}

// ------------------------------------------------------------------ jingle

/// A short synth jingle, interleaved for `channels` at `rate`: a bright
/// rising arpeggio by day, a slower minor one with a low pad by night. Each
/// station plays it in its own key.
pub fn jingle(rate: u32, channels: u16, station: usize, night: bool) -> Vec<f32> {
    let rate_f = rate as f32;
    let seconds = if night { 2.8 } else { 2.2 };
    let frames = (rate_f * seconds) as usize;
    let channels = usize::from(channels.max(1));
    // Semitone steps above the station's root.
    let roots = [57.0, 60.0, 55.0, 62.0, 59.0, 52.0];
    let root = roots[station % roots.len()] + if night { -12.0 } else { 0.0 };
    let steps: &[f32] = if night { &[0.0, 3.0, 7.0, 10.0, 15.0] } else { &[0.0, 4.0, 7.0, 11.0, 16.0, 19.0] };
    let note_len = if night { 0.30 } else { 0.16 };
    let hz = |midi: f32| 440.0 * 2f32.powf((midi - 69.0) / 12.0);
    let mut dry = vec![0.0f32; frames];
    for (index, step) in steps.iter().enumerate() {
        let start = (index as f32 * note_len * rate_f) as usize;
        let freq = hz(root + step);
        let length = ((note_len * 2.6 + 0.5) * rate_f) as usize;
        for n in 0..length.min(frames.saturating_sub(start)) {
            let t = n as f32 / rate_f;
            // Two detuned saw-ish voices, softened by a few harmonics.
            let mut voice = 0.0;
            for (detune, weight) in [(1.0, 0.6), (1.006, 0.4)] {
                for harmonic in 1..=5 {
                    let h = harmonic as f32;
                    voice += weight * (std::f32::consts::TAU * freq * detune * h * t).sin() / h;
                }
            }
            let attack = (t / 0.012).min(1.0);
            let decay = (-t * if night { 2.2 } else { 3.4 }).exp();
            dry[start + n] += voice * attack * decay * 0.11;
        }
    }
    if night {
        // A low pad under the whole jingle.
        for (n, sample) in dry.iter_mut().enumerate() {
            let t = n as f32 / rate_f;
            let swell = (t / 0.6).min(1.0) * ((seconds - t) / 0.8).clamp(0.0, 1.0);
            let pad = (std::f32::consts::TAU * hz(root - 12.0) * t).sin()
                + 0.5 * (std::f32::consts::TAU * hz(root - 5.0) * t).sin();
            *sample += pad * swell * 0.05;
        }
    }
    // A rising whoosh of filtered noise into the first note.
    let mut seed = 0x1234_5678u32 ^ station as u32;
    let mut soft = 0.0f32;
    for (n, sample) in dry.iter_mut().enumerate().take((rate_f * 0.5) as usize) {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let white = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
        let t = n as f32 / (rate_f * 0.5);
        soft += (0.05 + 0.5 * t) * (white - soft);
        *sample += soft * t * (1.0 - t) * 0.5;
    }
    // A stereo echo, a radio studio's slapback.
    let delay = (rate_f * if night { 0.33 } else { 0.21 }) as usize;
    let mut out = Vec::with_capacity(frames * channels);
    let mut wet = vec![0.0f32; frames];
    for n in 0..frames {
        let echo = if n >= delay { wet[n - delay] } else { 0.0 };
        wet[n] = dry[n] + echo * 0.42;
        let left = dry[n] + echo * 0.35;
        let right = dry[n] + if n >= delay / 2 { wet[n - delay / 2] * 0.3 } else { 0.0 };
        let fade = ((frames - n) as f32 / (rate_f * 0.4)).min(1.0);
        for channel in 0..channels {
            out.push((if channel % 2 == 0 { left } else { right } * fade).clamp(-1.0, 1.0));
        }
    }
    out
}

// ------------------------------------------------------------------- voice

/// Spoken idents, ready to play: by station and night, at the output rate.
static VOICES: Mutex<Option<HashMap<(usize, bool, u32), Vec<f32>>>> = Mutex::new(None);
/// Idents being spoken now, so each is asked for once.
static SPEAKING: Mutex<Vec<(usize, bool, u32)>> = Mutex::new(Vec::new());

/// Has the computer speak an ident into the cache, in the background, so
/// it is ready when the station wants it.
pub fn prepare_voice(cache: &Path, station: usize, night: bool, variant: u32) {
    let key = (station, night, variant % 3);
    if VOICES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_some_and(|voices| voices.contains_key(&key))
    {
        return;
    }
    {
        let mut speaking = SPEAKING.lock().unwrap_or_else(PoisonError::into_inner);
        if speaking.contains(&key) {
            return;
        }
        speaking.push(key);
    }
    let text = ident_text(station, night, variant);
    let file = cache.join(format!("ident-{}-{}-{}.wav", station, u8::from(night), key.2));
    let _ = std::thread::Builder::new()
        .name("vicetune-voice".into())
        .spawn(move || {
            if !file.exists() {
                if let Some(parent) = file.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Err(error) = speak_to_file(&text, &file) {
                    log::info!("station voice unavailable: {error}");
                }
            }
            if let Some(voice) = std::fs::read(&file).ok().and_then(|bytes| read_wav(&bytes)) {
                VOICES
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get_or_insert_with(HashMap::new)
                    .insert(key, over_the_air(&voice.0, voice.1));
            }
            SPEAKING
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .retain(|speaking| *speaking != key);
        });
}

/// Plays the ident now: the jingle, the voice over it once it is ready, and
/// the music ducked under both. Returns false when nothing plays here.
pub fn play_ident(station: usize, night: bool, variant: u32) -> bool {
    let Some((rate, channels)) = crate::sink::effects_format() else {
        return false;
    };
    let mut clip = jingle(rate, channels, station, night);
    let voice = VOICES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(|voices| voices.get(&(station, night, variant % 3)).cloned());
    let channel_count = usize::from(channels.max(1));
    if let Some((voice, voice_rate)) = voice.map(|voice| (voice, 22_050u32)) {
        let voice = resample(&voice, voice_rate, rate);
        // The voice comes in as the arpeggio peaks.
        let offset = (rate as f32 * 0.55) as usize;
        let needed = (offset + voice.len()) * channel_count;
        if clip.len() < needed {
            clip.resize(needed, 0.0);
        }
        for (n, sample) in voice.iter().enumerate() {
            for channel in 0..channel_count {
                let index = (offset + n) * channel_count + channel;
                clip[index] = (clip[index] * 0.55 + sample * 0.9).clamp(-1.0, 1.0);
            }
        }
    }
    let length = Duration::from_secs_f32(clip.len() as f32 / channel_count as f32 / rate as f32);
    if !crate::sink::play_clip(clip) {
        return false;
    }
    crate::sink::duck(0.35);
    let _ = std::thread::Builder::new()
        .name("vicetune-duck".into())
        .spawn(move || {
            std::thread::sleep(length.saturating_sub(Duration::from_millis(250)));
            crate::sink::duck(1.0);
        });
    true
}

/// Mono samples and their own rate from a 16-bit PCM WAV file.
pub fn read_wav_any(bytes: &[u8]) -> Option<(Vec<f32>, u32)> {
    read_wav_at(bytes, None)
}

/// Mono samples from a 16-bit PCM WAV file, at 22.05 kHz.
fn read_wav(bytes: &[u8]) -> Option<(Vec<f32>, u32)> {
    read_wav_at(bytes, Some(22_050))
}

fn read_wav_at(bytes: &[u8], target: Option<u32>) -> Option<(Vec<f32>, u32)> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let (mut at, mut format) = (12, None);
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().ok()?) as usize;
        let body = bytes.get(at + 8..(at + 8 + size).min(bytes.len()))?;
        if id == b"fmt " && body.len() >= 16 {
            let kind = u16::from_le_bytes([body[0], body[1]]);
            let channels = u16::from_le_bytes([body[2], body[3]]).max(1);
            let rate = u32::from_le_bytes(body[4..8].try_into().ok()?);
            let bits = u16::from_le_bytes([body[14], body[15]]);
            format = Some((kind, channels, rate, bits));
        } else if id == b"data" {
            let (kind, channels, rate, bits) = format?;
            if !(kind == 1 || kind == 0xFFFE) || bits != 16 {
                return None;
            }
            let samples: Vec<f32> = body
                .chunks_exact(2 * channels as usize)
                .map(|frame| i16::from_le_bytes([frame[0], frame[1]]) as f32 / 32768.0)
                .collect();
            return Some(match target {
                Some(target) => (resample(&samples, rate, target), target),
                None => (samples, rate),
            });
        }
        at += 8 + size + (size & 1);
    }
    None
}

/// Linear resampling of mono samples, enough for a voice.
pub fn resample(samples: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || samples.is_empty() {
        return samples.to_vec();
    }
    let ratio = from as f64 / to as f64;
    let length = (samples.len() as f64 / ratio) as usize;
    (0..length)
        .map(|n| {
            let position = n as f64 * ratio;
            let index = position as usize;
            let fraction = (position - index as f64) as f32;
            let a = samples[index.min(samples.len() - 1)];
            let b = samples[(index + 1).min(samples.len() - 1)];
            a + (b - a) * fraction
        })
        .collect()
}

/// Makes a voice sound broadcast: the low and very high ends rolled off
/// as on an FM radio, compressed and gently saturated, and levelled.
fn over_the_air(voice: &[f32], rate: u32) -> Vec<f32> {
    let dt = 1.0 / rate as f32;
    let high_pass = |cutoff: f32| {
        let rc = 1.0 / (std::f32::consts::TAU * cutoff);
        rc / (rc + dt)
    };
    let low_pass = |cutoff: f32| {
        let rc = 1.0 / (std::f32::consts::TAU * cutoff);
        dt / (rc + dt)
    };
    let (hp, lp) = (high_pass(180.0), low_pass(4200.0));
    let (mut previous_in, mut previous_hp, mut smoothed) = (0.0f32, 0.0f32, 0.0f32);
    let mut filtered: Vec<f32> = voice
        .iter()
        .map(|&sample| {
            let highs = hp * (previous_hp + sample - previous_in);
            previous_in = sample;
            previous_hp = highs;
            smoothed += lp * (highs - smoothed);
            smoothed
        })
        .collect();
    let peak = filtered.iter().fold(0.0f32, |peak, sample| peak.max(sample.abs())).max(1e-4);
    for sample in &mut filtered {
        // Drive, then soft clip: the radio's compression.
        *sample = (*sample / peak * 2.2).tanh() * 0.8;
    }
    filtered
}

/// Speaks `text` into a WAV file with the computer's own voice.
fn speak_to_file(text: &str, file: &Path) -> std::io::Result<()> {
    let status = speech_command(text, file)?.status()?;
    if status.success() && file.exists() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!("text to speech failed ({status})")))
    }
}

#[cfg(windows)]
fn speech_command(text: &str, file: &Path) -> std::io::Result<std::process::Command> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let quote = |value: &str| value.replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName System.Speech; \
         $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
         try {{ $s.SelectVoiceByHints([System.Speech.Synthesis.VoiceGender]::Male) }} catch {{}}; \
         $s.Rate = 1; \
         $f = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(22050, [System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen, [System.Speech.AudioFormat.AudioChannel]::Mono); \
         $s.SetOutputToWaveFile('{}', $f); $s.Speak('{}'); $s.Dispose()",
        quote(&file.to_string_lossy()),
        quote(text)
    );
    let mut command = std::process::Command::new("powershell");
    command
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW);
    Ok(command)
}

#[cfg(target_os = "macos")]
fn speech_command(text: &str, file: &Path) -> std::io::Result<std::process::Command> {
    let mut command = std::process::Command::new("say");
    command.args(["--data-format=LEI16@22050", "-o"]).arg(file).arg(text);
    Ok(command)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn speech_command(text: &str, file: &Path) -> std::io::Result<std::process::Command> {
    let mut command = std::process::Command::new("espeak-ng");
    command.args(["-v", "en-us+m3", "-s", "165", "-w"]).arg(file).arg(text);
    Ok(command)
}

/// Where idents are kept between runs.
pub fn voice_cache(cache_root: &Path) -> PathBuf {
    cache_root.join("station-voices")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idents_name_the_station_and_its_frequency() {
        assert_eq!(ident_text(0, false, 0), "You're listening to Vice 101 point 5.");
        assert!(ident_text(5, true, 0).starts_with("Late night on Night 99 point 9"));
    }

    #[test]
    fn night_is_nine_to_six() {
        assert!(is_night(22) && is_night(3));
        assert!(!is_night(12) && !is_night(6));
    }

    #[test]
    fn jingles_are_bounded_and_end_quietly() {
        for night in [false, true] {
            let clip = jingle(48_000, 2, 3, night);
            assert!(clip.len() > 48_000 * 2);
            assert!(clip.iter().all(|sample| sample.abs() <= 1.0));
            assert!(clip[clip.len() - 2].abs() < 0.01);
        }
    }

    #[test]
    fn the_library_plays_before_spotify() {
        let playlists = [("spotify:playlist:a", "Work"), ("spotify:playlist:b", "My Lo-Fi Mix")];
        assert_eq!(
            library_match(&STATIONS[2], playlists.iter().copied()).as_deref(),
            Some("spotify:playlist:b")
        );
        assert_eq!(library_match(&STATIONS[0], playlists.iter().copied()), None);
    }

    #[test]
    fn a_wav_reads_and_the_voice_is_levelled() {
        let mut wav = Vec::new();
        let data: Vec<u8> = (0..2205i16).flat_map(|n| ((n % 200 - 100) * 100).to_le_bytes()).collect();
        wav.extend(b"RIFF");
        wav.extend(((36 + data.len()) as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(22_050u32.to_le_bytes());
        wav.extend((22_050u32 * 2).to_le_bytes());
        wav.extend(2u16.to_le_bytes());
        wav.extend(16u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend((data.len() as u32).to_le_bytes());
        wav.extend(&data);
        let (samples, rate) = read_wav(&wav).unwrap();
        assert_eq!((samples.len(), rate), (2205, 22_050));
        let aired = over_the_air(&samples, rate);
        assert!(aired.iter().all(|sample| sample.abs() <= 0.8 + 1e-6));
    }

    #[test]
    fn every_third_song_gets_an_ident() {
        let mut on_air = OnAir::new(0, None);
        on_air.ident_at = None;
        on_air.track_changed("a", 3);
        for (song, due) in [("b", false), ("c", false), ("d", true)] {
            on_air.track_changed(song, 3);
            assert_eq!(on_air.ident_at.take().is_some(), due, "{song}");
        }
    }
}
