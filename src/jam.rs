//! Spotify Jams: listening together. ViceTune starts, joins, leaves and
//! ends Jams through the same Spotify service the Spotify apps use, so a
//! Jam started here is an ordinary Spotify Jam. Friends join from their
//! Spotify app with the invite link or the QR code, add songs to the queue
//! and control playback, and the music plays here; ViceTune can also join
//! a Jam someone started in Spotify.
//!
//! Spotify has no public API for Jams; this is the one its own clients
//! call. It needs Spotify Premium to start a Jam.

use librespot_core::session::Session;
use reqwest::Method;
use serde_json::Value;

/// Someone in the Jam.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Member {
    pub username: String,
    pub name: String,
    pub image: Option<String>,
    pub host: bool,
}

/// A Jam as Spotify describes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Jam {
    pub id: String,
    /// What the invite link and QR code carry.
    pub token: String,
    /// Whether this account started it (and can end it).
    pub host: bool,
    pub members: Vec<Member>,
}

impl Jam {
    /// The link friends open to join, as the Spotify apps share it.
    pub fn invite_link(&self) -> String {
        invite_link(&self.token)
    }

    pub fn host_name(&self) -> Option<&str> {
        self.members.iter().find(|member| member.host).map(|member| member.name.as_str())
    }
}

pub fn invite_link(token: &str) -> String {
    format!("https://open.spotify.com/socialsession/{token}")
}

/// What ViceTune asks of Spotify.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// The Jam this account is in, if any.
    Current,
    /// Start a Jam here, or return the one already going.
    Start,
    /// Join the Jam behind an invite.
    Join(String),
    /// Who is in the Jam now.
    Refresh(String),
    /// Leave someone else's Jam.
    Leave(String),
    /// End the Jam for everyone (only the host).
    End(String),
}

/// The Jam token in an invite: `open.spotify.com/socialsession/TOKEN`
/// (with or without `https://`, a locale or `?si=`), or
/// `spotify:socialsession:TOKEN`.
pub fn token_from_link(text: &str) -> Option<String> {
    let text = text.trim();
    let rest = if let Some(rest) = text.strip_prefix("spotify:socialsession:") {
        rest
    } else {
        let without_scheme = text
            .strip_prefix("https://")
            .or_else(|| text.strip_prefix("http://"))
            .unwrap_or(text);
        let path = without_scheme.strip_prefix("open.spotify.com/")?;
        let path = match path.split_once('/') {
            Some((first, rest)) if first.starts_with("intl-") => rest,
            _ => path,
        };
        path.strip_prefix("socialsession/")?
    };
    let token: String = rest
        .split(['?', '#', '/'])
        .next()
        .unwrap_or_default()
        .to_owned();
    (!token.is_empty() && token.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).then_some(token)
}

/// Asks Spotify. `device` is this player's Spotify Connect id, where the
/// Jam plays. Returns the Jam after the request, or `None` when there is
/// none (after leaving or ending, or when not in one).
pub async fn request(session: &Session, http: &reqwest::Client, device: &str, request: &Request) -> anyhow::Result<Option<Jam>> {
    let device = ("local_device_id", device.to_owned());
    let (method, path, query): (Method, String, Vec<(&str, String)>) = match request {
        Request::Current => (Method::GET, "v2/sessions/current".into(), vec![device]),
        Request::Start => (
            Method::GET,
            "v2/sessions/current_or_new".into(),
            vec![device, ("type", "REMOTE".into())],
        ),
        Request::Join(token) => (
            Method::POST,
            format!("v2/sessions/join/{token}"),
            vec![
                ("join_type", "deeplinking".into()),
                device,
                ("playback_control", "listen_and_control".into()),
            ],
        ),
        Request::Refresh(token) => (Method::GET, format!("v2/sessions/info/{token}"), vec![]),
        Request::Leave(id) => (Method::POST, format!("v3/sessions/{id}/leave"), vec![device]),
        Request::End(id) => (Method::DELETE, format!("v3/sessions/{id}"), vec![device]),
    };
    let body = call(session, http, method, &path, &query).await?;
    if matches!(request, Request::Leave(_) | Request::End(_)) {
        return Ok(None);
    }
    Ok(body.as_ref().and_then(|body| parse(body, &session.username())))
}

async fn call(
    session: &Session,
    http: &reqwest::Client,
    method: Method,
    path: &str,
    query: &[(&str, String)],
) -> anyhow::Result<Option<Value>> {
    let base = session.spclient().base_url().await?;
    let login = session.login5().auth_token().await?;
    let client_token = session.spclient().client_token().await?;
    let response = http
        .request(method, format!("{base}/social-connect/{path}"))
        .query(query)
        .bearer_auth(&login.access_token)
        .header("client-token", client_token)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .map_err(reqwest::Error::without_url)?;
    let status = response.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        anyhow::bail!("{}", failure(status.as_u16(), &text));
    }
    if text.trim().is_empty() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_str(&text)?))
}

