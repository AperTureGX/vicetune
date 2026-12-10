//! The station DJs: each FM station has a host with a name, a personality
//! and a voice, and hundreds of recorded lines (station IDs, welcomes,
//! banter, teases, lines for the time of day). They are rendered with the
//! Kokoro v1.0 voices (tools/voices) and downloaded into the cache when a
//! station is first tuned in.
//!
//! With the AI DJ on, Claude writes a fresh line about the song coming up,
//! in the DJ's own personality, and the same Kokoro voice speaks it on this
//! computer (sherpa-onnx, downloaded once). The line plays over the start
//! of that song with the music ducked, like a real host talking over an
//! intro.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::Deserialize;

/// Where the recorded lines live: the repository's voices/ folder.
const PACK_BASE: &str = "https://raw.githubusercontent.com/AperTureGX/vicetune/main/voices/";

/// Claude, for the AI DJ's lines: fast and light, a line is short.
const CLAUDE_MODEL: &str = "claude-haiku-5-5";

#[derive(Clone, Debug, Deserialize)]
pub struct Manifest {
    pub version: u32,
    pub stations: Vec<StationVoice>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct StationVoice {
    pub station: String,
    pub freq: String,
    pub dj: String,
    pub voice: String,
    /// The voice's speaker number in the Kokoro v1.0 model.
    pub sid: u32,
    pub speed: f32,
    pub persona: String,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Line {
    pub category: String,
    pub file: String,
    pub text: String,
}

/// A song, as the AI DJ is told about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub uri: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub year: Option<String>,
}

/// A line Claude wrote and the voice spoke, waiting for its song.
struct AiLine {
    uri: String,
    samples: Arc<Vec<f32>>,
    rate: u32,
    text: String,
}

/// What the AI DJ is doing, for the Radio DJ window.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum AiStatus {
    #[default]
    Idle,
    Writing(String),
    Ready(String),
    Failed(String),
}

/// The voice program and model, as the Radio DJ window shows them.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum EngineStatus {
    #[default]
    Unknown,
    Missing,
    Downloading(String, f32),
    Ready,
    Failed(String),
    Unsupported,
}

#[derive(Default)]
struct Shared {
    manifest: Option<Arc<Manifest>>,
    manifest_asked: bool,
    /// Files downloaded or being downloaded, by pack path.
    fetching: HashSet<String>,
    /// Decoded lines at 24 kHz mono, by pack path.
    decoded: HashMap<String, Arc<Vec<f32>>>,
    ai: Option<AiLine>,
    ai_asked: Option<String>,
    ai_status: AiStatus,
    engine: EngineStatus,
    /// The last line spoken, for the Radio DJ window.
    last_spoken: Option<(String, String)>,
}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Shared) -> T) -> T {
    let mut guard = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    f(guard.get_or_insert_with(Shared::default))
}

fn pack_dir(cache: &Path) -> PathBuf {
    cache.join("station-voices")
}

fn http() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(60))
        .user_agent(concat!("ViceTune/", env!("CARGO_PKG_VERSION")))
        .build()
        .unwrap_or_else(|_| reqwest::blocking::Client::new())
}

// ----------------------------------------------------------- recorded lines

/// The DJs and their lines, once known: from the cache at once, then from
/// the repository in the background.
pub fn manifest(cache: &Path) -> Option<Arc<Manifest>> {
    let (known, asked) = with(|shared| (shared.manifest.clone(), shared.manifest_asked));
    if known.is_some() || asked {
        return known;
    }
    with(|shared| shared.manifest_asked = true);
    let file = pack_dir(cache).join("manifest.json");
    if let Some(manifest) = std::fs::read(&file).ok().and_then(|bytes| serde_json::from_slice::<Manifest>(&bytes).ok()) {
        with(|shared| shared.manifest = Some(Arc::new(manifest)));
    }
    let _ = std::thread::Builder::new().name("vicetune-dj-manifest".into()).spawn(move || {
        let fetched = http()
            .get(format!("{PACK_BASE}manifest.json"))
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .and_then(reqwest::blocking::Response::bytes);
        match fetched {
            Ok(bytes) => {
                if let Ok(manifest) = serde_json::from_slice::<Manifest>(&bytes) {
                    if let Some(parent) = file.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let _ = std::fs::write(&file, &bytes);
                    with(|shared| shared.manifest = Some(Arc::new(manifest)));
                }
            }
            Err(error) => log::info!("station voices unavailable: {error}"),
        }
    });
    with(|shared| shared.manifest.clone())
}

/// The DJ for station `index` (0 to 5), once the manifest is here.
pub fn voice_for(cache: &Path, index: usize) -> Option<StationVoice> {
    let name = crate::radio::STATIONS.get(index)?.name;
    manifest(cache)?.stations.iter().find(|voice| voice.station == name).cloned()
}

