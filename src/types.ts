// DTO mirrors of the Rust backend (src-tauri/src/state.rs, stats.rs, api.rs).

export interface ArtistDto {
  id: string;
  name: string;
}

export interface AlbumDto {
  id: string;
  title: string;
  coverUri: string;
  coverUrl: string | null;
  year: number | null;
  genre?: string;
}

export interface TrackDto {
  id: string;
  title: string;
  artists: ArtistDto[];
  albums: AlbumDto[];
  durationMs: number;
  explicit: boolean;
  available: boolean;
  refId: string;
  artistsName: string;
  albumTitle: string;
  coverUrl: string | null;
}

export interface AlbumSummaryDto {
  id: string;
  title: string;
  artists: ArtistDto[];
  year: number | null;
  coverUrl: string | null;
  genre?: string;
  trackCount: number;
}

export interface SearchDto {
  tracks: TrackDto[];
  albums: AlbumSummaryDto[];
  artists: ArtistDto[];
}

export interface AlbumFullDto {
  id: string;
  title: string;
  artists: ArtistDto[];
  year: number | null;
  coverUrl: string | null;
  genre?: string;
  tracks: TrackDto[];
}

export interface ArtistFullDto {
  name: string;
  coverUrl?: string | null;
  tracks: TrackDto[];
}

export interface PlaylistDto {
  uid: number;
  kind: number;
  title: string;
  trackCount: number;
}

export interface PlaylistFullDto {
  title: string;
  tracks: TrackDto[];
}

export interface LikedDto {
  total: number;
  tracks: TrackDto[];
}

export interface AuthDto {
  hasToken: boolean;
  loggedIn: boolean;
  uid: number | null;
  login: string;
}

export interface PlayerSnapshot {
  current: TrackDto | null;
  queue: TrackDto[];
  index: number | null;
  position: number;
  duration: number;
  paused: boolean;
  hasPlayer: boolean;
  shuffle: boolean;
  repeat: string; // "off" | "all" | "one"
  volume: number;
  queueIsWave: boolean;
  waveSource: string;
  waveLoading: boolean;
  status: string;
  likedRefs: string[];
  sourceContext: string;
}

export interface LyricLine {
  time: number | null;
  text: string;
}

export interface TrackLyrics {
  lines: LyricLine[];
  timed: boolean;
  writers: string[];
  source: string;
  downloadUrl: string;
}

export interface ListenEvent {
  ts: number;
  trackId: string;
  albumId: string;
  refId: string;
  title: string;
  artists: string;
  album: string;
  coverUri: string;
  coverUrl: string;
  duration: number;
  listened: number;
  completed: boolean;
  source: string;
}

export interface TopArtist {
  name: string;
  plays: number;
  seconds: number;
}

export interface TopTrack {
  trackId: string;
  title: string;
  artists: string;
  coverUrl: string;
  plays: number;
  seconds: number;
}

export interface DayBucket {
  label: string;
  plays: number;
  seconds: number;
}

export interface StatsSummary {
  totalPlays: number;
  totalSeconds: number;
  completed: number;
  uniqueTracks: number;
  uniqueArtists: number;
  topArtists: TopArtist[];
  topTracks: TopTrack[];
  series: DayBucket[];
  range: string;
}

export type RangeKey = 'today' | 'week' | 'month' | 'all';

export type Page =
  | 'home'
  | 'search'
  | 'library'
  | 'liked'
  | 'history'
  | 'analytics'
  | 'identity'
  | 'listening'
  | 'lyrics'
  | 'settings';

export type Detail =
  | { type: 'album'; id: string }
  | { type: 'artist'; id: string }
  | { type: 'playlist'; uid: number; kind: number };

export interface PlayerActions {
  toggle(): void;
  next(): void;
  prev(): void;
  seek(seconds: number): void;
  setVolume(v: number): void;
  toggleShuffle(): void;
  cycleRepeat(): void;
  like(track: TrackDto): void;
  playQueue(tracks: TrackDto[], index: number, source: string): void;
  playAt(index: number): void;
  waveStart(mood: string | null, discover: boolean): void;
}

export function isLiked(snap: PlayerSnapshot | null, track: TrackDto): boolean {
  if (!snap) return false;
  return snap.likedRefs.includes(track.refId) || snap.likedRefs.includes(track.id);
}