/// What to tell someone when Spotify says no.
fn failure(status: u16, body: &str) -> String {
    let reason = serde_json::from_str::<Value>(body).ok().and_then(|body| {
        body["error_type"]
            .as_str()
            .or_else(|| body["message"].as_str())
            .map(str::to_owned)
    });
    match (status, reason.as_deref()) {
        (_, Some(reason)) if reason.contains("PREMIUM") || reason.contains("premium") => {
            "Starting a Jam needs Spotify Premium.".to_owned()
        }
        (_, Some(reason)) if reason.contains("SESSION_NOT_FOUND") || reason.contains("NOT_FOUND") => {
            "That Jam has ended.".to_owned()
        }
        (_, Some(reason)) if reason.contains("FULL") => "That Jam is full.".to_owned(),
        (401 | 403, _) => "Spotify didn't allow the Jam. Jams need Spotify Premium, and Jams may not be available in your country.".to_owned(),
        (_, Some(reason)) => format!("Spotify said no to the Jam ({reason})."),
        _ => format!("Spotify couldn't start the Jam (HTTP {status}). Try again in a moment."),
    }
}

/// A Jam from Spotify's answer. `me` is this account's username.
fn parse(body: &Value, me: &str) -> Option<Jam> {
    let id = body["session_id"].as_str()?.to_owned();
    let token = body["join_session_token"].as_str().unwrap_or_default().to_owned();
    let owner = body["session_owner_id"].as_str().unwrap_or_default();
    let host = body["is_session_owner"].as_bool().unwrap_or(!owner.is_empty() && owner == me);
    let members = body["session_members"]
        .as_array()
        .map(|members| {
            members
                .iter()
                .filter_map(|member| {
                    let username = member["username"].as_str().or_else(|| member["id"].as_str())?.to_owned();
                    let name = member["display_name"].as_str().filter(|name| !name.is_empty()).unwrap_or(&username).to_owned();
                    let image = member["image_url"]
                        .as_str()
                        .or_else(|| member["large_image_url"].as_str())
                        .filter(|url| !url.is_empty())
                        .map(str::to_owned);
                    let host = !owner.is_empty() && username == owner;
                    Some(Member { username, name, image, host })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Jam { id, token, host, members })
}

/// The invite as a QR code: whether each module is dark, row by row, and
/// the width. A phone camera opens the link in Spotify.
pub fn qr(link: &str) -> Option<(Vec<bool>, usize)> {
    let code = qrcode::QrCode::new(link.as_bytes()).ok()?;
    let width = code.width();
    Some((code.to_colors().into_iter().map(|colour| colour == qrcode::Color::Dark).collect(), width))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invite_links_in_every_form() {
        for link in [
            "https://open.spotify.com/socialsession/AbC123_x-Y",
            "open.spotify.com/socialsession/AbC123_x-Y?si=abc",
            "https://open.spotify.com/intl-de/socialsession/AbC123_x-Y",
            "spotify:socialsession:AbC123_x-Y",
        ] {
            assert_eq!(token_from_link(link).as_deref(), Some("AbC123_x-Y"), "{link}");
        }
        assert_eq!(token_from_link("https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC"), None);
        assert_eq!(token_from_link("https://open.spotify.com.evil/socialsession/x"), None);
        assert_eq!(token_from_link("https://open.spotify.com/socialsession/"), None);
        assert_eq!(
            invite_link("AbC123"),
            "https://open.spotify.com/socialsession/AbC123"
        );
    }

    #[test]
    fn an_invite_opened_as_a_link_becomes_a_jam_uri() {
        assert_eq!(
            crate::link::parse("https://open.spotify.com/socialsession/AbC123?si=x").as_deref(),
            Some("spotify:socialsession:AbC123")
        );
    }

    #[test]
    fn reads_spotifys_answer() {
        let body = serde_json::json!({
            "session_id": "s1",
            "join_session_token": "tok",
            "session_owner_id": "me",
            "is_session_owner": true,
            "session_members": [
                {"username": "me", "display_name": "Me", "image_url": "https://i.scdn.co/image/x"},
                {"username": "friend", "display_name": ""}
            ]
        });
        let jam = parse(&body, "me").unwrap();
        assert!(jam.host);
        assert_eq!(jam.token, "tok");
        assert_eq!(jam.members.len(), 2);
        assert!(jam.members[0].host);
        assert_eq!(jam.members[1].name, "friend");
        assert_eq!(jam.host_name(), Some("Me"));
        assert_eq!(jam.invite_link(), "https://open.spotify.com/socialsession/tok");
    }

    #[test]
    fn explains_refusals() {
        assert!(failure(403, r#"{"error_type":"USER_NOT_PREMIUM"}"#).contains("Premium"));
        assert!(failure(400, r#"{"error_type":"SESSION_NOT_FOUND"}"#).contains("ended"));
        assert!(failure(500, "").contains("HTTP 500"));
    }

    #[test]
    fn the_qr_code_is_square() {
        let (modules, width) = qr("https://open.spotify.com/socialsession/abc").unwrap();
        assert_eq!(modules.len(), width * width);
    }
}