/// Downloads a station's lines that are not in the cache yet, in the
/// background: about a megabyte a station.
pub fn prefetch(cache: &Path, index: usize) {
    let Some(voice) = voice_for(cache, index) else {
        return;
    };
    let dir = pack_dir(cache);
    let wanted: Vec<String> = with(|shared| {
        voice
            .lines
            .iter()
            .map(|line| line.file.clone())
            .filter(|file| !dir.join(file).exists() && shared.fetching.insert(file.clone()))
            .collect()
    });
    if wanted.is_empty() {
        return;
    }
    let _ = std::thread::Builder::new().name("vicetune-dj-lines".into()).spawn(move || {
        let client = http();
        for file in wanted {
            let path = dir.join(&file);
            let fetched = client
                .get(format!("{PACK_BASE}{file}"))
                .send()
                .and_then(reqwest::blocking::Response::error_for_status)
                .and_then(reqwest::blocking::Response::bytes);
            match fetched {
                Ok(bytes) if !bytes.is_empty() => {
                    if let Some(parent) = path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let partial = path.with_extension("part");
                    if std::fs::write(&partial, &bytes).is_ok() {
                        let _ = std::fs::rename(&partial, &path);
                    }
                }
                _ => log::debug!("station line {file} not fetched"),
            }
            with(|shared| shared.fetching.remove(&file));
        }
    });
}

/// When a DJ speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    TuneIn,
    BetweenSongs,
}

/// Picks a line for the moment and hour that is downloaded and was not
/// heard lately.
pub fn pick<'a>(
    voice: &'a StationVoice,
    cache: &Path,
    moment: Moment,
    hour: u8,
    recent: &VecDeque<String>,
    roll: u32,
) -> Option<&'a Line> {
    let daypart = match hour {
        6..=10 => "morning",
        11..=16 => "afternoon",
        17..=20 => "evening",
        _ => "late",
    };
    let categories: &[&str] = match moment {
        Moment::TuneIn => &["welcome"],
        // Station IDs, banter, a word on the time of day, now and then a tease.
        Moment::BetweenSongs => match roll % 20 {
            0..=5 => &["ident"],
            6..=12 => &["banter"],
            13..=16 => &[daypart],
            _ => &["tease"],
        },
    };
    let dir = pack_dir(cache);
    let ready = |line: &&Line| categories.contains(&line.category.as_str()) && dir.join(&line.file).exists();
    let fresh: Vec<&Line> = voice.lines.iter().filter(ready).filter(|line| !recent.contains(&line.file)).collect();
    let pool: Vec<&Line> = if fresh.is_empty() { voice.lines.iter().filter(ready).collect() } else { fresh };
    if pool.is_empty() {
        // Nothing of that kind downloaded yet: any downloaded station ID.
        return voice
            .lines
            .iter()
            .filter(|line| line.category == "ident" && dir.join(&line.file).exists())
            .nth(roll as usize % 8);
    }
    Some(pool[(roll as usize / 20) % pool.len()])
}

/// Decodes a downloaded line to mono at 24 kHz.
fn decoded(cache: &Path, file: &str) -> Option<Arc<Vec<f32>>> {
    if let Some(samples) = with(|shared| shared.decoded.get(file).cloned()) {
        return Some(samples);
    }
    let bytes = std::fs::read(pack_dir(cache).join(file)).ok()?;
    let (samples, rate) = decode_mp3(bytes)?;
    let samples = Arc::new(crate::radio::resample(&samples, rate, 24_000));
    with(|shared| {
        if shared.decoded.len() > 40 {
            shared.decoded.clear();
        }
        shared.decoded.insert(file.to_owned(), Arc::clone(&samples));
    });
    Some(samples)
}

/// Mono samples and their rate from an MP3.
fn decode_mp3(bytes: Vec<u8>) -> Option<(Vec<f32>, u32)> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::DecoderOptions;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;
    let stream = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("mp3");
    let probed = symphonia::default::get_probe()
        .format(&hint, stream, &FormatOptions::default(), &MetadataOptions::default())
        .ok()?;
    let mut format = probed.format;
    let track = format.default_track()?.clone();
    let mut decoder = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).ok()?;
    let rate = track.codec_params.sample_rate?;
    let mut mono = Vec::new();
    while let Ok(packet) = format.next_packet() {
        let Ok(buffer) = decoder.decode(&packet) else {
            continue;
        };
        let spec = *buffer.spec();
        let channels = spec.channels.count().max(1);
        let mut samples = SampleBuffer::<f32>::new(buffer.capacity() as u64, spec);
        samples.copy_interleaved_ref(buffer);
        mono.extend(samples.samples().chunks_exact(channels).map(|frame| frame.iter().sum::<f32>() / channels as f32));
    }
    (!mono.is_empty()).then_some((mono, rate))
}

