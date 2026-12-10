//! Smart playlists and Rediscover: songs picked by rules from your Liked
//! Songs, using what ViceTune knows that Spotify doesn't show — each
//! song's tempo (measured while it plays here) and when you last played it.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::api::models::{PlayHistory, SavedTrack};

/// A rule for picking songs from your Liked Songs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SmartPlaylist {
    pub name: String,
    /// Tempo limits, in beats per minute. Only songs whose tempo ViceTune
    /// has measured can match a limit.
    pub min_bpm: Option<f32>,
    pub max_bpm: Option<f32>,
    /// Not played for at least this many days.
    pub unplayed_days: Option<u32>,
    /// Liked within this many days.
    pub liked_within_days: Option<u32>,
    /// Liked more than this many days ago.
    pub liked_before_days: Option<u32>,
    /// Part of an artist's name.
    pub artist: String,
    /// At most this many songs.
    pub limit: usize,
    /// In a fresh random order each time.
    pub shuffle: bool,
}

impl Default for SmartPlaylist {
    fn default() -> Self {
        Self {
            name: "My smart playlist".into(),
            min_bpm: None,
            max_bpm: None,
            unplayed_days: None,
            liked_within_days: None,
            liked_before_days: None,
            artist: String::new(),
            limit: 100,
            shuffle: true,
        }
    }
}

impl SmartPlaylist {
    /// The rule in a few words, for the list.
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        match (self.min_bpm, self.max_bpm) {
            (Some(low), Some(high)) => parts.push(format!("{low:.0}–{high:.0} BPM")),
            (Some(low), None) => parts.push(format!("over {low:.0} BPM")),
            (None, Some(high)) => parts.push(format!("under {high:.0} BPM")),
            (None, None) => {}
        }
        if let Some(days) = self.unplayed_days {
            parts.push(format!("not played in {days} days"));
        }
        if let Some(days) = self.liked_within_days {
            parts.push(format!("liked in the last {days} days"));
        }
        if let Some(days) = self.liked_before_days {
            parts.push(format!("liked over {days} days ago"));
        }
        if !self.artist.trim().is_empty() {
            parts.push(format!("by \"{}\"", self.artist.trim()));
        }
        if parts.is_empty() {
            "All your liked songs".into()
        } else {
            let mut text = parts.join(", ");
            text[..1].make_ascii_uppercase();
            text
        }
    }
}

/// When each song was last played, from the listening history.
pub fn last_played(plays: &[PlayHistory]) -> HashMap<&str, i64> {
    let mut last: HashMap<&str, i64> = HashMap::new();
    for play in plays {
        let Some(at) = play.played_at.as_deref().and_then(|at| at.parse::<jiff::Timestamp>().ok()) else {
            continue;
        };
        let entry = last.entry(play.track.uri.as_str()).or_insert(i64::MIN);
        *entry = (*entry).max(at.as_second());
    }
    last
}

/// The songs a rule picks, as URIs. `bpm` gives a song's measured tempo;
/// `seed` orders a shuffle.
pub fn pick(
    rule: &SmartPlaylist,
    liked: &[SavedTrack],
    plays: &[PlayHistory],
    bpm: impl Fn(&str) -> Option<f32>,
    now: i64,
    seed: u64,
) -> Vec<String> {
    let last = last_played(plays);
    let day = 86_400;
    let artist = rule.artist.trim().to_lowercase();
    let mut songs: Vec<&SavedTrack> = liked
        .iter()
        .filter(|saved| !saved.track.uri.is_empty() && !saved.track.uri.starts_with("spotify:local:"))
        .filter(|saved| {
            let track = &saved.track;
            if rule.min_bpm.is_some() || rule.max_bpm.is_some() {
                let Some(tempo) = bpm(&track.uri) else { return false };
                if rule.min_bpm.is_some_and(|low| tempo < low) || rule.max_bpm.is_some_and(|high| tempo > high) {
                    return false;
                }
            }
            if let Some(days) = rule.unplayed_days
                && last.get(track.uri.as_str()).is_some_and(|&at| now - at < i64::from(days) * day)
            {
                return false;
            }
            let liked_at = saved
                .added_at
                .as_deref()
                .and_then(|at| at.parse::<jiff::Timestamp>().ok())
                .map(|at| at.as_second());
            if let Some(days) = rule.liked_within_days
                && liked_at.is_none_or(|at| now - at > i64::from(days) * day)
            {
                return false;
            }
            if let Some(days) = rule.liked_before_days
                && liked_at.is_none_or(|at| now - at < i64::from(days) * day)
            {
                return false;
            }
            artist.is_empty() || track.artists.iter().any(|person| person.name.to_lowercase().contains(&artist))
        })
        .collect();
    if rule.shuffle {
        shuffle(&mut songs, seed);
    }
    songs.truncate(rule.limit.max(1));
    songs.into_iter().map(|saved| saved.track.uri.clone()).collect()
}

/// Rediscover: songs you liked over a year ago and haven't played for
/// three months, in a random order.
pub fn rediscover(liked: &[SavedTrack], plays: &[PlayHistory], now: i64, seed: u64) -> Vec<String> {
    let rule = SmartPlaylist {
        name: "Rediscover".into(),
        unplayed_days: Some(90),
        liked_before_days: Some(365),
        limit: 60,
        shuffle: true,
        ..SmartPlaylist::default()
    };
    pick(&rule, liked, plays, |_| None, now, seed)
}

