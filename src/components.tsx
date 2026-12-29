import { Component, useEffect, useState, type ReactNode } from 'react';
import { Heart, Loader2, Music, Play, X } from 'lucide-react';
import { applyPalette, clearAmbientContext, extractPalette, setAmbientContext } from './artwork';
import { loadSettings } from './settings';
import type {
  AlbumSummaryDto,
  ListenEvent,
  PlaylistDto,
  TrackDto,
} from './types';

export function fmtTime(sec: number): string {
  if (!isFinite(sec) || sec < 0) sec = 0;
  const s = Math.floor(sec);
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${m}:${r.toString().padStart(2, '0')}`;
}

export function fmtLong(sec: number): string {
  const s = Math.floor(sec);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (h > 0) return `${h} ч ${m} мин`;
  if (m > 0) return `${m} мин`;
  return `${s} сек`;
}

export function fmtDateTime(ts: number): string {
  return new Date(ts * 1000).toLocaleString('ru-RU', {
    day: '2-digit',
    month: 'short',
    hour: '2-digit',
    minute: '2-digit',
  });
}

export function eventToTrack(e: ListenEvent): TrackDto {
  return {
    id: e.trackId,
    title: e.title,
    artists: e.artists
      .split(',')
      .map((n) => n.trim())
      .filter(Boolean)
      .map((name) => ({ id: '', name })),
    albums: [
      {
        id: e.albumId,
        title: e.album,
        coverUri: e.coverUri,
        coverUrl: e.coverUrl || null,
        year: null,
      },
    ],
    durationMs: Math.round(e.duration * 1000),
    explicit: false,
    available: true,
    refId: e.refId,
    artistsName: e.artists,
    albumTitle: e.album,
    coverUrl: e.coverUrl || null,
  };
}

export function Cover({
  url,
  size,
  className,
}: {
  url: string | null | undefined;
  size: number;
  className?: string;
}) {
  const [err, setErr] = useState(false);
  useEffect(() => setErr(false), [url]);
  const fluid = size >= 999; // card covers: CSS (.card-cover) drives the size
  if (!url || err) {
    return (
      <div
        className={`${className ?? ''} row-cover-fallback`}
        style={
          fluid
            ? { flex: 'none', background: 'var(--elevated)' }
            : { width: size, height: size, borderRadius: Math.max(6, size * 0.16), flex: 'none', background: 'var(--elevated)' }
        }
      >
        <Music size={Math.round((fluid ? 54 : size) * 0.42)} />
      </div>
    );
  }
  return (
    <img
      className={className}
      src={url}
      alt=""
      loading="lazy"
      onError={() => setErr(true)}
      style={fluid ? { flex: 'none' } : { width: size, height: size, flex: 'none' }}
    />
  );
}

export function TrackRow({
  track,
  index,
  current,
  playing,
  liked,
  rightMeta,
  onPlay,
  onLike,
}: {
  track: TrackDto;
  index?: number | null;
  current?: boolean;
  playing?: boolean;
  liked: boolean;
  rightMeta?: ReactNode;
  onPlay: () => void;
  onLike?: () => void;
}) {
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  return (
    <div
      className={`track-row${current ? ' current' : ''}`}
      onClick={onPlay}
      title={track.title}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
        setMenu({ x: e.clientX, y: e.clientY });
      }}
    >
      <div className="row-index">
        {current && playing ? (
          <span className="eq"><span /><span /><span /></span>
        ) : index != null ? (
          index + 1
        ) : null}
      </div>
      <Cover url={track.coverUrl} size={46} className="row-cover" />
      <div className="row-main">
        <div className={`row-title${current ? ' current' : ''}`}>{track.title}</div>
        <div className="row-artist">{track.artistsName}</div>
      </div>
      <div className="row-album">{track.albumTitle}</div>
      {rightMeta !== undefined ? (
        <div className="row-meta">{rightMeta}</div>
      ) : null}
      <div className="row-dur">{track.durationMs ? fmtTime(track.durationMs / 1000) : ''}</div>
      <button
        className={`icon-btn${liked ? ' on' : ''}`}
        title={liked ? 'Убрать из «Мне нравится»' : 'Нравится'}
        onClick={(e) => {
          e.stopPropagation();
          onLike?.();
        }}
      >
        <Heart size={18} fill={liked ? 'currentColor' : 'none'} />
      </button>
      {menu && (
        <>
          <div className="ctx-overlay" onClick={(e) => { e.stopPropagation(); setMenu(null); }} />
          <GlassPopover style={{ left: menu.x, top: menu.y }} onClick={(e) => e.stopPropagation()}>
            <button onClick={() => { setMenu(null); onPlay(); }}>Играть</button>
            {onLike && (
              <button onClick={() => { setMenu(null); onLike(); }}>
                {liked ? 'Убрать из «Мне нравится»' : 'Нравится'}
              </button>
            )}
            <button
              onClick={() => {
                setMenu(null);
                void navigator.clipboard?.writeText(track.title).catch(() => {});
              }}
            >
              Копировать название
            </button>
            <button
              onClick={() => {
                setMenu(null);
                void navigator.clipboard?.writeText(track.artistsName).catch(() => {});
              }}
            >
              Копировать исполнителя
            </button>
          </GlassPopover>
        </>
      )}
    </div>
  );
}

export function TrackCard({
  track,
  current,
  onPlay,
}: {
  track: TrackDto;
  current?: boolean;
  onPlay: () => void;
}) {
  return (
    <div className="card" onClick={onPlay}>
      <div className="card-cover-wrap">
        <Cover url={track.coverUrl} size={1000} className="card-cover" />
        <button
          className="card-play"
          title="Играть"
          onClick={(e) => {
            e.stopPropagation();
            onPlay();
          }}
        >
          <Play size={19} fill="currentColor" />
        </button>
      </div>
      <div className="card-title">{track.title}</div>
      <div className={`card-sub${current ? ' current' : ''}`}>{track.artistsName}</div>
    </div>
  );
}

export function AlbumCard({
  title,
  sub,
  coverUrl,
  onOpen,
}: {
  title: string;
  sub: string;
  coverUrl: string | null;
  onOpen: () => void;
}) {
  return (
    <div className="card" onClick={onOpen}>
      <Cover url={coverUrl} size={1000} className="card-cover" />
      <div className="card-title">{title}</div>
      <div className="card-sub">{sub}</div>
    </div>
  );
}

export function PlaylistCard({
  playlist,
  onOpen,
  onContextMenu,
}: {
  playlist: PlaylistDto;
  onOpen: () => void;
  onContextMenu?: (e: React.MouseEvent) => void;
}) {
  return (
    <div className="card" onClick={onOpen} onContextMenu={onContextMenu}>
      <div className="card-cover-wrap" style={{ aspectRatio: '1', background: 'var(--elevated)', display: 'grid', placeItems: 'center' }}>
        <Music size={54} color="var(--muted)" />
      </div>
      <div className="card-title">{playlist.title}</div>
      <div className="card-sub">{playlist.trackCount} треков</div>
    </div>
  );
}

export function albumSummaryToCardProps(a: AlbumSummaryDto) {
  return {
    title: a.title,
    sub: `${a.artists.map((x) => x.name).join(', ')}${a.year ? ` · ${a.year}` : ''}`,
    coverUrl: a.coverUrl,
  };
}

export function Spinner({ text }: { text: string }) {
  return (
    <div className="spinner">
      <Loader2 className="spin" size={18} /> {text}
    </div>
  );
}

export function EmptyState({
  title,
  text,
  action,
}: {
  title: string;
  text: string;
  action?: ReactNode;
}) {
  return (
    <div className="empty">
      <h3>{title}</h3>
      <div style={{ marginBottom: action ? 18 : 0 }}>{text}</div>
      {action}
    </div>
  );
}

export class ErrorBoundary extends Component<
  { children: ReactNode },
  { err: string | null }
> {
  state = { err: null as string | null };
  static getDerivedStateFromError(e: unknown) {
    return { err: e instanceof Error ? e.message : String(e) };
  }
  componentDidCatch(e: unknown) {
    console.error('Page crash:', e);
  }
  render() {
    if (this.state.err) {
      return (
        <div className="error-box" role="alert">
          Эта страница упала с ошибкой: {this.state.err}. Перейдите в другой
          раздел в сайдбаре — приложение не должно зависать.
        </div>
      );
    }
    return this.props.children;
  }
}

export function YmrLogo({ size = 34, mono = false }: { size?: number; mono?: boolean }) {
  // Brand mark: beamed eighth notes (same artwork as the app icon).
  // `mono` renders a single-color version (currentColor) for small contexts.
  const ink = mono ? 'currentColor' : '#f5f6f8';
  return (
    <svg width={size} height={size} viewBox="0 0 64 64" aria-label="YMR" role="img">
      <path d="M28.6 47.5 L28.6 15.5 M50.4 42.5 L50.4 11.5" fill="none" stroke={ink} strokeWidth="3.6" strokeLinecap="round" />
      <path d="M28.6 15.2 L50.4 11.2 L50.4 21.8 L28.6 25.8 Z" fill={ink} />
      <ellipse cx="21.5" cy="47.5" rx="7.4" ry="5.6" fill={ink} transform="rotate(-16 21.5 47.5)" />
      <ellipse cx="43.3" cy="42.5" rx="7.4" ry="5.6" fill={ink} transform="rotate(-16 43.3 42.5)" />
    </svg>
  );
}


/* ================= Glass system (single source of truth) =================
   All floating UI (drawer, popovers, modals, palette, toasts, player)
   renders through these primitives so blur/opacity/border stay consistent
   and follow the user glass settings via CSS variables. */

export function GlassSurface({
  className = '',
  children,
  style,
  onClick,
}: {
  className?: string;
  children: ReactNode;
  style?: React.CSSProperties;
  onClick?: (e: React.MouseEvent) => void;
}) {
  return (
    <div className={`glass-panel ${className}`} style={style} onClick={onClick}>
      {children}
    </div>
  );
}

export function Scrim({
  children,
  onClose,
}: {
  children: ReactNode;
  onClose?: () => void;
}) {
  return (
    <div className="scrim" onClick={onClose}>
      {children}
    </div>
  );
}

/** Alias kept for readability at call sites that think in "backdrop" terms. */
export function BackdropOverlay({
  children,
  onClose,
}: {
  children: ReactNode;
  onClose?: () => void;
}) {
  return <Scrim onClose={onClose}>{children}</Scrim>;
}

export function GlassPopover({
  children,
  style,
  onClick,
}: {
  children: ReactNode;
  style?: React.CSSProperties;
  onClick?: (e: React.MouseEvent) => void;
}) {
  return (
    <div className="ctx-menu glass-panel" style={style} onClick={onClick}>
      {children}
    </div>
  );
}

export function GlassModal({
  open,
  title,
  children,
  onClose,
  wide,
}: {
  open: boolean;
  title?: string;
  children: ReactNode;
  onClose: () => void;
  wide?: boolean;
}) {
  if (!open) return null;
  return (
    <Scrim onClose={onClose}>
      <div className="glass-modal-wrap">
        <GlassSurface
          className={`glass-modal${wide ? ' wide' : ''}`}
          onClick={(e) => e.stopPropagation()}
        >
          {title && (
            <div className="glass-modal-head">
              <div className="glass-modal-title">{title}</div>
              <button className="icon-btn" onClick={onClose} title="Закрыть (Esc)">
                <X size={18} />
              </button>
            </div>
          )}
          {children}
        </GlassSurface>
      </div>
    </Scrim>
  );
}

export function GlassDrawer({
  open,
  title,
  children,
  onClose,
}: {
  open: boolean;
  title?: ReactNode;
  children: ReactNode;
  onClose: () => void;
}) {
  if (!open) return null;
  return (
    <Scrim onClose={onClose}>
      <div className="drawer glass-panel" onClick={(e) => e.stopPropagation()}>
        <div className="drawer-head">
          <div className="drawer-title">{title}</div>
          <button className="icon-btn" onClick={onClose} title="Закрыть">
            <X size={18} />
          </button>
        </div>
        {children}
      </div>
    </Scrim>
  );
}

/** Apply an artwork-derived palette to the app root while `coverUrl` is shown
    (album/playlist details). Cached and cheap; respects the dynArtwork toggle. */
export function useArtworkPalette(coverUrl: string | null | undefined) {
  useEffect(() => {
    if (!coverUrl) return;
    // Page-context source for the global ambient background.
    setAmbientContext(coverUrl);
    let alive = true;
    if (loadSettings().dynArtwork) {
      extractPalette(coverUrl)
        .then((p) => alive && p && applyPalette(p))
        .catch(() => {});
    }
    return () => {
      alive = false;
      clearAmbientContext(coverUrl);
    };
  }, [coverUrl]);
}
