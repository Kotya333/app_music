import { useEffect, useState } from 'react';
import { api, errText } from '../tauri';
import type { PlayerActions, RangeKey, StatsSummary, TrackDto } from '../types';
import { Cover, EmptyState, Spinner, fmtLong } from '../components';

const RANGES: { key: RangeKey; label: string }[] = [
  { key: 'today', label: 'Сегодня' },
  { key: 'week', label: 'Неделя' },
  { key: 'month', label: 'Месяц' },
  { key: 'all', label: 'Всё время' },
];

export default function AnalyticsPage({
  px,
}: {
  px: PlayerActions;
  notify?: (t: string) => void;
}) {
  const [range, setRange] = useState<RangeKey>('month');
  const [stats, setStats] = useState<StatsSummary | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    setLoading(true);
    api
      .stats(range)
      .then((s) => alive && setStats(s))
      .catch((e) => alive && setError(errText(e)))
      .finally(() => alive && setLoading(false));
    return () => {
      alive = false;
    };
  }, [range]);

  const replayTopTrack = (t: StatsSummary['topTracks'][number]) => {
    const track: TrackDto = {
      id: t.trackId,
      title: t.title,
      artists: t.artists
        .split(',')
        .map((n) => n.trim())
        .filter(Boolean)
        .map((name) => ({ id: '', name })),
      albums: [{ id: '', title: '', coverUri: '', coverUrl: t.coverUrl || null, year: null }],
      durationMs: 0,
      explicit: false,
      available: true,
      refId: t.trackId,
      artistsName: t.artists,
      albumTitle: '',
      coverUrl: t.coverUrl || null,
    };
    px.playQueue([track], 0, 'history');
  };

  const maxSec = stats ? Math.max(1, ...stats.series.map((b) => b.seconds)) : 1;
  const maxArtistSec = stats ? Math.max(1, ...stats.topArtists.map((a) => a.seconds)) : 1;
  const completedPct =
    stats && stats.totalPlays > 0 ? Math.round((stats.completed / stats.totalPlays) * 100) : 0;

  return (
    <div>
      <h1 className="page-title">Статистика прослушивания</h1>
      <p className="page-sub">Ваши привычки: топ исполнителей и треков, время и активность по дням.</p>

      <div className="tabs">
        {RANGES.map((r) => (
          <button key={r.key} className={`chip${range === r.key ? ' on' : ''}`} onClick={() => setRange(r.key)}>
            {r.label}
          </button>
        ))}
      </div>

      {loading && <Spinner text="Считаю статистику…" />}
      {error && <div className="error-box">{error}</div>}

      {stats && stats.totalPlays === 0 && !loading && (
        <EmptyState
          title="Данных пока нет"
          text="Послушайте несколько треков — статистика появится автоматически (история пишется локально, без отправки на сервер)."
        />
      )}

      {stats && stats.totalPlays > 0 && (
        <>
          <div className="stat-cards">
            <div className="stat-card">
              <div className="stat-value">{stats.totalPlays}</div>
              <div className="stat-label">Прослушиваний</div>
            </div>
            <div className="stat-card">
              <div className="stat-value">{fmtLong(stats.totalSeconds)}</div>
              <div className="stat-label">Время прослушивания</div>
            </div>
            <div className="stat-card">
              <div className="stat-value">{completedPct}%</div>
              <div className="stat-label">Дослушано до конца · {stats.completed}</div>
            </div>
            <div className="stat-card">
              <div className="stat-value">{stats.uniqueTracks}</div>
              <div className="stat-label">Уникальных треков</div>
            </div>
            <div className="stat-card">
              <div className="stat-value">{stats.uniqueArtists}</div>
              <div className="stat-label">Исполнителей</div>
            </div>
          </div>

          <div className="section-title">
            Активность {range === 'today' ? 'по часам' : range === 'week' ? 'за неделю' : 'за месяц'}
          </div>
          <div className="chart">
            {stats.series.map((b, i) => (
              <div
                key={b.label + i}
                className="chart-col"
                title={`${b.label}: ${b.plays} трек(ов), ${fmtLong(b.seconds)}`}
              >
                <div className="chart-bar" style={{ height: `${Math.max(1, (b.seconds / maxSec) * 100)}%` }} />
                <div className="chart-lab">{b.label}</div>
              </div>
            ))}
          </div>

          <div className="two-col">
            <div>
              <div className="section-title">Топ исполнителей</div>
              {stats.topArtists.length === 0 && <p className="page-sub">Нет данных</p>}
              {stats.topArtists.map((a) => (
                <div className="bar-line" key={a.name}>
                  <div className="bar-name" title={a.name}>{a.name}</div>
                  <div className="bar-track">
                    <div className="bar-fill" style={{ width: `${Math.max(2, (a.seconds / maxArtistSec) * 100)}%` }} />
                  </div>
                  <div className="bar-val">{fmtLong(a.seconds)} · {a.plays}</div>
                </div>
              ))}
            </div>

            <div>
              <div className="section-title">Топ треков</div>
              {stats.topTracks.length === 0 && <p className="page-sub">Нет данных</p>}
              <div className="rows">
                {stats.topTracks.map((t) => (
                  <div key={t.trackId + t.title} className="track-row" onClick={() => replayTopTrack(t)} title="Играть">
                    <Cover url={t.coverUrl || null} size={46} className="row-cover" />
                    <div className="row-main">
                      <div className="row-title">{t.title}</div>
                      <div className="row-artist">{t.artists}</div>
                    </div>
                    <div className="row-meta">{fmtLong(t.seconds)} · {t.plays}×</div>
                  </div>
                ))}
              </div>
              <p className="hint" style={{ marginTop: 10 }}>
                Нажмите на трек в топе, чтобы воспроизвести его снова.
              </p>
            </div>
          </div>
        </>
      )}
    </div>
  );
}
