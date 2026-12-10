//! Little rewards: hidden achievements that unlock as you use ViceTune,
//! each announced with a short neon popup.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::api::models::PlayHistory;

pub struct Achievement {
    pub id: &'static str,
    pub name: &'static str,
    /// How it was earned, shown once it is.
    pub done: &'static str,
    /// A hint while it is still locked, or nothing for a secret one.
    pub hint: Option<&'static str>,
}

pub const ALL: &[Achievement] = &[
    Achievement { id: "on_air", name: "On Air", done: "Tuned in to a ViceTune station.", hint: Some("Tune in to a station on the car radio.") },
    Achievement { id: "full_dial", name: "Full Dial", done: "Tuned all six stations.", hint: Some("Every station has its own sound.") },
    Achievement { id: "night_owl", name: "Night Owl", done: "Listened past 3 am.", hint: None },
    Achievement { id: "early_bird", name: "Early Bird", done: "Music before 6 in the morning.", hint: None },
    Achievement { id: "cruise_control", name: "Cruise Control", done: "Switched on the car radio.", hint: Some("There's a car radio somewhere in here.") },
    Achievement { id: "dj_booth", name: "DJ Booth", done: "Chose a DJ transition between two songs.", hint: Some("Mix two songs your way.") },
    Achievement { id: "jam_session", name: "Jam Session", done: "Started or joined a Spotify Jam.", hint: Some("Music's better together.") },
    Achievement { id: "show_off", name: "Show-Off", done: "Made a share card.", hint: Some("Let people see what you're playing.") },
    Achievement { id: "year_in_neon", name: "Year in Neon", done: "Watched your Vice Wrapped.", hint: Some("Your listening, wrapped.") },
    Achievement { id: "marathon", name: "Marathon", done: "Played 60 songs in one day.", hint: Some("Keep it going all day.") },
    Achievement { id: "on_a_roll", name: "On a Roll", done: "Listened 7 days in a row.", hint: Some("Keep a streak going for a week.") },
    Achievement { id: "regular", name: "Regular", done: "Listened on 7 different days.", hint: Some("Come back tomorrow. And the day after.") },
    Achievement { id: "crate_digger", name: "Crate Digger", done: "Played 100 different artists.", hint: Some("Dig deeper.") },
    Achievement { id: "storm_chaser", name: "Storm Chaser", done: "Kept the music on through a storm.", hint: None },
    Achievement { id: "moonlight_drive", name: "Moonlight Drive", done: "Listened under a full moon.", hint: None },
];

pub fn find(id: &str) -> Option<&'static Achievement> {
    ALL.iter().find(|achievement| achievement.id == id)
}

/// What has been counted towards the achievements.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tally {
    /// Stations tuned, by name.
    pub stations: BTreeSet<String>,
    /// Days music played, as YYYY-MM-DD.
    pub days: BTreeSet<String>,
}

/// The achievements the listening history earns: the hours, the days and
/// the artists. `zone` decides what a day and an hour are.
pub fn from_history(plays: &[PlayHistory], tally: &mut Tally, zone: &jiff::tz::TimeZone) -> Vec<&'static str> {
    let mut earned = Vec::new();
    let mut per_day: HashMap<jiff::civil::Date, usize> = HashMap::new();
    let mut artists: HashSet<&str> = HashSet::new();
    for play in plays {
        let Some(at) = play.played_at.as_deref().and_then(|at| at.parse::<jiff::Timestamp>().ok()) else {
            continue;
        };
        let local = at.to_zoned(zone.clone());
        match local.hour() {
            3 => earned.push("night_owl"),
            4 | 5 => earned.push("early_bird"),
            _ => {}
        }
        *per_day.entry(local.date()).or_default() += 1;
        tally.days.insert(local.date().to_string());
        for artist in &play.track.artists {
            artists.insert(artist.name.as_str());
        }
    }
    if per_day.values().any(|&count| count >= 60) {
        earned.push("marathon");
    }
    if tally.days.len() >= 7 {
        earned.push("regular");
    }
    if artists.len() >= 100 {
        earned.push("crate_digger");
    }
    earned.sort_unstable();
    earned.dedup();
    earned
}

/// The listening streak on `today`: days in a row with music, ending today
/// or, before today's first song, yesterday.
pub fn streak(days: &BTreeSet<String>, today: jiff::civil::Date) -> u32 {
    let listened = |date: jiff::civil::Date| days.contains(&date.to_string());
    let mut day = today;
    if !listened(day) {
        match day.yesterday() {
            Ok(yesterday) => day = yesterday,
            Err(_) => return 0,
        }
    }
    let mut count = 0;
    while listened(day) {
        count += 1;
        match day.yesterday() {
            Ok(yesterday) => day = yesterday,
            Err(_) => break,
        }
    }
    count
}

/// Unlocks `id` if it is not yet: returns whether it is new.
pub fn unlock(unlocked: &mut BTreeMap<String, i64>, id: &str) -> bool {
    if find(id).is_none() || unlocked.contains_key(id) {
        return false;
    }
    unlocked.insert(id.to_owned(), jiff::Timestamp::now().as_second());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(at: &str, artist: &str) -> PlayHistory {
        let mut play = PlayHistory::default();
        play.played_at = Some(at.into());
        let mut person = crate::api::models::ArtistRef::default();
        person.name = artist.into();
        play.track.artists = vec![person];
        play
    }

    #[test]
    fn three_am_is_a_night_owl() {
        let mut tally = Tally::default();
        let earned = from_history(&[play("2026-12-05T03:20:00Z", "Kavinsky")], &mut tally, &jiff::tz::TimeZone::UTC);
        assert_eq!(earned, vec!["night_owl"]);
        assert_eq!(tally.days.len(), 1);
    }

    #[test]
    fn streaks_count_days_in_a_row() {
        let days: BTreeSet<String> = ["2026-12-07", "2026-12-08", "2026-12-09", "2026-12-01"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let date = |text: &str| text.parse::<jiff::civil::Date>().unwrap();
        assert_eq!(streak(&days, date("2026-12-09")), 3);
        // Before today's first song, yesterday's streak still counts.
        assert_eq!(streak(&days, date("2026-12-10")), 3);
        assert_eq!(streak(&days, date("2026-12-12")), 0);
    }

    #[test]
    fn unlocking_twice_is_not_new() {
        let mut unlocked = BTreeMap::new();
        assert!(unlock(&mut unlocked, "on_air"));
        assert!(!unlock(&mut unlocked, "on_air"));
        assert!(!unlock(&mut unlocked, "no_such_thing"));
    }

    #[test]
    fn ids_are_unique() {
        let ids: HashSet<_> = ALL.iter().map(|a| a.id).collect();
        assert_eq!(ids.len(), ALL.len());
    }
}
