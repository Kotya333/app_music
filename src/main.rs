//! Yandex Music Rust — быстрый неофициальный клиент на Iced + mpv.
//!
//! Запуск:
//!   yandex-music-rust                  -> GUI
//!   yandex-music-rust --check          -> проверить токен (печать uid/login)
//!   yandex-music-rust --search "текст"-> поиск треков
//!   yandex-music-rust --stream-url ID -> прямая ссылка на поток трека
//!   yandex-music-rust --liked          -> список «Мне нравится»
//!
//! Интерфейс — в духе SoundCloud: тёмная тема, оранжевый акцент,
//! сайдбар + поиск, карточки и строки треков с обложками, «волна»
//! (волноформа из баров), нижний плеер. Никакого стекла и зерна:
//! честный layout на виджетах Iced.

mod api;
mod config;
mod player;

use api::{cover_url, AccountInfo, AlbumInfo, ApiClient, PlaylistSummary, SearchData, Track};
use iced::font::{Font, Weight};
use iced::widget::image::Handle as ImageHandle;
use iced::widget::{
    button, column, container, horizontal_space, image, row, scrollable, slider, text,
    text_input, vertical_space, Column, Row, Space,
};
use iced::{
    alignment::Alignment, Application, Background, Border, Color, Command, Element, Length,
    Settings, Subscription, Theme,
};
use player::{MpvPlayer, PlayerEvent};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const OAUTH_URL: &str =
    "https://oauth.yandex.ru/authorize?response_type=token&client_id=23cabbbdc6cd418abb4b39c32c41195d";

const MOODS: [&str; 7] = [
    "Бодрое", "Спокойное", "Весёлое", "Грустное", "Для работы", "Для прогулки", "Незнакомое",
];

// ---------------- colors (SoundCloud-ish dark) ----------------

fn rgb8(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}
fn bg_color() -> Color { rgb8(18, 18, 18) }
fn panel_color() -> Color { rgb8(28, 28, 28) }
fn card_color() -> Color { rgb8(35, 35, 35) }
fn hover_color() -> Color { rgb8(44, 44, 44) }
fn border_color() -> Color { rgb8(46, 46, 46) }
fn text_color() -> Color { rgb8(245, 245, 245) }
fn muted_color() -> Color { rgb8(170, 170, 170) }
fn faint_color() -> Color { rgb8(110, 110, 110) }

const ACCENTS: [(u8, u8, u8, &str); 4] = [
    (255, 87, 0, "SoundCloud"),
    (120, 200, 255, "Небо"),
    (160, 230, 90, "Лайм"),
    (190, 140, 255, "Фиолет"),
];

// ---------------- internal messages from background tasks ----------------

enum Msg {
    AccountReady(AccountInfo),
    AccountFailed(String),
    LikedLoaded { refs: Vec<String>, tracks: Vec<Track> },
    PlaylistsLoaded(Vec<PlaylistSummary>),
    PlaylistLoaded { title: String, tracks: Vec<Track> },
    SearchLoaded(Box<SearchData>),
    AlbumLoaded(Box<AlbumInfo>),
    ArtistLoaded { name: String, tracks: Vec<Track> },
    StreamResolved { track: Track, url: String },
    CoverLoaded { url: String, bytes: Option<Vec<u8>> },
    LikeToggled { track: Track, liked: bool },
    LyricsLoaded { track_id: String, lines: Option<Vec<String>> },
    WaveLoaded { session_id: Option<String>, batch_id: Option<String>, tracks: Vec<Track>, append: bool },
    WaveFailed(String),
    Error(String),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum ListKind {
    Liked,
    Playlist,
    Search,
    Album,
    Artist,
    Wave,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum RepeatMode {
    Off,
    All,
    One,
}

#[derive(Clone, PartialEq, Debug)]
enum View {
    Wave,
    Collection,
    Liked,
    Playlist { uid: u64, kind: u64, title: String },
    Search,
    Album { id: String },
    Artist { id: String, name: String },
    Lyrics,
    Settings,
}

fn same_track(a: &Track, b: &Track) -> bool {
    a.ref_id() == b.ref_id() || (!a.id.is_empty() && a.id == b.id && a.album_title() == b.album_title())
}

fn fmt_time(secs: f32) -> String {
    let secs = if secs.is_finite() { secs.max(0.0) } else { 0.0 };
    let s = secs as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn fmt_duration_ms(ms: i64) -> String {
    if ms <= 0 {
        "—".to_string()
    } else {
        fmt_time((ms / 1000) as f32)
    }
}

fn truncate_str(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max).collect();
        out.push('…');
        out
    }
}

fn bold() -> Font {
    Font { weight: Weight::Bold, ..Font::DEFAULT }
}

// ---------------- Iced messages ----------------

#[derive(Debug, Clone)]
enum Message {
    Tick,
    Nav(View),
    SearchChanged(String),
    SearchSubmitted,
    PlayTrack { kind: ListKind, index: usize },
    PlayList { kind: ListKind, shuffled: bool },
    LikeTrack { kind: ListKind, index: usize },
    HeroPlay,
    TogglePause,
    Next,
    Prev,
    LikeCurrent,
    ShuffleToggled,
    RepeatCycled,
    SeekChanged(f32),
    SeekTo(f32),
    VolumeChanged(f32),
    MoodToggled(usize),
    StartWave,
    TokenChanged(String),
    LoginSubmitted,
    GuestClicked,
    SignOutClicked,
    ReloadLibrary,
    AccentPicked(usize),
    OpenPlaylist(usize),
    OpenAlbum(String),
    OpenArtist(String, String),
}

// ---------------- app state ----------------

struct App {
    runtime: tokio::runtime::Runtime,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    player_tx: Sender<PlayerEvent>,
    player_rx: Receiver<PlayerEvent>,

    client: Option<ApiClient>,
    account: Option<AccountInfo>,
    token_input: String,
    busy: bool,
    status: String,

    view: View,
    liked_tracks: Vec<Track>,
    liked_ids: HashSet<String>,
    liked_refs_count: usize,
    library_loading: bool,
    library_requested: bool,
    liked_error: Option<String>,
    playlists_error: Option<String>,
    playlists: Vec<PlaylistSummary>,
    playlist_tracks: Vec<Track>,
    search_query: String,
    search_data: Option<SearchData>,
    album_info: Option<AlbumInfo>,
    artist_tracks: Vec<Track>,

    covers: HashMap<String, ImageHandle>,
    pending_covers: HashSet<String>,

    selected_track: Option<Track>,
    accent_idx: usize,

    moods_on: [bool; 7],
    lyrics_cache: HashMap<String, Vec<String>>,
    lyrics_tried: HashSet<String>,
    lyrics_pending: Option<String>,

    player: Option<MpvPlayer>,
    player_volume: f32,
    now_playing: Option<Track>,
    queue: Vec<Track>,
    queue_index: usize,
    queue_is_wave: bool,
    wave_session_id: Option<String>,
    wave_batch_id: Option<String>,
    wave_loading: bool,
    wave_pending_next: bool,
    wave_seeds: Vec<String>,
    wave_source: String,
    wave_error: Option<String>,
    wave_history: Vec<String>,
    position: f32,
    duration: f32,
    paused: bool,
    shuffle: bool,
    repeat: RepeatMode,
    rand_state: u64,
}

impl App {
    fn accent(&self) -> Color {
        let (r, g, b, _) = ACCENTS[self.accent_idx.min(ACCENTS.len() - 1)];
        rgb8(r, g, b)
    }

    fn spawn<F>(&self, fut: F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        self.runtime.spawn(fut);
    }

    fn next_rand(&mut self) -> u64 {
        let mut x = self.rand_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rand_state = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }

    fn needs_login(&self) -> bool {
        self.client.is_none()
    }

    fn player_duration(&self) -> f32 {
        if self.duration > 0.0 {
            self.duration
        } else {
            self.now_playing
                .as_ref()
                .map(|t| (t.duration_ms / 1000) as f32)
                .unwrap_or(0.0)
        }
    }

    fn display_track(&self) -> Option<Track> {
        self.now_playing.clone().or_else(|| self.selected_track.clone()).or_else(|| {
            if self.queue_is_wave {
                self.queue.first().cloned()
            } else {
                None
            }
        }).or_else(|| self.liked_tracks.first().cloned()).or_else(|| {
            self.search_data.as_ref().and_then(|d| d.tracks.first().cloned())
        })
    }

    fn display_is_now(&self, t: &Track) -> bool {
        self.now_playing.as_ref().map(|n| same_track(n, t)).unwrap_or(false)
    }

    fn is_liked(&self, track: &Track) -> bool {
        self.liked_ids.contains(&track.ref_id()) || self.liked_ids.contains(&track.id)
    }

    // ---------- backend actions (spawn internal tasks) ----------

    fn refresh_account(&mut self) {
        let Some(client) = self.client.clone() else { return };
        self.busy = true;
        self.status = "Проверяю токен…".into();
        let tx = self.tx.clone();
        self.spawn(async move {
            match client.account_status().await {
                Ok(info) => {
                    let _ = tx.send(Msg::AccountReady(info));
                }
                Err(e) => {
                    let _ = tx.send(Msg::AccountFailed(e));
                }
            }
        });
    }

    fn load_library(&mut self, uid: u64) {
        let Some(client) = self.client.clone() else { return };
        self.busy = true;
        self.library_loading = true;
        self.library_requested = true;
        self.liked_error = None;
        self.playlists_error = None;
        let tx = self.tx.clone();
        let tx2 = self.tx.clone();
        let client2 = client.clone();
        self.spawn(async move {
            match client.liked_tracks(uid).await {
                Ok((refs, tracks)) => {
                    let _ = tx.send(Msg::LikedLoaded { refs, tracks });
                }
                Err(e) => {
                    let _ = tx.send(Msg::Error(format!("Не загрузить «Мне нравится»: {e}")));
                }
            }
        });
        self.spawn(async move {
            match client2.user_playlists(uid).await {
                Ok(list) => {
                    let _ = tx2.send(Msg::PlaylistsLoaded(list));
                }
                Err(e) => {
                    let _ = tx2.send(Msg::Error(format!("Не загрузить плейлисты: {e}")));
                }
            }
        });
    }

    fn open_playlist(&mut self, summary: PlaylistSummary) {
        let Some(client) = self.client.clone() else { return };
        self.view = View::Playlist {
            uid: summary.uid,
            kind: summary.kind,
            title: summary.title.clone(),
        };
        self.playlist_tracks.clear();
        self.busy = true;
        self.status = format!("Загружаю плейлист «{}»…", summary.title);
        let tx = self.tx.clone();
        self.spawn(async move {
            match client.playlist_tracks(summary.uid, summary.kind).await {
                Ok((title, tracks)) => {
                    let _ = tx.send(Msg::PlaylistLoaded { title, tracks });
                }
                Err(e) => {
                    let _ = tx.send(Msg::Error(format!("Не загрузить плейлист: {e}")));
                }
            }
        });
    }

