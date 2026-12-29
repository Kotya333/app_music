import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AlbumFullDto,
  ArtistFullDto,
  AuthDto,
  LikedDto,
  ListenEvent,
  PlayerSnapshot,
  PlaylistDto,
  PlaylistFullDto,
  RangeKey,
  SearchDto,
  StatsSummary,
  TrackDto,
  TrackLyrics,
} from './types';

/** True only inside a real Tauri webview. In a plain browser `npm run dev`
 *  serves the frontend without the Rust backend, and Tauri's internals
 *  (window.__TAURI_INTERNALS__) do not exist -> invoke() would throw the
 *  cryptic "Cannot read properties of undefined (reading 'invoke')". */
export const isTauri: boolean =
  typeof window !== 'undefined' &&
  ('__TAURI_INTERNALS__' in window || '__TAURI__' in window);

function inv<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri) {
    return Promise.reject(
      new Error(
        'Бэкенд Tauri недоступен: страница открыта в обычном браузере. ' +
          'Запустите приложение через `npx tauri dev` (не `npm run dev`).',
      ),
    );
  }
  return invoke<T>(cmd, args);
}

export const api = {
  authState: () => inv<AuthDto>('get_auth_state'),
  setToken: (token: string) => inv<AuthDto>('set_token', { token }),
  logout: () => inv<AuthDto>('logout'),

  search: (query: string) => inv<SearchDto>('search_tracks', { query }),
  album: (albumId: string) => inv<AlbumFullDto>('get_album', { albumId }),
  artist: (artistId: string) => inv<ArtistFullDto>('get_artist', { artistId }),
  liked: () => inv<LikedDto>('get_liked'),
  playlists: () => inv<PlaylistDto[]>('get_playlists'),
  playlistTracks: (uid: number, kind: number) =>
    inv<PlaylistFullDto>('get_playlist_tracks', { uid, kind }),

  playQueue: (tracks: TrackDto[], index: number, source: string) =>
    inv<PlayerSnapshot>('play_queue', { tracks, index, source }),
  playAt: (index: number) => inv<PlayerSnapshot>('play_at', { index }),
  togglePause: () => inv<PlayerSnapshot>('toggle_pause'),
  next: () => inv<PlayerSnapshot>('next_track'),
  prev: () => inv<PlayerSnapshot>('prev_track'),
  seek: (seconds: number) => inv<PlayerSnapshot>('seek', { seconds }),
  setVolume: (volume: number) => inv<PlayerSnapshot>('set_volume', { volume }),
  setShuffle: (on: boolean) => inv<PlayerSnapshot>('set_shuffle', { on }),
  setRepeat: (mode: string) => inv<PlayerSnapshot>('set_repeat', { mode }),
  playerState: () => inv<PlayerSnapshot>('get_player_state'),
  likeToggle: (track: TrackDto) => inv<boolean>('like_toggle', { track }),

  waveStart: (mood: string | null, discover: boolean) =>
    inv<PlayerSnapshot>('wave_start', { mood, discover }),

  lyrics: (trackId: string) => inv<TrackLyrics>('get_lyrics', { trackId }),

  history: (range: RangeKey) => inv<ListenEvent[]>('get_history', { range }),
  stats: (range: RangeKey) => inv<StatsSummary>('get_stats', { range }),
  clearHistory: () => inv<void>('clear_history'),

  openMiniplayer: () => inv<void>('open_miniplayer'),
  setMiniMode: (expanded: boolean) => inv<void>('set_mini_mode', { expanded }),
  setMiniSize: (width: number, height: number) => inv<unknown>('set_mini_size', { width, height }),
  setMiniAlwaysOnTop: (on: boolean) => inv<void>('set_mini_always_on_top', { on }),
  setStatsEnabled: (enabled: boolean) => inv<void>('set_stats_enabled', { enabled }),
  showMain: () => inv<void>('show_main'),
  closeMiniplayer: () => inv<void>('close_miniplayer'),
};

export function onPlayerState(cb: (s: PlayerSnapshot) => void): Promise<UnlistenFn> {
  if (!isTauri) return Promise.resolve(() => {});
  return listen<PlayerSnapshot>('player-state', (e) => cb(e.payload));
}

export function errText(e: unknown): string {
  if (typeof e === 'string') return e;
  if (e instanceof Error) return e.message;
  return String(e);
}

/** Rejects if the promise doesn't settle in time — a hung backend lock
 *  (long stream fetch) must not leave player buttons silently dead. */
export function withTimeout<T>(p: Promise<T>, ms = 10000, label = 'Плеер не отвечает'): Promise<T> {
  return Promise.race([
    p,
    new Promise<never>((_, reject) =>
      window.setTimeout(() => reject(new Error(label)), ms),
    ),
  ]);
}
