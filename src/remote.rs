//! The phone remote: a small web page served on the local network, opened
//! by scanning a QR code. It shows the song and has big buttons, so a phone
//! can drive ViceTune on a car PC or across the room. No app to install.
//!
//! Only phones with the link can use it: every address carries a random
//! key, kept in Settings so the code stays the same between runs, and
//! replaced when the listener asks. The server listens only while the
//! remote is turned on.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// The ports tried, in order.
const PORTS: std::ops::Range<u16> = 47_800..47_820;

/// What a phone asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    TogglePlay,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
    Like,
    Shuffle,
    Station(u8),
}

impl Command {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "play" => Self::TogglePlay,
            "next" => Self::Next,
            "prev" => Self::Previous,
            "volup" => Self::VolumeUp,
            "voldown" => Self::VolumeDown,
            "like" => Self::Like,
            "shuffle" => Self::Shuffle,
            station if station.starts_with("station") => {
                let n: u8 = station["station".len()..].parse().ok()?;
                (1..=6).contains(&n).then_some(Self::Station(n))?
            }
            _ => return None,
        })
    }
}

/// The running server.
pub struct Remote {
    pub url: String,
    pub qr: Vec<bool>,
    pub qr_width: usize,
    state: Arc<Mutex<String>>,
    commands: Receiver<Command>,
    stop: Arc<AtomicBool>,
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Remote {
    /// Starts listening on the local network. `wake` repaints the app when a
    /// command comes in.
    pub fn start(token: &str, wake: impl Fn() + Send + Sync + 'static) -> std::io::Result<Self> {
        let (listener, port) = PORTS
            .clone()
            .find_map(|port| TcpListener::bind(("0.0.0.0", port)).ok().map(|listener| (listener, port)))
            .ok_or_else(|| std::io::Error::other("no free port for the phone remote"))?;
        listener.set_nonblocking(true)?;
        let address = local_address().map_or_else(|| "localhost".to_owned(), |ip| ip.to_string());
        let url = format!("http://{address}:{port}/{token}/");
        let code = qrcode::QrCode::new(url.as_bytes()).map_err(|error| std::io::Error::other(error.to_string()))?;
        let qr_width = code.width();
        let qr = code.to_colors().into_iter().map(|color| color == qrcode::Color::Dark).collect();
        let state = Arc::new(Mutex::new("{}".to_owned()));
        let (sender, commands) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(wake);
        {
            let (state, stop, token) = (Arc::clone(&state), Arc::clone(&stop), token.to_owned());
            std::thread::Builder::new()
                .name("vicetune-remote".into())
                .spawn(move || serve(listener, &token, &state, &sender, &stop, &wake))?;
        }
        Ok(Self { url, qr, qr_width, state, commands, stop })
    }

    /// What the page shows, as JSON.
    pub fn publish(&self, state: String) {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner) = state;
    }

    /// Commands phones sent since the last call.
    pub fn commands(&self) -> Vec<Command> {
        self.commands.try_iter().collect()
    }
}

/// A new random key for the remote's address.
pub fn new_token() -> String {
    use rand::Rng;
    let alphabet = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut random = rand::rng();
    (0..12).map(|_| alphabet[random.random_range(0..alphabet.len())] as char).collect()
}

/// This computer's address on the local network: the one the system would
/// use to reach the internet. Nothing is sent; connecting a UDP socket only
/// picks the route.
fn local_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then_some(ip)
}

fn serve(
    listener: TcpListener,
    token: &str,
    state: &Mutex<String>,
    sender: &Sender<Command>,
    stop: &AtomicBool,
    wake: &Arc<dyn Fn() + Send + Sync>,
) {
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                if let Err(error) = answer(stream, token, state, sender, wake) {
                    log::debug!("phone remote request failed: {error}");
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(60));
            }
            Err(error) => {
                log::debug!("phone remote accept failed: {error}");
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }
}