    fn do_search(&mut self, query: String) {
        let Some(client) = self.client.clone() else { return };
        self.view = View::Search;
        self.busy = true;
        self.status = format!("Ищу «{query}»…");
        let tx = self.tx.clone();
        self.spawn(async move {
            match client.search(&query).await {
                Ok(data) => {
                    let _ = tx.send(Msg::SearchLoaded(Box::new(data)));
                }
                Err(e) => {
                    let _ = tx.send(Msg::Error(format!("Поиск не удался: {e}")));
                }
            }
        });
    }

    fn open_album(&mut self, album_id: String) {
        let Some(client) = self.client.clone() else { return };
        self.view = View::Album { id: album_id.clone() };
        self.album_info = None;
        self.busy = true;
        self.status = "Загружаю альбом…".into();
        let tx = self.tx.clone();
        self.spawn(async move {
            match client.album_with_tracks(&album_id).await {
                Ok(info) => {
                    let _ = tx.send(Msg::AlbumLoaded(Box::new(info)));
                }
                Err(e) => {
                    let _ = tx.send(Msg::Error(format!("Не загрузить альбом: {e}")));
                }
            }
        });
    }

    fn open_artist(&mut self, artist_id: String, fallback_name: String) {
        let Some(client) = self.client.clone() else { return };
        self.view = View::Artist { id: artist_id.clone(), name: fallback_name };
        self.artist_tracks.clear();
        self.busy = true;
        self.status = "Загружаю исполнителя…".into();
        let tx = self.tx.clone();
        self.spawn(async move {
            match client.artist_tracks(&artist_id).await {
                Ok((name, tracks)) => {
                    let _ = tx.send(Msg::ArtistLoaded { name, tracks });
                }
                Err(e) => {
                    let _ = tx.send(Msg::Error(format!("Не загрузить исполнителя: {e}")));
                }
            }
        });
    }

    fn login_with_token_input(&mut self) {
        let token = self.token_input.trim().to_string();
        if token.is_empty() {
            self.status = "Вставьте OAuth-токен.".into();
            return;
        }
        if let Err(e) = config::save_token(&token) {
            self.status = e;
            return;
        }
        self.client = Some(ApiClient::new(Some(token)));
        self.account = None;
        self.library_requested = false;
        self.refresh_account();
    }

    fn continue_as_guest(&mut self) {
        self.client = Some(ApiClient::anonymous());
        self.account = None;
        self.status = "Гость: каталог и поиск доступны, полные треки — только с токеном и Плюсом.".into();
    }

    fn sign_out(&mut self) {
        config::clear_token();
        self.stop_player();
        self.client = None;
        self.account = None;
        self.liked_tracks.clear();
        self.liked_ids.clear();
        self.playlists.clear();
        self.playlist_tracks.clear();
        self.queue.clear();
        self.queue_index = 0;
        self.queue_is_wave = false;
        self.wave_session_id = None;
        self.wave_batch_id = None;
        self.wave_loading = false;
        self.wave_pending_next = false;
        self.wave_history.clear();
        self.liked_refs_count = 0;
        self.library_loading = false;
        self.library_requested = false;
        self.liked_error = None;
        self.playlists_error = None;
        self.now_playing = None;
        self.selected_track = None;
        self.token_input.clear();
        self.view = View::Wave;
        self.status = "Вы вышли. Токен удалён с диска.".into();
    }

    // ---------- lists / playback ----------

    fn search_tracks(&self) -> Vec<Track> {
        self.search_data.as_ref().map(|d| d.tracks.clone()).unwrap_or_default()
    }

    fn list_clone(&self, kind: ListKind) -> Vec<Track> {
        match kind {
            ListKind::Liked => self.liked_tracks.clone(),
            ListKind::Playlist => self.playlist_tracks.clone(),
            ListKind::Search => self.search_tracks(),
            ListKind::Album => self.album_info.as_ref().map(|a| a.tracks.clone()).unwrap_or_default(),
            ListKind::Artist => self.artist_tracks.clone(),
            ListKind::Wave => self.queue.clone(),
        }
    }

    fn list_len(&self, kind: ListKind) -> usize {
        match kind {
            ListKind::Liked => self.liked_tracks.len(),
            ListKind::Playlist => self.playlist_tracks.len(),
            ListKind::Search => self.search_data.as_ref().map(|d| d.tracks.len()).unwrap_or(0),
            ListKind::Album => self.album_info.as_ref().map(|a| a.tracks.len()).unwrap_or(0),
            ListKind::Artist => self.artist_tracks.len(),
            ListKind::Wave => self.queue.len(),
        }
    }

    fn track_at(&self, kind: ListKind, idx: usize) -> Option<Track> {
        match kind {
            ListKind::Liked => self.liked_tracks.get(idx).cloned(),
            ListKind::Playlist => self.playlist_tracks.get(idx).cloned(),
            ListKind::Search => self.search_data.as_ref().and_then(|d| d.tracks.get(idx).cloned()),
            ListKind::Album => self.album_info.as_ref().and_then(|a| a.tracks.get(idx).cloned()),
            ListKind::Artist => self.artist_tracks.get(idx).cloned(),
            ListKind::Wave => self.queue.get(idx).cloned(),
        }
    }

    fn play_track(&mut self, track: &Track, kind: ListKind) {
        self.selected_track = Some(track.clone());
        self.queue_is_wave = false;
        self.wave_pending_next = false;
        self.queue = self.list_clone(kind);
        if let Some(pos) = self.queue.iter().position(|t| same_track(t, track)) {
            self.queue_index = pos;
        }
        self.play_current_index();
    }

    fn play_single(&mut self, track: &Track) {
        self.selected_track = Some(track.clone());
        self.queue_is_wave = false;
        self.wave_pending_next = false;
        self.queue = vec![track.clone()];
        self.queue_index = 0;
        self.play_current_index();
    }

    fn play_list_from(&mut self, kind: ListKind, shuffled: bool) {
        let list = self.list_clone(kind);
        if list.is_empty() {
            return;
        }
        if shuffled {
            self.shuffle = true;
        }
        self.queue = list;
        self.queue_is_wave = false;
        self.wave_pending_next = false;
        self.queue_index = if shuffled && !self.queue.is_empty() {
            (self.next_rand() as usize) % self.queue.len()
        } else {
            0
        };
        self.selected_track = self.queue.get(self.queue_index).cloned();
        self.play_current_index();
    }

    fn play_display(&mut self) {
        let Some(display) = self.display_track() else { return };
        if self.display_is_now(&display) && self.player.is_some() {
            self.toggle_pause();
            return;
        }
        if self.queue_is_wave {
            if let Some(pos) = self.queue.iter().position(|t| same_track(t, &display)) {
                self.queue_index = pos;
                self.play_current_index();
                return;
            }
        }
        if let Some(pos) = self.liked_tracks.iter().position(|x| same_track(x, &display)) {
            let tr = self.liked_tracks[pos].clone();
            self.play_track(&tr, ListKind::Liked);
        } else if let Some(pos) = self.queue.iter().position(|x| same_track(x, &display)) {
            self.queue_index = pos;
            self.play_current_index();
        } else {
            self.play_single(&display);
        }
    }

    fn play_current_index(&mut self) {
        let Some(track) = self.queue.get(self.queue_index).cloned() else { return };
        let Some(client) = self.client.clone() else {
            self.status = "Сначала войдите по токену.".into();
            return;
        };
        self.now_playing = Some(track.clone());
        self.selected_track = Some(track.clone());
        self.position = 0.0;
        self.duration = if track.duration_ms > 0 { (track.duration_ms / 1000) as f32 } else { 0.0 };
        self.paused = false;
        self.busy = true;
        self.status = format!("Получаю поток: {} — {}", track.artists_name(), track.title);
        if track.cover_uri().is_some() {
            self.ensure_cover_track(&track, true);
        }
        if self.queue_is_wave {
            let rr = track.ref_id();
            if !self.wave_history.contains(&rr) {
                self.wave_history.push(rr);
            }
            if self.wave_history.len() > 500 {
                let drop = self.wave_history.len() - 500;
                self.wave_history.drain(..drop);
            }
        }
        let tx = self.tx.clone();
        let wave_fb = if self.queue_is_wave {
            self.wave_session_id
                .clone()
                .map(|sid| (sid, self.wave_batch_id.clone(), track.ref_id()))
        } else {
            None
        };
        self.spawn(async move {
            if let Some((sid, batch, tref)) = wave_fb {
                let _ = client
                    .wave_feedback(&sid, "trackStarted", Some(&tref), None, batch.as_deref())
                    .await;
            }
            match client.stream_url(&track.id).await {
                Ok(url) => {
                    let _ = tx.send(Msg::StreamResolved { track, url });
                }
                Err(e) => {
                    let _ = tx.send(Msg::Error(format!("Не получить поток: {e}")));
                }
            }
        });
    }

    fn toggle_pause(&mut self) {
        let Some(player) = self.player.as_mut() else { return };
        self.paused = !self.paused;
        player.set_paused(self.paused);
    }

    fn stop_player(&mut self) {
        if let Some(mut p) = self.player.take() {
            p.stop();
        }
        self.paused = false;
    }

    fn wave_feedback_current(&mut self, event: &str, total: Option<f32>) {
        if !self.queue_is_wave {
            return;
        }
        let Some(sid) = self.wave_session_id.clone() else { return };
        let Some(client) = self.client.clone() else { return };
        let Some(now) = self.now_playing.clone() else { return };
        let batch = self.wave_batch_id.clone();
        let r = now.ref_id();
        let ev = event.to_string();
        self.spawn(async move {
            let _ = client.wave_feedback(&sid, &ev, Some(&r), total, batch.as_deref()).await;
        });
    }

    fn advance(&mut self, manual: bool) {
        if self.queue.is_empty() {
            return;
        }
        if !manual && self.repeat == RepeatMode::One {
            let total = self.player_duration();
            self.wave_feedback_current("trackFinished", Some(if total > 0.0 { total } else { self.position }));
            self.play_current_index();
            return;
        }
        if manual {
            self.wave_feedback_current("skip", Some(self.position));
        } else {
            let total = self.player_duration();
            self.wave_feedback_current("trackFinished", Some(if total > 0.0 { total } else { self.position }));
        }
        if self.queue_is_wave
            && self.queue_index + 1 >= self.queue.len()
            && self.wave_session_id.is_some()
        {
            if self.wave_loading {
                self.status = "Подгружаю следующую партию волны…".into();
                return;
            }
            self.wave_pending_next = true;
            self.status = "Подгружаю следующую партию волны…".into();
            self.load_more_wave();
            return;
        }
        let next = if self.shuffle && self.queue.len() > 1 {
            let mut idx = (self.next_rand() as usize) % self.queue.len();
            if idx == self.queue_index {
                idx = (idx + 1) % self.queue.len();
            }
            idx
        } else if self.queue_index + 1 < self.queue.len() {
            self.queue_index + 1
        } else if manual || self.repeat == RepeatMode::All {
            0
        } else {
            self.paused = true;
            self.position = self.duration;
            self.status = "Очередь закончилась.".into();
            return;
        };
        self.queue_index = next;
        self.play_current_index();
    }

