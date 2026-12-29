//! Application state for the Tauri backend.
//!
//! The queue / wave / player logic here is a port of the Iced App methods
//! (play_current_index, advance, start_wave, load_more_wave, toggle_like)
//! from the Iced main.rs. Business rules are unchanged; only the transport
//! differs (Tauri commands + events instead of Msg channel).

use crate::api::{
    cover_url, AccountInfo, AlbumInfo, AlbumRef, AlbumSummary, ApiClient, ArtistRef,
    ArtistSummary, PlaylistSummary, SearchData, Track,
};
use crate::config;
use crate::player::{MpvPlayer, PlayerEvent};
use crate::stats::{ListenEvent, StatsStore};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

// ---------------- DTOs (frontend-facing) ----------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistDto {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumDto {
    pub id: String,
    pub title: String,
    pub cover_uri: String,
    pub cover_url: Option<String>,
    pub year: Option<i64>,
    pub genre: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackDto {
    pub id: String,
    pub title: String,
    pub artists: Vec<ArtistDto>,
    pub albums: Vec<AlbumDto>,
    pub duration_ms: i64,
    pub explicit: bool,
    pub available: bool,
    // computed
    pub ref_id: String,
    pub artists_name: String,
    pub album_title: String,
    pub cover_url: Option<String>,
}

fn album_dto(a: &AlbumRef) -> AlbumDto {
    AlbumDto {
        id: a.id.clone(),
        title: a.title.clone(),
        cover_uri: a.cover_uri.clone(),
        cover_url: cover_url(&a.cover_uri, "400x400"),
        year: a.year,
        genre: a.genre.clone(),
    }
}

impl TrackDto {
    pub fn from_track(t: &Track) -> Self {
        Self {
            id: t.id.clone(),
            title: t.title.clone(),
            artists: t
                .artists
                .iter()
                .map(|a| ArtistDto { id: a.id.clone(), name: a.name.clone() })
                .collect(),
            albums: t.albums.iter().map(album_dto).collect(),
            duration_ms: t.duration_ms,
            explicit: t.explicit,
            available: t.available,
            ref_id: t.ref_id(),
            artists_name: t.artists_name(),
            album_title: t.album_title(),
            cover_url: t.cover_uri().and_then(|u| cover_url(&u, "400x400")),
        }
    }

    pub fn to_track(&self) -> Track {
        Track {
            id: self.id.clone(),
            title: self.title.clone(),
            artists: self
                .artists
                .iter()
                .map(|a| ArtistRef { id: a.id.clone(), name: a.name.clone() })
                .collect(),
            albums: self
                .albums
                .iter()
                .map(|a| AlbumRef {
                    id: a.id.clone(),
                    title: a.title.clone(),
                    cover_uri: a.cover_uri.clone(),
                    year: a.year,
                    genre: a.genre.clone(),
                })
                .collect(),
            duration_ms: self.duration_ms,
            explicit: self.explicit,
            available: self.available,
        }
    }
}

