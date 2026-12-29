import { useEffect, useMemo, useRef, useState } from 'react';
import { Search } from 'lucide-react';
import { api, errText } from './tauri';
import type { AlbumSummaryDto, ArtistDto, PlayerActions, TrackDto } from './types';
import { isLiked } from './types';
import { Cover, fmtTime } from './components';
import type { PlayerSnapshot } from './types';

export interface PaletteAction {
  id: string;
  label: string;
  hint?: string;
  run: () => void;
}

export default function CommandPalette({
  open,
  onClose,
  actions,
  px,
  snap,
  onOpenAlbum,
  onOpenArtist,
}: {
  open: boolean;
  onClose: () => void;
  actions: PaletteAction[];
  px: PlayerActions;
  snap: PlayerSnapshot | null;
  onOpenAlbum?: (id: string) => void;
  onOpenArtist?: (id: string) => void;
}) {
  const [query, setQuery] = useState('');
  const [selected, setSelected] = useState(0);
  const [tracks, setTracks] = useState<TrackDto[]>([]);
  const [albums, setAlbums] = useState<AlbumSummaryDto[]>([]);
  const [artists, setArtists] = useState<ArtistDto[]>([]);
  const [trackLoading, setTrackLoading] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (open) {
      setQuery('');
      setSelected(0);
      setTracks([]);
      setAlbums([]);
      setArtists([]);
      // Focus after paint so the shortcut feels instant.
      requestAnimationFrame(() => inputRef.current?.focus());
    }
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const q = query.trim();
    if (q.length < 2) {
      setTracks([]);
      setAlbums([]);
      setArtists([]);
      return;
    }
    let alive = true;
    setTrackLoading(true);
    const t = setTimeout(() => {
      api
        .search(q)
        .then((r) => {
          if (!alive) return;
          setTracks(r.tracks.slice(0, 6));
          setAlbums((r.albums || []).slice(0, 3));
          setArtists((r.artists || []).slice(0, 3));
        })
        .catch(() => {
          if (!alive) return;
          setTracks([]);
          setAlbums([]);
          setArtists([]);
        })
        .finally(() => alive && setTrackLoading(false));
    }, 300);
    return () => {
      alive = false;
      clearTimeout(t);
    };
  }, [query, open]);

  const filteredActions = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return actions;
    return actions.filter(
      (a) =>
        a.label.toLowerCase().includes(q) ||
        (a.hint || '').toLowerCase().includes(q),
    );
  }, [actions, query]);

  const total = filteredActions.length + tracks.length + albums.length + artists.length;

  useEffect(() => {
    setSelected((s) => (total === 0 ? 0 : Math.min(s, total - 1)));
  }, [total]);

  if (!open) return null;

  const runAction = (a: PaletteAction) => {
    onClose();
    a.run();
  };

  const runTrack = (t: TrackDto, i: number) => {
    onClose();
    px.playQueue(tracks, i, 'search');
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      onClose();
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      setSelected((s) => (total === 0 ? 0 : (s + 1) % total));
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      setSelected((s) => (total === 0 ? 0 : (s - 1 + total) % total));
    } else if (e.key === 'Enter') {
      e.preventDefault();
      if (selected < filteredActions.length) {
        const a = filteredActions[selected];
        if (a) runAction(a);
      } else if (selected < filteredActions.length + tracks.length) {
        const ti = selected - filteredActions.length;
        const t = tracks[ti];
        if (t) runTrack(t, ti);
      } else if (selected < filteredActions.length + tracks.length + albums.length) {
        const ai = selected - filteredActions.length - tracks.length;
        const al = albums[ai];
        if (al) {
          onClose();
          onOpenAlbum?.(al.id);
        }
      } else {
        const ri = selected - filteredActions.length - tracks.length - albums.length;
        const ar = artists[ri];
        if (ar) {
          onClose();
          onOpenArtist?.(ar.id);
        }
      }
    }
  };

  return (
    <div className="scrim cmdk-scrim" onClick={onClose}>
      <div className="cmdk glass-panel" onClick={(e) => e.stopPropagation()}>
        <div className="cmdk-input-row">
          <Search size={18} color="var(--muted)" />
          <input
            ref={inputRef}
            className="cmdk-input"
            placeholder="Команда, трек, альбом или исполнитель… (Ctrl+K)"
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setSelected(0);
            }}
            onKeyDown={onKeyDown}
          />
          <kbd className="kbd">Esc</kbd>
        </div>

        <div className="cmdk-list">
          {filteredActions.map((a, i) => (
            <button
              key={a.id}
              className={`cmdk-item${selected === i ? ' sel' : ''}`}
              onMouseEnter={() => setSelected(i)}
              onClick={() => runAction(a)}
            >
              <span className="cmdk-label">{a.label}</span>
              {a.hint && <span className="cmdk-hint">{a.hint}</span>}
            </button>
          ))}

          {(tracks.length > 0 || trackLoading) && filteredActions.length > 0 && (
            <div className="cmdk-sep">Треки</div>
          )}
          {tracks.map((t, i) => {
            const pos = filteredActions.length + i;
            return (
              <button
                key={t.refId}
                className={`cmdk-item${selected === pos ? ' sel' : ''}`}
                onMouseEnter={() => setSelected(pos)}
                onClick={() => runTrack(t, i)}
              >
                <span className="cmdk-label">
                  {t.title}
                  <span className="cmdk-sub"> — {t.artistsName}</span>
                </span>
                <span className="cmdk-hint">
                  {isLiked(snap, t) ? '♥ · ' : ''}
                  {t.durationMs ? fmtTime(t.durationMs / 1000) : ''}
                </span>
              </button>
            );
          })}

          {albums.length > 0 && <div className="cmdk-sep">Альбомы</div>}
          {albums.map((al, i) => {
            const pos = filteredActions.length + tracks.length + i;
            return (
              <button
                key={al.id}
                className={`cmdk-item${selected === pos ? ' sel' : ''}`}
                onMouseEnter={() => setSelected(pos)}
                onClick={() => {
                  onClose();
                  onOpenAlbum?.(al.id);
                }}
              >
                <Cover url={al.coverUrl} size={34} className="cmdk-cover" />
                <span className="cmdk-label">
                  {al.title}
                  <span className="cmdk-sub"> — {al.artists.map((a) => a.name).join(', ')}</span>
                </span>
                <span className="cmdk-hint">Альбом</span>
              </button>
            );
          })}

          {artists.length > 0 && <div className="cmdk-sep">Исполнители</div>}
          {artists.map((ar, i) => {
            const pos = filteredActions.length + tracks.length + albums.length + i;
            return (
              <button
                key={ar.id}
                className={`cmdk-item${selected === pos ? ' sel' : ''}`}
                onMouseEnter={() => setSelected(pos)}
                onClick={() => {
                  onClose();
                  onOpenArtist?.(ar.id);
                }}
              >
                <span className="cmdk-artist-tile">{(ar.name || '?').slice(0, 1).toUpperCase()}</span>
                <span className="cmdk-label">{ar.name}</span>
                <span className="cmdk-hint">Исполнитель</span>
              </button>
            );
          })}

          {total === 0 && (
            <div className="cmdk-empty">
              {trackLoading ? 'Ищу…' : 'Ничего не найдено'}
            </div>
          )}
        </div>

        <div className="cmdk-foot">
          <span><kbd>↑↓</kbd> навигация</span>
          <span><kbd>Enter</kbd> выбрать</span>
          <span><kbd>Ctrl+K</kbd> закрыть</span>
        </div>
      </div>
    </div>
  );
}

export function paletteError(e: unknown): string {
  return errText(e);
}