    fn prev_track(&mut self) {
        if self.position > 3.0 {
            if let Some(p) = self.player.as_mut() {
                p.seek(0.0);
            }
            self.position = 0.0;
            return;
        }
        if self.queue.is_empty() {
            return;
        }
        self.queue_index = if self.queue_index == 0 {
            self.queue.len() - 1
        } else {
            self.queue_index - 1
        };
        self.play_current_index();
    }

    fn toggle_like(&mut self, track: &Track) {
        let Some(uid) = self.account.as_ref().map(|a| a.uid) else {
            self.status = "Нужен вход по токену, чтобы ставить лайки.".into();
            return;
        };
        let Some(client) = self.client.clone() else { return };
        let reference = track.ref_id();
        let liked = self.liked_ids.contains(&reference) || self.liked_ids.contains(&track.id);
        let desired = !liked;
        let tx = self.tx.clone();
        let track_owned = track.clone();
        let wave_fb = if self.queue_is_wave
            && self.now_playing.as_ref().map(|n| same_track(n, track)).unwrap_or(false)
        {
            self.wave_session_id.clone().map(|sid| (sid, self.wave_batch_id.clone()))
        } else {
            None
        };
        self.spawn(async move {
            let res = if desired {
                client.like_track(uid, &reference).await
            } else {
                client.unlike_track(uid, &reference).await
            };
            match res {
                Ok(()) => {
                    if let Some((sid, batch)) = wave_fb {
                        let _ = client
                            .wave_feedback(
                                &sid,
                                if desired { "like" } else { "unlike" },
                                Some(&reference),
                                None,
                                batch.as_deref(),
                            )
                            .await;
                    }
                    let _ = tx.send(Msg::LikeToggled { track: track_owned, liked: desired });
                }
                Err(e) => {
                    let _ = tx.send(Msg::Error(format!("Лайк не применился: {e}")));
                }
            }
        });
    }

    // ---------- wave ----------

    fn build_local_wave_tracks(&mut self) -> Vec<Track> {
        let mut pool: Vec<Track> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for t in self.liked_tracks.iter() {
            if seen.insert(t.ref_id()) {
                pool.push(t.clone());
            }
        }
        if pool.len() < 20 {
            for t in self.search_tracks() {
                if seen.insert(t.ref_id()) {
                    pool.push(t);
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

    fn start_wave(&mut self) {
        let Some(client) = self.client.clone() else {
            self.status = "Сначала войдите по токену — «Моя волна» персональная.".into();
            return;
        };
        if self.account.is_none() {
            self.status = "«Моя волна» требует входа по токену.".into();
            return;
        }
        if self.wave_loading {
            return;
        }
        let mut seeds: Vec<String> = vec!["user:onyourwave".to_string()];
        if self.moods_on[6] {
            seeds.push("settingDiversity:discover".to_string());
        }
        let mood_seed = [
            (2usize, "settingMoodEnergy:fun"),
            (0, "settingMoodEnergy:active"),
            (1, "settingMoodEnergy:calm"),
            (3, "settingMoodEnergy:sad"),
        ]
        .iter()
        .find(|(i, _)| self.moods_on[*i])
        .map(|(_, seed)| seed.to_string());
        if let Some(seed) = mood_seed {
            seeds.push(seed);
        }
        self.wave_seeds = seeds.clone();
        self.wave_loading = true;
        self.wave_error = None;
        self.busy = true;
        self.status = "Собираю «Мою волну»…".into();
        let history = self.wave_history.clone();
        let tx = self.tx.clone();
        self.spawn(async move {
            match client.wave_session_new(&seeds, &history).await {
                Ok(batch) if !batch.unknown_session && !batch.tracks.is_empty() => {
                    let _ = tx.send(Msg::WaveLoaded {
                        session_id: batch.session_id,
                        batch_id: batch.batch_id,
                        tracks: batch.tracks,
                        append: false,
                    });
                }
                Ok(_) => {
                    let _ = tx.send(Msg::WaveFailed("Ротор вернул пустую партию".into()));
                }
                Err(e) => {
                    let _ = tx.send(Msg::WaveFailed(e));
                }
            }
        });
    }

    fn load_more_wave(&mut self) {
        let Some(client) = self.client.clone() else { return };
        let Some(sid) = self.wave_session_id.clone() else { return };
        if self.wave_loading {
            return;
        }
        self.wave_loading = true;
        self.busy = true;
        let history = self.wave_history.clone();
        let seeds = self.wave_seeds.clone();
        let tx = self.tx.clone();
        self.spawn(async move {
            let fresh = match client.wave_session_tracks(&sid, &history).await {
                Ok(batch) if !batch.unknown_session && !batch.tracks.is_empty() => Some(batch),
                _ => match client.wave_session_new(&seeds, &history).await {
                    Ok(batch) if !batch.unknown_session && !batch.tracks.is_empty() => Some(batch),
                    Ok(_) => None,
                    Err(e) => {
                        let _ = tx.send(Msg::WaveFailed(e));
                        None
                    }
                },
            };
            if let Some(batch) = fresh {
                let _ = tx.send(Msg::WaveLoaded {
                    session_id: batch.session_id,
                    batch_id: batch.batch_id,
                    tracks: batch.tracks,
                    append: true,
                });
            }
        });
    }

    // ---------- covers ----------

    fn ensure_cover_url(&mut self, url: String) {
        if self.covers.contains_key(&url) || self.pending_covers.contains(&url) {
            return;
        }
        let Some(client) = self.client.clone() else { return };
        self.pending_covers.insert(url.clone());
        let tx = self.tx.clone();
        self.spawn(async move {
            let bytes = client.cover_bytes(&url).await.ok();
            let _ = tx.send(Msg::CoverLoaded { url, bytes });
        });
    }

    fn ensure_cover_track(&mut self, track: &Track, large: bool) {
        let Some(uri) = track.cover_uri() else { return };
        if large {
            if let Some(u) = cover_url(&uri, "480x480") {
                self.ensure_cover_url(u);
            }
        }
        if let Some(u) = cover_url(&uri, "200x200") {
            self.ensure_cover_url(u);
        }
    }

    fn cover_handle(&self, track: &Track, large: bool) -> Option<ImageHandle> {
        let uri = track.cover_uri()?;
        if large {
            if let Some(u) = cover_url(&uri, "480x480") {
                if let Some(h) = self.covers.get(&u) {
                    return Some(h.clone());
                }
            }
        }
        let u = cover_url(&uri, "200x200")?;
        self.covers.get(&u).cloned()
    }

    fn load_covers_for_visible(&mut self) {
        let mut tracks: Vec<Track> = Vec::new();
        match &self.view {
            View::Wave => {
                tracks.extend(self.queue.iter().take(48).cloned());
                if let Some(t) = self.display_track() {
                    tracks.push(t);
                }
            }
            View::Liked => tracks.extend(self.liked_tracks.iter().take(90).cloned()),
            View::Playlist { .. } => tracks.extend(self.playlist_tracks.iter().take(90).cloned()),
            View::Search => tracks.extend(self.search_tracks().iter().take(50).cloned()),
            View::Album { .. } => {
                if let Some(a) = &self.album_info {
                    tracks.extend(a.tracks.iter().take(90).cloned());
                }
            }
            View::Artist { .. } => tracks.extend(self.artist_tracks.iter().take(90).cloned()),
            _ => {}
        }
        if let Some(t) = &self.now_playing {
            let t = t.clone();
            self.ensure_cover_track(&t, true);
        }
        for t in &tracks {
            self.ensure_cover_track(t, false);
        }
    }

    // ---------- internal message processing ----------

    fn process_internal(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::AccountReady(info) => {
                    self.busy = false;
                    let login = if info.login.is_empty() {
                        format!("uid {}", info.uid)
                    } else {
                        info.login.clone()
                    };
                    self.status = format!("Вы вошли как {login}. Загружаю библиотеку…");
                    self.account = Some(info);
                    if let Some(uid) = self.account.as_ref().map(|a| a.uid) {
                        self.load_library(uid);
                    }
                }
                Msg::AccountFailed(e) => {
                    self.busy = false;
                    self.status = format!("Не удалось войти: {e}");
                    self.client = None;
                }
                Msg::LikedLoaded { refs, tracks } => {
                    self.busy = false;
                    self.library_loading = false;
                    self.liked_error = None;
                    self.liked_ids = refs.iter().cloned().collect();
                    for r in &refs {
                        self.liked_ids.insert(r.split(':').next().unwrap_or(r).to_string());
                    }
                    let n = tracks.len();
                    self.liked_refs_count = refs.len();
                    self.liked_tracks = tracks;
                    self.status = if n < refs.len() {
                        format!("«Мне нравится»: загружено {n} из {} треков.", refs.len())
                    } else {
                        format!("«Мне нравится»: {n} треков.")
                    };
                }
                Msg::PlaylistsLoaded(list) => {
                    self.library_loading = false;
                    self.playlists_error = None;
                    self.playlists = list;
                }
                Msg::PlaylistLoaded { title, tracks } => {
                    self.busy = false;
                    self.playlist_tracks = tracks;
                    if let View::Playlist { title: t, .. } = &mut self.view {
                        if !title.is_empty() {
                            *t = title;
                        }
                    }
                    self.status = format!("Плейлист загружен: {} треков.", self.playlist_tracks.len());
                }
                Msg::SearchLoaded(data) => {
                    self.busy = false;
                    self.status = format!(
                        "Нашлось треков: {}, альбомов: {}, исполнителей: {}.",
                        data.tracks.len(),
                        data.albums.len(),
                        data.artists.len()
                    );
                    self.search_data = Some(*data);
                }
                Msg::AlbumLoaded(info) => {
                    self.busy = false;
                    self.status = format!("Альбом: {} треков.", info.tracks.len());
                    self.album_info = Some(*info);
                }
                Msg::ArtistLoaded { name, tracks } => {
                    self.busy = false;
                    self.artist_tracks = tracks;
                    if let View::Artist { name: n, .. } = &mut self.view {
                        if !name.is_empty() {
                            *n = name;
                        }
                    }
                }
                Msg::StreamResolved { track, url } => {
                    self.busy = false;
                    self.stop_player();
                    match MpvPlayer::start(&url, self.player_tx.clone()) {
                        Ok(mut p) => {
                            p.set_volume(self.player_volume);
                            self.player = Some(p);
                            self.paused = false;
                            self.position = 0.0;
                            if track.duration_ms > 0 {
                                self.duration = (track.duration_ms / 1000) as f32;
                            }
                            self.status = format!("Играет: {} — {}", track.artists_name(), track.title);
                        }
                        Err(e) => {
                            self.status = e;
                        }
                    }
                }
                Msg::CoverLoaded { url, bytes } => {
                    self.pending_covers.remove(&url);
                    if let Some(bytes) = bytes {
                        if !bytes.is_empty() {
                            self.covers.insert(url, ImageHandle::from_memory(bytes));
                        }
                    }
                }
                Msg::LikeToggled { track, liked } => {
                    let reference = track.ref_id();
                    if liked {
                        self.liked_ids.insert(reference.clone());
                        self.liked_ids.insert(reference.split(':').next().unwrap_or("").to_string());
                        if !self.liked_tracks.iter().any(|t| same_track(t, &track)) {
                            self.liked_tracks.push(track);
                        }
                    } else {
                        self.liked_ids.remove(&reference);
                        self.liked_ids.remove(reference.split(':').next().unwrap_or(""));
                        self.liked_tracks.retain(|t| !same_track(t, &track));
                    }
                }
                Msg::LyricsLoaded { track_id, lines } => {
                    self.lyrics_tried.insert(track_id.clone());
                    self.lyrics_pending = None;
                    if let Some(lines) = lines {
                        self.lyrics_cache.insert(track_id, lines);
                    }
                }
                Msg::WaveLoaded { session_id, batch_id, tracks, append } => {
                    self.wave_loading = false;
                    self.busy = false;
                    self.wave_error = None;
                    if append {
                        let old_len = self.queue.len();
                        let mut have: HashSet<String> = self.queue.iter().map(|t| t.ref_id()).collect();
                        for t in tracks {
                            if have.insert(t.ref_id()) {
                                self.queue.push(t);
                            }
                        }
                        if session_id.is_some() {
                            self.wave_session_id = session_id;
                            self.wave_batch_id = batch_id;
                        }
                        if self.wave_pending_next && self.queue.len() > old_len {
                            self.wave_pending_next = false;
                            self.queue_is_wave = true;
                            self.wave_source = "Моя волна · Rotor".to_string();
                            self.queue_index = old_len;
                            self.play_current_index();
                        } else {
                            self.wave_pending_next = false;
                            self.status = "Волна не вернула новых треков.".into();
                        }
                    } else {
                        self.wave_session_id = session_id;
                        self.wave_batch_id = batch_id;
                        self.queue = tracks;
                        self.queue_index = 0;
                        self.queue_is_wave = true;
                        self.wave_source = if self.wave_session_id.is_some() {
                            "Моя волна · Rotor".to_string()
                        } else {
                            "Локальная волна".to_string()
                        };
                        self.wave_history.clear();
                        self.play_current_index();
                    }
                }
                Msg::WaveFailed(e) => {
                    self.wave_loading = false;
                    self.busy = false;
                    self.wave_pending_next = false;
                    self.wave_error = Some(e.clone());
                    let local = self.build_local_wave_tracks();
                    if local.is_empty() {
                        self.status = format!(
                            "Волна недоступна: {e}. Сначала загрузите «Мне нравится» или плейлисты."
                        );
                    } else {
                        self.queue = local;
                        self.queue_index = 0;
                        self.queue_is_wave = false;
                        self.wave_session_id = None;
                        self.wave_batch_id = None;
                        self.wave_source = "Локальная волна".to_string();
                        self.status = format!(
                            "Ротор недоступен ({e}) — включил локальную волну из вашей коллекции."
                        );
                        self.play_current_index();
                    }
                }
                Msg::Error(e) => {
                    self.busy = false;
                    self.wave_loading = false;
                    if e.starts_with("Не загрузить «Мне нравится»") {
                        self.library_loading = false;
                        self.liked_error = Some(e.clone());
                    } else if e.starts_with("Не загрузить плейлисты") {
                        self.library_loading = false;
                        self.playlists_error = Some(e.clone());
                    }
                    self.status = e;
                }
            }
        }
    }

    fn process_player_events(&mut self) {
        while let Ok(ev) = self.player_rx.try_recv() {
            match ev {
                PlayerEvent::Ended => {
                    self.advance(false);
                }
                PlayerEvent::Position(pos) => {
                    self.position = pos;
                }
                PlayerEvent::Paused(p) => {
                    self.paused = p;
                }
            }
        }
    }

    fn ensure_lyrics_fetch(&mut self) {
        if !matches!(self.view, View::Lyrics) {
            return;
        }
        let Some(t) = self.now_playing.clone() else { return };
        if self.lyrics_tried.contains(&t.id) || self.lyrics_pending.as_deref() == Some(t.id.as_str()) {
            return;
        }
        let Some(client) = self.client.clone() else { return };
        self.lyrics_pending = Some(t.id.clone());
        let tx = self.tx.clone();
        let tid = t.id.clone();
        self.spawn(async move {
            let lines = client.lyrics(&tid).await.ok();
            let _ = tx.send(Msg::LyricsLoaded { track_id: tid, lines });
        });
    }
}

// ---------------- small style helpers ----------------

fn radius_border(radius: f32, color: Color, width: f32) -> Border {
    Border { color, width, radius: radius.into() }
}

fn card_appearance() -> container::Appearance {
    container::Appearance {
        background: Some(Background::Color(card_color())),
        border: radius_border(12.0, border_color(), 1.0),
        ..Default::default()
    }
}

fn panel_appearance() -> container::Appearance {
    container::Appearance {
        background: Some(Background::Color(panel_color())),
        border: radius_border(12.0, border_color(), 1.0),
        ..Default::default()
    }
}

fn t(s: impl Into<String>, size: f32, color: Color) -> Element<'static, Message> {
    text(s.into()).size(size).style(color).into()
}

fn tb(s: impl Into<String>, size: f32, color: Color) -> Element<'static, Message> {
    text(s.into()).size(size).style(color).font(bold()).into()
}

fn pill_button(
    label: String,
    msg: Message,
    primary: bool,
    accent: Color,
) -> Element<'static, Message> {
    let (bgc, fg) = if primary {
        (accent, rgb8(17, 17, 17))
    } else {
        (hover_color(), text_color())
    };
    button(text(label).size(14.0).style(fg).font(if primary { bold() } else { Font::DEFAULT }))
        .padding([9, 16])
        .on_press(msg)
        .style(button_style(Some(bgc), fg, 999.0))
        .into()
}