/// A touch of broadcast polish on a realistic voice: rumble rolled off,
/// peaks gently tamed, levelled.
fn studio(voice: &[f32], rate: u32) -> Vec<f32> {
    let dt = 1.0 / rate as f32;
    let rc = 1.0 / (std::f32::consts::TAU * 90.0);
    let a = rc / (rc + dt);
    let (mut previous_in, mut previous_out) = (0.0f32, 0.0f32);
    let filtered: Vec<f32> = voice
        .iter()
        .map(|&sample| {
            let out = a * (previous_out + sample - previous_in);
            previous_in = sample;
            previous_out = out;
            out
        })
        .collect();
    let peak = filtered.iter().fold(0.0f32, |peak, sample| peak.max(sample.abs())).max(1e-4);
    filtered.iter().map(|sample| (sample / peak * 1.3).tanh() * 0.85).collect()
}

/// Plays a DJ line over the music: a station ID gets its jingle under it,
/// everything else is the voice alone with the music ducked.
fn play_voice(samples: &[f32], rate: u32, jingle: Option<(usize, bool)>) -> bool {
    let Some((out_rate, channels)) = crate::sink::effects_format() else {
        return false;
    };
    let voice = studio(&crate::radio::resample(samples, rate, out_rate), out_rate);
    let channel_count = usize::from(channels.max(1));
    let (mut clip, offset) = match jingle {
        Some((station, night)) => (crate::radio::jingle(out_rate, channels, station, night), (out_rate as f32 * 0.55) as usize),
        None => (Vec::new(), (out_rate as f32 * 0.15) as usize),
    };
    let needed = (offset + voice.len() + (out_rate as usize / 4)) * channel_count;
    if clip.len() < needed {
        clip.resize(needed, 0.0);
    }
    let bed = if jingle.is_some() { 0.5 } else { 1.0 };
    for (n, sample) in voice.iter().enumerate() {
        for channel in 0..channel_count {
            let index = (offset + n) * channel_count + channel;
            clip[index] = clip[index] * bed + sample * 0.95;
        }
    }
    let length = Duration::from_secs_f32(clip.len() as f32 / channel_count as f32 / out_rate as f32);
    if !crate::sink::play_clip(clip) {
        return false;
    }
    crate::sink::duck(if jingle.is_some() { 0.35 } else { 0.28 });
    let _ = std::thread::Builder::new().name("vicetune-duck".into()).spawn(move || {
        std::thread::sleep(length.saturating_sub(Duration::from_millis(300)));
        crate::sink::duck(1.0);
    });
    true
}

/// Speaks a recorded line now. Returns false when nothing could play.
pub fn speak_line(cache: &Path, voice: &StationVoice, line: &Line, station: usize, night: bool) -> bool {
    let Some(samples) = decoded(cache, &line.file) else {
        return false;
    };
    let jingle = (line.category == "ident").then_some((station, night));
    let spoke = play_voice(&samples, 24_000, jingle);
    if spoke {
        with(|shared| shared.last_spoken = Some((voice.dj.clone(), line.text.clone())));
    }
    spoke
}

/// The last thing a DJ said, and who said it.
pub fn last_spoken() -> Option<(String, String)> {
    with(|shared| shared.last_spoken.clone())
}

// ------------------------------------------------------------------ AI DJ

/// The voice program and model on this computer, pinned with their SHA-256
/// so only these exact files are ever run.
struct Download {
    url: &'static str,
    sha256: &'static str,
    label: &'static str,
}

const SHERPA_VERSION: &str = "v1.13.8";

#[cfg(windows)]
const PROGRAM: Option<Download> = Some(Download {
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-win-x64-shared-MT-Release.tar.bz2",
    sha256: "6dffdc715a4465b989446a6105265d2cb345e7101591a17d35534b6758f6e8df",
    label: "voice program",
});
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const PROGRAM: Option<Download> = Some(Download {
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-linux-x64-shared.tar.bz2",
    sha256: LINUX_PROGRAM_SHA256,
    label: "voice program",
});
#[cfg(not(any(windows, all(target_os = "linux", target_arch = "x86_64"))))]
const PROGRAM: Option<Download> = None;

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const LINUX_PROGRAM_SHA256: &str = include_str!("../assets/sherpa-linux-x64.sha256");

const MODEL: Download = Download {
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/kokoro-int8-multi-lang-v1_0.tar.bz2",
    sha256: "72c347230107ef8a31098ec4d468a605244beef5f1ed00db97efa13518800653",
    label: "DJ voices",
};

fn engine_dir(cache: &Path) -> PathBuf {
    cache.join("dj-voice").join(SHERPA_VERSION)
}

fn program_path(dir: &Path) -> PathBuf {
    dir.join("bin").join(if cfg!(windows) { "sherpa-onnx-offline-tts.exe" } else { "sherpa-onnx-offline-tts" })
}

fn model_dir(dir: &Path) -> PathBuf {
    dir.join("model")
}

fn engine_installed(dir: &Path) -> bool {
    program_path(dir).exists() && model_dir(dir).join("model.int8.onnx").exists() && dir.join("ready").exists()
}

