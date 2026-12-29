import { useEffect, useState } from 'react';
import { ChevronLeft, Play, Shuffle, X } from 'lucide-react';
import { api, errText } from '../tauri';
import type {
  AlbumFullDto,
  Detail,
  Page,
  PlayerActions,
  PlayerSnapshot,
  SearchDto,
} from '../types';
import { isLiked } from '../types';
import { AlbumCard, albumSummaryToCardProps, Cover, EmptyState, Spinner, TrackRow, useArtworkPalette } from '../components';

export default function SearchPage({
  query,
  snap,
  px,
  nav,
  onSuggest,
}: {
  query: string;
  snap: PlayerSnapshot | null;
  px: PlayerActions;
  nav: (page: Page, detail?: Detail) => void;
  onSuggest?: (q: string) => void;
}) {
  const [recents, setRecents] = useState<string[]>(() => {
    try {
      const raw = JSON.parse(localStorage.getItem('ymr-recent-searches') || '[]');
      return Array.isArray(raw) ? raw.filter((x) => typeof x === 'string') : [];
    } catch {
      return [];
    }
  });
  const [cat, setCat] = useState<'all' | 'tracks' | 'albums' | 'artists'>('all');

  const saveRecent = (q: string) => {
    setRecents((prev) => {
      const next = [q, ...prev.filter((x) => x.toLowerCase() !== q.toLowerCase())].slice(0, 8);
      try {
        localStorage.setItem('ymr-recent-searches', JSON.stringify(next));
      } catch {
        /* storage unavailable */
      }
      return next;
    });
  };
  const clearRecents = () => {
    setRecents([]);
    try {
      localStorage.removeItem('ymr-recent-searches');
    } catch {
      /* storage unavailable */
    }
  };
  const [results, setResults] = useState<SearchDto | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [searchedFor, setSearchedFor] = useState('');

  useEffect(() => {
    const q = query.trim();
    if (q.length < 2) {
      setResults(null);
      setSearchedFor('');
      setLoading(false);
      return;
    }
    setLoading(true);
    let cancelled = false;
    const timer = setTimeout(() => {
      api
        .search(q)
        .then((r) => {
          if (cancelled) return;
          setResults(r);
          setSearchedFor(q);
          setError(null);
          saveRecent(q);
        })
        .catch((e) => {
          if (!cancelled) setError(errText(e));
        })
        .finally(() => {
          if (!cancelled) setLoading(false);
        });
    }, 450);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [query]);

  const currentRef = snap?.current?.refId;

  return (
    <div>
      <h1 className="page-title">Поиск</h1>
      <p className="page-sub">Треки, альбомы и исполнители. Запрос вводится в поле сверху.</p>

      {loading && (
        <div className="skel-list" aria-label="Ищу…">
          {[0, 1, 2, 3, 4].map((i) => (
            <div key={i} className="skel-row">
              <div className="skel-box" />
              <div className="skel-lines">
                <div className="skel-line w60" />
                <div className="skel-line w35" />
              </div>
            </div>
          ))}
        </div>
      )}
      {error && <div className="error-box">{error}</div>}

      {!loading && !results && !error && (
        <>
          <EmptyState
            title="Что послушаем?"
            text="Введите название трека, исполнителя или альбома в строке поиска сверху."
          />
          {recents.length > 0 && (
            <>
              <div className="search-recents-head">
                <span className="section-title" style={{ margin: 0 }}>Недавние запросы</span>
                <button className="btn" onClick={clearRecents} title="Очистить историю поиска">
                  <X size={14} /> Очистить
                </button>
              </div>
              <div className="mood-row">
                {recents.map((r) => (
                  <button key={r} className="chip" onClick={() => onSuggest?.(r)}>
                    {r}
                  </button>
                ))}
              </div>
            </>
          )}
          {snap?.current && (
            <div className="mood-row">
              <span className="hint">Похожее:</span>
              <button
                className="chip"
                onClick={() => onSuggest?.(snap.current!.artistsName.split(',')[0].trim())}
              >
                {snap.current.artistsName.split(',')[0].trim()}
              </button>
            </div>
          )}
        </>
      )}

      {results && (
        <>
          {results.tracks.length === 0 && results.albums.length === 0 && results.artists.length === 0 ? (
            <EmptyState title="Ничего не нашлось" text={`По запросу «${searchedFor}» пусто. Попробуйте другое название.`} />
          ) : (
            <>
              <div className="tabs search-tabs">
                {(
                  [
                    ['all', 'Все'],
                    ['tracks', 'Треки'],
                    ['albums', 'Альбомы'],
                    ['artists', 'Исполнители'],
                  ] as const
                ).map(([key, label]) => (
                  <button
                    key={key}
                    className={`chip${cat === key ? ' on' : ''}`}
                    onClick={() => setCat(key)}
                  >
                    {label}
                  </button>
                ))}
              </div>

              {(cat === 'all' || cat === 'tracks') && results.tracks.length > 0 && (
                <>
                  <div className="section-title">Треки</div>
                  <div className="rows">
                    {results.tracks.map((t, i) => (
                      <TrackRow
                        key={t.refId}
                        track={t}
                        index={i}
                        current={t.refId === currentRef}
                        playing={t.refId === currentRef && !!snap && !snap.paused}
                        liked={isLiked(snap, t)}
                        onPlay={() => px.playQueue(results.tracks, i, 'search')}
                        onLike={() => px.like(t)}
                      />
                    ))}
                  </div>
                </>
              )}

              {(cat === 'all' || cat === 'artists') && results.artists.length > 0 && (
                <>
                  <div className="section-title">Исполнители</div>
                  <div className="grid">
                    {results.artists.map((a) => (
                      <div key={a.id} className="card" onClick={() => nav('search', { type: 'artist', id: a.id })}>
                        <div
                          className="card-cover-wrap"
                          style={{ aspectRatio: '1', display: 'grid', placeItems: 'center', background: 'var(--elevated)', fontSize: 64, fontWeight: 800, color: 'var(--accent)' }}
                        >
                          {(a.name || '?').slice(0, 1).toUpperCase()}
                        </div>
                        <div className="card-title">{a.name}</div>
                        <div className="card-sub">Исполнитель</div>
                      </div>
                    ))}
                  </div>
                </>
              )}

              {(cat === 'all' || cat === 'albums') && results.albums.length > 0 && (
                <>
                  <div className="section-title">Альбомы</div>
                  <div className="grid">
                    {results.albums.map((a) => (
                      <AlbumCard key={a.id} {...albumSummaryToCardProps(a)} onOpen={() => nav('search', { type: 'album', id: a.id })} />
                    ))}
                  </div>
                </>
              )}
            </>
          )}
        </>
      )}
    </div>
  );
}

export function AlbumDetail({
  id,
  snap,
  px,
  onBack,
}: {
  id: string;
  snap: PlayerSnapshot | null;
  px: PlayerActions;
  onBack: () => void;
}) {
  const [album, setAlbum] = useState<AlbumFullDto | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    api.album(id).then((a) => alive && setAlbum(a)).catch((e) => alive && setError(errText(e)));
    return () => {
      alive = false;
    };
  }, [id]);

  useArtworkPalette(album?.coverUrl);

  if (error) return <div className="error-box">{error}</div>;
  if (!album) return <Spinner text="Загружаю альбом…" />;

  const currentRef = snap?.current?.refId;
  return (
    <div>
      <button className="btn back-btn" onClick={onBack}>
        <ChevronLeft size={16} /> Назад
      </button>
      <div className="detail-head">
        <Cover url={album.coverUrl} size={210} className="detail-cover" />
        <div>
          <div className="detail-kind">Альбом{album.year ? ` · ${album.year}` : ''}</div>
          <h1 className="detail-title">{album.title}</h1>
          <div className="detail-sub">
            {album.artists.map((a) => a.name).join(', ')} · {album.tracks.length} треков
          </div>
          <div style={{ display: 'flex', gap: 10 }}>
            <button
              className="btn btn-primary"
              disabled={album.tracks.length === 0}
              onClick={() => px.playQueue(album.tracks, 0, 'album')}
            >
              <Play size={16} fill="currentColor" /> Играть
            </button>
            <button
              className="btn"
              disabled={album.tracks.length === 0}
              onClick={() =>
                px.playQueue(album.tracks, Math.floor(Math.random() * album.tracks.length), 'album')
              }
            >
              <Shuffle size={16} /> Случайно
            </button>
          </div>
        </div>
      </div>
      <div className="rows">
        {album.tracks.map((t, i) => (
          <TrackRow
            key={t.refId}
            track={t}
            index={i}
            current={t.refId === currentRef}
            playing={t.refId === currentRef && !!snap && !snap.paused}
            liked={isLiked(snap, t)}
            onPlay={() => px.playQueue(album.tracks, i, 'album')}
            onLike={() => px.like(t)}
          />
        ))}
      </div>
    </div>
  );
}