fn ghost_button(label: String, msg: Message, fg: Color) -> Element<'static, Message> {
    button(text(label).size(16.0).style(fg))
        .padding([8, 12])
        .on_press(msg)
        .style(button_style(Some(hover_color()), fg, 999.0))
        .into()
}

fn nav_button(label: String, active: bool, msg: Message, accent: Color) -> Element<'static, Message> {
    let (bgc, fg) = if active {
        (accent, rgb8(17, 17, 17))
    } else {
        (Color::TRANSPARENT, muted_color())
    };
    button(text(label).size(15.0).style(fg).font(if active { bold() } else { Font::DEFAULT }))
        .width(Length::Fill)
        .padding([11, 14])
        .on_press(msg)
        .style(button_style(if active { Some(bgc) } else { None }, fg, 10.0))
        .into()
}

fn seek_slider_style(accent: Color) -> slider::Appearance {
    slider::Appearance {
        rail: slider::Rail {
            colors: (rgb8(70, 70, 70), accent),
            width: 4.0,
            border_radius: 2.0.into(),
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius: 7.0 },
            color: accent,
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
    }
}

fn button_style(bg: Option<Color>, fg: Color, radius: f32) -> iced::theme::Button {
    struct Sheet(Option<Color>, Color, f32);
    impl button::StyleSheet for Sheet {
        type Style = Theme;
        fn active(&self, _style: &Theme) -> button::Appearance {
            button::Appearance {
                background: self.0.map(Background::Color),
                text_color: self.1,
                border: radius_border(self.2, Color::TRANSPARENT, 0.0),
                ..Default::default()
            }
        }
    }
    iced::theme::Button::custom(Sheet(bg, fg, radius))
}

fn slider_style(accent: Color) -> iced::theme::Slider {
    struct Sheet(Color);
    impl slider::StyleSheet for Sheet {
        type Style = Theme;
        fn active(&self, _style: &Theme) -> slider::Appearance {
            seek_slider_style(self.0)
        }
        fn hovered(&self, _style: &Theme) -> slider::Appearance {
            seek_slider_style(self.0)
        }
        fn dragging(&self, _style: &Theme) -> slider::Appearance {
            seek_slider_style(self.0)
        }
    }
    iced::theme::Slider::Custom(Box::new(Sheet(accent)))
}

impl App {
    // ---------- building blocks ----------

