import { useEffect, useMemo, useState } from 'react';
import { ChevronLeft, Heart, LayoutGrid, List, Music, Play, Shuffle } from 'lucide-react';
import { api, errText } from '../tauri';
import type { Detail, Page, PlayerActions, PlayerSnapshot, PlaylistDto, TrackDto } from '../types';
import { isLiked } from '../types';
import { Cover, EmptyState, GlassPopover, PlaylistCard, Spinner, TrackRow, fmtLong, useArtworkPalette } from '../components';

export default function Library({
  snap,
  px,
  nav,
  loggedIn,
}: {
  snap: PlayerSnapshot | null;
  px: PlayerActions;
  nav: (page: Page, detail?: Detail) => void;
  loggedIn: boolean;
}) {
  const [playlists, setPlaylists] = useState<PlaylistDto[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState('');
  const [sort, setSort] = useState<'name' | 'count'>('name');
  const [view, setView] = useState<'grid' | 'list'>('grid');
  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number; playlist: PlaylistDto } | null>(null);
  const openCtx = (e: React.MouseEvent, playlist: PlaylistDto) => {
    e.preventDefault();
    setCtxMenu({
      x: Math.min(e.clientX, window.innerWidth - 250),
      y: Math.min(e.clientY, window.innerHeight - 150),
      playlist,
    });
  };

  const filteredPlaylists = useMemo(() => {
    const q = filter.trim().toLowerCase();
    const arr = playlists.filter((p) => !q || p.title.toLowerCase().includes(q));
    return [...arr].sort((a, b) =>
      sort === 'count' ? b.trackCount - a.trackCount : a.title.localeCompare(b.title),
    );
  }, [playlists, filter, sort]);

  useEffect(() => {
    if (!loggedIn) return;
    let alive = true;
    setLoading(true);
    api
      .playlists()
      .then((p) => alive && setPlaylists(p))
      .catch((e) => alive && setError(errText(e)))
      .finally(() => alive && setLoading(false));
    return () => {
      alive = false;
    };
  }, [loggedIn]);

  if (!loggedIn) {
    return (
      <div>
        <h1 className="page-title">Коллекция</h1>
        <p className="page-sub">Ваши плейлисты и лайки.</p>
        <EmptyState
          title="Нужен вход по токену"
          text="Войдите в Настройках, чтобы увидеть свою коллекцию."
          action={
            <button className="btn btn-primary" onClick={() => nav('settings')}>
              Открыть настройки
            </button>
          }
        />
      </div>
    );
  }

  return (
    <div>
      <h1 className="page-title">Коллекция</h1>
      <p className="page-sub">Ваши плейлисты и лайки.</p>
      {loading && <Spinner text="Загружаю плейлисты…" />}
      {error && <div className="error-box">{error}</div>}
      <div className="library-tools">
        <input
          className="search-input"
          style={{ maxWidth: 320, height: 36 }}
          placeholder="Фильтр плейлистов…"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
        />
        <select className="sort-select" value={sort} onChange={(e) => setSort(e.target.value as 'name' | 'count')}>
          <option value="name">По названию</option>
          <option value="count">По количеству треков</option>
        </select>
        <div className="view-toggle">
          <button className={`icon-btn${view === 'grid' ? ' on' : ''}`} title="Сетка" onClick={() => setView('grid')}>
            <LayoutGrid size={18} />
          </button>
          <button className={`icon-btn${view === 'list' ? ' on' : ''}`} title="Список" onClick={() => setView('list')}>
            <List size={18} />
          </button>
        </div>
      </div>
      {view === 'list' ? (
        <div className="rows" style={{ marginBottom: 18 }}>
          <div
            className="track-row"
            onClick={() => nav('liked')}
            title="Мне нравится"
          >
            <div className="row-cover-fallback row-cover" style={{ background: 'var(--accent)', color: '#14100c' }}>
              <Heart size={20} fill="currentColor" />
            </div>
            <div className="row-main">
              <div className="row-title">Мне нравится</div>
              <div className="row-artist">Все лайкнутые треки</div>
            </div>
          </div>
          {filteredPlaylists.map((p) => (
            <div
              key={`${p.uid}:${p.kind}`}
              className="track-row"
              onClick={() => nav('library', { type: 'playlist', uid: p.uid, kind: p.kind })}
              onContextMenu={(e) => openCtx(e, p)}
              title={p.title}
            >
              <div className="row-cover-fallback row-cover">
                <Music size={20} />
              </div>
              <div className="row-main">
                <div className="row-title">{p.title}</div>
                <div className="row-artist">{p.trackCount} треков</div>
              </div>
            </div>
          ))}
        </div>
      ) : (
      <div className="grid">
        <div className="card liked-card" onClick={() => nav('liked')}>
          <Heart size={52} fill="currentColor" style={{ margin: 'auto auto 14px 4px' }} />
          <div className="card-title">Мне нравится</div>
          <div className="card-sub">Все лайкнутые треки</div>
        </div>
        {filteredPlaylists.map((p) => (
          <PlaylistCard
            key={`${p.uid}:${p.kind}`}
            playlist={p}
            onOpen={() => nav('library', { type: 'playlist', uid: p.uid, kind: p.kind })}
            onContextMenu={(e) => openCtx(e, p)}
          />
        ))}
      </div>
      )}
      {!loading && playlists.length === 0 && !error && (
        <div style={{ marginTop: 22 }}>
          <EmptyState title="Плейлистов пока нет" text="Создайте плейлист в Яндекс Музыке — он появится здесь." />
        </div>
      )}

      {ctxMenu && (
        <>
          <div className="ctx-overlay" onClick={() => setCtxMenu(null)} />
          <GlassPopover style={{ left: ctxMenu.x, top: ctxMenu.y }} onClick={(e) => e.stopPropagation()}>
            <button
              onClick={() => {
                const pl = ctxMenu.playlist;
                setCtxMenu(null);
                nav('library', { type: 'playlist', uid: pl.uid, kind: pl.kind });
              }}
            >
              Открыть
            </button>
            <button
              onClick={() => {
                void navigator.clipboard?.writeText(ctxMenu.playlist.title).catch(() => {});
                setCtxMenu(null);
              }}
            >
              Копировать название
            </button>
          </GlassPopover>
        </>
      )}
    </div>
  );
}