export function ArtistDetail({
  id,
  snap,
  px,
  onBack,
}: {
  id: string;
  snap: PlayerSnapshot | null;
  px: PlayerActions;
  onBack: () => void;
}) {
  const [name, setName] = useState('');
  const [tracks, setTracks] = useState<import('../types').TrackDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    setLoading(true);
    api
      .artist(id)
      .then((r) => {
        if (!alive) return;
        setName(r.name);
        setTracks(r.tracks);
      })
      .catch((e) => alive && setError(errText(e)))
      .finally(() => alive && setLoading(false));
    return () => {
      alive = false;
    };
  }, [id]);

  useArtworkPalette(tracks[0]?.coverUrl);

  if (error) return <div className="error-box">{error}</div>;
  if (loading) return <Spinner text="Загружаю исполнителя…" />;

  const currentRef = snap?.current?.refId;
  return (
    <div>
      <button className="btn back-btn" onClick={onBack}>
        <ChevronLeft size={16} /> Назад
      </button>
      <div className="detail-head">
        <div
          className="detail-cover"
          style={{ display: 'grid', placeItems: 'center', fontSize: 92, fontWeight: 800, color: 'var(--accent)' }}
        >
          {(name || '?').slice(0, 1).toUpperCase()}
        </div>
        <div>
          <div className="detail-kind">Исполнитель</div>
          <h1 className="detail-title">{name || '—'}</h1>
          <div className="detail-sub">Популярные треки · {tracks.length}</div>
          <button
            className="btn btn-primary"
            disabled={tracks.length === 0}
            onClick={() => px.playQueue(tracks, 0, 'artist')}
          >
            <Play size={16} fill="currentColor" /> Играть
          </button>
        </div>
      </div>
      <div className="rows">
        {tracks.map((t, i) => (
          <TrackRow
            key={t.refId}
            track={t}
            index={i}
            current={t.refId === currentRef}
            playing={t.refId === currentRef && !!snap && !snap.paused}
            liked={isLiked(snap, t)}
            onPlay={() => px.playQueue(tracks, i, 'artist')}
            onLike={() => px.like(t)}
          />
        ))}
      </div>
    </div>
  );
}