    fn cover_el(&self, track: &Track, size: f32, large: bool) -> Element<'_, Message> {
        if let Some(h) = self.cover_handle(track, large) {
            return image::Image::new(h)
                .width(Length::Fixed(size))
                .height(Length::Fixed(size))
                .into();
        }
        container(t("—", 40.0, faint_color()))
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center)
            .style(container::Appearance {
                background: Some(Background::Color(rgb8(43, 43, 43))),
                border: radius_border(8.0, Color::TRANSPARENT, 0.0),
                ..Default::default()
            })
            .into()
    }

    fn track_row(&self, track: &Track, kind: ListKind, idx: usize) -> Element<'_, Message> {
        let accent = self.accent();
        let is_now = self.display_is_now(track);
        let liked = self.is_liked(track);
        let play_btn = button(
            row![
                self.cover_el(track, 48.0, false),
                column![
                    t(truncate_str(&track.title, 60), 15.0, if is_now { accent } else { text_color() }),
                    t(truncate_str(&track.artists_name(), 70), 13.0, muted_color())
                ]
                .spacing(2)
                .width(Length::Fill),
                t(fmt_duration_ms(track.duration_ms), 13.0, faint_color())
            ]
            .spacing(12)
            .align_items(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([6, 10])
        .on_press(Message::PlayTrack { kind, index: idx })
        .style(button_style(Some(Color::TRANSPARENT), text_color(), 10.0));
        let heart = button(
            text(if liked { "♥" } else { "♡" })
                .size(20.0)
                .style(if liked { accent } else { muted_color() }),
        )
        .width(Length::Fixed(42.0))
        .height(Length::Fixed(42.0))
        .padding(0)
        .on_press(Message::LikeTrack { kind, index: idx })
        .style(button_style(None, muted_color(), 999.0));
        row![play_btn, heart].spacing(4).align_items(Alignment::Center).height(Length::Fixed(60.0)).into()
    }

    fn track_card(&self, track: &Track, kind: ListKind, idx: usize, w: f32) -> Element<'_, Message> {
        let accent = self.accent();
        let is_now = self.display_is_now(track);
        let inner = column![
            self.cover_el(track, w - 20.0, false),
            t(truncate_str(&track.title, 34), 14.0, if is_now { accent } else { text_color() }),
            t(truncate_str(&track.artists_name(), 40), 12.0, muted_color()),
            t(fmt_duration_ms(track.duration_ms), 12.0, faint_color())
        ]
        .spacing(5)
        .width(Length::Fixed(w));
        button(container(inner).padding(10).style(card_appearance()))
            .padding(0)
            .on_press(Message::PlayTrack { kind, index: idx })
            .style(button_style(None, text_color(), 12.0))
            .into()
    }

    fn track_grid2(&self, tracks: &[Track], kind: ListKind) -> Element<'_, Message> {
        let mut col = Column::new().spacing(14);
        let mut row = Row::new().spacing(14);
        for (i, track) in tracks.iter().enumerate() {
            if i > 0 && i % 4 == 0 {
                col = col.push(row);
                row = Row::new().spacing(14);
            }
            row = row.push(self.track_card(track, kind, i, 190.0));
        }
        if !tracks.is_empty() {
            col = col.push(row);
        }
        col.into()
    }

    fn list_header(&self, title: String, meta: String, kind: ListKind) -> Element<'_, Message> {
        let accent = self.accent();
        let mut col = column![
            tb(title, 28.0, text_color()),
            t(meta, 14.0, muted_color())
        ]
        .spacing(6);
        if self.list_len(kind) > 0 {
            col = col.push(
                row![
                    pill_button("Играть".to_string(), Message::PlayList { kind, shuffled: false }, true, accent),
                    pill_button("Перемешать".to_string(), Message::PlayList { kind, shuffled: true }, false, accent)
                ]
                .spacing(10),
            );
        }
        col.into()
    }

    fn track_list(&self, kind: ListKind) -> Element<'_, Message> {
        let total = self.list_len(kind);
        if total == 0 {
            let mut col = column![
                tb("Пока пусто", 18.0, text_color()),
                t(
                    if self.busy { "Загружаю…" } else { "Здесь появятся треки после загрузки." },
                    14.0,
                    muted_color()
                )
            ]
            .spacing(8);
            if matches!(kind, ListKind::Liked) {
                if let Some(e) = &self.liked_error {
                    col = col.push(t(e.clone(), 13.0, text_color()));
                } else if self.liked_refs_count > 0 {
                    col = col.push(t(
                        format!(
                            "Яндекс отдал {} ссылок, но треки не раскрылись.",
                            self.liked_refs_count
                        ),
                        13.0,
                        muted_color(),
                    ));
                }
                if self.account.is_some() && !self.busy {
                    col = col.push(pill_button(
                        "Повторить загрузку".to_string(),
                        Message::ReloadLibrary,
                        false,
                        self.accent(),
                    ));
                }
                if self.account.is_none() {
                    col = col.push(t("Войдите по токену в настройках, чтобы увидеть библиотеку.", 13.0, muted_color()));
                }
            }
            return container(col.padding(28)).style(panel_appearance()).width(Length::Fill).into();
        }
        let mut col = Column::new().spacing(4);
        for idx in 0..total {
            if let Some(track) = self.track_at(kind, idx) {
                col = col.push(self.track_row(&track, kind, idx));
            }
        }
        container(col.padding(8)).style(panel_appearance()).width(Length::Fill).into()
    }

    // ---------- views ----------

    fn wave_view(&self) -> Element<'_, Message> {
        let accent = self.accent();
        let display = self.display_track();
        let is_now = display.as_ref().map(|t| self.display_is_now(t)).unwrap_or(false);
        let playing = is_now && self.player.is_some() && !self.paused;
        let liked = display.as_ref().map(|t| self.is_liked(t)).unwrap_or(false);

        let (title, artist) = match &display {
            Some(t) => (
                if t.title.is_empty() { format!("Трек {}", t.id) } else { t.title.clone() },
                t.artists_name(),
            ),
            None => ("Выберите трек".to_string(), "коллекция · поиск".to_string()),
        };

        let hero_info: Column<Message> = column![
            t(
                if is_now { "СЕЙЧАС ИГРАЕТ · МОЯ ВОЛНА" } else { "МОЯ ВОЛНА" },
                12.0,
                muted_color()
            ),
            tb(truncate_str(&title, 60), 30.0, text_color()),
            t(truncate_str(&artist, 80), 16.0, muted_color()),
            row![
                ghost_button(
                    if liked { "♥".to_string() } else { "♡".to_string() },
                    Message::LikeCurrent,
                    if liked { accent } else { text_color() }
                ),
                ghost_button("<<".to_string(), Message::Prev, text_color()),
                button(container(text(if playing { "||" } else { ">" }).size(20.0).style(rgb8(17, 17, 17)).font(bold())).width(Length::Fill).height(Length::Fill).align_x(iced::alignment::Horizontal::Center).align_y(iced::alignment::Vertical::Center))
                    .width(Length::Fixed(58.0))
                    .height(Length::Fixed(58.0))
                    .on_press(Message::HeroPlay)
                    .style(button_style(Some(accent), rgb8(17, 17, 17), 999.0)),
                ghost_button(">>".to_string(), Message::Next, text_color()),
                ghost_button("×".to_string(), Message::Next, text_color())
            ]
            .spacing(10)
            .align_items(Alignment::Center)
        ]
        .spacing(12)
        .width(Length::Fill);

        let hero_cover: Element<Message> = match &display {
            Some(t) => self.cover_el(t, 190.0, true),
            None => container(t("—", 60.0, faint_color()))
                .width(Length::Fixed(190.0))
                .height(Length::Fixed(190.0))
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center)
                .style(card_appearance())
                .into(),
        };

        let hero: Element<Message> = container(
            row![hero_cover, hero_info].spacing(22).align_items(Alignment::Center),
        )
        .padding(22)
        .width(Length::Fill)
        .style(panel_appearance())
        .into();

        // mood chips
        let mut chips = Row::new().spacing(8);
        for (i, m) in MOODS.iter().enumerate() {
            let on = self.moods_on[i];
            chips = chips.push(
                button(text(*m).size(13.0).style(if on { rgb8(17, 17, 17) } else { text_color() }).font(if on { bold() } else { Font::DEFAULT }))
                    .padding([8, 14])
                    .on_press(Message::MoodToggled(i))
                    .style(button_style(Some(if on { accent } else { hover_color() }), if on { rgb8(17, 17, 17) } else { text_color() }, 999.0)),
            );
        }
        let wave_info = if self.wave_loading {
            "Собираю волну: запрашиваю партию у Яндекса…".to_string()
        } else if let Some(e) = &self.wave_error {
            format!("Ротор недоступен: {e}. Дальше — локальная волна из лайков.")
        } else if self.queue_is_wave && !self.wave_source.is_empty() {
            format!("Источник: {}", self.wave_source)
        } else {
            "Персональная подборка по вашим лайкам и прослушиваниям.".to_string()
        };
        let mood_card: Element<Message> = container(
            column![
                tb("Настроить волну", 17.0, text_color()),
                chips,
                row![
                    pill_button(
                        if self.wave_loading { "Собираю волну…".to_string() } else { "Включить «Мою волну»".to_string() },
                        Message::StartWave,
                        true,
                        accent
                    ),
                    t(wave_info, 13.0, muted_color())
                ]
                .spacing(14)
                .align_items(Alignment::Center)
            ]
            .spacing(12),
        )
        .padding(18)
        .width(Length::Fill)
        .style(panel_appearance())
        .into();

        let queue_title = if self.queue_is_wave { "Моя волна · дальше" } else { "Дальше в волне" };
        let next_tracks: Vec<Track> = if self.queue_is_wave {
            self.queue.clone()
        } else {
            self.liked_tracks.clone()
        };
        let mut section = column![
            tb(queue_title, 22.0, text_color()),
            t(
                if next_tracks.is_empty() {
                    "Очередь пуста — включите трек в коллекции или поиске."
                } else {
                    "Нажмите на карточку, чтобы играть с этого трека."
                },
                14.0,
                muted_color()
            )
        ]
        .spacing(8);
        if !next_tracks.is_empty() {
            section = section.push(self.track_grid2(&next_tracks, if self.queue_is_wave { ListKind::Wave } else { ListKind::Liked }));
        }

        column![hero, mood_card, section].spacing(20).into()
    }

    fn collection_view(&self) -> Element<'_, Message> {
        let accent = self.accent();
        let liked_sub = if self.account.is_none() {
            "войдите по токену".to_string()
        } else if self.library_loading && self.liked_tracks.is_empty() {
            "загружаю…".to_string()
        } else if !self.liked_tracks.is_empty() && self.liked_refs_count > self.liked_tracks.len() {
            format!("{} из {} треков", self.liked_tracks.len(), self.liked_refs_count)
        } else {
            format!("{} треков", self.liked_tracks.len())
        };

        let liked_tile_inner = column![
            container(tb("♥", 52.0, text_color()))
                .width(Length::Fixed(170.0))
                .height(Length::Fixed(170.0))
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center),
            tb(truncate_str("Мне нравится", 30), 15.0, text_color()),
            t(liked_sub, 13.0, muted_color())
        ]
        .spacing(6)
        .width(Length::Fixed(190.0));
        let liked_tile: Element<Message> = button(container(liked_tile_inner).padding(10).style(container::Appearance {
            background: Some(Background::Color(accent)),
            border: radius_border(12.0, Color::TRANSPARENT, 0.0),
            ..Default::default()
        }))
        .padding(0)
        .on_press(Message::Nav(View::Liked))
        .style(button_style(None, text_color(), 12.0))
        .into();

        let mut col = column![
            tb("Коллекция", 28.0, text_color()),
            t("Ваши плейлисты и лайки", 14.0, muted_color())
        ]
        .spacing(8);

        // grid rows: liked tile, then playlists
        let mut row = Row::new().spacing(14);
        row = row.push(liked_tile);
        let mut count_in_row = 1usize;
        for (i, pl) in self.playlists.iter().enumerate() {
            if count_in_row >= 4 {
                col = col.push(row);
                row = Row::new().spacing(14);
                count_in_row = 0;
            }
            let title = if pl.title.is_empty() {
                format!("Плейлист {}", pl.kind)
            } else {
                pl.title.clone()
            };
            let inner = column![
                container(t("—", 44.0, faint_color()))
                    .width(Length::Fixed(170.0))
                    .height(Length::Fixed(170.0))
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center)
                    .style(container::Appearance {
                        background: Some(Background::Color(rgb8(43, 43, 43))),
                        border: radius_border(8.0, Color::TRANSPARENT, 0.0),
                        ..Default::default()
                    }),
                tb(truncate_str(&title, 30), 15.0, text_color()),
                t(format!("{} треков", pl.track_count), 13.0, muted_color())
            ]
            .spacing(6)
            .width(Length::Fixed(190.0));
            row = row.push(
                button(container(inner).padding(10).style(card_appearance()))
                    .padding(0)
                    .on_press(Message::OpenPlaylist(i))
                    .style(button_style(None, text_color(), 12.0)),
            );
            count_in_row += 1;
        }
        col = col.push(row);

        if self.account.is_some() && self.playlists.is_empty() && !self.library_loading {
            col = col.push(t("Плейлистов пока нет.", 14.0, muted_color()));
        }
        // library status / errors / retry
        let mut notes: Vec<String> = Vec::new();
        if let Some(e) = &self.liked_error {
            notes.push(e.clone());
        }
        if let Some(e) = &self.playlists_error {
            notes.push(e.clone());
        }
        if self.liked_refs_count > 0 && self.liked_tracks.len() < self.liked_refs_count {
            notes.push(format!(
                "«Мне нравится»: раскрыто {} из {} треков.",
                self.liked_tracks.len(),
                self.liked_refs_count
            ));
        }
        for note in &notes {
            col = col.push(t(note.clone(), 13.0, text_color()));
        }
        if self.library_loading {
            col = col.push(t("Загружаю библиотеку…", 13.0, muted_color()));
        } else if self.account.is_some() && !notes.is_empty() {
            col = col.push(pill_button("Повторить загрузку библиотеки".to_string(), Message::ReloadLibrary, false, accent));
        }
        col.into()
    }

    fn search_view(&self) -> Element<'_, Message> {
        let Some(data) = &self.search_data else {
            return column![
                tb("Поиск", 28.0, text_color()),
                t("Введите запрос в строку сверху и нажмите Enter.", 15.0, muted_color())
            ]
            .spacing(10)
            .into();
        };
        let accent = self.accent();
        let mut col = column![
            tb("Поиск", 28.0, text_color()),
            t(self.search_query.clone(), 15.0, muted_color())
        ]
        .spacing(10);

        if !data.tracks.is_empty() {
            col = col.push(tb("Треки", 20.0, text_color()));
            col = col.push(container(
                data.tracks
                    .iter()
                    .enumerate()
                    .fold(Column::new().spacing(4), |c, (i, tr)| c.push(self.track_row(tr, ListKind::Search, i)))
                    .padding(8),
            )
            .style(panel_appearance())
            .width(Length::Fill));
        }
        if !data.albums.is_empty() {
            col = col.push(tb("Альбомы", 20.0, text_color()));
            let mut arow = Row::new().spacing(14);
            for alb in data.albums.iter().take(8) {
                let mut sub = alb.artists.iter().map(|a| a.name.clone()).collect::<Vec<_>>().join(", ");
                if sub.is_empty() {
                    sub = format!("{} треков", alb.track_count);
                }
                let inner = column![
                    container(t("—", 44.0, faint_color()))
                        .width(Length::Fixed(170.0))
                        .height(Length::Fixed(170.0))
                        .align_x(iced::alignment::Horizontal::Center)
                        .align_y(iced::alignment::Vertical::Center)
                        .style(container::Appearance {
                            background: Some(Background::Color(rgb8(43, 43, 43))),
                            border: radius_border(8.0, Color::TRANSPARENT, 0.0),
                            ..Default::default()
                        }),
                    tb(truncate_str(&alb.title, 30), 15.0, text_color()),
                    t(truncate_str(&sub, 36), 13.0, muted_color())
                ]
                .spacing(6)
                .width(Length::Fixed(190.0));
                arow = arow.push(
                    button(container(inner).padding(10).style(card_appearance()))
                        .padding(0)
                        .on_press(Message::OpenAlbum(alb.id.clone()))
                        .style(button_style(None, text_color(), 12.0)),
                );
            }
            col = col.push(arow);
        }
        if !data.artists.is_empty() {
            col = col.push(tb("Исполнители", 20.0, text_color()));
            let mut arow = Row::new().spacing(10);
            for art in data.artists.iter().take(10) {
                arow = arow.push(pill_button(
                    art.name.clone(),
                    Message::OpenArtist(art.id.clone(), art.name.clone()),
                    false,
                    accent,
                ));
            }
            col = col.push(arow);
        }
        if data.tracks.is_empty() && data.albums.is_empty() && data.artists.is_empty() {
            col = col.push(t("Ничего не нашлось.", 15.0, muted_color()));
        }
        col.into()
    }

    fn album_view(&self) -> Element<'_, Message> {
        let accent = self.accent();
        let mut col = Column::new().spacing(14);
        col = col.push(ghost_button("← Поиск".to_string(), Message::Nav(View::Search), text_color()));
        match &self.album_info {
            Some(info) => {
                let artists = info.artists.iter().map(|a| a.name.clone()).collect::<Vec<_>>().join(", ");
                let mut meta = format!("{} треков", info.tracks.len());
                if let Some(y) = info.year {
                    meta = format!("{y} · {}", meta);
                }
                let first_cover = info.tracks.first().cloned();
                let cover_el: Element<Message> = match &first_cover {
                    Some(tr) => self.cover_el(tr, 150.0, true),
                    None => container(t("—", 52.0, faint_color()))
                        .width(Length::Fixed(150.0))
                        .height(Length::Fixed(150.0))
                        .align_x(iced::alignment::Horizontal::Center)
                        .align_y(iced::alignment::Vertical::Center)
                        .style(card_appearance())
                        .into(),
                };
                let head = container(
                    row![
                        cover_el,
                        column![
                            t("АЛЬБОМ", 12.0, muted_color()),
                            tb(truncate_str(&info.title, 50), 26.0, text_color()),
                            t(artists, 15.0, muted_color()),
                            t(meta, 13.0, faint_color())
                        ]
                        .spacing(6)
                    ]
                    .spacing(18)
                    .align_items(Alignment::Center),
                )
                .padding(18)
                .width(Length::Fill)
                .style(panel_appearance());
                col = col.push(head);
                if !info.tracks.is_empty() {
                    col = col.push(
                        row![
                            pill_button("Играть".to_string(), Message::PlayList { kind: ListKind::Album, shuffled: false }, true, accent),
                            pill_button("Перемешать".to_string(), Message::PlayList { kind: ListKind::Album, shuffled: true }, false, accent)
                        ]
                        .spacing(10),
                    );
                }
                col = col.push(self.track_list(ListKind::Album));
            }
            None => {
                col = col.push(t(if self.busy { "Загружаю альбом…" } else { "Альбом не загрузился." }, 15.0, muted_color()));
            }
        }
        col.into()
    }

    fn artist_view(&self, name: &str) -> Element<'_, Message> {
        let accent = self.accent();
        let mut col = Column::new().spacing(14);
        col = col.push(ghost_button("← Поиск".to_string(), Message::Nav(View::Search), text_color()));
        let head = container(
            row![
                container(tb(name.chars().next().map(|c| c.to_string()).unwrap_or_else(|| "?".into()).to_uppercase(), 40.0, text_color()))
                    .width(Length::Fixed(110.0))
                    .height(Length::Fixed(110.0))
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center)
                    .style(container::Appearance {
                        background: Some(Background::Color(hover_color())),
                        border: radius_border(999.0, Color::TRANSPARENT, 0.0),
                        ..Default::default()
                    }),
                column![
                    t("ИСПОЛНИТЕЛЬ", 12.0, muted_color()),
                    tb(truncate_str(name, 50), 26.0, text_color()),
                    t(format!("{} треков", self.artist_tracks.len()), 14.0, muted_color())
                ]
                .spacing(6)
            ]
            .spacing(18)
            .align_items(Alignment::Center),
        )
        .padding(18)
        .width(Length::Fill)
        .style(panel_appearance());
        col = col.push(head);
        if !self.artist_tracks.is_empty() {
            col = col.push(
                row![
                    pill_button("Играть".to_string(), Message::PlayList { kind: ListKind::Artist, shuffled: false }, true, accent),
                    pill_button("Перемешать".to_string(), Message::PlayList { kind: ListKind::Artist, shuffled: true }, false, accent)
                ]
                .spacing(10),
            );
        }
        col = col.push(self.track_list(ListKind::Artist));
        col.into()
    }

    fn lyrics_view(&self) -> Element<'_, Message> {
        let Some(now) = &self.now_playing else {
            return column![
                tb("Текст", 28.0, text_color()),
                t("Включите трек — здесь появится текст песни.", 15.0, muted_color())
            ]
            .spacing(10)
            .into();
        };
        let accent = self.accent();
        let dur = self.player_duration();
        let mut col = column![
            tb("Текст", 28.0, text_color()),
            t(format!("{} — {}", now.artists_name(), now.title), 15.0, muted_color())
        ]
        .spacing(10);
        match self.lyrics_cache.get(&now.id) {
            Some(lines) => {
                let cur = if dur > 0.0 {
                    ((self.position / dur) * lines.len() as f32) as usize
                } else {
                    0
                };
                for (i, line) in lines.iter().enumerate() {
                    let is_cur = i == cur;
                    let ratio = if lines.len() > 1 { i as f32 / (lines.len() - 1) as f32 } else { 0.0 };
                    let secs = ratio * dur;
                    col = col.push(
                        button(
                            text(line.clone())
                                .size(if is_cur { 21.0 } else { 17.0 })
                                .style(if is_cur { accent } else { muted_color() })
                                .font(if is_cur { bold() } else { Font::DEFAULT }),
                        )
                        .width(Length::Fill)
                        .padding([7, 12])
                        .on_press(Message::SeekTo(secs))
                        .style(button_style(None, text_color(), 8.0)),
                    );
                }
            }
            None => {
                let msg = if self.lyrics_tried.contains(&now.id) {
                    "Текст не найден для этого трека."
                } else {
                    "Загружаю текст…"
                };
                col = col.push(t(msg, 15.0, muted_color()));
            }
        }
        col.into()
    }

    fn settings_view(&self) -> Element<'_, Message> {
        let accent = self.accent();
        let mut accent_row = Row::new().spacing(10);
        for (i, (r, g, b, name)) in ACCENTS.iter().enumerate() {
            let active = i == self.accent_idx;
            let c = rgb8(*r, *g, *b);
            accent_row = accent_row.push(
                button(text(if active { "✓" } else { "" }).size(16.0).style(rgb8(17, 17, 17)).font(bold()))
                    .width(Length::Fixed(42.0))
                    .height(Length::Fixed(42.0))
                    .on_press(Message::AccentPicked(i))
                    .style(button_style(Some(c), rgb8(17, 17, 17), 999.0)),
            );
            let _ = name;
        }

        let account_block: Element<Message> = match &self.account {
            Some(acc) => column![
                tb(
                    if acc.login.is_empty() { format!("uid {}", acc.uid) } else { acc.login.clone() },
                    18.0,
                    text_color()
                ),
                t("Токен сохранён на этом компьютере.", 13.0, muted_color()),
                row![
                    pill_button("Обновить библиотеку".to_string(), Message::ReloadLibrary, false, accent),
                    pill_button("Выйти".to_string(), Message::SignOutClicked, false, accent)
                ]
                .spacing(10)
            ]
            .spacing(10)
            .into(),
            None => column![
                t("Вы гость: поиск и каталог доступны, лайки и «Моя волна» — только с токеном.", 14.0, muted_color()),
                text_input("OAuth-токен", &self.token_input)
                    .secure(true)
                    .on_input(Message::TokenChanged)
                    .on_submit(Message::LoginSubmitted)
                    .padding([10, 12])
                    .width(Length::Fill),
                pill_button("Войти по токену".to_string(), Message::LoginSubmitted, true, accent),
                t(format!("Токен: страница выдачи — {OAUTH_URL}"), 12.0, faint_color())
            ]
            .spacing(10)
            .into(),
        };

        column![
            tb("Настройки", 28.0, text_color()),
            container(
                column![
                    tb("Акцент", 17.0, text_color()),
                    accent_row,
                    t("Цвет кнопок, волны и активных элементов.", 13.0, muted_color())
                ]
                .spacing(10)
            )
            .padding(18)
            .width(Length::Fill)
            .style(panel_appearance()),
            container(
                column![
                    tb("Аккаунт", 17.0, text_color()),
                    account_block,
                    t(format!("Файл токена: {}", config::token_path().display()), 12.0, faint_color()),
                    t("Воспроизведение — внешний mpv (установите через winget, если не найден).", 12.0, faint_color())
                ]
                .spacing(10)
            )
            .padding(18)
            .width(Length::Fill)
            .style(panel_appearance())
        ]
        .spacing(16)
        .into()
    }

    fn list_page(&self, title: String, kind: ListKind, meta: String) -> Element<'_, Message> {
        column![
            ghost_button("← Коллекция".to_string(), Message::Nav(View::Collection), text_color()),
            self.list_header(title, meta, kind),
            self.track_list(kind)
        ]
        .spacing(14)
        .into()
    }

    fn main_content(&self) -> Element<'_, Message> {
        let content: Element<Message> = match &self.view {
            View::Wave => self.wave_view(),
            View::Collection => self.collection_view(),
            View::Liked => {
                let meta = if self.liked_refs_count > self.liked_tracks.len() {
                    format!("{} из {} треков", self.liked_tracks.len(), self.liked_refs_count)
                } else {
                    format!("{} треков", self.liked_tracks.len())
                };
                self.list_page("Мне нравится".to_string(), ListKind::Liked, meta)
            }
            View::Playlist { title, kind, .. } => {
                let name = if title.is_empty() { format!("Плейлист {kind}") } else { title.clone() };
                let meta = format!("{} треков", self.playlist_tracks.len());
                self.list_page(name, ListKind::Playlist, meta)
            }
            View::Search => self.search_view(),
            View::Album { .. } => self.album_view(),
            View::Artist { name, .. } => self.artist_view(name),
            View::Lyrics => self.lyrics_view(),
            View::Settings => self.settings_view(),
        };
        scrollable(container(content).width(Length::Fill).padding(24))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn sidebar(&self) -> Element<'_, Message> {
        let accent = self.accent();
        let is_wave = matches!(self.view, View::Wave);
        let is_collection = matches!(self.view, View::Collection | View::Liked | View::Playlist { .. });
        let is_search = matches!(self.view, View::Search | View::Album { .. } | View::Artist { .. });
        let is_lyrics = matches!(self.view, View::Lyrics);
        let is_settings = matches!(self.view, View::Settings);

        let liked_label = if self.account.is_some() {
            format!("Мне нравится · {}", self.liked_tracks.len())
        } else {
            "Мне нравится".to_string()
        };
        let account_line = match &self.account {
            Some(acc) => {
                if acc.login.is_empty() {
                    format!("uid {}", acc.uid)
                } else {
                    acc.login.clone()
                }
            }
            None => "Гость".to_string(),
        };

        let inner = column![
            row![
                container(tb("Я", 20.0, rgb8(17, 17, 17)))
                    .width(Length::Fixed(36.0))
                    .height(Length::Fixed(36.0))
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center)
                    .style(container::Appearance {
                        background: Some(Background::Color(accent)),
                        border: radius_border(10.0, Color::TRANSPARENT, 0.0),
                        ..Default::default()
                    }),
                column![
                    tb("Yandex Music", 17.0, text_color()),
                    t("iced · mpv", 12.0, faint_color())
                ]
                .spacing(2)
            ]
            .spacing(10)
            .align_items(Alignment::Center),
            vertical_space().height(Length::Fixed(18.0)),
            nav_button("Главная · волна".to_string(), is_wave, Message::Nav(View::Wave), accent),
            nav_button("Коллекция".to_string(), is_collection, Message::Nav(View::Collection), accent),
            nav_button(liked_label, matches!(self.view, View::Liked), Message::Nav(View::Liked), accent),
            nav_button("Поиск".to_string(), is_search, Message::Nav(View::Search), accent),
            nav_button("Текст".to_string(), is_lyrics, Message::Nav(View::Lyrics), accent),
            vertical_space(),
            t(account_line, 13.0, muted_color()),
            nav_button("Настройки".to_string(), is_settings, Message::Nav(View::Settings), accent)
        ]
        .spacing(8)
        .padding(16)
        .height(Length::Fill);

        container(inner)
            .width(Length::Fixed(236.0))
            .height(Length::Fill)
            .style(panel_appearance())
            .into()
    }

    fn topbar(&self) -> Element<'_, Message> {
        let accent = self.accent();
        let right_text = if self.busy {
            "Загружаю…".to_string()
        } else {
            truncate_str(&self.status, 64)
        };
        container(
            row![
                text_input("Поиск треков, артистов, альбомов…", &self.search_query)
                    .on_input(Message::SearchChanged)
                    .on_submit(Message::SearchSubmitted)
                    .padding([10, 14])
                    .width(Length::Fill)
,
                pill_button("Найти".to_string(), Message::SearchSubmitted, true, accent),
                t(right_text, 13.0, muted_color())
            ]
            .spacing(12)
            .align_items(Alignment::Center),
        )
        .padding([12, 16])
        .width(Length::Fill)
        .style(container::Appearance {
            background: Some(Background::Color(panel_color())),
            border: radius_border(0.0, border_color(), 1.0),
            ..Default::default()
        })
        .into()
    }

    fn player_bar(&self) -> Element<'_, Message> {
        let accent = self.accent();
        let display = self.display_track();
        let is_now = display.as_ref().map(|t| self.display_is_now(t)).unwrap_or(false);
        let playing = is_now && self.player.is_some() && !self.paused;
        let liked = display.as_ref().map(|t| self.is_liked(t)).unwrap_or(false);
        let dur = if is_now {
            self.player_duration()
        } else {
            display.as_ref().map(|t| (t.duration_ms / 1000) as f32).unwrap_or(0.0)
        };
        let pos = if is_now { self.position } else { 0.0 };

        let (title, artist) = match &display {
            Some(t) => (truncate_str(&t.title, 40), truncate_str(&t.artists_name(), 46)),
            None => ("Ничего не выбрано".to_string(), "коллекция · поиск".to_string()),
        };
        let cover_el: Element<Message> = match &display {
            Some(t) => self.cover_el(t, 56.0, true),
            None => container(t("—", 24.0, faint_color()))
                .width(Length::Fixed(56.0))
                .height(Length::Fixed(56.0))
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center)
                .style(card_appearance())
                .into(),
        };

        let seek = slider(0.0..=dur.max(1.0), pos, Message::SeekChanged)
            .width(Length::Fill)
            .style(slider_style(accent));
        let vol = slider(0.0..=100.0, self.player_volume, Message::VolumeChanged)
            .width(Length::Fixed(110.0))
            .style(slider_style(accent));

        let rep_label = match self.repeat {
            RepeatMode::Off => "Повтор",
            RepeatMode::All => "Повтор: все",
            RepeatMode::One => "Повтор: один",
        };

        container(
            row![
                cover_el,
                column![tb(title, 15.0, text_color()), t(artist, 13.0, muted_color())]
                    .spacing(2)
                    .width(Length::Fixed(230.0)),
                ghost_button(
                    if liked { "♥".to_string() } else { "♡".to_string() },
                    Message::LikeCurrent,
                    if liked { accent } else { text_color() }
                ),
                ghost_button("<<".to_string(), Message::Prev, text_color()),
                button(container(text(if playing { "||" } else { ">" }).size(18.0).style(rgb8(17, 17, 17)).font(bold())).width(Length::Fill).height(Length::Fill).align_x(iced::alignment::Horizontal::Center).align_y(iced::alignment::Vertical::Center))
                    .width(Length::Fixed(52.0))
                    .height(Length::Fixed(52.0))
                    .on_press(Message::TogglePause)
                    .style(button_style(Some(accent), rgb8(17, 17, 17), 999.0)),
                ghost_button(">>".to_string(), Message::Next, text_color()),
                column![
                    seek,
                    row![
                        t(fmt_time(pos), 12.0, faint_color()),
                        horizontal_space(),
                        t(fmt_time(dur), 12.0, faint_color())
                    ]
                ]
                .spacing(2)
                .width(Length::Fill),
                pill_button(
                    if self.shuffle { "Шаффл ✓".to_string() } else { "Шаффл".to_string() },
                    Message::ShuffleToggled,
                    self.shuffle,
                    accent
                ),
                pill_button(rep_label.to_string(), Message::RepeatCycled, self.repeat != RepeatMode::Off, accent),
                vol
            ]
            .spacing(12)
            .align_items(Alignment::Center),
        )
        .padding([10, 16])
        .width(Length::Fill)
        .style(container::Appearance {
            background: Some(Background::Color(panel_color())),
            border: radius_border(0.0, border_color(), 1.0),
            ..Default::default()
        })
        .into()
    }

    fn login_screen(&self) -> Element<'_, Message> {
        let accent = self.accent();
        let card = container(
            column![
                tb("Yandex Music", 26.0, text_color()),
                t("Быстрый клиент на Iced + mpv. Вставьте OAuth-токен вашего аккаунта — он сохранится на этом компьютере.", 14.0, muted_color()),
                text_input("OAuth-токен", &self.token_input)
                    .secure(true)
                    .on_input(Message::TokenChanged)
                    .on_submit(Message::LoginSubmitted)
                    .padding([12, 14])
                    .width(Length::Fill),
                row![
                    pill_button("Войти по токену".to_string(), Message::LoginSubmitted, true, accent),
                    pill_button("Продолжить как гость".to_string(), Message::GuestClicked, false, accent)
                ]
                .spacing(10),
                t(format!("1) Откройте: {OAUTH_URL}"), 12.0, faint_color()),
                t("2) Разрешите доступ и скопируйте токен из адресной строки (token=...).", 12.0, faint_color()),
                t("3) Вставьте токен выше и нажмите «Войти по токену».", 12.0, faint_color()),
                t(truncate_str(&self.status, 120), 13.0, muted_color())
            ]
            .spacing(14)
            .width(Length::Fixed(480.0)),
        )
        .padding(28)
        .style(panel_appearance());

        container(column![vertical_space(), card, vertical_space()].align_items(Alignment::Center))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center)
            .style(container::Appearance {
                background: Some(Background::Color(bg_color())),
                ..Default::default()
            })
            .into()
    }
}

