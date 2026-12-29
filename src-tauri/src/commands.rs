//! Tauri commands: thin async wrappers over Inner + ApiClient.
//! Every mutating command re-emits the full player snapshot on the
//! "player-state" event so the main window and the miniplayer stay in sync.

use crate::api::{cover_url, ApiClient, TrackLyrics};
use crate::config;
use crate::state::{
    emit_state, tracks_dto, AlbumFullDto, ArtistFullDto, AuthDto, LikedDto, PlayerSnapshot,
    PlaylistDto, PlaylistFullDto, SearchDto, Shared, TrackDto,
};
use crate::stats::{self, ListenEvent, StatsSummary};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};

type CmdResult<T> = Result<T, String>;

async fn snap(state: &Shared) -> PlayerSnapshot {
    state.0.lock().await.snapshot()
}

#[tauri::command]
pub async fn get_auth_state(state: State<'_, Shared>) -> CmdResult<AuthDto> {
    let mut g = state.0.lock().await;
    if g.has_token && !g.account_fetched {
        let _ = g.ensure_account().await;
    }
    let dto = match &g.account {
        Some(a) => AuthDto {
            has_token: g.has_token,
            logged_in: true,
            uid: Some(a.uid),
            login: a.login.clone(),
        },
        None => AuthDto {
            has_token: g.has_token,
            logged_in: false,
            uid: None,
            login: String::new(),
        },
    };
    Ok(dto)
}

#[tauri::command]
pub async fn set_token(
    app: AppHandle,
    state: State<'_, Shared>,
    token: String,
) -> CmdResult<AuthDto> {
    let token = token.trim().to_string();
    if token.is_empty() {
        return Err("пустой токен".to_string());
    }
    config::save_token(&token)?;
    let (dto, snapshot) = {
        let mut g = state.0.lock().await;
        g.client = ApiClient::new(Some(token));
        g.has_token = true;
        g.account = None;
        g.account_fetched = false;
        let acc = g.ensure_account().await?;
        let dto = AuthDto {
            has_token: true,
            logged_in: true,
            uid: Some(acc.uid),
            login: acc.login.clone(),
        };
        // Warm the liked cache (also fills liked_refs in snapshots).
        if let Ok((refs, tracks)) = g.client.liked_tracks(acc.uid).await {
            g.set_liked_cache(&refs, tracks);
        }
        let s = g.snapshot();
        (dto, s)
    };
    emit_state(&app, &snapshot);
    Ok(dto)
}

#[tauri::command]
pub async fn logout(app: AppHandle, state: State<'_, Shared>) -> CmdResult<AuthDto> {
    config::clear_token();
    let snapshot = {
        let mut g = state.0.lock().await;
        g.client = ApiClient::new(None);
        g.has_token = false;
        g.account = None;
        g.account_fetched = false;
        g.liked_tracks.clear();
        g.liked_ids.clear();
        g.liked_refs_count = 0;
        g.snapshot()
    };
    emit_state(&app, &snapshot);
    Ok(AuthDto::default())
}

#[tauri::command]
pub async fn search_tracks(state: State<'_, Shared>, query: String) -> CmdResult<SearchDto> {
    let client = {
        let g = state.0.lock().await;
        g.client.clone()
    };
    let data = client.search(&query).await?;
    let dto = SearchDto::from(&data);
    let mut g = state.0.lock().await;
    g.search_cache = data.tracks.clone();
    Ok(dto)
}

#[tauri::command]
pub async fn get_album(state: State<'_, Shared>, album_id: String) -> CmdResult<AlbumFullDto> {
    let client = {
        let g = state.0.lock().await;
        g.client.clone()
    };
    let info = client.album_with_tracks(&album_id).await?;
    Ok(AlbumFullDto::from(&info))
}

#[tauri::command]
pub async fn get_artist(state: State<'_, Shared>, artist_id: String) -> CmdResult<ArtistFullDto> {
    let client = {
        let g = state.0.lock().await;
        g.client.clone()
    };
    let (name, tracks, cover_uri) = client.artist_tracks(&artist_id).await?;
    Ok(ArtistFullDto {
        name,
        cover_url: cover_uri.as_deref().and_then(|u| cover_url(u, "400x400")),
        tracks: tracks_dto(&tracks),
    })
}

#[tauri::command]
pub async fn get_liked(state: State<'_, Shared>) -> CmdResult<LikedDto> {
    let (client, uid) = {
        let mut g = state.0.lock().await;
        let acc = g.ensure_account().await?;
        (g.client.clone(), acc.uid)
    };
    let (refs, tracks) = client.liked_tracks(uid).await?;
    let dto_tracks = tracks_dto(&tracks);
    let total = refs.len();
    let mut g = state.0.lock().await;
    g.set_liked_cache(&refs, tracks);
    Ok(LikedDto {
        total,
        tracks: dto_tracks,
    })
}