/// Whether the voice program and model are here, and what is happening.
pub fn engine_status(cache: &Path) -> EngineStatus {
    let status = with(|shared| shared.engine.clone());
    match status {
        EngineStatus::Unknown => {
            let status = if PROGRAM.is_none() {
                EngineStatus::Unsupported
            } else if engine_installed(&engine_dir(cache)) {
                EngineStatus::Ready
            } else {
                EngineStatus::Missing
            };
            with(|shared| shared.engine = status.clone());
            status
        }
        other => other,
    }
}

/// Downloads the voice program and the DJ voices (about 155 MB), checks
/// their SHA-256, and unpacks them into the cache.
pub fn install_engine(cache: &Path) {
    let Some(program) = PROGRAM else {
        return;
    };
    if matches!(with(|shared| shared.engine.clone()), EngineStatus::Downloading(..)) {
        return;
    }
    let dir = engine_dir(cache);
    with(|shared| shared.engine = EngineStatus::Downloading("Starting".into(), 0.0));
    let _ = std::thread::Builder::new().name("vicetune-dj-install".into()).spawn(move || {
        let result = (|| -> Result<(), String> {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
            let bytes = download(&program, 0.0, 0.15)?;
            unpack(&bytes, &dir, |path| {
                // bin/ of the program: the voice program and its libraries.
                let mut parts = path.components();
                parts.next()?;
                let rest: PathBuf = parts.collect();
                let top = rest.components().next()?.as_os_str().to_str()?.to_owned();
                ((top == "bin" || top == "lib") && !rest.to_string_lossy().ends_with(".a")).then(|| {
                    // Libraries go next to the program, where it looks for them.
                    PathBuf::from("bin").join(rest.file_name().unwrap_or_default())
                })
            })?;
            drop(bytes);
            let bytes = download(&MODEL, 0.15, 1.0)?;
            unpack(&bytes, &dir, |path| {
                let mut parts = path.components();
                parts.next()?;
                let rest: PathBuf = parts.collect();
                let keep = ["model.int8.onnx", "voices.bin", "tokens.txt", "lexicon-us-en.txt"]
                    .iter()
                    .any(|name| rest == Path::new(name))
                    || rest.starts_with("espeak-ng-data");
                keep.then(|| PathBuf::from("model").join(rest))
            })?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(program_path(&dir), std::fs::Permissions::from_mode(0o755));
            }
            std::fs::write(dir.join("ready"), SHERPA_VERSION).map_err(|error| error.to_string())?;
            Ok(())
        })();
        with(|shared| {
            shared.engine = match result {
                Ok(()) => EngineStatus::Ready,
                Err(error) => EngineStatus::Failed(error),
            }
        });
    });
}

fn download(item: &Download, from: f32, to: f32) -> Result<Vec<u8>, String> {
    use sha2::Digest;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(1800))
        .build()
        .map_err(|error| error.to_string())?;
    let mut response = client
        .get(item.url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|error| format!("Couldn't download the {}: {error}", item.label))?;
    let total = response.content_length().unwrap_or(0).max(1);
    let mut bytes = Vec::with_capacity(total as usize);
    let mut chunk = vec![0u8; 256 * 1024];
    loop {
        let read = response.read(&mut chunk).map_err(|error| format!("The {} download stopped: {error}", item.label))?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
        let progress = from + (to - from) * (bytes.len() as f32 / total as f32).min(1.0);
        let label = format!("Downloading the {} ({} of {} MB)", item.label, bytes.len() / 1_000_000, total / 1_000_000);
        with(|shared| shared.engine = EngineStatus::Downloading(label, progress));
    }
    let digest = sha2::Sha256::digest(&bytes);
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    if hex != item.sha256.trim() {
        return Err(format!("The {} download didn't match its checksum, so it wasn't used.", item.label));
    }
    Ok(bytes)
}

