//! Listening history + statistics store.
//!
//! Events are appended when a track *finishes* (completed or skipped) or
//! when playback switches away from it. The full track snapshot is stored
//! with every event so History/Analytics never need to re-resolve refs:
//! replay works offline from the snapshot, and aggregates are computed here.
//!
//! File: <config_dir>/listens.json (next to token.txt).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_EVENTS: usize = 10_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListenEvent {
    /// Unix seconds when the track started playing.
    pub ts: i64,
    pub track_id: String,
    pub album_id: String,
    pub ref_id: String,
    pub title: String,
    /// Display artists string ("A, B").
    pub artists: String,
    pub album: String,
    /// Raw coverUri template (".../%%") for rebuilding Track DTOs on replay.
    pub cover_uri: String,
    /// Resolved cover URL for display.
    pub cover_url: String,
    /// Nominal track duration, seconds.
    pub duration: f32,
    /// Actually listened seconds (position at finish/skip).
    pub listened: f32,
    /// True when the track played to the end (vs skipped/switched).
    pub completed: bool,
    /// Context the play came from: wave/search/liked/playlist/album/artist/history.
    pub source: String,
}

#[derive(Default)]
pub struct StatsStore {
    pub events: Vec<ListenEvent>,
    path: PathBuf,
}

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl StatsStore {
    pub fn load() -> Self {
        let path = crate::config::config_dir().join("listens.json");
        let events: Vec<ListenEvent> = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Self { events, path }
    }

    pub fn record(&mut self, ev: ListenEvent) {
        // Ignore accidental zero-length blips (<1s and not completed).
        if ev.listened < 1.0 && !ev.completed {
            return;
        }
        self.events.push(ev);
        if self.events.len() > MAX_EVENTS {
            let drop = self.events.len() - MAX_EVENTS;
            self.events.drain(..drop);
        }
        self.save();
    }

    pub fn clear(&mut self) {
        self.events.clear();
        let _ = std::fs::remove_file(&self.path);
    }

    fn save(&self) {
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string(&self.events) {
            let tmp = self.path.with_extension("json.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(&tmp, &self.path);
            }
        }
    }

    /// Events with ts >= cutoff, newest first.
    pub fn since(&self, cutoff: i64) -> Vec<ListenEvent> {
        let mut out: Vec<ListenEvent> =
            self.events.iter().filter(|e| e.ts >= cutoff).cloned().collect();
        out.sort_by(|a, b| b.ts.cmp(&a.ts));
        out
    }
}

/// Range argument from the frontend -> cutoff unix seconds.
pub fn range_cutoff(range: &str) -> i64 {
    let now = now_unix();
    match range {
        // Start of today in UTC (good enough for day-bucket stats v1).
        "today" => now - (now.rem_euclid(86_400)),
        "week" => now - 7 * 86_400,
        "month" => now - 30 * 86_400,
        _ => 0,
    }
}

// ---------------- aggregates for the Analytics page ----------------

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopArtist {
    pub name: String,
    pub plays: u64,
    pub seconds: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopTrack {
    pub track_id: String,
    pub title: String,
    pub artists: String,
    pub cover_url: String,
    pub plays: u64,
    pub seconds: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayBucket {
    /// "2026-12-28" (UTC) or "HH:00" for the today/hourly view.
    pub label: String,
    pub plays: u64,
    pub seconds: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsSummary {
    pub total_plays: u64,
    pub total_seconds: f64,
    pub completed: u64,
    pub unique_tracks: u64,
    pub unique_artists: u64,
    pub top_artists: Vec<TopArtist>,
    pub top_tracks: Vec<TopTrack>,
    /// Per-day (or per-hour for "today") buckets ending now, chronological.
    pub series: Vec<DayBucket>,
    pub range: String,
}

/// "YYYY-MM-DD" for a unix timestamp (UTC), civil-from-days algorithm.
pub fn date_label(ts: i64) -> String {
    let days = ts.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let yr = if mo <= 2 { y + 1 } else { y };
    format!("{yr:04}-{mo:02}-{d:02}")
}

pub fn summarize(events: &[ListenEvent], range: &str) -> StatsSummary {
    let cutoff = range_cutoff(range);
    let evs: Vec<&ListenEvent> = events.iter().filter(|e| e.ts >= cutoff).collect();

    let mut total_seconds = 0.0f64;
    let mut completed = 0u64;
    let mut track_set = std::collections::HashSet::new();
    let mut artist_map: HashMap<String, (u64, f64)> = HashMap::new();
    let mut track_map: HashMap<String, TopTrack> = HashMap::new();

    for e in &evs {
        total_seconds += e.listened as f64;
        if e.completed {
            completed += 1;
        }
        track_set.insert(e.ref_id.clone());
        // Split "A, B" into individual artists for attribution.
        for name in e.artists.split(',') {
            let name = name.trim();
            if name.is_empty() || name == "—" {
                continue;
            }
            let ent = artist_map.entry(name.to_string()).or_insert((0, 0.0));
            ent.0 += 1;
            ent.1 += e.listened as f64;
        }
        let ent = track_map
            .entry(e.ref_id.clone())
            .or_insert_with(|| TopTrack {
                track_id: e.track_id.clone(),
                title: e.title.clone(),
                artists: e.artists.clone(),
                cover_url: e.cover_url.clone(),
                plays: 0,
                seconds: 0.0,
            });
        ent.plays += 1;
        ent.seconds += e.listened as f64;
    }

    let unique_artists = artist_map.len() as u64;
    let mut top_artists: Vec<TopArtist> = artist_map
        .into_iter()
        .map(|(name, (plays, seconds))| TopArtist { name, plays, seconds })
        .collect();
    top_artists.sort_by(|a, b| b.seconds.partial_cmp(&a.seconds).unwrap_or(std::cmp::Ordering::Equal));
    top_artists.truncate(15);

    let mut top_tracks: Vec<TopTrack> = track_map.into_values().collect();
    top_tracks.sort_by(|a, b| b.plays.cmp(&a.plays).then_with(|| {
        b.seconds.partial_cmp(&a.seconds).unwrap_or(std::cmp::Ordering::Equal)
    }));
    top_tracks.truncate(20);

    // Time series: today -> hourly (24), week -> 7 days, month/all -> 30 days.
    let now = now_unix();
    let (bucket_secs, n_buckets, hourly): (i64, usize, bool) = match range {
        "today" => (3600, 24, true),
        "week" => (86_400, 7, false),
        _ => (86_400, 30, false),
    };
    let cur_bucket_start = now - now.rem_euclid(bucket_secs);
    let mut series: Vec<DayBucket> = Vec::new();
    for i in (0..n_buckets).rev() {
        let start = cur_bucket_start - (i as i64) * bucket_secs;
        let label = if hourly {
            format!("{:02}:00", (start.rem_euclid(86_400) / 3600))
        } else {
            date_label(start)
        };
        series.push(DayBucket { label, plays: 0, seconds: 0.0 });
    }
    for e in &evs {
        let idx_from_now = (cur_bucket_start - (e.ts - e.ts.rem_euclid(bucket_secs))) / bucket_secs;
        if idx_from_now >= 0 && (idx_from_now as usize) < n_buckets {
            let pos = n_buckets - 1 - idx_from_now as usize;
            series[pos].plays += 1;
            series[pos].seconds += e.listened as f64;
        }
    }

    StatsSummary {
        total_plays: evs.len() as u64,
        total_seconds,
        completed,
        unique_tracks: track_set.len() as u64,
        unique_artists,
        top_artists,
        top_tracks,
        series,
        range: range.to_string(),
    }
}