#[tauri::command]
pub async fn get_playlists(state: State<'_, Shared>) -> CmdResult<Vec<PlaylistDto>> {
    let (client, uid) = {
        let mut g = state.0.lock().await;
        let acc = g.ensure_account().await?;
        (g.client.clone(), acc.uid)
    };
    let list = client.user_playlists(uid).await?;
    Ok(list.iter().map(PlaylistDto::from).collect())
}

#[tauri::command]
pub async fn get_playlist_tracks(
    state: State<'_, Shared>,
    uid: u64,
    kind: u64,
) -> CmdResult<PlaylistFullDto> {
    let client = {
        let g = state.0.lock().await;
        g.client.clone()
    };
    let (title, tracks) = client.playlist_tracks(uid, kind).await?;
    Ok(PlaylistFullDto {
        title,
        tracks: tracks_dto(&tracks),
    })
}

#[tauri::command]
pub async fn play_queue(
    app: AppHandle,
    state: State<'_, Shared>,
    tracks: Vec<TrackDto>,
    index: usize,
    source: String,
) -> CmdResult<PlayerSnapshot> {
    let queue: Vec<_> = tracks.iter().map(|t| t.to_track()).collect();
    let snap = {
        let mut g = state.0.lock().await;
        if queue.is_empty() {
            return Err("пустая очередь".to_string());
        }
        g.queue = queue;
        g.queue_is_wave = false;
        g.wave_pending_next = false;
        g.source_context = source;
        g.play_at(index, false).await?;
        g.snapshot()
    };
    emit_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn play_at(
    app: AppHandle,
    state: State<'_, Shared>,
    index: usize,
) -> CmdResult<PlayerSnapshot> {
    let snap = {
        let mut g = state.0.lock().await;
        g.play_at(index, false).await?;
        g.snapshot()
    };
    emit_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn toggle_pause(
    app: AppHandle,
    state: State<'_, Shared>,
) -> CmdResult<PlayerSnapshot> {
    let snap = {
        let mut g = state.0.lock().await;
        g.toggle_pause().await?;
        g.snapshot()
    };
    emit_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn next_track(app: AppHandle, state: State<'_, Shared>) -> CmdResult<PlayerSnapshot> {
    let snap = {
        let mut g = state.0.lock().await;
        g.advance(true).await?;
        g.snapshot()
    };
    emit_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn prev_track(app: AppHandle, state: State<'_, Shared>) -> CmdResult<PlayerSnapshot> {
    let snap = {
        let mut g = state.0.lock().await;
        g.prev().await?;
        g.snapshot()
    };
    emit_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn seek(app: AppHandle, state: State<'_, Shared>, seconds: f32) -> CmdResult<PlayerSnapshot> {
    let snap = {
        let mut g = state.0.lock().await;
        g.seek_to(seconds).await?;
        g.snapshot()
    };
    emit_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn set_volume(
    app: AppHandle,
    state: State<'_, Shared>,
    volume: f32,
) -> CmdResult<PlayerSnapshot> {
    let v = volume.clamp(0.0, 100.0);
    let snap = {
        let mut g = state.0.lock().await;
        g.volume = v;
        if let Some(p) = g.player.as_mut() {
            p.set_volume(v);
        }
        g.snapshot()
    };
    emit_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn set_shuffle(
    app: AppHandle,
    state: State<'_, Shared>,
    on: bool,
) -> CmdResult<PlayerSnapshot> {
    let snap = {
        let mut g = state.0.lock().await;
        g.shuffle = on;
        g.snapshot()
    };
    emit_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn set_repeat(
    app: AppHandle,
    state: State<'_, Shared>,
    mode: String,
) -> CmdResult<PlayerSnapshot> {
    let mode = match mode.as_str() {
        "all" | "one" => mode,
        _ => "off".to_string(),
    };
    let snap = {
        let mut g = state.0.lock().await;
        g.repeat = mode;
        g.snapshot()
    };
    emit_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn get_player_state(state: State<'_, Shared>) -> CmdResult<PlayerSnapshot> {
    Ok(snap(&*state).await)
}

#[tauri::command]
pub async fn like_toggle(
    app: AppHandle,
    state: State<'_, Shared>,
    track: TrackDto,
) -> CmdResult<bool> {
    let t = track.to_track();
    let reference = t.ref_id();
    let (client, uid, desired, wave_fb) = {
        let mut g = state.0.lock().await;
        let acc = g.ensure_account().await.map_err(|_| {
            "Нужен вход по токену, чтобы ставить лайки".to_string()
        })?;
        let desired = !g.is_liked(&t);
        let wave_fb = if g.queue_is_wave
            && g.now_playing
                .as_ref()
                .map(|n| n.id == t.id && n.ref_id() == t.ref_id())
                .unwrap_or(false)
        {
            g.wave_session_id.clone().map(|sid| (sid, g.wave_batch_id.clone()))
        } else {
            None
        };
        (g.client.clone(), acc.uid, desired, wave_fb)
    };
    if desired {
        client.like_track(uid, &reference).await?;
    } else {
        client.unlike_track(uid, &reference).await?;
    }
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
    let snapshot = {
        let mut g = state.0.lock().await;
        g.toggle_like_local(&t, desired);
        g.snapshot()
    };
    emit_state(&app, &snapshot);
    Ok(desired)
}

#[tauri::command]
pub async fn wave_start(
    app: AppHandle,
    state: State<'_, Shared>,
    mood: Option<String>,
    discover: bool,
) -> CmdResult<PlayerSnapshot> {
    let snap = {
        let mut g = state.0.lock().await;
        g.start_wave(mood, discover).await?;
        g.snapshot()
    };
    emit_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn get_lyrics(state: State<'_, Shared>, track_id: String) -> CmdResult<TrackLyrics> {
    let client = {
        let g = state.0.lock().await;
        g.client.clone()
    };
    client.lyrics_full(&track_id).await
}

#[tauri::command]
pub async fn get_history(
    state: State<'_, Shared>,
    range: String,
) -> CmdResult<Vec<ListenEvent>> {
    let g = state.0.lock().await;
    let mut evs = g.stats.since(stats::range_cutoff(&range));
    evs.truncate(500);
    Ok(evs)
}

#[tauri::command]
pub async fn get_stats(state: State<'_, Shared>, range: String) -> CmdResult<StatsSummary> {
    let g = state.0.lock().await;
    Ok(stats::summarize(&g.stats.events, &range))
}

#[tauri::command]
pub async fn clear_history(state: State<'_, Shared>) -> CmdResult<()> {
    let mut g = state.0.lock().await;
    g.stats.clear();
    g.pending_listen.take();
    Ok(())
}

#[tauri::command]
pub async fn open_miniplayer(app: AppHandle) -> CmdResult<()> {
    if let Some(w) = app.get_webview_window("mini") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return Ok(());
    }
    WebviewWindowBuilder::new(&app, "mini", WebviewUrl::App("mini.html".into()))
        .title("Мини-плеер — Yandex Music Rust")
        .inner_size(420.0, 196.0)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn show_main(app: AppHandle) -> CmdResult<()> {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    Ok(())
}

#[tauri::command]
pub async fn close_miniplayer(app: AppHandle) -> CmdResult<()> {
    if let Some(w) = app.get_webview_window("mini") {
        let _ = w.close();
    }
    // If the main window was hidden behind the mini player, bring it back
    // so the user is never left without a main window.
    if let Some(m) = app.get_webview_window("main") {
        if !m.is_visible().unwrap_or(true) {
            let _ = m.show();
            let _ = m.unminimize();
            let _ = m.set_focus();
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn set_mini_mode(app: AppHandle, expanded: bool) -> CmdResult<()> {
    if let Some(w) = app.get_webview_window("mini") {
        let (width, height) = if expanded {
            (420.0, 196.0)
        } else {
            (360.0, 92.0)
        };
        w.set_size(tauri::Size::Logical(tauri::LogicalSize { width, height }))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Set the mini window to an exact logical size. The frontend tweens
/// through intermediate sizes so compact <-> expanded animates the real
/// window instead of jumping.
#[tauri::command]
pub async fn set_mini_size(app: AppHandle, width: f64, height: f64) -> CmdResult<()> {
    if let Some(w) = app.get_webview_window("mini") {
        let width = width.clamp(200.0, 1200.0);
        let height = height.clamp(60.0, 800.0);
        w.set_size(tauri::Size::Logical(tauri::LogicalSize { width, height }))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn set_mini_always_on_top(app: AppHandle, on: bool) -> CmdResult<()> {
    if let Some(w) = app.get_webview_window("mini") {
        w.set_always_on_top(on).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn set_stats_enabled(state: State<'_, Shared>, enabled: bool) -> CmdResult<()> {
    {
        let mut g = state.0.lock().await;
        g.stats_enabled = enabled;
        if !enabled {
            g.pending_listen = None;
        }
    }
    crate::state::persist_stats_enabled(enabled);
    Ok(())
}
