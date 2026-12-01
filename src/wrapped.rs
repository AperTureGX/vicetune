//! Vice Wrapped: the last seven days of listening here, any time. Counted
//! from ViceTune's own play history, so it covers what played on this
//! computer.

use std::collections::HashMap;

use crate::api::models::PlayHistory;

/// The week, summed up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recap {
    pub plays: usize,
    pub minutes: u64,
    /// Song, artist, plays, cover.
    pub top_tracks: Vec<(String, String, usize, Option<String>)>,
    /// Artist, plays.
    pub top_artists: Vec<(String, usize)>,
    pub different_artists: usize,
    /// The day with the most listening, by name, and the hour of day most
    /// played at (local time).
    pub best_day: Option<String>,
    pub peak_hour: Option<u8>,
    /// Days in a row, up to today, with something played.
    pub streak: u32,
}

impl Recap {
    /// A title for the week: what the listening looked like.
    pub fn rank(&self) -> &'static str {
        match self.minutes {
            0 => "STANDING BY",
            1..=59 => "STREET LEVEL",
            60..=299 => "NEON REGULAR",
            300..=899 => "NIGHT CRUISER",
            900..=1799 => "VICE LEGEND",
            _ => "KING OF THE CITY",
        }
    }
}

/// Sums up the plays from the seven days up to `now`.
pub fn recap(plays: &[PlayHistory], now: jiff::Timestamp, zone: &jiff::tz::TimeZone) -> Recap {
    let since = now - jiff::SignedDuration::from_hours(24 * 7);
    let mut week: Vec<(&PlayHistory, jiff::Zoned)> = plays
        .iter()
        .filter_map(|play| {
            let at: jiff::Timestamp = play.played_at.as_deref()?.parse().ok()?;
            (at > since && at <= now).then(|| (play, at.to_zoned(zone.clone())))
        })
        .collect();
    week.sort_by(|a, b| b.1.cmp(&a.1));
    let mut recap = Recap { plays: week.len(), ..Recap::default() };
    if week.is_empty() {
        return recap;
    }
    let mut tracks: HashMap<&str, (String, String, usize, Option<String>)> = HashMap::new();
    let mut artists: HashMap<&str, usize> = HashMap::new();
    let mut days: HashMap<jiff::civil::Date, u64> = HashMap::new();
    let mut hours = [0u32; 24];
    let mut milliseconds = 0u64;
    for (play, at) in &week {
        let track = &play.track;
        milliseconds += u64::from(track.duration_ms);
        let artist = track.artists.first().map(|artist| artist.name.clone()).unwrap_or_default();
        let entry = tracks.entry(track.uri.as_str()).or_insert_with(|| {
            let art = track
                .album
                .as_ref()
                .and_then(|album| album.images.first())
                .map(|image| image.url.clone())
                .filter(|url| !url.is_empty());
            (track.name.clone(), artist, 0, art)
        });
        entry.2 += 1;
        for artist in &track.artists {
            if !artist.name.is_empty() {
                *artists.entry(artist.name.as_str()).or_default() += 1;
            }
        }
        *days.entry(at.date()).or_default() += u64::from(track.duration_ms);
        hours[at.hour() as usize] += 1;
    }
    recap.minutes = milliseconds / 60_000;
    let mut top_tracks: Vec<_> = tracks.into_values().collect();
    // Most played, then by name so the order is stable.
    top_tracks.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    top_tracks.truncate(5);
    recap.top_tracks = top_tracks;
    recap.different_artists = artists.len();
    let mut top_artists: Vec<(String, usize)> =
        artists.into_iter().map(|(name, count)| (name.to_owned(), count)).collect();
    top_artists.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_artists.truncate(5);
    recap.top_artists = top_artists;
    recap.best_day = days
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(date, _)| date.strftime("%A").to_string());
    recap.peak_hour = hours
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(&a.0)))
        .map(|(hour, _)| hour as u8);
    let today = now.to_zoned(zone.clone()).date();
    let mut day = today;
    while days.contains_key(&day) && recap.streak < 7 {
        recap.streak += 1;
        match day.yesterday() {
            Ok(yesterday) => day = yesterday,
            Err(_) => break,
        }
    }
    recap
}

/// "9 pm", "12 am".
pub fn hour_label(hour: u8) -> String {
    let twelve = if hour % 12 == 0 { 12 } else { hour % 12 };
    format!("{twelve} {}", if hour < 12 { "am" } else { "pm" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::{ArtistRef, Track};

    fn play(name: &str, artist: &str, at: &str) -> PlayHistory {
        PlayHistory {
            track: Track {
                name: name.into(),
                uri: format!("spotify:track:{name}"),
                duration_ms: 180_000,
                artists: vec![ArtistRef { name: artist.into(), ..ArtistRef::default() }],
                ..Track::default()
            },
            played_at: Some(at.into()),
            context: None,
        }
    }

    #[test]
    fn the_week_is_counted_and_ranked() {
        let plays = vec![
            play("A", "One", "2026-12-01T21:00:00Z"),
            play("A", "One", "2026-11-30T21:10:00Z"),
            play("B", "Two", "2026-11-30T09:00:00Z"),
            play("C", "One", "2026-11-29T21:00:00Z"),
            // Older than a week: left out.
            play("Z", "Old", "2026-11-01T10:00:00Z"),
        ];
        let now: jiff::Timestamp = "2026-12-01T22:00:00Z".parse().unwrap();
        let recap = recap(&plays, now, &jiff::tz::TimeZone::UTC);
        assert_eq!(recap.plays, 4);
        assert_eq!(recap.minutes, 12);
        assert_eq!(recap.top_tracks[0].0, "A");
        assert_eq!(recap.top_tracks[0].2, 2);
        assert_eq!(recap.top_artists[0], ("One".to_owned(), 3));
        assert_eq!(recap.different_artists, 2);
        assert_eq!(recap.peak_hour, Some(21));
        assert_eq!(recap.streak, 3);
        assert_eq!(recap.best_day.as_deref(), Some("Monday"));
        assert_eq!(recap.rank(), "STREET LEVEL");
    }

    #[test]
    fn an_empty_week() {
        let recap = recap(&[], jiff::Timestamp::now(), &jiff::tz::TimeZone::UTC);
        assert_eq!(recap.plays, 0);
        assert_eq!(recap.rank(), "STANDING BY");
    }

    #[test]
    fn hours_read_naturally() {
        assert_eq!(hour_label(0), "12 am");
        assert_eq!(hour_label(13), "1 pm");
        assert_eq!(hour_label(12), "12 pm");
    }
}