/// Unpacks the files of a .tar.bz2 that `place` names a destination for.
fn unpack(bytes: &[u8], dir: &Path, place: impl Fn(&Path) -> Option<PathBuf>) -> Result<(), String> {
    with(|shared| shared.engine = EngineStatus::Downloading("Unpacking".into(), 1.0));
    let mut archive = tar::Archive::new(bzip2::read::BzDecoder::new(bytes));
    for entry in archive.entries().map_err(|error| error.to_string())? {
        let mut entry = entry.map_err(|error| error.to_string())?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path().map_err(|error| error.to_string())?.into_owned();
        let Some(target) = place(&path) else {
            continue;
        };
        // Never outside the folder.
        if target.components().any(|part| !matches!(part, std::path::Component::Normal(_))) {
            continue;
        }
        let target = dir.join(target);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let mut contents = Vec::new();
        entry.read_to_end(&mut contents).map_err(|error| error.to_string())?;
        std::fs::write(&target, contents).map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Removes the voice program and DJ voices.
pub fn remove_engine(cache: &Path) {
    let _ = std::fs::remove_dir_all(cache.join("dj-voice"));
    with(|shared| shared.engine = EngineStatus::Unknown);
}

pub fn ai_status() -> AiStatus {
    with(|shared| shared.ai_status.clone())
}

/// Has Claude write the DJ's line about `next` and the voice speak it, in
/// the background, ready for when that song starts. Asks once per song.
pub fn prepare_ai_line(
    cache: &Path,
    api_key: &str,
    voice: &StationVoice,
    hour: u8,
    previous: Option<Song>,
    next: Song,
    notes: Vec<String>,
) {
    let asked = with(|shared| {
        if shared.ai_asked.as_deref() == Some(next.uri.as_str()) {
            return true;
        }
        shared.ai_asked = Some(next.uri.clone());
        shared.ai_status = AiStatus::Writing(format!("{} — {}", next.title, next.artist));
        false
    });
    if asked || engine_status(cache) != EngineStatus::Ready {
        return;
    }
    let (dir, key, voice) = (engine_dir(cache), api_key.to_owned(), voice.clone());
    let _ = std::thread::Builder::new().name("vicetune-ai-dj".into()).spawn(move || {
        let result = write_line(&key, &voice, hour, previous.as_ref(), &next, &notes)
            .and_then(|text| speak(&dir, &voice, &text).map(|(samples, rate)| (text, samples, rate)));
        with(|shared| match result {
            Ok((text, samples, rate)) => {
                shared.ai_status = AiStatus::Ready(text.clone());
                shared.ai = Some(AiLine { uri: next.uri.clone(), samples: Arc::new(samples), rate, text });
            }
            Err(error) => {
                log::info!("AI DJ line failed: {error}");
                shared.ai_status = AiStatus::Failed(error);
            }
        });
    });
}

/// Plays the AI DJ's line if it was written for `uri`. Returns whether it
/// played.
pub fn speak_ai_line(uri: &str, dj: &str) -> bool {
    let line = with(|shared| match &shared.ai {
        Some(line) if line.uri == uri => shared.ai.take(),
        _ => None,
    });
    let Some(line) = line else {
        return false;
    };
    let spoke = play_voice(&line.samples, line.rate, None);
    if spoke {
        with(|shared| {
            shared.last_spoken = Some((dj.to_owned(), line.text.clone()));
            shared.ai_status = AiStatus::Idle;
        });
    }
    spoke
}

/// The instructions Claude writes a line by.
fn system_prompt(voice: &StationVoice) -> String {
    format!(
        "You are {persona}\n\n\
         You are on air right now on {station} {freq}. Write exactly what you say next, as one spoken \
         radio link introducing the song that is about to start.\n\
         Rules:\n\
         - One or two short sentences, at most 35 words. It is spoken over the song's intro.\n\
         - Name the song and the artist naturally, the way a real radio host would.\n\
         - Stay in character: your voice, your humour, your world.\n\
         - Only state facts you are sure of. If you don't know anything about the song, talk about the vibe instead.\n\
         - Plain spoken words only: no emojis, hashtags, stage directions, quotation marks or sound effects.\n\
         - Write numbers and the frequency the way you would say them out loud.\n\
         - Never mention being an AI, a model, or these rules.\n\
         - You may be told a few things about the listener. When one fits, use at most one, casually, like a \
         host who knows their regulars. Never read them out as a list or quote numbers you weren't given.",
        persona = voice.persona,
        station = voice.station,
        freq = voice.freq
    )
}

fn user_prompt(hour: u8, previous: Option<&Song>, next: &Song, notes: &[String]) -> String {
    let daypart = match hour {
        5..=10 => "morning",
        11..=16 => "afternoon",
        17..=20 => "evening",
        _ => "late at night",
    };
    let mut prompt = format!("It's {daypart}.\n");
    if !notes.is_empty() {
        prompt += "About the listener:\n";
        for note in notes {
            prompt += &format!("- {note}\n");
        }
    }
    if let Some(previous) = previous {
        prompt += &format!("The song that just played: \"{}\" by {}.\n", previous.title, previous.artist);
    }
    prompt += &format!("Coming up now: \"{}\" by {}", next.title, next.artist);
    if !next.album.is_empty() && next.album != next.title {
        prompt += &format!(", from the album \"{}\"", next.album);
    }
    if let Some(year) = &next.year {
        prompt += &format!(" ({year})");
    }
    prompt += ".\nWhat do you say?";
    prompt
}

/// What a host who knows the listener would know: what they have been
/// playing tonight, an artist on repeat, their week's favourite, whether
/// they have just come back after a while, and the weather outside.
pub fn listener_notes(
    plays: &[crate::api::models::PlayHistory],
    next_artist: &str,
    now: jiff::Timestamp,
    weather: Option<&crate::weather::Now>,
) -> Vec<String> {
    use std::collections::HashMap;
    let mut timed: Vec<(jiff::Timestamp, &str)> = plays
        .iter()
        .filter_map(|play| {
            let at = play.played_at.as_deref()?.parse::<jiff::Timestamp>().ok()?;
            let artist = play.track.artists.first().map(|artist| artist.name.as_str())?;
            Some((at, artist))
        })
        .filter(|(at, _)| *at <= now)
        .collect();
    timed.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    let ago = |at: jiff::Timestamp| (now.as_second() - at.as_second()) as f64 / 3600.0;
    let mut notes = Vec::new();

    // Tonight: the last six hours.
    let tonight: Vec<&str> = timed.iter().take_while(|(at, _)| ago(*at) < 6.0).map(|(_, artist)| *artist).collect();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for artist in &tonight {
        *counts.entry(artist).or_default() += 1;
    }
    let run = tonight.iter().take_while(|artist| **artist == next_artist).count();
    if run >= 1 && !next_artist.is_empty() {
        notes.push(format!(
            "The last {} played {} too, so this makes it {} in a row.",
            if run == 1 { "song".to_owned() } else { format!("{run} songs") },
            next_artist,
            run + 1
        ));
    } else if let Some((artist, count)) = counts.iter().max_by_key(|(_, count)| **count).filter(|(_, count)| **count >= 3) {
        notes.push(format!("They've played {artist} {count} times in the last few hours."));
    }
    if tonight.len() >= 15 {
        notes.push(format!("They've been listening for hours: {} songs so far this session.", tonight.len()));
    }

    // Back after a break: the newest play before this last hour is old.
    let recent = timed.iter().take_while(|(at, _)| ago(*at) < 1.0).count();
    if recent <= 2
        && let Some((before, _)) = timed.get(recent)
    {
        let hours = ago(*before);
        if hours >= 24.0 {
            let days = (hours / 24.0).round() as i64;
            notes.push(format!("They just came back after {} away. Welcome them back.", if days == 1 { "a day".to_owned() } else { format!("{days} days") }));
        } else if hours >= 10.0 {
            notes.push("They've just tuned in for the first time today. Welcome them back.".to_owned());
        }
    }

    // The week's favourite, from their Wrapped.
    let mut week: HashMap<&str, usize> = HashMap::new();
    for (_, artist) in timed.iter().take_while(|(at, _)| ago(*at) < 24.0 * 7.0) {
        *week.entry(artist).or_default() += 1;
    }
    if let Some((artist, count)) = week.iter().max_by_key(|(_, count)| **count).filter(|(_, count)| **count >= 8) {
        notes.push(format!("Their number one artist this week, in their Vice Wrapped, is {artist} ({count} plays)."));
    }

    if let Some(weather) = weather {
        notes.push(format!(
            "Outside in {} it's {} and {}.",
            weather.place,
            weather.temperature_text(),
            weather.sky.label().to_lowercase()
        ));
    }
    notes
}

/// Asks Claude for the line.
fn write_line(
    api_key: &str,
    voice: &StationVoice,
    hour: u8,
    previous: Option<&Song>,
    next: &Song,
    notes: &[String],
) -> Result<String, String> {
    let text = ask_claude(api_key, &system_prompt(voice), &user_prompt(hour, previous, next, notes), 150)?;
    let cleaned = clean_line(&text);
    if cleaned.is_empty() {
        return Err("Claude's line came back empty.".into());
    }
    Ok(cleaned)
}

/// Asks Claude, and returns its answer's text. Blocks: call it off the
/// interface's thread.
pub fn ask_claude(api_key: &str, system: &str, prompt: &str, max_tokens: u32) -> Result<String, String> {
    let body = serde_json::json!({
        "model": CLAUDE_MODEL,
        "max_tokens": max_tokens,
        "system": system,
        "messages": [{ "role": "user", "content": prompt }],
    });
    let response = http()
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .json(&body)
        .send()
        .map_err(|error| format!("Couldn't reach Claude: {error}"))?;
    let status = response.status();
    let reply: serde_json::Value = response.json().map_err(|error| format!("Claude's reply didn't read: {error}"))?;
    if !status.is_success() {
        let message = reply["error"]["message"].as_str().unwrap_or("unknown error");
        return Err(match status.as_u16() {
            401 => "Claude didn't accept the API key.".to_owned(),
            _ => format!("Claude answered {status}: {message}"),
        });
    }
    let text: String = reply["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|block| block["text"].as_str())
        .collect::<Vec<_>>()
        .join(" ");
    if text.trim().is_empty() {
        return Err("Claude's answer came back empty.".into());
    }
    Ok(text.trim().to_owned())
}

/// Has a station's DJ read `text` aloud, ducking the music, once the voice
/// engine is installed. Returns whether it could start.
pub fn say(cache: &Path, voice: &StationVoice, text: &str) -> bool {
    if engine_status(cache) != EngineStatus::Ready {
        return false;
    }
    let text: String = text.chars().filter(|c| !matches!(c, '*' | '#' | '_' | '`')).collect();
    let (dir, voice) = (engine_dir(cache), voice.clone());
    std::thread::Builder::new()
        .name("vicetune-dj-say".into())
        .spawn(move || match speak(&dir, &voice, &text) {
            Ok((samples, rate)) => {
                play_voice(&samples, rate, None);
                with(|shared| shared.last_spoken = Some((voice.dj.clone(), text)));
            }
            Err(error) => log::info!("DJ couldn't say it: {error}"),
        })
        .is_ok()
}

/// Keeps only what should be spoken: no quotes, asterisks or stage
/// directions, on one line, not too long.
fn clean_line(text: &str) -> String {
    let mut out = String::new();
    let (mut starred, mut bracketed) = (false, 0usize);
    for character in text.chars() {
        match character {
            '*' => starred = !starred,
            '[' | '(' => bracketed += 1,
            ']' | ')' => bracketed = bracketed.saturating_sub(1),
            '"' | '\u{201c}' | '\u{201d}' | '#' => {}
            _ if !starred && bracketed == 0 => out.push(character),
            _ => {}
        }
    }
    out.split_whitespace().take(60).collect::<Vec<_>>().join(" ").replace(" .", ".").replace(" ,", ",")
}

/// Speaks `text` in the DJ's voice with the voice program, returning mono
/// samples and their rate.
fn speak(dir: &Path, voice: &StationVoice, text: &str) -> Result<(Vec<f32>, u32), String> {
    let model = model_dir(dir);
    let out = std::env::temp_dir().join(format!("vicetune-dj-{}.wav", std::process::id()));
    let mut command = std::process::Command::new(program_path(dir));
    command
        .arg(format!("--kokoro-model={}", model.join("model.int8.onnx").display()))
        .arg(format!("--kokoro-voices={}", model.join("voices.bin").display()))
        .arg(format!("--kokoro-tokens={}", model.join("tokens.txt").display()))
        .arg(format!("--kokoro-data-dir={}", model.join("espeak-ng-data").display()))
        .arg(format!("--kokoro-lexicon={}", model.join("lexicon-us-en.txt").display()))
        .arg("--num-threads=2")
        .arg(format!("--sid={}", voice.sid))
        .arg(format!("--speed={}", voice.speed))
        .arg(format!("--output-filename={}", out.display()))
        .arg(text)
        .current_dir(dir.join("bin"))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    #[cfg(target_os = "linux")]
    command.env("LD_LIBRARY_PATH", dir.join("bin"));
    let output = command.output().map_err(|error| format!("The voice program didn't start: {error}"))?;
    if !output.status.success() {
        let tail: String = String::from_utf8_lossy(&output.stderr).lines().last().unwrap_or_default().to_owned();
        return Err(format!("The voice program failed: {tail}"));
    }
    let bytes = std::fs::read(&out).map_err(|error| format!("The voice program wrote nothing: {error}"))?;
    let _ = std::fs::remove_file(&out);
    crate::radio::read_wav_any(&bytes).ok_or_else(|| "The voice program's audio didn't read.".to_owned())
}

/// A quick test of the AI DJ, from the Radio DJ window: the DJ introduces
/// `song` right away.
pub fn test_ai(cache: &Path, api_key: &str, voice: &StationVoice, hour: u8, song: Song, notes: Vec<String>) {
    with(|shared| shared.ai_asked = None);
    prepare_ai_line(cache, api_key, voice, hour, None, song.clone(), notes);
    let dj = voice.dj.clone();
    let _ = std::thread::Builder::new().name("vicetune-ai-dj-test".into()).spawn(move || {
        for _ in 0..240 {
            std::thread::sleep(Duration::from_millis(250));
            if speak_ai_line(&song.uri, &dj) || matches!(ai_status(), AiStatus::Failed(_)) {
                return;
            }
        }
    });
}

// ------------------------------------------------------- the API key, sealed

fn key_file(state: &Path) -> PathBuf {
    state.join("anthropic-api-key")
}

/// Keeps the Anthropic API key, sealed to this Windows user.
pub fn save_key(state: &Path, key: &str) -> std::io::Result<()> {
    let sealed = crate::credentials::seal_local(key.trim().as_bytes(), b"vicetune-anthropic-key")
        .map_err(|_| std::io::Error::other("couldn't protect the key"))?;
    std::fs::create_dir_all(state)?;
    let file = key_file(state);
    std::fs::write(&file, sealed)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

pub fn load_key(state: &Path) -> Option<String> {
    let sealed = std::fs::read(key_file(state)).ok()?;
    let key = crate::credentials::open_local(&sealed, b"vicetune-anthropic-key").ok()?;
    String::from_utf8(key).ok().filter(|key| !key.is_empty())
}

pub fn forget_key(state: &Path) {
    let _ = std::fs::remove_file(key_file(state));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice() -> StationVoice {
        StationVoice {
            station: "VICE".into(),
            freq: "101.5".into(),
            dj: "Rico Vance".into(),
            voice: "am_michael".into(),
            sid: 16,
            speed: 1.0,
            persona: "Rico Vance, a smooth host.".into(),
            lines: vec![],
        }
    }

    #[test]
    fn the_host_knows_the_listener() {
        let play = |hours_ago: i64, artist: &str| {
            let mut play = crate::api::models::PlayHistory::default();
            let at = jiff::Timestamp::from_second(1_765_000_000 - hours_ago * 3600).unwrap();
            play.played_at = Some(at.to_string());
            let mut person = crate::api::models::ArtistRef::default();
            person.name = artist.into();
            play.track.artists = vec![person];
            play
        };
        let now = jiff::Timestamp::from_second(1_765_000_000).unwrap();
        let notes = listener_notes(&[play(0, "Kavinsky"), play(0, "Kavinsky"), play(72, "Daft Punk")], "Kavinsky", now, None);
        assert!(notes[0].contains("Kavinsky") && notes[0].contains("3 in a row"), "{notes:?}");
        let notes = listener_notes(&[play(50, "Daft Punk")], "Kavinsky", now, None);
        assert!(notes.iter().any(|note| note.contains("2 days away")), "{notes:?}");
    }

    #[test]
    fn the_prompt_names_the_song_and_the_station() {
        let song = Song {
            uri: "spotify:track:1".into(),
            title: "Nightcall".into(),
            artist: "Kavinsky".into(),
            album: "OutRun".into(),
            year: Some("2013".into()),
        };
        let prompt = user_prompt(23, None, &song, &["Back after 3 days away.".to_owned()]);
        assert!(prompt.contains("About the listener:\n- Back after 3 days away."));
        assert!(prompt.contains("late at night"));
        assert!(prompt.contains("\"Nightcall\" by Kavinsky, from the album \"OutRun\" (2013)"));
        let system = system_prompt(&voice());
        assert!(system.contains("Rico Vance") && system.contains("VICE 101.5"));
    }

    #[test]
    fn lines_are_cleaned_for_speaking() {
        assert_eq!(
            clean_line("\"Here's Nightcall *leans into the mic* by Kavinsky.\" (smiles)"),
            "Here's Nightcall by Kavinsky."
        );
        assert_eq!(clean_line("  Up next:\n#Neon  vibes "), "Up next: Neon vibes");
    }

    #[test]
    fn picks_avoid_recent_lines() {
        let dir = std::env::temp_dir().join(format!("vicetune-dj-pick-{}", std::process::id()));
        let mut voice = voice();
        for n in 0..3 {
            let file = format!("VICE/banter-0{n}.mp3");
            std::fs::create_dir_all(pack_dir(&dir).join("VICE")).unwrap();
            std::fs::write(pack_dir(&dir).join(&file), b"x").unwrap();
            voice.lines.push(Line { category: "banter".into(), file, text: format!("line {n}") });
        }
        let recent: VecDeque<String> = ["VICE/banter-00.mp3".to_owned(), "VICE/banter-01.mp3".to_owned()].into();
        // A roll of 6 to 12 picks banter.
        let line = pick(&voice, &dir, Moment::BetweenSongs, 12, &recent, 7).unwrap();
        assert_eq!(line.file, "VICE/banter-02.mp3");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Downloads the voice program and voices (about 155 MB) and speaks a
    /// line: `cargo test --lib dj::tests::the_voice_program_speaks -- --ignored`.
    #[test]
    #[ignore]
    fn the_voice_program_speaks() {
        let cache = std::env::temp_dir().join("vicetune-dj-engine-test");
        if engine_status(&cache) != EngineStatus::Ready {
            install_engine(&cache);
            loop {
                std::thread::sleep(Duration::from_secs(2));
                match with(|shared| shared.engine.clone()) {
                    EngineStatus::Ready => break,
                    EngineStatus::Failed(error) => panic!("{error}"),
                    _ => {}
                }
            }
        }
        let started = std::time::Instant::now();
        let (samples, rate) = speak(&engine_dir(&cache), &voice(), "That was Kavinsky. Up next, Midnight City.").unwrap();
        eprintln!("spoke {:.1} s of audio in {:.1} s", samples.len() as f32 / rate as f32, started.elapsed().as_secs_f32());
        assert_eq!(rate, 24_000);
        assert!(samples.len() > rate as usize);
    }

    #[test]
    fn an_mp3_decodes() {
        // Rendered with tools/voices; skipped until the pack is in the repo.
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("voices/VICE/ident-01.mp3");
        if let Ok(bytes) = std::fs::read(path) {
            let (samples, rate) = decode_mp3(bytes).unwrap();
            assert_eq!(rate, 24_000);
            assert!(samples.len() > 24_000);
        }
    }
}