impl iced::Application for App {
    type Executor = iced::executor::Default;
    type Message = Message;
    type Flags = ();
    type Theme = Theme;

    fn new(_flags: ()) -> (Self, Command<Message>) {
        let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
        let (tx, rx) = channel::<Msg>();
        let (player_tx, player_rx) = channel::<PlayerEvent>();
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9e3779b97f4a7c15)
            ^ ((std::process::id() as u64) << 32);

        let mut app = Self {
            runtime,
            tx,
            rx,
            player_tx,
            player_rx,
            client: None,
            account: None,
            token_input: String::new(),
            busy: false,
            status: String::new(),
            view: View::Wave,
            liked_tracks: Vec::new(),
            liked_ids: HashSet::new(),
            liked_refs_count: 0,
            library_loading: false,
            library_requested: false,
            liked_error: None,
            playlists_error: None,
            playlists: Vec::new(),
            playlist_tracks: Vec::new(),
            search_query: String::new(),
            search_data: None,
            album_info: None,
            artist_tracks: Vec::new(),
            covers: HashMap::new(),
            pending_covers: HashSet::new(),
            selected_track: None,
            accent_idx: 0,
            moods_on: [false, true, false, false, false, false, false],
            lyrics_cache: HashMap::new(),
            lyrics_tried: HashSet::new(),
            lyrics_pending: None,
            player: None,
            player_volume: 80.0,
            now_playing: None,
            queue: Vec::new(),
            queue_index: 0,
            queue_is_wave: false,
            wave_session_id: None,
            wave_batch_id: None,
            wave_loading: false,
            wave_pending_next: false,
            wave_seeds: Vec::new(),
            wave_source: String::new(),
            wave_error: None,
            wave_history: Vec::new(),
            position: 0.0,
            duration: 0.0,
            paused: false,
            shuffle: false,
            repeat: RepeatMode::Off,
            rand_state: seed | 1,
        };
        if let Some(token) = config::load_token() {
            app.token_input = token.clone();
            app.client = Some(ApiClient::new(Some(token)));
            app.refresh_account();
        } else {
            app.status = "Войдите по OAuth-токену или продолжите как гость.".into();
        }
        (app, Command::none())
    }

    fn title(&self) -> String {
        "Yandex Music — Iced".to_string()
    }

    fn update(&mut self, message: Message) -> Command<Message> {
        match message {
            Message::Tick => {
                self.process_internal();
                self.process_player_events();
                self.ensure_lyrics_fetch();
                if !self.needs_login() {
                    self.load_covers_for_visible();
                }
            }
            Message::Nav(view) => {
                self.view = view;
                if matches!(self.view, View::Collection | View::Liked)
                    && self.account.is_some()
                    && !self.library_requested
                    && !self.library_loading
                {
                    if let Some(uid) = self.account.as_ref().map(|a| a.uid) {
                        self.load_library(uid);
                    }
                }
            }
            Message::SearchChanged(v) => {
                self.search_query = v;
            }
            Message::SearchSubmitted => {
                let q = self.search_query.trim().to_string();
                if !q.is_empty() {
                    self.do_search(q);
                }
            }
            Message::PlayTrack { kind, index } => {
                if kind == ListKind::Wave {
                    if self.queue.get(index).is_some() {
                        self.queue_index = index;
                        self.play_current_index();
                    }
                } else if let Some(t) = self.track_at(kind, index) {
                    self.play_track(&t, kind);
                }
            }
            Message::PlayList { kind, shuffled } => {
                self.play_list_from(kind, shuffled);
            }
            Message::LikeTrack { kind, index } => {
                if let Some(t) = self.track_at(kind, index) {
                    self.toggle_like(&t);
                }
            }
            Message::HeroPlay => {
                self.play_display();
            }
            Message::TogglePause => {
                self.toggle_pause();
            }
            Message::Next => {
                self.advance(true);
            }
            Message::Prev => {
                self.prev_track();
            }
            Message::LikeCurrent => {
                if let Some(t) = self.display_track() {
                    self.toggle_like(&t);
                }
            }
            Message::ShuffleToggled => {
                self.shuffle = !self.shuffle;
            }
            Message::RepeatCycled => {
                self.repeat = match self.repeat {
                    RepeatMode::Off => RepeatMode::All,
                    RepeatMode::All => RepeatMode::One,
                    RepeatMode::One => RepeatMode::Off,
                };
            }
            Message::SeekChanged(v) => {
                self.position = v;
                if let Some(p) = self.player.as_mut() {
                    p.seek(v);
                }
            }
            Message::SeekTo(v) => {
                self.position = v;
                if let Some(p) = self.player.as_mut() {
                    p.seek(v);
                }
            }
            Message::VolumeChanged(v) => {
                self.player_volume = v;
                if let Some(p) = self.player.as_mut() {
                    p.set_volume(v);
                }
            }
            Message::MoodToggled(i) => {
                if i < self.moods_on.len() {
                    self.moods_on[i] = !self.moods_on[i];
                }
            }
            Message::StartWave => {
                self.start_wave();
            }
            Message::TokenChanged(v) => {
                self.token_input = v;
            }
            Message::LoginSubmitted => {
                self.login_with_token_input();
            }
            Message::GuestClicked => {
                self.continue_as_guest();
            }
            Message::SignOutClicked => {
                self.sign_out();
            }
            Message::ReloadLibrary => {
                if let Some(uid) = self.account.as_ref().map(|a| a.uid) {
                    self.load_library(uid);
                }
            }
            Message::AccentPicked(i) => {
                self.accent_idx = i.min(ACCENTS.len() - 1);
            }
            Message::OpenPlaylist(i) => {
                if let Some(pl) = self.playlists.get(i).cloned() {
                    self.open_playlist(pl);
                }
            }
            Message::OpenAlbum(id) => {
                self.open_album(id);
            }
            Message::OpenArtist(id, name) => {
                self.open_artist(id, name);
            }
        }
        Command::none()
    }

    fn view(&self) -> Element<Message> {
        if self.needs_login() {
            return self.login_screen();
        }
        let body = row![self.sidebar(), self.main_content()].height(Length::Fill);
        column![self.topbar(), body, self.player_bar()]
            .height(Length::Fill)
            .into()
    }

    fn theme(&self) -> Theme {
        Theme::Dark
    }

    fn subscription(&self) -> Subscription<Message> {
        iced::time::every(Duration::from_millis(300)).map(|_| Message::Tick)
    }
}