pub fn tracks_dto(tracks: &[Track]) -> Vec<TrackDto> {
    tracks.iter().map(TrackDto::from_track).collect()
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumSummaryDto {
    pub id: String,
    pub title: String,
    pub artists: Vec<ArtistDto>,
    pub year: Option<i64>,
    pub cover_url: Option<String>,
    pub genre: String,
    pub track_count: u64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchDto {
    pub tracks: Vec<TrackDto>,
    pub albums: Vec<AlbumSummaryDto>,
    pub artists: Vec<ArtistDto>,
}

impl From<&SearchData> for SearchDto {
    fn from(s: &SearchData) -> Self {
        Self {
            tracks: tracks_dto(&s.tracks),
            albums: s
                .albums
                .iter()
                .map(|a: &AlbumSummary| AlbumSummaryDto {
                    id: a.id.clone(),
                    title: a.title.clone(),
                    artists: a
                        .artists
                        .iter()
                        .map(|x| ArtistDto { id: x.id.clone(), name: x.name.clone() })
                        .collect(),
                    year: a.year,
                    cover_url: cover_url(&a.cover_uri, "400x400"),
                    genre: a.genre.clone(),
                    track_count: a.track_count,
                })
                .collect(),
            artists: s
                .artists
                .iter()
                .map(|a: &ArtistSummary| ArtistDto { id: a.id.clone(), name: a.name.clone() })
                .collect(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumFullDto {
    pub id: String,
    pub title: String,
    pub artists: Vec<ArtistDto>,
    pub year: Option<i64>,
    pub cover_url: Option<String>,
    pub genre: String,
    pub tracks: Vec<TrackDto>,
}

impl From<&AlbumInfo> for AlbumFullDto {
    fn from(a: &AlbumInfo) -> Self {
        let uri = a.tracks.first().and_then(|t| t.cover_uri()).unwrap_or_default();
        Self {
            id: a.id.clone(),
            title: a.title.clone(),
            artists: a
                .artists
                .iter()
                .map(|x| ArtistDto { id: x.id.clone(), name: x.name.clone() })
                .collect(),
            year: a.year,
            cover_url: cover_url(&uri, "400x400"),
            genre: a.genre.clone(),
            tracks: tracks_dto(&a.tracks),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistDto {
    pub uid: u64,
    pub kind: u64,
    pub title: String,
    pub track_count: u64,
}

impl From<&PlaylistSummary> for PlaylistDto {
    fn from(p: &PlaylistSummary) -> Self {
        Self {
            uid: p.uid,
            kind: p.kind,
            title: p.title.clone(),
            track_count: p.track_count,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistFullDto {
    pub title: String,
    pub tracks: Vec<TrackDto>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LikedDto {
    /// Total refs Yandex returned ("N из M" denominator).
    pub total: usize,
    pub tracks: Vec<TrackDto>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistFullDto {
    pub name: String,
    pub cover_url: Option<String>,
    pub tracks: Vec<TrackDto>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthDto {
    pub has_token: bool,
    pub logged_in: bool,
    pub uid: Option<u64>,
    pub login: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerSnapshot {
    pub current: Option<TrackDto>,
    pub queue: Vec<TrackDto>,
    pub index: Option<usize>,
    pub position: f32,
    pub duration: f32,
    pub paused: bool,
    pub has_player: bool,
    pub shuffle: bool,
    pub repeat: String,
    pub volume: f32,
    pub queue_is_wave: bool,
    pub wave_source: String,
    pub wave_loading: bool,
    pub status: String,
    pub liked_refs: Vec<String>,
    pub source_context: String,
}

// ---------------- shared state ----------------

pub struct Shared(pub Arc<tokio::sync::Mutex<Inner>>);

pub struct Inner {
    pub runtime: Arc<tokio::runtime::Runtime>,
    pub handle: tokio::runtime::Handle,
    pub player_tx: Sender<(u64, PlayerEvent)>,
    pub player_rx: Option<Receiver<(u64, PlayerEvent)>>,
    pub shared_ref: std::sync::Weak<tokio::sync::Mutex<Inner>>,

    pub client: ApiClient,
    pub has_token: bool,
    pub account: Option<AccountInfo>,
    pub account_fetched: bool,

    pub player: Option<MpvPlayer>,
    pub player_id: u64,
    pub queue: Vec<Track>,
    pub queue_index: usize,
    pub now_playing: Option<Track>,
    pub position: f32,
    pub duration: f32,
    pub paused: bool,
    pub shuffle: bool,
    pub repeat: String, // "off" | "all" | "one"
    pub volume: f32,
    pub status: String,
    pub source_context: String,
    play_gen: u64,
    rand_state: u64,

    pub queue_is_wave: bool,
    pub wave_session_id: Option<String>,
    pub wave_batch_id: Option<String>,
    pub wave_seeds: Vec<String>,
    pub wave_history: Vec<String>,
    pub wave_loading: bool,
    pub wave_pending_next: bool,
    pub wave_source: String,

    pub liked_tracks: Vec<Track>,
    pub liked_ids: HashSet<String>,
    pub liked_refs_count: usize,
    pub search_cache: Vec<Track>,

    pub stats: StatsStore,
    pub stats_enabled: bool,
    pub pending_listen: Option<ListenEvent>,

    /// Circuit breaker against EOF/error spin cycles: consecutive failed
    /// or instantly-ending tracks. Reset once playback really progresses.
    pub fail_streak: u32,
    pub play_started_at: Option<std::time::Instant>,
}

fn same_track(a: &Track, b: &Track) -> bool {
    a.id == b.id && a.ref_id() == b.ref_id()
}

impl Inner {
    pub fn new() -> Self {
        let runtime = Arc::new(
            tokio::runtime::Runtime::new().expect("tokio runtime"),
        );
        let handle = runtime.handle().clone();
        let (player_tx, player_rx) = channel::<(u64, PlayerEvent)>();
        let token = config::load_token();
        let has_token = token.is_some();
        let client = ApiClient::new(token);
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        Self {
            runtime,
            handle,
            player_tx,
            player_rx: Some(player_rx),
            shared_ref: std::sync::Weak::new(),
            client,
            has_token,
            account: None,
            account_fetched: false,
            player: None,
            queue: Vec::new(),
            queue_index: 0,
            now_playing: None,
            position: 0.0,
            duration: 0.0,
            paused: false,
            shuffle: false,
            repeat: "off".to_string(),
            volume: 80.0,
            status: String::new(),
            source_context: String::new(),
            play_gen: 0,
            player_id: 0,
            rand_state: (now_ms.wrapping_mul(2685821657736338717)) | 1,
            queue_is_wave: false,
            wave_session_id: None,
            wave_batch_id: None,
            wave_seeds: Vec::new(),
            wave_history: Vec::new(),
            wave_loading: false,
            wave_pending_next: false,
            wave_source: String::new(),
            liked_tracks: Vec::new(),
            liked_ids: HashSet::new(),
            liked_refs_count: 0,
            search_cache: Vec::new(),
            stats: StatsStore::load(),
            stats_enabled: load_stats_enabled(),
            pending_listen: None,
            fail_streak: 0,
            play_started_at: None,
        }
    }

    fn next_rand(&mut self) -> u64 {
        let mut x = self.rand_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rand_state = x;
        x
    }

    pub fn snapshot(&self) -> PlayerSnapshot {
        PlayerSnapshot {
            current: self.now_playing.as_ref().map(TrackDto::from_track),
            queue: tracks_dto(&self.queue),
            index: if self.queue.is_empty() { None } else { Some(self.queue_index) },
            position: self.position,
            duration: self.duration,
            paused: self.paused,
            has_player: self.player.is_some(),
            shuffle: self.shuffle,
            repeat: self.repeat.clone(),
            volume: self.volume,
            queue_is_wave: self.queue_is_wave,
            wave_source: self.wave_source.clone(),
            wave_loading: self.wave_loading,
            status: self.status.clone(),
            liked_refs: self.liked_ids.iter().cloned().collect(),
            source_context: self.source_context.clone(),
        }
    }

    pub fn is_liked(&self, track: &Track) -> bool {
        self.liked_ids.contains(&track.ref_id()) || self.liked_ids.contains(&track.id)
    }

    pub fn set_liked_cache(&mut self, refs: &[String], tracks: Vec<Track>) {
        self.liked_refs_count = refs.len();
        self.liked_ids.clear();
        for r in refs {
            self.liked_ids.insert(r.clone());
            if let Some(p) = r.split(':').next() {
                self.liked_ids.insert(p.to_string());
            }
        }
        self.liked_tracks = tracks;
        for t in &self.liked_tracks {
            self.liked_ids.insert(t.ref_id());
            self.liked_ids.insert(t.id.clone());
        }
    }

    pub async fn ensure_account(&mut self) -> Result<AccountInfo, String> {
        if let Some(a) = &self.account {
            return Ok(a.clone());
        }
        if !self.has_token {
            return Err("нет токена".to_string());
        }
        let acc = self.client.account_status().await?;
        self.account = Some(acc.clone());
        self.account_fetched = true;
        Ok(acc)
    }

    fn finalize_pending(&mut self, completed: bool) {
        if !self.stats_enabled {
            self.pending_listen = None;
            return;
        }
        if let Some(mut ev) = self.pending_listen.take() {
            ev.listened = self.position;
            if completed && ev.listened < ev.duration * 0.9 && ev.duration > 0.0 {
                ev.listened = ev.duration;
            }
            ev.completed = completed;
            self.stats.record(ev);
        }
    }

    pub fn stop_player(&mut self) {
        if let Some(mut p) = self.player.take() {
            p.stop();
        }
        self.paused = false;
        self.player_id = 0;
    }

    /// Drops the player handle if its process has died (mpv quit at EOF /
    /// crashed / IPC lost). Returns true when a live player remains.
    /// Without this, toggle_pause flips the UI flag and writes into the
    /// void: the icon changes, nothing else happens.
    fn drop_dead_player(&mut self) -> bool {
        let alive = match self.player.as_mut() {
            Some(p) => p.is_alive(),
            None => false,
        };
        if !alive {
            self.player = None;
            self.player_id = 0;
        }
        alive
    }

    /// Relaunches the current track (used to resurrect a dead/broken
    /// player) and restores position + pause state afterwards.
    async fn restart_current_at(&mut self, pos: f32, paused: bool) -> Result<(), String> {
        self.play_current().await?;
        if pos > 1.0 {
            if let Some(p) = self.player.as_mut() {
                let _ = p.seek(pos);
            }
            self.position = pos;
        }
        self.paused = paused;
        if let Some(p) = self.player.as_mut() {
            let _ = p.set_paused(paused);
        }
        Ok(())
    }

    /// Seek with self-healing: a dead player is restarted at the target
    /// position instead of silently swallowing the seek.
    pub async fn seek_to(&mut self, seconds: f32) -> Result<(), String> {
        let live = self.drop_dead_player();
        if !live {
            if self.now_playing.is_some() && !self.queue.is_empty() {
                let was_paused = self.paused;
                return self.restart_current_at(seconds, was_paused).await;
            }
        } else {
            let sent = self
                .player
                .as_mut()
                .map(|p| p.seek(seconds))
                .unwrap_or(false);
            if !sent && self.now_playing.is_some() && !self.queue.is_empty() {
                // IPC broken mid-flight: restart at the target position.
                let was_paused = self.paused;
                self.player = None;
                self.player_id = 0;
                return self.restart_current_at(seconds, was_paused).await;
            }
        }
        self.position = seconds;
        Ok(())
    }

    fn wave_feedback_current(&self, event: &str, total: Option<f32>) {
        if !self.queue_is_wave {
            return;
        }
        let (Some(sid), Some(now)) = (&self.wave_session_id, &self.now_playing) else {
            return;
        };
        let client = self.client.clone();
        let batch = self.wave_batch_id.clone();
        let r = now.ref_id();
        let ev = event.to_string();
        let sid = sid.clone();
        self.handle.spawn(async move {
            let _ = client.wave_feedback(&sid, &ev, Some(&r), total, batch.as_deref()).await;
        });
    }

    pub async fn play_current(&mut self) -> Result<(), String> {
        let Some(track) = self.queue.get(self.queue_index).cloned() else {
            return Err("очередь пуста".to_string());
        };
        self.play_gen += 1;
        let gen = self.play_gen;
        self.play_started_at = None;
        self.now_playing = Some(track.clone());
        self.position = 0.0;
        self.duration = if track.duration_ms > 0 {
            (track.duration_ms / 1000) as f32
        } else {
            0.0
        };
        self.paused = false;
        self.status = format!("Получаю поток: {} — {}", track.artists_name(), track.title);

        // Stats: pending listen event for this play.
        self.pending_listen = Some(ListenEvent {
            ts: crate::stats::now_unix(),
            track_id: track.id.clone(),
            album_id: track
                .albums
                .first()
                .map(|a| a.id.clone())
                .unwrap_or_default(),
            ref_id: track.ref_id(),
            title: track.title.clone(),
            artists: track.artists_name(),
            album: track.album_title(),
            cover_uri: track.cover_uri().unwrap_or_default(),
            cover_url: track
                .cover_uri()
                .and_then(|u| cover_url(&u, "200x200"))
                .unwrap_or_default(),
            duration: self.duration,
            listened: 0.0,
            completed: false,
            source: self.source_context.clone(),
        });

        if self.queue_is_wave {
            let rr = track.ref_id();
            if !self.wave_history.contains(&rr) {
                self.wave_history.push(rr);
            }
            if self.wave_history.len() > 500 {
                let drop = self.wave_history.len() - 500;
                self.wave_history.drain(..drop);
            }
            self.wave_feedback_current("trackStarted", None);
        }

        let url = self.client.stream_url(&track.id).await?;
        if gen != self.play_gen {
            return Ok(()); // superseded by a newer play request
        }
        self.stop_player();
        // start() sleeps while polling the IPC socket — keep it off the
        // async worker (the state lock is held during play_current).
        let url_for_start = url.clone();
        let tx = self.player_tx.clone();
        let started = match tokio::task::spawn_blocking(move || {
            MpvPlayer::start(&url_for_start, tx)
        })
        .await
        {
            Ok(r) => r,
            Err(e) => Err(format!("Не удалось запустить плеер: {e}")),
        };
        match started {
            Ok(mut p) => {
                let pid = p.id();
                p.set_volume(self.volume);
                self.player = Some(p);
                self.player_id = pid;
                self.paused = false;
                self.position = 0.0;
                self.play_started_at = Some(std::time::Instant::now());
                self.status =
                    format!("Играет: {} — {}", track.artists_name(), track.title);
                Ok(())
            }
            Err(e) => {
                self.status = e.clone();
                Err(e)
            }
        }
    }

    /// Switch queue/index and play, finalizing the previous listen event.
    pub async fn play_at(&mut self, idx: usize, completed_prev: bool) -> Result<(), String> {
        if idx >= self.queue.len() {
            return Err("индекс за пределами очереди".to_string());
        }
        self.finalize_pending(completed_prev);
        self.queue_index = idx;
        self.play_current().await
    }

    pub async fn advance(&mut self, manual: bool) -> Result<(), String> {
        if self.queue.is_empty() {
            return Ok(());
        }
        let ended = !manual;
        if ended && self.repeat == "one" {
            let total = if self.duration > 0.0 { self.duration } else { self.position };
            self.wave_feedback_current("trackFinished", Some(total));
            self.finalize_pending(true);
            match self.play_current().await {
                Ok(()) => return Ok(()),
                Err(e) => {
                    self.fail_streak += 1;
                    if self.fail_streak >= 5 {
                        self.paused = true;
                        self.status = format!("Не удалось получить поток: {e}");
                        return Ok(());
                    }
                    // fall through to the normal advance below
                }
            }
        }
        if manual {
            self.wave_feedback_current("skip", Some(self.position));
        } else {
            let total = if self.duration > 0.0 { self.duration } else { self.position };
            self.wave_feedback_current("trackFinished", Some(total));
        }
        self.finalize_pending(ended);

        if self.queue_is_wave
            && self.queue_index + 1 >= self.queue.len()
            && self.wave_session_id.is_some()
        {
            if self.wave_loading {
                self.status = "Подгружаю следующую партию волны…".into();
                return Ok(());
            }
            self.wave_pending_next = true;
            self.status = "Подгружаю следующую партию волны…".into();
            return match self.load_more_wave().await {
                Ok(()) => Ok(()),
                Err(e) => {
                    self.fail_streak += 1;
                    self.paused = true;
                    self.status = format!("Не удалось продолжить волну: {e}");
                    Ok(())
                }
            };
        }

        let next = if self.shuffle && self.queue.len() > 1 {
            let mut idx = (self.next_rand() as usize) % self.queue.len();
            if idx == self.queue_index {
                idx = (idx + 1) % self.queue.len();
            }
            idx
        } else if self.queue_index + 1 < self.queue.len() {
            self.queue_index + 1
        } else if manual || self.repeat == "all" {
            0
        } else {
            self.paused = true;
            self.position = self.duration;
            self.status = "Очередь закончилась.".into();
            if let Some(p) = self.player.as_mut() {
                p.set_paused(true);
            }
            return Ok(());
        };
        self.queue_index = next;
        for _attempt in 0..5 {
            match self.play_current().await {
                Ok(()) => return Ok(()),
                Err(e) => {
                    self.fail_streak += 1;
                    if self.fail_streak >= 5 {
                        self.paused = true;
                        self.status = format!("Не удалось получить поток: {e}");
                        return Ok(());
                    }
                    if self.queue_index + 1 < self.queue.len() {
                        self.queue_index += 1;
                        continue;
                    }
                    self.paused = true;
                    self.status = format!("Не удалось получить поток: {e}");
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    pub async fn prev(&mut self) -> Result<(), String> {
        if self.position > 3.0 {
            if self.drop_dead_player() {
                if let Some(p) = self.player.as_mut() {
                    let _ = p.seek(0.0);
                }
                self.position = 0.0;
                return Ok(());
            }
            if self.now_playing.is_some() && !self.queue.is_empty() {
                return self.restart_current_at(0.0, false).await;
            }
            self.position = 0.0;
            return Ok(());
        }
        if self.queue.is_empty() {
            return Ok(());
        }
        self.finalize_pending(false);
        self.queue_index = if self.queue_index == 0 {
            self.queue.len() - 1
        } else {
            self.queue_index - 1
        };
        self.play_current().await
    }

    /// After a resume, verify playback actually moves again. mpv can
    /// accept unpause yet stay internally stuck (stalled stream after a
    /// long pause): the UI flips its icon, the position freezes and
    /// there is no sound. If the position hasn't advanced shortly after
    /// resume, restart the track at the same position.
    fn spawn_resume_watchdog(&mut self) {
        let Some(shared) = self.shared_ref.upgrade() else {
            return;
        };
        let (gen, pid) = (self.play_gen, self.player_id);
        let start_pos = self.position;
        self.handle.spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
            let mut g = shared.lock().await;
            if g.player_id != pid || g.play_gen != gen || g.paused {
                return;
            }
            if g.position <= start_pos + 0.05 && g.duration > g.position + 3.0 {
                let pos = g.position;
                g.status = "Плеер не возобновил воспроизведение — перезапускаю трек…".into();
                let _ = g.restart_current_at(pos, false).await;
            }
        });
    }

    pub async fn toggle_pause(&mut self) -> Result<(), String> {
        // Dead player process (mpv quit at EOF / crashed): resurrect the
        // current track at the saved position instead of flipping a flag
        // that only changes the icon.
        if !self.drop_dead_player() {
            if self.now_playing.is_some() && !self.queue.is_empty() {
                let pos = self.position;
                return self.restart_current_at(pos, false).await;
            }
            self.paused = true;
            return Ok(());
        }
        self.paused = !self.paused;
        let want_paused = self.paused;
        let sent = self
            .player
            .as_mut()
            .map(|p| p.set_paused(want_paused))
            .unwrap_or(false);
        if !sent {
            // No working IPC (no writer / broken pipe): pausing a live
            // process is impossible, so stop it and remember the position;
            // resume restarts the track at that position above.
            if self.paused {
                self.player = None; // Drop kills the process
                self.player_id = 0;
            } else if self.now_playing.is_some() && !self.queue.is_empty() {
                let pos = self.position;
                self.player = None;
                self.player_id = 0;
                return self.restart_current_at(pos, false).await;
            } else {
                self.paused = true;
            }
        } else if !self.paused {
            // Successful resume into a live player: make sure it really
            // starts moving (see spawn_resume_watchdog).
            self.spawn_resume_watchdog();
        }
        Ok(())
    }

    fn build_local_wave_tracks(&mut self) -> Vec<Track> {
        let mut pool: Vec<Track> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for t in self.liked_tracks.iter() {
            if seen.insert(t.ref_id()) {
                pool.push(t.clone());
            }
        }
        if pool.len() < 20 {
            for t in &self.search_cache {
                if seen.insert(t.ref_id()) {
                    pool.push(t.clone());
                }
            }
        }
        for i in (1..pool.len()).rev() {
            let j = (self.next_rand() as usize) % (i + 1);
            pool.swap(i, j);
        }
        pool.truncate(80);
        pool
    }

    fn apply_local_wave(&mut self, pool: Vec<Track>) {
        self.queue = pool;
        self.queue_index = 0;
        self.queue_is_wave = false;
        self.wave_session_id = None;
        self.wave_batch_id = None;
        self.wave_source = "Локальная волна".to_string();
    }

    pub async fn start_wave(&mut self, mood: Option<String>, discover: bool) -> Result<(), String> {
        let acc = self.ensure_account().await.map_err(|_| {
            "«Моя волна» требует входа по токену".to_string()
        })?;
        let _ = acc;
        if self.wave_loading {
            return Ok(());
        }
        let mut seeds: Vec<String> = vec!["user:onyourwave".to_string()];
        if discover {
            seeds.push("settingDiversity:discover".to_string());
        }
        if let Some(m) = mood.as_deref() {
            let seed = match m {
                "fun" => Some("settingMoodEnergy:fun"),
                "active" => Some("settingMoodEnergy:active"),
                "calm" => Some("settingMoodEnergy:calm"),
                "sad" => Some("settingMoodEnergy:sad"),
                _ => None,
            };
            if let Some(s) = seed {
                seeds.push(s.to_string());
            }
        }
        self.wave_seeds = seeds.clone();
        self.wave_loading = true;
        self.status = "Собираю «Мою волну»…".into();
        let history = self.wave_history.clone();
        let client = self.client.clone();
        let result = client.wave_session_new(&seeds, &history).await;
        self.wave_loading = false;
        match result {
            Ok(batch) if !batch.unknown_session && !batch.tracks.is_empty() => {
                self.finalize_pending(false);
                self.wave_session_id = batch.session_id;
                self.wave_batch_id = batch.batch_id;
                self.queue = batch.tracks;
                self.queue_index = 0;
                self.queue_is_wave = true;
                self.wave_source = "Моя волна · Rotor".to_string();
                self.wave_history.clear();
                self.source_context = "wave".to_string();
                self.play_current().await
            }
            Ok(_) => self.start_local_wave("Ротор вернул пустую партию").await,
            Err(e) => self.start_local_wave(&e).await,
        }
    }

    async fn start_local_wave(&mut self, rotor_err: &str) -> Result<(), String> {
        // Refresh liked cache if empty (local wave is built from it).
        if self.liked_tracks.is_empty() {
            if let Ok(acc) = self.ensure_account().await {
                if let Ok((refs, tracks)) = self.client.liked_tracks(acc.uid).await {
                    self.set_liked_cache(&refs, tracks);
                }
            }
        }
        let pool = self.build_local_wave_tracks();
        if pool.is_empty() {
            self.status = format!(
                "Волна недоступна: {rotor_err}. Сначала загрузите «Мне нравится»."
            );
            return Err(self.status.clone());
        }
        self.finalize_pending(false);
        self.apply_local_wave(pool);
        self.source_context = "wave".to_string();
        self.status = format!(
            "Ротор недоступен ({rotor_err}) — локальная волна из вашей коллекции."
        );
        self.play_current().await
    }

    pub async fn load_more_wave(&mut self) -> Result<(), String> {
        let Some(sid) = self.wave_session_id.clone() else {
            return Ok(());
        };
        if self.wave_loading {
            return Ok(());
        }
        self.wave_loading = true;
        let history = self.wave_history.clone();
        let seeds = self.wave_seeds.clone();
        let client = self.client.clone();
        let fresh = match client.wave_session_tracks(&sid, &history).await {
            Ok(batch) if !batch.unknown_session && !batch.tracks.is_empty() => Some(batch),
            _ => match client.wave_session_new(&seeds, &history).await {
                Ok(batch) if !batch.unknown_session && !batch.tracks.is_empty() => Some(batch),
                Ok(_) => None,
                Err(e) => {
                    self.wave_loading = false;
                    self.wave_pending_next = false;
                    self.paused = true;
                    return Err(e);
                }
            },
        };
        self.wave_loading = false;
        let Some(batch) = fresh else {
            self.wave_pending_next = false;
            self.paused = true;
            self.status = "Волна не вернула новых треков.".into();
            return Ok(());
        };
        let old_len = self.queue.len();
        let mut have: HashSet<String> = self.queue.iter().map(|t| t.ref_id()).collect();
        for t in batch.tracks {
            if have.insert(t.ref_id()) {
                self.queue.push(t);
            }
        }
        if batch.session_id.is_some() {
            self.wave_session_id = batch.session_id;
            self.wave_batch_id = batch.batch_id;
        }
        if self.wave_pending_next && self.queue.len() > old_len {
            self.wave_pending_next = false;
            self.queue_index = old_len;
            self.play_current().await
        } else {
            self.wave_pending_next = false;
            Ok(())
        }
    }

    pub fn toggle_like_local(&mut self, track: &Track, liked: bool) {
        let reference = track.ref_id();
        if liked {
            self.liked_ids.insert(reference.clone());
            self.liked_ids.insert(
                reference.split(':').next().unwrap_or("").to_string(),
            );
            if !self.liked_tracks.iter().any(|t| same_track(t, track)) {
                self.liked_tracks.push(track.clone());
            }
        } else {
            self.liked_ids.remove(&reference);
            self.liked_ids.remove(reference.split(':').next().unwrap_or(""));
            self.liked_tracks.retain(|t| !same_track(t, track));
        }
    }
}

fn load_stats_enabled() -> bool {
    let path = crate::config::config_dir().join("settings.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("statsEnabled").and_then(|x| x.as_bool()))
        .unwrap_or(true)
}

pub fn persist_stats_enabled(enabled: bool) {
    let dir = crate::config::config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(
        dir.join("settings.json"),
        format!("{{\"statsEnabled\":{enabled}}}"),
    );
}

/// Background pump: mpv IPC events -> state updates + "player-state" emits.
pub fn spawn_pump(
    handle: AppHandle,
    shared: Arc<tokio::sync::Mutex<Inner>>,
    rx: Receiver<(u64, PlayerEvent)>,
    runtime: Arc<tokio::runtime::Runtime>,
) {
    std::thread::spawn(move || {
        let mut last_emit = std::time::Instant::now();
        while let Ok((pid, ev)) = rx.recv() {
            match ev {
                PlayerEvent::Ended => {
                    let shared = shared.clone();
                    let snap = runtime.block_on(async move {
                        let mut g = shared.lock().await;
                        if g.player_id != pid {
                            return None; // stale event from a previous player instance
                        }
                        // A track that played to (near) its natural end is a
                        // success even if it is very short — don't feed the
                        // circuit breaker with legitimate short tracks.
                        let natural = g.duration > 0.0 && g.position >= g.duration * 0.9;
                        if natural {
                            g.fail_streak = 0;
                        }
                        let rapid = g
                            .play_started_at
                            .map(|t| t.elapsed().as_secs() < 3)
                            .unwrap_or(false);
                        if rapid && !natural {
                            g.fail_streak += 1;
                        }
                        if g.fail_streak >= 5 {
                            g.stop_player();
                            g.paused = true;
                            g.play_started_at = None;
                            g.status = "Поток прерывается (сеть или ссылка на трек). Остановлено после нескольких попыток — нажмите «Следующий» или перезапустите волну.".into();
                        } else {
                            let _ = g.advance(false).await;
                        }
                        Some(g.snapshot())
                    });
                    if let Some(snap) = snap {
                        let _ = handle.emit("player-state", snap);
                        last_emit = std::time::Instant::now();
                    }
                }
                PlayerEvent::Paused(p) => {
                    let shared = shared.clone();
                    let snap = runtime.block_on(async move {
                        let mut g = shared.lock().await;
                        if g.player_id != pid {
                            return None;
                        }
                        g.paused = p;
                        Some(g.snapshot())
                    });
                    if let Some(snap) = snap {
                        let _ = handle.emit("player-state", snap);
                        last_emit = std::time::Instant::now();
                    }
                }
                PlayerEvent::Position(pos) => {
                    let shared = shared.clone();
                    let should_emit = last_emit.elapsed() >= std::time::Duration::from_millis(200);
                    let snap = runtime.block_on(async move {
                        let mut g = shared.lock().await;
                        if g.player_id != pid {
                            return None;
                        }
                        g.position = pos;
                        if pos > 5.0 {
                            g.fail_streak = 0;
                        }
                        if should_emit { Some(g.snapshot()) } else { None }
                    });
                    if let Some(snap) = snap {
                        let _ = handle.emit("player-state", snap);
                        last_emit = std::time::Instant::now();
                    }
                }
            }
        }
    });
}

pub fn emit_state(handle: &AppHandle, snap: &PlayerSnapshot) {
    let _ = handle.emit("player-state", snap.clone());
}
