//! "Listening to … on ViceTune" on the Discord profile, through the
//! Discord app's local IPC socket (Rich Presence). Nothing leaves this
//! computer except to the Discord app already running on it; when Discord
//! is closed the status simply waits and connects once it opens.

use std::io::{Read, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The ViceTune application on Discord's developer portal.
pub const CLIENT_ID: &str = "1577018633153151086";

/// What is showing: a song, or nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Presence {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art_url: Option<String>,
    /// When the song started and will end, in Unix milliseconds; none while
    /// it is paused.
    pub span_ms: Option<(u64, u64)>,
}

/// The app's side: hands the background thread what to show.
pub struct Discord {
    sender: Sender<Option<Presence>>,
    last: Option<Option<Presence>>,
}

impl Discord {
    pub fn start() -> Self {
        let (sender, receiver) = mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("vicetune-discord".into())
            .spawn(move || run(receiver));
        Self { sender, last: None }
    }

    /// Shows `presence`, or clears the status for `None`. Unchanged ones and
    /// small clock drifts send nothing.
    pub fn show(&mut self, presence: Option<Presence>) {
        if let Some(last) = &self.last {
            if same(last.as_ref(), presence.as_ref()) {
                return;
            }
        }
        self.last = Some(presence.clone());
        let _ = self.sender.send(presence);
    }
}

/// Whether two statuses look the same on a profile: the same song, and
/// times within two seconds of each other.
fn same(a: Option<&Presence>, b: Option<&Presence>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.title == b.title
                && a.artist == b.artist
                && a.album == b.album
                && a.art_url == b.art_url
                && match (a.span_ms, b.span_ms) {
                    (None, None) => true,
                    (Some((a, _)), Some((b, _))) => a.abs_diff(b) < 2000,
                    _ => false,
                }
        }
        _ => false,
    }
}

pub fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

// ------------------------------------------------------------------ thread

fn run(receiver: Receiver<Option<Presence>>) {
    let mut wanted: Option<Presence> = None;
    let mut connection: Option<Connection> = None;
    let mut retry_at = Instant::now();
    let mut dirty = false;
    loop {
        match receiver.recv_timeout(Duration::from_secs(5)) {
            Ok(presence) => {
                wanted = presence;
                // Take only the newest of a burst.
                while let Ok(presence) = receiver.try_recv() {
                    wanted = presence;
                }
                dirty = true;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                if let Some(mut connection) = connection.take() {
                    let _ = connection.set_activity(None);
                }
                return;
            }
        }
        if connection.is_none() && (dirty || wanted.is_some()) && Instant::now() >= retry_at {
            connection = Connection::open().ok();
            if connection.is_none() {
                retry_at = Instant::now() + Duration::from_secs(15);
                continue;
            }
            dirty = true;
        }
        if dirty {
            if let Some(open) = &mut connection {
                if open.set_activity(wanted.as_ref()).is_err() {
                    connection = None;
                    retry_at = Instant::now() + Duration::from_secs(5);
                    continue;
                }
            }
            dirty = connection.is_none();
        }
    }
}

#[cfg(windows)]
type Pipe = std::fs::File;
#[cfg(unix)]
type Pipe = std::os::unix::net::UnixStream;

struct Connection {
    pipe: Pipe,
    nonce: u64,
}

impl Connection {
    fn open() -> std::io::Result<Self> {
        let mut last = std::io::Error::new(std::io::ErrorKind::NotFound, "Discord is not running");
        for path in candidates() {
            match connect(&path) {
                Ok(pipe) => {
                    let mut connection = Self { pipe, nonce: 0 };
                    connection.send(0, &serde_json::json!({ "v": 1, "client_id": CLIENT_ID }))?;
                    let (op, _) = connection.receive()?;
                    if op != 1 {
                        return Err(std::io::Error::other("Discord refused the handshake"));
                    }
                    return Ok(connection);
                }
                Err(error) => last = error,
            }
        }
        Err(last)
    }

    fn set_activity(&mut self, presence: Option<&Presence>) -> std::io::Result<()> {
        self.nonce += 1;
        let payload = serde_json::json!({
            "cmd": "SET_ACTIVITY",
            "args": { "pid": std::process::id(), "activity": presence.map(activity) },
            "nonce": format!("vicetune-{}", self.nonce),
        });
        self.send(1, &payload)?;
        // Discord answers each command; reading keeps the pipe from filling.
        let (op, _) = self.receive()?;
        if op == 2 {
            return Err(std::io::Error::other("Discord closed the connection"));
        }
        Ok(())
    }

