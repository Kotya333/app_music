// Prevent a console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod commands;
mod config;
mod player;
mod state;
mod stats;

use std::sync::Arc;
use tauri::Manager;

fn main() {
    let mut inner = state::Inner::new();
    let player_rx = inner.player_rx.take().expect("player rx");
    let runtime = inner.runtime.clone();
    let mut shared = Arc::new(tokio::sync::Mutex::new(inner));
    // Let Inner reach its own Arc<Mutex<Inner>> (resume watchdog spawns
    // back into the state). Must run while the Arc is uniquely owned.
    let weak_shared = Arc::downgrade(&shared);
    if let Some(mutex_mut) = Arc::get_mut(&mut shared) {
        mutex_mut.get_mut().shared_ref = weak_shared;
    }
    let pump_shared = shared.clone();
    let exit_shared = shared.clone();
    let exit_runtime = runtime.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .manage(state::Shared(shared))
        .setup(move |app| {
            let handle = app.handle().clone();
            state::spawn_pump(handle, pump_shared.clone(), player_rx, runtime.clone());
            // Push the initial snapshot to the frontend once it is ready;
            // the frontend also pulls get_player_state on mount.
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the main window while the mini player is alive hides
            // the main window instead of stranding the user with only the
            // (taskbar-less) mini player and no way back.
            if window.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    if window.app_handle().get_webview_window("mini").is_some() {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_auth_state,
            commands::set_token,
            commands::logout,
            commands::search_tracks,
            commands::get_album,
            commands::get_artist,
            commands::get_liked,
            commands::get_playlists,
            commands::get_playlist_tracks,
            commands::play_queue,
            commands::play_at,
            commands::toggle_pause,
            commands::next_track,
            commands::prev_track,
            commands::seek,
            commands::set_volume,
            commands::set_shuffle,
            commands::set_repeat,
            commands::get_player_state,
            commands::like_toggle,
            commands::wave_start,
            commands::get_lyrics,
            commands::get_history,
            commands::get_stats,
            commands::clear_history,
            commands::open_miniplayer,
            commands::show_main,
            commands::close_miniplayer,
            commands::set_mini_mode,
            commands::set_mini_size,
            commands::set_mini_always_on_top,
            commands::set_stats_enabled,
        ])
        .build(tauri::generate_context!())
        .expect("ошибка запуска приложения")
        .run(move |_app, event| {
            if let tauri::RunEvent::ExitRequested { .. } = event {
                // Kill mpv explicitly: process exit does not run Child::drop,
                // and an orphaned mpv would keep playing audio with no UI.
                let shared = exit_shared.clone();
                let _ = exit_runtime.block_on(async move {
                    let mut g = shared.lock().await;
                    g.stop_player();
                });
            }
        });
}
