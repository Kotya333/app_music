import { useEffect, useMemo, useState } from 'react';
import { Download } from 'lucide-react';
import { api, errText } from '../tauri';
import type {
  Detail,
  ListenEvent,
  Page,
  PlayerActions,
  PlayerSnapshot,
  StatsSummary,
  TrackDto,
} from '../types';
import { isLiked } from '../types';
import { AlbumCard, Cover, EmptyState, Spinner, TrackRow, fmtDateTime, fmtLong, useArtworkPalette } from '../components';
import { extractPalette } from '../artwork';

interface AlbumAgg {
  id: string;
  title: string;
  coverUrl: string | null;
  artists: string;
  count: number;
}

const DONUT_COLORS = ['#f28c45', '#ffa45f', '#38bdf8', '#a3e635', '#a78bfa', '#f472b6', '#facc15', '#94a3b8'];

function GenreDonut({ data }: { data: { genre: string; count: number }[] }) {
  const total = data.reduce((acc, d) => acc + d.count, 0) || 1;
  const r = 52;
  const c = 2 * Math.PI * r;
  let acc = 0;
  return (
    <div className="donut-wrap">
      <svg width="132" height="132" viewBox="0 0 132 132" className="donut-svg" aria-label="Жанры">
        <circle cx="66" cy="66" r={r} fill="none" stroke="rgba(255,255,255,0.06)" strokeWidth="16" />
        {data.map((d, i) => {
          const frac = d.count / total;
          const dash = frac * c;
          const offset = -acc * c;
          acc += frac;
          return (
            <circle
              key={d.genre}
              cx="66"
              cy="66"
              r={r}
              fill="none"
              stroke={DONUT_COLORS[i % DONUT_COLORS.length]}
              strokeWidth="16"
              strokeDasharray={`${Math.max(0, dash - 2)} ${c - dash + 2}`}
              strokeDashoffset={offset}
              transform="rotate(-90 66 66)"
            />
          );
        })}
      </svg>
      <div className="donut-legend">
        {data.map((d, i) => (
          <div className="donut-legend-row" key={d.genre}>
            <span className="donut-dot" style={{ background: DONUT_COLORS[i % DONUT_COLORS.length] }} />
            <span className="donut-legend-name">{d.genre}</span>
            <span className="donut-legend-val">
              {d.count} · {Math.round((d.count / total) * 100)}%
            </span>
          </div>
        ))}
      </div>
    </div>
  );
}