export function PlaylistDetail({
  uid,
  kind,
  snap,
  px,
  onBack,
}: {
  uid: number;
  kind: number;
  snap: PlayerSnapshot | null;
  px: PlayerActions;
  onBack: () => void;
}) {
  const [title, setTitle] = useState('');
  const [tracks, setTracks] = useState<TrackDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    setLoading(true);
    api
      .playlistTracks(uid, kind)
      .then((r) => {
        if (!alive) return;
        setTitle(r.title);
        setTracks(r.tracks);
      })
      .catch((e) => alive && setError(errText(e)))
      .finally(() => alive && setLoading(false));
    return () => {
      alive = false;
    };
  }, [uid, kind]);

  useArtworkPalette(tracks[0]?.coverUrl);

  if (error) return <div className="error-box">{error}</div>;
  if (loading) return <Spinner text="Загружаю плейлист…" />;

  const currentRef = snap?.current?.refId;
  return (
    <div>
      <button className="btn back-btn" onClick={onBack}>
        <ChevronLeft size={16} /> Назад
      </button>
      <div className="detail-head">
        <Cover url={tracks[0]?.coverUrl} size={210} className="detail-cover" />
        <div>
          <div className="detail-kind">Плейлист</div>
          <h1 className="detail-title">{title || 'Плейлист'}</h1>
          <div className="detail-sub">{tracks.length} треков</div>
          <div style={{ display: 'flex', gap: 10 }}>
            <button
              className="btn btn-primary"
              disabled={tracks.length === 0}
              onClick={() => px.playQueue(tracks, 0, 'playlist')}
            >
              <Play size={16} fill="currentColor" /> Играть
            </button>
            <button
              className="btn"
              disabled={tracks.length === 0}
              onClick={() => px.playQueue(tracks, Math.floor(Math.random() * tracks.length), 'playlist')}
            >
              <Shuffle size={16} /> Случайно
            </button>
          </div>
        </div>
      </div>
      {tracks.length === 0 ? (
        <EmptyState title="Пусто" text="В этом плейлисте пока нет треков." />
      ) : (
        <div className="rows">
          {tracks.map((t, i) => (
            <TrackRow
              key={t.refId + ':' + i}
              track={t}
              index={i}
              current={t.refId === currentRef}
              playing={t.refId === currentRef && !!snap && !snap.paused}
              liked={isLiked(snap, t)}
              onPlay={() => px.playQueue(tracks, i, 'playlist')}
              onLike={() => px.like(t)}
            />
          ))}
        </div>
      )}
    </div>
  );
}