// ---------------- CLI helpers ----------------

fn print_usage() {
    println!("Yandex Music Rust — быстрый неофициальный клиент");
    println!();
    println!("Использование:");
    println!("  yandex-music-rust                  GUI");
    println!("  yandex-music-rust --check          проверить токен (YM_TOKEN или файл конфига)");
    println!("  yandex-music-rust --search ТЕКСТ   поиск треков");
    println!("  yandex-music-rust --stream-url ID  прямая ссылка на поток трека (живёт ~минуту)");
    println!("  yandex-music-rust --liked          «Мне нравится» (нужен токен)");
    println!();
    println!("Токен: {} или переменная YM_TOKEN", config::token_path().display());
}

fn cli(args: &[String]) -> bool {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print_usage();
        return true;
    }
    let has = |flag: &str| args.iter().any(|a| a == flag);
    if !(has("--check") || has("--search") || has("--stream-url") || has("--liked")) {
        return false;
    }

    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let client = ApiClient::new(config::load_token());

    runtime.block_on(async move {
        if has("--check") {
            match client.account_status().await {
                Ok(acc) => println!("OK: login={} uid={}", acc.login, acc.uid),
                Err(e) => {
                    eprintln!("Ошибка авторизации: {e}");
                    std::process::exit(1);
                }
            }
            return;
        }
        if has("--liked") {
            match client.account_status().await {
                Ok(acc) => match client.liked_tracks(acc.uid).await {
                    Ok((_refs, tracks)) => {
                        println!("Мне нравится: {} треков", tracks.len());
                        for t in tracks.iter().take(50) {
                            println!("- {} — {} [{}]", t.artists_name(), t.title, t.ref_id());
                        }
                    }
                    Err(e) => eprintln!("Ошибка: {e}"),
                },
                Err(e) => eprintln!("Ошибка авторизации: {e}"),
            }
            return;
        }
        if has("--search") {
            let idx = args.iter().position(|a| a == "--search").unwrap();
            let query = args.iter().skip(idx + 1).cloned().collect::<Vec<_>>().join(" ");
            match client.search(&query).await {
                Ok(data) => {
                    for t in &data.tracks {
                        println!("{} — {} [{}]", t.artists_name(), t.title, t.ref_id());
                    }
                }
                Err(e) => eprintln!("Ошибка поиска: {e}"),
            }
            return;
        }
        if has("--stream-url") {
            let idx = args.iter().position(|a| a == "--stream-url").unwrap();
            let Some(id) = args.get(idx + 1) else {
                eprintln!("Укажите id трека после --stream-url");
                return;
            };
            match client.stream_url(id).await {
                Ok(url) => println!("{url}"),
                Err(e) => eprintln!("Ошибка: {e}"),
            }
        }
    });
    true
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if cli(&args) {
        return;
    }
    let settings = Settings {
        window: iced::window::Settings {
            size: iced::Size::new(1280.0, 800.0),
            min_size: Some(iced::Size::new(920.0, 620.0)),
            ..Default::default()
        },
        ..Settings::default()
    };
    if let Err(e) = App::run(settings) {
        eprintln!("Не удалось запустить GUI: {e}");
    }
}