fn answer(
    stream: TcpStream,
    token: &str,
    state: &Mutex<String>,
    sender: &Sender<Command>,
    wake: &Arc<dyn Fn() + Send + Sync>,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream);
    let mut request = String::new();
    reader.read_line(&mut request)?;
    // Headers, then any body, which is not used.
    let mut length = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = value.trim().parse().unwrap_or(0).min(4096);
        }
    }
    if length > 0 {
        let mut body = vec![0; length];
        reader.read_exact(&mut body)?;
    }
    let mut stream = reader.into_inner();
    let mut parts = request.split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let route = route(path, token);
    let (status, kind, body): (&str, &str, Vec<u8>) = match (method, route) {
        ("GET", Some("")) => ("200 OK", "text/html; charset=utf-8", PAGE.as_bytes().to_vec()),
        ("GET", Some("state")) => (
            "200 OK",
            "application/json",
            state.lock().unwrap_or_else(PoisonError::into_inner).clone().into_bytes(),
        ),
        ("POST", Some(command)) if command.starts_with("cmd/") => match Command::parse(&command[4..]) {
            Some(command) => {
                let _ = sender.send(command);
                wake();
                ("204 No Content", "text/plain", Vec::new())
            }
            None => ("404 Not Found", "text/plain", b"unknown command".to_vec()),
        },
        _ => ("404 Not Found", "text/plain", b"not found".to_vec()),
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)?;
    stream.flush()
}

/// The part of `path` after the key, or none when the key is wrong.
fn route<'a>(path: &'a str, token: &str) -> Option<&'a str> {
    let rest = path.strip_prefix('/')?.strip_prefix(token)?;
    let rest = match rest.strip_prefix('/') {
        Some(rest) => rest,
        None if rest.is_empty() => "",
        None => return None,
    };
    Some(rest.split('?').next().unwrap_or(""))
}

/// The remote's page: the song, big buttons, the six stations.
const PAGE: &str = include_str!("../assets/remote.html");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_key_opens_the_remote() {
        assert_eq!(route("/abc/", "abc"), Some(""));
        assert_eq!(route("/abc", "abc"), Some(""));
        assert_eq!(route("/abc/state", "abc"), Some("state"));
        assert_eq!(route("/abc/cmd/next?x=1", "abc"), Some("cmd/next"));
        assert_eq!(route("/abd/state", "abc"), None);
        assert_eq!(route("/abcd/state", "abc"), None);
        assert_eq!(route("/", "abc"), None);
    }

    #[test]
    fn commands_parse() {
        assert_eq!(Command::parse("next"), Some(Command::Next));
        assert_eq!(Command::parse("station3"), Some(Command::Station(3)));
        assert_eq!(Command::parse("station9"), None);
        assert_eq!(Command::parse("rm"), None);
        assert_eq!(new_token().len(), 12);
    }

    #[test]
    fn a_phone_reaches_the_page_and_sends_a_command() {
        let token = new_token();
        let remote = Remote::start(&token, || {}).unwrap();
        remote.publish(r#"{"title":"Song"}"#.into());
        let port = remote.url.rsplit(':').next().unwrap().split('/').next().unwrap().to_owned();
        let ask = |request: String| {
            let mut stream = TcpStream::connect(("127.0.0.1", port.parse::<u16>().unwrap())).unwrap();
            stream.write_all(request.as_bytes()).unwrap();
            let mut reply = String::new();
            stream.read_to_string(&mut reply).unwrap();
            reply
        };
        assert!(ask(format!("GET /{token}/ HTTP/1.1\r\n\r\n")).contains("ViceTune"));
        assert!(ask(format!("GET /{token}/state HTTP/1.1\r\n\r\n")).ends_with(r#"{"title":"Song"}"#));
        assert!(ask("GET /wrong/state HTTP/1.1\r\n\r\n".into()).starts_with("HTTP/1.1 404"));
        assert!(ask(format!("POST /{token}/cmd/next HTTP/1.1\r\nContent-Length: 0\r\n\r\n")).starts_with("HTTP/1.1 204"));
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(remote.commands(), vec![Command::Next]);
    }
}
