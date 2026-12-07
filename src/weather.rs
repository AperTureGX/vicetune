//! The weather outside, for the scenes: rain in the neon city when it rains
//! where you are, and the temperature on the car radio. Open-Meteo answers
//! without an account; ViceTune only asks once you name your town in
//! Settings, and then every twenty minutes.

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const REFRESH: Duration = Duration::from_secs(20 * 60);
const RETRY: Duration = Duration::from_secs(3 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky {
    Clear,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Storm,
}

impl Sky {
    /// From a WMO weather code, as Open-Meteo gives it.
    pub fn from_code(code: u32) -> Self {
        match code {
            0 | 1 => Self::Clear,
            2 | 3 => Self::Cloudy,
            45 | 48 => Self::Fog,
            51..=57 => Self::Drizzle,
            61..=67 | 80..=82 => Self::Rain,
            71..=77 | 85 | 86 => Self::Snow,
            95..=99 => Self::Storm,
            _ => Self::Cloudy,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Clear => "Clear",
            Self::Cloudy => "Cloudy",
            Self::Fog => "Fog",
            Self::Drizzle => "Drizzle",
            Self::Rain => "Rain",
            Self::Snow => "Snow",
            Self::Storm => "Storm",
        }
    }

    /// How much falls: none, light, or heavy.
    pub fn falling(self) -> f32 {
        match self {
            Self::Drizzle => 0.35,
            Self::Rain | Self::Snow => 0.75,
            Self::Storm => 1.0,
            _ => 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    pub place: String,
    pub temperature: f32,
    pub fahrenheit: bool,
    pub sky: Sky,
}

impl Now {
    pub fn temperature_text(&self) -> String {
        format!("{:.0}°{}", self.temperature, if self.fahrenheit { "F" } else { "C" })
    }
}

#[derive(Default)]
pub struct Weather {
    pub now: Option<Now>,
    pub error: Option<String>,
    asked_for: Option<(String, bool)>,
    next: Option<Instant>,
    pending: Option<Receiver<Result<Now, String>>>,
}

impl Weather {
    /// Asks again when it is time, or when the town or units change, and
    /// collects an answer that has come. Never waits.
    pub fn update(&mut self, city: &str, fahrenheit: bool) {
        // The demo shows the weather it is told to, for screenshots.
        #[cfg(feature = "demo")]
        if let Ok(code) = std::env::var("VICETUNE_DEMO_WEATHER") {
            let code = code.parse().unwrap_or(63);
            self.now = Some(Now { place: "Miami".into(), temperature: 24.0, fahrenheit, sky: Sky::from_code(code) });
            return;
        }
        let city = city.trim();
        if city.is_empty() {
            *self = Self::default();
            return;
        }
        if let Some(pending) = &self.pending {
            match pending.try_recv() {
                Ok(Ok(now)) => {
                    self.now = Some(now);
                    self.error = None;
                    self.pending = None;
                    self.next = Some(Instant::now() + REFRESH);
                }
                Ok(Err(error)) => {
                    self.error = Some(error);
                    self.pending = None;
                    self.next = Some(Instant::now() + RETRY);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.pending = None,
            }
        }
        let wanted = (city.to_owned(), fahrenheit);
        let changed = self.asked_for.as_ref() != Some(&wanted);
        if !changed && self.next.is_some_and(|next| Instant::now() < next) {
            return;
        }
        if changed {
            self.now = None;
            self.error = None;
        }
        self.asked_for = Some(wanted);
        self.next = Some(Instant::now() + RETRY);
        let (send, receive) = channel();
        self.pending = Some(receive);
        let city = city.to_owned();
        std::thread::spawn(move || {
            let _ = send.send(fetch(&city, fahrenheit));
        });
    }
}

fn fetch(city: &str, fahrenheit: bool) -> Result<Now, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|error| error.to_string())?;
    let found: serde_json::Value = client
        .get("https://geocoding-api.open-meteo.com/v1/search")
        .query(&[("name", city), ("count", "1"), ("format", "json")])
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .and_then(reqwest::blocking::Response::json)
        .map_err(|_| "Couldn't reach the weather service".to_owned())?;
    let place = found["results"]
        .get(0)
        .ok_or_else(|| format!("Couldn't find \"{city}\""))?;
    let (Some(latitude), Some(longitude)) = (place["latitude"].as_f64(), place["longitude"].as_f64()) else {
        return Err(format!("Couldn't find \"{city}\""));
    };
    let name = place["name"].as_str().unwrap_or(city).to_owned();
    let forecast: serde_json::Value = client
        .get("https://api.open-meteo.com/v1/forecast")
        .query(&[
            ("latitude", latitude.to_string()),
            ("longitude", longitude.to_string()),
            ("current", "temperature_2m,weather_code".to_owned()),
            ("temperature_unit", if fahrenheit { "fahrenheit" } else { "celsius" }.to_owned()),
        ])
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .and_then(reqwest::blocking::Response::json)
        .map_err(|_| "Couldn't reach the weather service".to_owned())?;
    let current = &forecast["current"];
    let temperature = current["temperature_2m"].as_f64().ok_or("No weather for that town")? as f32;
    let code = current["weather_code"].as_u64().unwrap_or(2) as u32;
    Ok(Now { place: name, temperature, fahrenheit, sky: Sky::from_code(code) })
}

/// How lit the moon is now, 0 new to 1 full, and whether it is waxing
/// (lit on the right, seen from the north).
pub fn moon_phase(unix_seconds: f64) -> (f32, bool) {
    const SYNODIC_DAYS: f64 = 29.530_588_853;
    // A new moon: 6 January 2000, 18:14 UTC.
    const NEW_MOON: f64 = 947_182_440.0;
    let age = ((unix_seconds - NEW_MOON) / 86_400.0).rem_euclid(SYNODIC_DAYS) / SYNODIC_DAYS;
    let lit = (1.0 - (age * std::f64::consts::TAU).cos()) / 2.0;
    (lit as f32, age < 0.5)
}

/// How dark the sky is at a local time of day, in hours: 0 at midday, 1 in
/// the dead of night, with dawn and dusk in between.
pub fn darkness(hour: f32) -> f32 {
    let from_noon = (hour - 13.0).abs().min(24.0 - (hour - 13.0).abs());
    ((from_noon - 5.5) / 3.0).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_full_and_new_moons() {
        // Full moon: 15 November 2024, 21:28 UTC. New moon: 1 December 2024, 06:21 UTC.
        let (full, _) = moon_phase(1_731_706_080.0);
        let (new, _) = moon_phase(1_733_034_060.0);
        assert!(full > 0.97, "{full}");
        assert!(new < 0.03, "{new}");
    }

    #[test]
    fn night_is_dark_and_noon_is_light() {
        assert_eq!(darkness(13.0), 0.0);
        assert_eq!(darkness(1.0), 1.0);
        assert!(darkness(20.0) > 0.3 && darkness(20.0) < 1.0);
    }

    #[test]
    fn weather_codes() {
        assert_eq!(Sky::from_code(63), Sky::Rain);
        assert_eq!(Sky::from_code(95), Sky::Storm);
        assert_eq!(Sky::from_code(73), Sky::Snow);
    }
}