export default function IdentityPage({
  snap,
  px,
  login,
  loggedIn,
  notify,
  nav,
}: {
  snap: PlayerSnapshot | null;
  px: PlayerActions;
  login: string;
  loggedIn: boolean;
  notify: (t: string) => void;
  nav?: (page: Page, detail?: Detail) => void;
}) {
  const [stats, setStats] = useState<StatsSummary | null>(null);
  const [liked, setLiked] = useState<TrackDto[]>([]);
  const [likedTotal, setLikedTotal] = useState(0);
  const [playlistsCount, setPlaylistsCount] = useState<number | null>(null);
  const [recent, setRecent] = useState<ListenEvent[]>([]);
  const [allEvents, setAllEvents] = useState<ListenEvent[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [exporting, setExporting] = useState(false);

  useEffect(() => {
    let alive = true;
    setLoading(true);
    (async () => {
      try {
        const [st, hist] = await Promise.all([api.stats('all'), api.history('month')]);
        if (!alive) return;
        setStats(st);
        setRecent(hist.slice(0, 12));
        const allSettled = await Promise.allSettled([api.history('all')]);
        if (alive && allSettled[0].status === 'fulfilled') setAllEvents(allSettled[0].value);
        if (loggedIn) {
          const [lk, pls] = await Promise.allSettled([api.liked(), api.playlists()]);
          if (!alive) return;
          if (lk.status === 'fulfilled') {
            setLiked(lk.value.tracks);
            setLikedTotal(lk.value.total);
          }
          if (pls.status === 'fulfilled') setPlaylistsCount(pls.value.length);
        }
      } catch (e) {
        if (alive) setError(errText(e));
      } finally {
        if (alive) setLoading(false);
      }
    })();
    return () => {
      alive = false;
    };
  }, [loggedIn]);

  const favoriteAlbums: AlbumAgg[] = useMemo(() => {
    const map = new Map<string, AlbumAgg>();
    for (const t of liked) {
      const a = t.albums[0];
      if (!a || !a.id) continue;
      const ent =
        map.get(a.id) ||
        ({ id: a.id, title: a.title || t.albumTitle, coverUrl: a.coverUrl || t.coverUrl, artists: t.artistsName, count: 0 } as AlbumAgg);
      ent.count += 1;
      map.set(a.id, ent);
    }
    return [...map.values()].sort((x, y) => y.count - x.count).slice(0, 6);
  }, [liked]);

  // Favorite artists from account likes (separate from local most-played).
  const likedArtists = useMemo(() => {
    const map = new Map<string, number>();
    for (const t of liked) {
      const name = t.artists[0]?.name;
      if (name) map.set(name, (map.get(name) || 0) + 1);
    }
    return [...map.entries()]
      .map(([name, count]) => ({ name, count }))
      .sort((a, b) => b.count - a.count)
      .slice(0, 8);
  }, [liked]);
  const maxLikedArtist = Math.max(1, ...likedArtists.map((a) => a.count));

  // Genres from liked albums (API data; empty genre string = API didn't send it).
  const genres = useMemo(() => {
    const map = new Map<string, number>();
    for (const t of liked) {
      const g = (t.albums[0]?.genre || '').trim();
      if (g) map.set(g, (map.get(g) || 0) + 1);
    }
    return [...map.entries()]
      .map(([genre, count]) => ({ genre, count }))
      .sort((a, b) => b.count - a.count)
      .slice(0, 6);
  }, [liked]);

  // Artists first seen in local history within the last 30 days.
  const discovered = useMemo(() => {
    const src = allEvents.length ? allEvents : recent;
    if (!src.length) return [] as { name: string; firstTs: number; plays: number }[];
    const nowSec = Math.floor(Date.now() / 1000);
    const cutoff = nowSec - 30 * 86400;
    const first = new Map<string, number>();
    const plays = new Map<string, number>();
    for (const e of src) {
      for (const raw of e.artists.split(',')) {
        const name = raw.trim();
        if (!name) continue;
        const prev = first.get(name);
        if (prev == null || e.ts < prev) first.set(name, e.ts);
        if (e.ts >= cutoff) plays.set(name, (plays.get(name) || 0) + 1);
      }
    }
    return [...first.entries()]
      .filter(([, ts]) => ts >= cutoff)
      .map(([name, firstTs]) => ({ name, firstTs, plays: plays.get(name) || 0 }))
      .sort((a, b) => b.firstTs - a.firstTs)
      .slice(0, 6);
  }, [allEvents, recent]);

  // Listening activity per day, last 14 days (local history, ts is seconds).
  const dayActivity = useMemo(() => {
    const src = allEvents.length ? allEvents : recent;
    const out: { label: string; count: number }[] = [];
    const midnight = Math.floor(Date.now() / 1000);
    const todayStart = midnight - (midnight % 86400);
    for (let i = 13; i >= 0; i--) {
      const start = todayStart - i * 86400;
      const d = new Date(start * 1000);
      const count = src.reduce((acc, e) => (e.ts >= start && e.ts < start + 86400 ? acc + 1 : acc), 0);
      out.push({
        label: `${String(d.getDate()).padStart(2, '0')}.${String(d.getMonth() + 1).padStart(2, '0')}`,
        count,
      });
    }
    return out;
  }, [allEvents, recent]);
  const maxDay = Math.max(1, ...dayActivity.map((d) => d.count));

  const tasteCovers = useMemo(() => {
    const seen = new Set<string>();
    const out: string[] = [];
    const push = (u: string | null | undefined) => {
      if (u && !seen.has(u)) {
        seen.add(u);
        out.push(u);
      }
    };
    for (const a of favoriteAlbums) push(a.coverUrl);
    for (const t of stats?.topTracks || []) push(t.coverUrl || null);
    return out.slice(0, 8);
  }, [favoriteAlbums, stats]);

  const topCover = stats?.topTracks[0]?.coverUrl || liked[0]?.coverUrl || null;
  useArtworkPalette(topCover);

  const hasData = (stats && stats.totalPlays > 0) || liked.length > 0;
  const maxArtistSec = stats ? Math.max(1, ...stats.topArtists.map((a) => a.seconds)) : 1;
  const currentRef = snap?.current?.refId;

  const exportPoster = async () => {
    setExporting(true);
    try {
      const topCover = stats?.topTracks[0]?.coverUrl || liked[0]?.coverUrl || null;
      const palette = (await extractPalette(topCover)) || {
        primary: 'rgb(242,140,69)',
        secondary: 'rgb(255,164,95)',
        accent: 'rgb(242,140,69)',
        bg: 'rgb(16,17,19)',
      };
      const canvas = document.createElement('canvas');
      canvas.width = 1200;
      canvas.height = 630;
      const x = canvas.getContext('2d');
      if (!x) throw new Error('canvas недоступен');
      const grad = x.createLinearGradient(0, 0, 1200, 630);
      grad.addColorStop(0, palette.bg);
      grad.addColorStop(0.55, palette.primary);
      grad.addColorStop(1, palette.bg);
      x.fillStyle = grad;
      x.fillRect(0, 0, 1200, 630);
      // Vinyl deco circles
      x.strokeStyle = 'rgba(255,255,255,0.18)';
      for (const r of [150, 205, 260]) {
        x.beginPath();
        x.arc(1020, 120, r, 0, Math.PI * 2);
        x.lineWidth = 2;
        x.stroke();
      }
      x.fillStyle = palette.accent;
      x.beginPath();
      x.arc(1020, 120, 92, 0, Math.PI * 2);
      x.fill();
      x.fillStyle = '#14100c';
      x.font = '800 92px Inter, sans-serif';
      x.fillText('Y', 995, 158);

      x.fillStyle = '#f4f4f5';
      x.font = '800 54px Inter, sans-serif';
      x.fillText('YMR · Music Identity', 64, 110);
      x.font = '600 34px Inter, sans-serif';
      x.fillStyle = 'rgba(244,244,245,0.85)';
      x.fillText(login || 'Гость', 64, 162);

      let ty = 250;
      x.font = '700 26px Inter, sans-serif';
      x.fillStyle = 'rgba(244,244,245,0.65)';
      x.fillText('ЛЮБИМЫЕ ИСПОЛНИТЕЛИ', 64, ty);
      ty += 40;
      x.font = '600 30px Inter, sans-serif';
      x.fillStyle = '#f4f4f5';
      const artists = (stats?.topArtists || []).slice(0, 4).map((a) => a.name);
      x.fillText(artists.length ? artists.join('  ·  ') : '—', 64, ty);

      const genreLine = genres.slice(0, 3).map((g) => g.genre).join('  ·  ');
      if (genreLine) {
        ty += 34;
        x.font = '600 24px Inter, sans-serif';
        x.fillStyle = palette.secondary;
        x.fillText(genreLine, 64, ty);
      }

      ty += 56;
      x.font = '700 26px Inter, sans-serif';
      x.fillStyle = 'rgba(244,244,245,0.65)';
      x.fillText('ТОП ТРЕКОВ', 64, ty);
      ty += 40;
      x.font = '500 27px Inter, sans-serif';
      x.fillStyle = '#f4f4f5';
      for (const t of (stats?.topTracks || []).slice(0, 3)) {
        x.fillText(`${t.title} — ${t.artists}`, 64, ty);
        ty += 38;
      }

      x.font = '500 24px Inter, sans-serif';
      x.fillStyle = 'rgba(244,244,245,0.75)';
      const facts = [
        stats ? `${stats.totalPlays} прослушиваний` : '',
        stats ? fmtLong(stats.totalSeconds) : '',
        likedTotal ? `${likedTotal} лайков` : '',
        playlistsCount != null ? `${playlistsCount} плейлистов` : '',
      ]
        .filter(Boolean)
        .join('  ·  ');
      x.fillText(facts, 64, 578);
      x.font = '500 22px Inter, sans-serif';
      x.fillStyle = 'rgba(244,244,245,0.5)';
      x.fillText('Personal Music Experience · собрано локально из вашей истории и лайков', 64, 606);

      // Album covers strip (best-effort: CORS failures simply skip a cover,
      // the canvas stays exportable because we wait with a timeout).
      const loadImg = (url: string) =>
        new Promise<HTMLImageElement | null>((res) => {
          const img = new Image();
          img.crossOrigin = 'anonymous';
          img.onload = () => res(img);
          img.onerror = () => res(null);
          img.src = url;
          window.setTimeout(() => res(null), 2500);
        });
      const coverImgs = await Promise.all(tasteCovers.slice(0, 5).map(loadImg));
      coverImgs.forEach((img, i) => {
        if (!img) return;
        const cx = 688 + i * 92;
        const cy = 492;
        const sz = 78;
        x.save();
        x.beginPath();
        try {
          x.roundRect(cx, cy, sz, sz, 12);
        } catch {
          x.rect(cx, cy, sz, sz);
        }
        x.clip();
        x.drawImage(img, cx, cy, sz, sz);
        x.restore();
      });

      // Palette strip along the bottom edge.
      const stripColors = [palette.primary, palette.secondary, palette.accent, palette.bg];
      stripColors.forEach((col, i) => {
        x.fillStyle = col;
        x.fillRect((1200 / stripColors.length) * i, 618, 1200 / stripColors.length, 12);
      });

      const a = document.createElement('a');
      a.href = canvas.toDataURL('image/png');
      a.download = 'ymr-music-identity.png';
      a.click();
      notify('Карточка профиля сохранена');
    } catch (e) {
      notify(`Не удалось экспортировать: ${errText(e)}`);
    } finally {
      setExporting(false);
    }
  };

  if (loading) {
    return (
      <div>
        <h1 className="page-title">Personal Music Identity</h1>
        <Spinner text="Собираю ваш музыкальный профиль…" />
      </div>
    );
  }

  return (
    <div>
      <div className="identity-hero">
        <div className="identity-avatar">{(login || 'Г').slice(0, 1).toUpperCase()}</div>
        <div style={{ flex: 1, minWidth: 0 }}>
          <div className="hero-kicker">Personal Music Identity</div>
          <div className="identity-name">{loggedIn ? login || 'Слушатель' : 'Гостевой профиль'}</div>
          <div className="identity-facts">
            {stats ? `${stats.totalPlays} прослушиваний` : '0 прослушиваний'}
            {stats ? ` · ${fmtLong(stats.totalSeconds)}` : ''}
            {likedTotal ? ` · ${likedTotal} лайков` : ''}
            {playlistsCount != null ? ` · ${playlistsCount} плейлистов` : ''}
          </div>
          {genres.length > 0 && (
            <div className="identity-genres-line">
              {genres.slice(0, 3).map((g) => g.genre).join(' · ')}
            </div>
          )}
          <div className="hint" style={{ marginTop: 6 }}>
            Источники: локальная история прослушиваний этого приложения и «Мне нравится»
            из Яндекс Музыки. Чужих сервисов и выдуманных цифр здесь нет.
          </div>
        </div>
        <button className="btn btn-primary" onClick={() => void exportPoster()} disabled={exporting || !hasData}>
          <Download size={16} /> {exporting ? 'Рисую…' : 'Экспорт карточки'}
        </button>
      </div>

      {error && <div className="error-box" style={{ marginTop: 18 }}>{error}</div>}

      {!hasData && !error && (
        <div style={{ marginTop: 22 }}>
          <EmptyState
            title="Данных пока мало"
            text="Послушайте музыку в этом приложении или поставьте лайки в Яндекс Музыке — здесь появятся ваши любимые исполнители, треки и альбомы. Локальная статистика пишется только на этом компьютере."
          />
        </div>
      )}

      {stats && stats.topArtists.length > 0 && (
        <>
          <div className="section-title">Чаще всего слушаете</div>
          <p className="page-sub" style={{ marginTop: -8 }}>По секундам прослушивания · локальная история этого приложения</p>
          {stats.topArtists.map((a) => (
            <div className="bar-line" key={a.name}>
              <div className="bar-name" title={a.name}>{a.name}</div>
              <div className="bar-track">
                <div className="bar-fill" style={{ width: `${Math.max(2, (a.seconds / maxArtistSec) * 100)}%` }} />
              </div>
              <div className="bar-val">{fmtLong(a.seconds)} · {a.plays}</div>
            </div>
          ))}
        </>
      )}

      {likedArtists.length > 0 && (
        <>
          <div className="section-title">Любимые исполнители</div>
          <p className="page-sub" style={{ marginTop: -8 }}>По количеству лайков · ваш аккаунт Яндекс Музыки</p>
          {likedArtists.map((a) => (
            <div className="bar-line" key={a.name}>
              <div className="bar-name" title={a.name}>{a.name}</div>
              <div className="bar-track">
                <div className="bar-fill" style={{ width: `${Math.max(2, (a.count / maxLikedArtist) * 100)}%` }} />
              </div>
              <div className="bar-val">{a.count} лайков</div>
            </div>
          ))}
        </>
      )}

      {genres.length > 0 && (
        <>
          <div className="section-title">Музыкальные жанры</div>
          <p className="page-sub" style={{ marginTop: -8 }}>По жанрам понравившихся альбомов · данные API</p>
          <GenreDonut data={genres} />
        </>
      )}
      {loggedIn && genres.length === 0 && liked.length > 0 && (
        <p className="hint" style={{ marginTop: 8 }}>
          API не вернул жанры для ваших понравившихся альбомов — блок жанров недоступен для этих данных.
        </p>
      )}

      {tasteCovers.length > 1 && (
        <>
          <div className="section-title">Вкус в обложках</div>
          <div className="taste-mosaic">
            {tasteCovers.map((u, i) => (
              <Cover key={u + i} url={u} size={200} className="taste-cover" />
            ))}
          </div>
        </>
      )}

      {stats && stats.topTracks.length > 0 && (
        <>
          <div className="section-title">Любимые треки</div>
          <div className="rows">
            {stats.topTracks.slice(0, 10).map((t) => (
              <div
                key={t.trackId + t.title}
                className="track-row"
                title="Играть"
                onClick={() =>
                  px.playQueue(
                    [
                      {
                        id: t.trackId,
                        title: t.title,
                        artists: t.artists.split(',').map((n) => n.trim()).filter(Boolean).map((name) => ({ id: '', name })),
                        albums: [{ id: '', title: '', coverUri: '', coverUrl: t.coverUrl || null, year: null }],
                        durationMs: 0,
                        explicit: false,
                        available: true,
                        refId: t.trackId,
                        artistsName: t.artists,
                        albumTitle: '',
                        coverUrl: t.coverUrl || null,
                      },
                    ],
                    0,
                    'history',
                  )
                }
              >
                <Cover url={t.coverUrl || null} size={46} className="row-cover" />
                <div className="row-main">
                  <div className="row-title">{t.title}</div>
                  <div className="row-artist">{t.artists}</div>
                </div>
                <div className="row-meta">{fmtLong(t.seconds)} · {t.plays}×</div>
              </div>
            ))}
          </div>
        </>
      )}

      {favoriteAlbums.length > 0 && (
        <>
          <div className="section-title">Любимые альбомы (из лайков)</div>
          <div className="grid">
            {favoriteAlbums.map((a) => (
              <AlbumCard
                key={a.id}
                title={a.title}
                sub={`${a.artists} · ${a.count} лайков`}
                coverUrl={a.coverUrl}
                onOpen={() => nav?.('search', { type: 'album', id: a.id })}
              />
            ))}
          </div>
        </>
      )}

      {(allEvents.length > 0 || recent.length > 0) && (
        <>
          <div className="section-title">Активность по дням</div>
          <p className="page-sub" style={{ marginTop: -8 }}>Прослушивания за последние 14 дней · локальная история</p>
          <div className="day-bars">
            {dayActivity.map((d) => (
              <div className="day-bar-col" key={d.label} title={`${d.label}: ${d.count}`}>
                <div className="day-bar-track">
                  <div className="day-bar-fill" style={{ height: `${Math.max(d.count ? 6 : 0, (d.count / maxDay) * 100)}%` }} />
                </div>
                <div className="day-bar-label">{d.label.slice(0, 5)}</div>
                <div className="day-bar-count">{d.count || ''}</div>
              </div>
            ))}
          </div>
        </>
      )}

      {discovered.length > 0 && (
        <>
          <div className="section-title">Открытия последних 30 дней</div>
          <p className="page-sub" style={{ marginTop: -8 }}>Исполнители, впервые появившиеся в вашей локальной истории за месяц</p>
          <div className="mood-row" style={{ marginTop: 0 }}>
            {discovered.map((d) => (
              <span className="chip discovered-chip" key={d.name} title={`Впервые: ${fmtDateTime(d.firstTs)}`}>
                {d.name}
                <span className="discovered-plays">{d.plays}×</span>
              </span>
            ))}
          </div>
        </>
      )}

      {recent.length > 0 && (
        <>
          <div className="section-title">Временная шкала · недавние треки</div>
          <div className="rows">
            {recent.slice(0, 8).map((e) => (
              <TrackRow
                key={`${e.ts}-${e.refId}`}
                track={{
                  id: e.trackId,
                  title: e.title,
                  artists: e.artists.split(',').map((n) => n.trim()).filter(Boolean).map((name) => ({ id: '', name })),
                  albums: [{ id: e.albumId, title: e.album, coverUri: e.coverUri, coverUrl: e.coverUrl || null, year: null }],
                  durationMs: Math.round(e.duration * 1000),
                  explicit: false,
                  available: true,
                  refId: e.refId,
                  artistsName: e.artists,
                  albumTitle: e.album,
                  coverUrl: e.coverUrl || null,
                }}
                current={e.refId === currentRef}
                playing={e.refId === currentRef && !!snap && !snap.paused}
                liked={isLiked(snap, {
                  id: e.trackId,
                  refId: e.refId,
                } as TrackDto)}
                rightMeta={fmtDateTime(e.ts)}
                onPlay={() =>
                  px.playQueue(
                    [
                      {
                        id: e.trackId,
                        title: e.title,
                        artists: e.artists.split(',').map((n) => n.trim()).filter(Boolean).map((name) => ({ id: '', name })),
                        albums: [{ id: e.albumId, title: e.album, coverUri: e.coverUri, coverUrl: e.coverUrl || null, year: null }],
                        durationMs: Math.round(e.duration * 1000),
                        explicit: false,
                        available: true,
                        refId: e.refId,
                        artistsName: e.artists,
                        albumTitle: e.album,
                        coverUrl: e.coverUrl || null,
                      },
                    ],
                    0,
                    'history',
                  )
                }
                onLike={() =>
                  px.like({
                    id: e.trackId,
                    title: e.title,
                    artists: e.artists.split(',').map((n) => n.trim()).filter(Boolean).map((name) => ({ id: '', name })),
                    albums: [{ id: e.albumId, title: e.album, coverUri: e.coverUri, coverUrl: e.coverUrl || null, year: null }],
                    durationMs: Math.round(e.duration * 1000),
                    explicit: false,
                    available: true,
                    refId: e.refId,
                    artistsName: e.artists,
                    albumTitle: e.album,
                    coverUrl: e.coverUrl || null,
                  })
                }
              />
            ))}
          </div>
        </>
      )}
    </div>
  );
}