    fn send(&mut self, op: u32, payload: &serde_json::Value) -> std::io::Result<()> {
        let body = serde_json::to_vec(payload)?;
        let mut frame = Vec::with_capacity(8 + body.len());
        frame.extend_from_slice(&op.to_le_bytes());
        frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
        frame.extend_from_slice(&body);
        self.pipe.write_all(&frame)?;
        self.pipe.flush()
    }

    fn receive(&mut self) -> std::io::Result<(u32, Vec<u8>)> {
        let mut header = [0u8; 8];
        self.pipe.read_exact(&mut header)?;
        let op = u32::from_le_bytes(header[..4].try_into().unwrap());
        let len = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
        if len > 1 << 20 {
            return Err(std::io::Error::other("oversized Discord reply"));
        }
        let mut body = vec![0; len];
        self.pipe.read_exact(&mut body)?;
        Ok((op, body))
    }
}

/// The Rich Presence activity for a song: "Listening to ViceTune", the
/// song and artist, the cover, and a bar counting down while it plays.
fn activity(presence: &Presence) -> serde_json::Value {
    let clip = |text: &str| -> String {
        let text = if text.chars().count() < 2 { format!("{text}  ") } else { text.to_owned() };
        text.chars().take(128).collect()
    };
    let mut activity = serde_json::json!({
        "type": 2,
        "details": clip(&presence.title),
        "state": clip(&format!("by {}", presence.artist)),
        "assets": {
            "large_text": clip(if presence.album.is_empty() { "ViceTune" } else { &presence.album }),
            "small_text": "ViceTune",
        },
    });
    if let Some(url) = presence.art_url.as_deref().filter(|url| url.starts_with("https://")) {
        activity["assets"]["large_image"] = url.into();
    }
    if let Some((start, end)) = presence.span_ms {
        activity["timestamps"] = serde_json::json!({ "start": start, "end": end });
    }
    activity
}

#[cfg(windows)]
fn candidates() -> Vec<std::path::PathBuf> {
    (0..10)
        .map(|index| std::path::PathBuf::from(format!(r"\\?\pipe\discord-ipc-{index}")))
        .collect()
}

#[cfg(unix)]
fn candidates() -> Vec<std::path::PathBuf> {
    let mut roots = Vec::new();
    for variable in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
        if let Some(value) = std::env::var_os(variable) {
            roots.push(std::path::PathBuf::from(value));
        }
    }
    roots.push("/tmp".into());
    let mut paths = Vec::new();
    for root in roots {
        // Flatpak and Snap builds of Discord keep the socket a level down.
        for sub in ["", "app/com.discordapp.Discord", "snap.discord", ".flatpak/dev.vencord.Vesktop/xdg-run"] {
            for index in 0..10 {
                paths.push(root.join(sub).join(format!("discord-ipc-{index}")));
            }
        }
    }
    paths
}

#[cfg(windows)]
fn connect(path: &std::path::Path) -> std::io::Result<Pipe> {
    std::fs::OpenOptions::new().read(true).write(true).open(path)
}

#[cfg(unix)]
fn connect(path: &std::path::Path) -> std::io::Result<Pipe> {
    let stream = std::os::unix::net::UnixStream::connect(path)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(start: u64) -> Presence {
        Presence {
            title: "Song".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            art_url: Some("https://i.scdn.co/image/x".into()),
            span_ms: Some((start, start + 180_000)),
        }
    }

    #[test]
    fn small_drifts_send_nothing_but_seeks_do() {
        assert!(same(Some(&song(10_000)), Some(&song(11_000))));
        assert!(!same(Some(&song(10_000)), Some(&song(40_000))));
        assert!(!same(Some(&song(10_000)), None));
    }

    #[test]
    fn the_activity_is_listening_with_cover_and_times() {
        let activity = activity(&song(1000));
        assert_eq!(activity["type"], 2);
        assert_eq!(activity["details"], "Song");
        assert_eq!(activity["state"], "by Artist");
        assert_eq!(activity["assets"]["large_image"], "https://i.scdn.co/image/x");
        assert_eq!(activity["timestamps"]["end"], 181_000);
    }

    #[test]
    fn a_frame_is_op_length_then_json() {
        #[cfg(unix)]
        {
            let (a, mut b) = std::os::unix::net::UnixStream::pair().unwrap();
            let mut connection = Connection { pipe: a, nonce: 0 };
            connection.send(1, &serde_json::json!({"x": 1})).unwrap();
            let mut header = [0u8; 8];
            b.read_exact(&mut header).unwrap();
            assert_eq!(u32::from_le_bytes(header[..4].try_into().unwrap()), 1);
            let len = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
            let mut body = vec![0; len];
            b.read_exact(&mut body).unwrap();
            assert_eq!(body, br#"{"x":1}"#);
        }
    }
}