export function LikedPage({
  snap,
  px,
  nav,
}: {
  snap: PlayerSnapshot | null;
  px: PlayerActions;
  nav: (page: Page, detail?: Detail) => void;
}) {
  const [tracks, setTracks] = useState<TrackDto[]>([]);
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState('');
  const [sort, setSort] = useState<'default' | 'title' | 'artist' | 'duration'>('default');

  const filteredTracks = useMemo(() => {
    const q = filter.trim().toLowerCase();
    const arr = tracks.filter(
      (t) =>
        !q ||
        t.title.toLowerCase().includes(q) ||
        t.artistsName.toLowerCase().includes(q),
    );
    const sorted = [...arr];
    if (sort === 'title') sorted.sort((a, b) => a.title.localeCompare(b.title));
    else if (sort === 'artist') sorted.sort((a, b) => a.artistsName.localeCompare(b.artistsName));
    else if (sort === 'duration') sorted.sort((a, b) => b.durationMs - a.durationMs);
    return sorted;
  }, [tracks, filter, sort]);

  useEffect(() => {
    let alive = true;
    setLoading(true);
    api
      .liked()
      .then((r) => {
        if (!alive) return;
        setTracks(r.tracks);
        setTotal(r.total);
      })
      .catch((e) => alive && setError(errText(e)))
      .finally(() => alive && setLoading(false));
    return () => {
      alive = false;
    };
  }, []);

  const currentRef = snap?.current?.refId;

  useArtworkPalette(tracks[0]?.coverUrl);
  const totalDurationSec = tracks.reduce((acc, t) => acc + (t.durationMs || 0) / 1000, 0);
  const playAll = () => {
    if (tracks.length) px.playQueue(tracks, 0, 'liked');
  };
  const shuffleAll = () => {
    if (!tracks.length) return;
    const shuffled = [...tracks].sort(() => Math.random() - 0.5);
    px.playQueue(shuffled, 0, 'liked');
  };

  return (
    <div>
      {/* Liked Songs hero: artwork-tinted gradient header (Spotify pattern, YMR palette) */}
      <div className="liked-hero">
        {tracks[0]?.coverUrl && (
          <img key={tracks[0].refId} src={tracks[0].coverUrl} alt="" className="liked-hero-bg" />
        )}
        <div className="liked-hero-tint" />
        <div className="liked-hero-icon">
          <Heart size={54} fill="currentColor" />
        </div>
        <div className="liked-hero-main">
          <div className="hero-kicker">Ваша коллекция</div>
          <h1 className="liked-hero-title">Мне нравится</h1>
          <p className="liked-hero-meta">
            {loading
              ? 'Загружаю…'
              : filter
                ? `${filteredTracks.length} из ${total} треков по запросу · ${fmtLong(totalDurationSec)}`
                : `${total} треков · ${fmtLong(totalDurationSec)}`}
          </p>
          <div className="liked-hero-actions">
            <button
              className="liked-play-round"
              title="Играть все"
              aria-label="Играть все"
              disabled={loading || tracks.length === 0}
              onClick={playAll}
            >
              <Play size={26} fill="currentColor" />
            </button>
            <button
              className="btn liked-shuffle-btn"
              disabled={loading || tracks.length === 0}
              onClick={shuffleAll}
            >
              <Shuffle size={16} /> Перемешать
            </button>
          </div>
        </div>
      </div>

      <div className="liked-tools glass-panel">
        <input
          className="search-input"
          style={{ maxWidth: 340, height: 38 }}
          placeholder="Поиск в понравившихся…"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
        />
        <select className="sort-select" value={sort} onChange={(e) => setSort(e.target.value as typeof sort)}>
          <option value="default">Порядок Яндекса</option>
          <option value="title">По названию</option>
          <option value="artist">По исполнителю</option>
          <option value="duration">Сначала длинные</option>
        </select>
      </div>

      {loading && <Spinner text="Загружаю «Мне нравится»…" />}
      {error && <div className="error-box">{error}</div>}
      {!loading && tracks.length === 0 && !error && (
        <EmptyState
          title="Пока пусто"
          text="Поставьте лайк любому треку — он появится здесь."
          action={
            <button className="btn btn-primary" onClick={() => nav('home')}>
              На главную
            </button>
          }
        />
      )}
      <div className="rows liked-rows">
        {filteredTracks.map((t, i) => (
          <TrackRow
            key={t.refId}
            track={t}
            index={i}
            current={t.refId === currentRef}
            playing={t.refId === currentRef && !!snap && !snap.paused}
            liked={isLiked(snap, t)}
            onPlay={() => px.playQueue(filteredTracks, i, 'liked')}
            onLike={() => px.like(t)}
          />
        ))}
      </div>
    </div>
  );
}