/// A song that is in a playlist more than once: where each extra copy is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Duplicate {
    pub name: String,
    pub artist: String,
    /// The rows of the copies after the first, and their URIs.
    pub extra_rows: Vec<(usize, String)>,
}

/// The songs in a playlist more than once: the same song, or the same
/// title by the same artist (another release of it). `rows` are the
/// playlist's songs in order, as (URI, title, first artist).
pub fn duplicates(rows: &[(String, String, String)]) -> Vec<Duplicate> {
    let mut first: HashMap<String, usize> = HashMap::new();
    let mut found: Vec<Duplicate> = Vec::new();
    let mut index_of: HashMap<usize, usize> = HashMap::new();
    for (row, (uri, name, artist)) in rows.iter().enumerate() {
        if uri.is_empty() || uri.starts_with("spotify:local:") {
            continue;
        }
        let key = format!("{}\u{1f}{}", normalise(name), normalise(artist));
        let by_uri = format!("uri\u{1f}{uri}");
        let original = first.get(&by_uri).or_else(|| first.get(&key)).copied();
        match original {
            Some(original) => {
                let slot = *index_of.entry(original).or_insert_with(|| {
                    found.push(Duplicate {
                        name: rows[original].1.clone(),
                        artist: rows[original].2.clone(),
                        extra_rows: Vec::new(),
                    });
                    found.len() - 1
                });
                found[slot].extra_rows.push((row, uri.clone()));
            }
            None => {
                first.insert(by_uri, row);
                first.insert(key, row);
            }
        }
    }
    found
}

/// A title or name for comparing: lower case, with "- Remastered 2011" and
/// "(Remastered)" style endings left off.
fn normalise(text: &str) -> String {
    let lower = text.to_lowercase();
    let cut = [" - remaster", " (remaster", " - 20", " - 19", " [remaster"]
        .iter()
        .filter_map(|marker| lower.find(marker))
        .min()
        .unwrap_or(lower.len());
    lower[..cut].trim().to_owned()
}

/// A shuffle from a seed: the same seed, the same order.
fn shuffle<T>(items: &mut [T], seed: u64) {
    let mut state = seed | 1;
    for i in (1..items.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let j = (state % (i as u64 + 1)) as usize;
        items.swap(i, j);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn liked(uri: &str, artist: &str, added: &str) -> SavedTrack {
        let mut saved = SavedTrack::default();
        saved.added_at = Some(added.into());
        saved.track.uri = uri.into();
        saved.track.name = uri.into();
        let mut person = crate::api::models::ArtistRef::default();
        person.name = artist.into();
        saved.track.artists = vec![person];
        saved
    }

    fn played(uri: &str, at: &str) -> PlayHistory {
        let mut play = PlayHistory::default();
        play.played_at = Some(at.into());
        play.track.uri = uri.into();
        play
    }

    const NOW: i64 = 1_765_000_000; // December 2025

    #[test]
    fn tempo_and_unplayed_rules() {
        let songs = [
            liked("spotify:track:fast", "Kavinsky", "2024-01-01T00:00:00Z"),
            liked("spotify:track:slow", "Kavinsky", "2024-01-01T00:00:00Z"),
            liked("spotify:track:unknown", "Kavinsky", "2024-01-01T00:00:00Z"),
            liked("spotify:track:recent", "Kavinsky", "2024-01-01T00:00:00Z"),
        ];
        let bpm = |uri: &str| match uri {
            "spotify:track:fast" | "spotify:track:recent" => Some(128.0),
            "spotify:track:slow" => Some(90.0),
            _ => None,
        };
        let plays = [played("spotify:track:recent", "2025-12-05T00:00:00Z")];
        let rule = SmartPlaylist {
            min_bpm: Some(120.0),
            unplayed_days: Some(30),
            shuffle: false,
            ..SmartPlaylist::default()
        };
        assert_eq!(pick(&rule, &songs, &plays, bpm, NOW, 1), vec!["spotify:track:fast"]);
        assert_eq!(rule.describe(), "Over 120 BPM, not played in 30 days");
    }

    #[test]
    fn rediscover_takes_old_likes_not_played_lately() {
        let songs = [
            liked("spotify:track:old", "A", "2023-05-01T00:00:00Z"),
            liked("spotify:track:new", "B", "2025-11-01T00:00:00Z"),
            liked("spotify:track:old-but-played", "C", "2023-05-01T00:00:00Z"),
        ];
        let plays = [played("spotify:track:old-but-played", "2025-11-20T00:00:00Z")];
        assert_eq!(rediscover(&songs, &plays, NOW, 7), vec!["spotify:track:old"]);
    }

    #[test]
    fn finds_the_same_song_twice_and_remasters() {
        let rows = vec![
            ("spotify:track:a".into(), "Nightcall".into(), "Kavinsky".into()),
            ("spotify:track:b".into(), "Other".into(), "X".into()),
            ("spotify:track:a".into(), "Nightcall".into(), "Kavinsky".into()),
            ("spotify:track:c".into(), "Nightcall - Remastered 2020".into(), "Kavinsky".into()),
        ];
        let found = duplicates(&rows);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Nightcall");
        assert_eq!(
            found[0].extra_rows,
            vec![(2, "spotify:track:a".into()), (3, "spotify:track:c".into())]
        );
    }

    #[test]
    fn the_same_seed_shuffles_the_same_way() {
        let mut a: Vec<u32> = (0..20).collect();
        let mut b = a.clone();
        shuffle(&mut a, 42);
        shuffle(&mut b, 42);
        assert_eq!(a, b);
        assert_ne!(a, (0..20).collect::<Vec<_>>());
    }
}
