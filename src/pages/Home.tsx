import { useEffect, useState } from 'react';
import {
  Heart,
  Pause,
  Play,
  SkipBack,
  SkipForward,
  Sparkles,
} from 'lucide-react';
import { api } from '../tauri';
import type { Detail, ListenEvent, Page, PlayerActions, PlayerSnapshot, PlaylistDto, TrackDto } from '../types';
import { isLiked } from '../types';
import { AlbumCard, Cover, EmptyState, PlaylistCard, TrackCard, TrackRow, eventToTrack, fmtDateTime, fmtTime } from '../components';

/* Artist photos survive page switches (no refetch on every Home visit). */
const artistCoverCache = new Map<string, string>();

export default function Home({
  snap,
  px,
  nav,
  notify,
  loggedIn,
}: {
  snap: PlayerSnapshot | null;
  px: PlayerActions;
  nav: (page: Page, detail?: Detail) => void;
  notify: (text: string) => void;
  login: string;
  loggedIn: boolean;
}) {
  const [recent, setRecent] = useState<ListenEvent[]>([]);
  const [playlists, setPlaylists] = useState<PlaylistDto[]>([]);
  const [likedTracks, setLikedTracks] = useState<TrackDto[]>([]);
  const [artistCovers, setArtistCovers] = useState<Record<string, string>>({});

  useEffect(() => {
    let alive = true;
    api.history('week').then((evs) => alive && setRecent(evs.slice(0, 12))).catch(() => {});
    if (loggedIn) {
      api.playlists().then((p) => alive && setPlaylists(p)).catch(() => {});
      api.liked().then((r) => alive && setLikedTracks(r.tracks)).catch(() => {});
    }
    return () => {
      alive = false;
    };
  }, [loggedIn]);

  useEffect(() => {
    if (!likedTracks.length) return;
    const counts = new Map<string, number>();
    const idByName = new Map<string, string>();
    for (const t of likedTracks) {
      const a = t.artists[0];
      if (!a?.name) continue;
      counts.set(a.name, (counts.get(a.name) || 0) + 1);
      if (a.id) idByName.set(a.name, a.id);
    }
    const topNames = [...counts.entries()]
      .sort((x, y) => y[1] - x[1])
      .slice(0, 5)
      .map((e) => e[0])
      .filter((n) => idByName.has(n));
    if (!topNames.length) return;
    let alive = true;
    const map: Record<string, string> = {};
    for (const n of topNames) {
      const cached = artistCoverCache.get(n);
      if (cached) map[n] = cached;
    }
    const missing = topNames.filter((n) => !artistCoverCache.has(n));
    if (!missing.length) {
      setArtistCovers(map);
      return;
    }
    Promise.allSettled(missing.map((n) => api.artist(idByName.get(n)!))).then((results) => {
      if (!alive) return;
      results.forEach((r, i) => {
        if (r.status === 'fulfilled' && r.value.coverUrl) {
          artistCoverCache.set(missing[i], r.value.coverUrl);
          map[missing[i]] = r.value.coverUrl;
        }
      });
      if (Object.keys(map).length) setArtistCovers(map);
    });
    return () => {
      alive = false;
    };
  }, [likedTracks]);

  const current = snap?.current ?? null;
  const playing = !!snap && snap.hasPlayer && !snap.paused;
  const idx = snap?.index ?? -1;
  const nextTracks = snap ? snap.queue.slice(idx + 1, idx + 7) : [];

  const startWave = () => px.waveStart(null, false);

  const favoriteArtists = (() => {
    const map = new Map<string, { id: string; name: string; count: number }>();
    for (const t of likedTracks) {
      const a = t.artists[0];
      if (!a?.name) continue;
      const ent = map.get(a.name) || { id: a.id, name: a.name, count: 0 };
      ent.count += 1;
      map.set(a.name, ent);
    }
    return [...map.values()].sort((a, b) => b.count - a.count).slice(0, 5);
  })();

  const favoriteAlbums = (() => {
    const map = new Map<string, { id: string; title: string; coverUrl: string | null; artists: string; count: number }>();
    for (const t of likedTracks) {
      const a = t.albums[0];
      if (!a?.id) continue;
      const ent =
        map.get(a.id) ||
        { id: a.id, title: a.title || t.albumTitle, coverUrl: a.coverUrl || t.coverUrl, artists: t.artistsName, count: 0 };
      ent.count += 1;
      map.set(a.id, ent);
    }
    return [...map.values()].sort((a, b) => b.count - a.count).slice(0, 6);
  })();

  return (
    <div>
      {/* Wave Hero — dynamic artwork gradient, big cover, up-next rail */}
      <div className="hero-v2">
        <Cover key={current?.refId ?? 'none'} url={current?.coverUrl} size={210} className="hero-cover-v2" />
        <div className="hero-main">
          <div key={current?.refId ?? 'none'} className="hero-track-swap">
          <div className="hero-title">{current ? current.title : 'Моя волна'}</div>
          <div className="hero-artist">
            {current ? current.artistsName : 'Персональная подборка под ваше настроение'}
          </div>
          <div className="hero-controls">
            <button className="icon-btn hero-ghost" title="Предыдущий" onClick={px.prev}>
              <SkipBack size={20} fill="currentColor" />
            </button>
            <button
              className="play-big hero-play"
              title={playing ? 'Пауза (Space)' : 'Играть (Space)'}
              onClick={() => (current ? px.toggle() : startWave())}
            >
              {playing ? <Pause size={26} fill="currentColor" /> : <Play size={26} fill="currentColor" />}
            </button>
            <button className="icon-btn hero-ghost" title="Следующий" onClick={px.next}>
              <SkipForward size={20} fill="currentColor" />
            </button>
            {current && (
              <button
                className={`icon-btn hero-ghost${isLiked(snap, current) ? ' on' : ''}`}
                title="Нравится"
                onClick={() => px.like(current)}
              >
                <Heart size={20} fill={isLiked(snap, current) ? 'currentColor' : 'none'} />
              </button>
            )}
            <button className="btn btn-primary hero-wave-btn" onClick={startWave} disabled={snap?.waveLoading}>
              <Sparkles size={16} />
              {snap?.waveLoading ? 'Собираю…' : 'Включить «Мою волну»'}
            </button>
          </div>
          </div>
        </div>

        {nextTracks.length > 0 && (
          <div className="hero-next">
            <div className="hero-next-title">Дальше в вашей волне</div>
            {nextTracks.slice(0, 4).map((t, i) => (
              <button
                key={t.refId + i}
                className="hero-next-row"
                title={`${t.title} — ${t.artistsName}`}
                onClick={() => px.playAt(idx + 1 + i)}
              >
                <Cover url={t.coverUrl} size={40} className="hero-next-cover" />
                <span className="hero-next-meta">
                  <span className="hero-next-track">{t.title}</span>
                  <span className="hero-next-artist">{t.artistsName}</span>
                </span>
                <span className="hero-next-dur">{fmtTime(t.durationMs / 1000)}</span>
              </button>
            ))}
          </div>
        )}
      </div>

      {recent.length > 0 && (
        <>
          <div className="section-title">Продолжить прослушивание</div>
          <div className="continue-row">
            {recent.slice(0, 8).map((e) => {
              const t = eventToTrack(e);
              return (
                <button
                  key={e.refId + e.ts}
                  className="continue-card"
                  title={`${t.title} — ${t.artistsName}`}
                  onClick={() => px.playQueue([t], 0, 'history')}
                >
                  <Cover url={t.coverUrl} size={54} className="continue-cover" />
                  <span className="continue-meta">
                    <span className="continue-title">{t.title}</span>
                    <span className="continue-artist">{t.artistsName}</span>
                    <span className="continue-date">{fmtDateTime(e.ts)}</span>
                  </span>
                </button>
              );
            })}
          </div>

          <div className="section-title">Недавно прослушанное</div>
          <div className="rows">
            {recent.slice(0, 5).map((e) => {
              const t = eventToTrack(e);
              return (
                <TrackRow
                  key={e.refId + e.ts}
                  track={t}
                  liked={isLiked(snap, t)}
                  rightMeta={fmtDateTime(e.ts)}
                  onPlay={() => px.playQueue([t], 0, 'history')}
                  onLike={() => px.like(t)}
                />
              );
            })}
          </div>
        </>
      )}

      {favoriteArtists.length > 0 && (
        <>
          <div className="section-title">Ваши исполнители</div>
          <div className="grid">
            {favoriteArtists.map((a) => (
              <div
                key={a.name}
                className="card artist-tile"
                onClick={() => a.id && nav('search', { type: 'artist', id: a.id })}
                title={a.name}
              >
                <div className="artist-avatar">
                  {(() => {
                    const cover =
                      artistCovers[a.name] ||
                      likedTracks.find((t) => t.artists[0]?.name === a.name && t.coverUrl)?.coverUrl;
                    return cover ? (
                      <img src={cover} alt={a.name} className="artist-photo" loading="lazy" />
                    ) : (
                      a.name.slice(0, 1).toUpperCase()
                    );
                  })()}
                </div>
                <div className="card-title">{a.name}</div>
                <div className="card-sub">{a.count} лайков</div>
              </div>
            ))}
          </div>
        </>
      )}

      {likedTracks.length > 0 && (
        <>
          <div className="section-title">Из понравившегося</div>
          <div className="grid">
            {likedTracks.slice(0, 6).map((t, i) => (
              <TrackCard
                key={t.refId}
                track={t}
                onPlay={() => px.playQueue(likedTracks, i, 'liked')}
              />
            ))}
          </div>
        </>
      )}

      {favoriteAlbums.length > 0 && (
        <>
          <div className="section-title">Рекомендованные альбомы</div>
          <div className="grid">
            {favoriteAlbums.map((a) => (
              <AlbumCard
                key={a.id}
                title={a.title}
                sub={`${a.artists} · ${a.count} лайков`}
                coverUrl={a.coverUrl}
                onOpen={() => nav('search', { type: 'album', id: a.id })}
              />
            ))}
          </div>
        </>
      )}

      {playlists.length > 0 && (
        <>
          <div className="section-title">Ваши плейлисты</div>
          <div className="grid">
            {playlists.slice(0, 6).map((p) => (
              <PlaylistCard
                key={`${p.uid}:${p.kind}`}
                playlist={p}
                onOpen={() => nav('library', { type: 'playlist', uid: p.uid, kind: p.kind })}
              />
            ))}
          </div>
        </>
      )}

      {!current && recent.length === 0 && playlists.length === 0 && likedTracks.length === 0 && (
        <div style={{ marginTop: 26 }}>
          <EmptyState
            title="Начните с волны"
            text="Включите «Мою волну» выше или найдите что-нибудь в поиске — здесь появятся недавние треки и плейлисты."
          />
        </div>
      )}
    </div>
  );
}
