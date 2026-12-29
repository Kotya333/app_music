import { useCallback, useEffect, useState } from 'react';
import { Trash2 } from 'lucide-react';
import { api, errText } from '../tauri';
import type { ListenEvent, PlayerActions, PlayerSnapshot, RangeKey } from '../types';
import { isLiked } from '../types';
import { EmptyState, Spinner, TrackRow, eventToTrack, fmtDateTime, fmtLong } from '../components';

const RANGES: { key: RangeKey; label: string }[] = [
  { key: 'today', label: 'Сегодня' },
  { key: 'week', label: 'Неделя' },
  { key: 'month', label: 'Месяц' },
  { key: 'all', label: 'Вся история' },
];

export default function HistoryPage({
  snap,
  px,
  notify,
}: {
  snap: PlayerSnapshot | null;
  px: PlayerActions;
  notify: (t: string) => void;
}) {
  const [range, setRange] = useState<RangeKey>('week');
  const [events, setEvents] = useState<ListenEvent[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    let alive = true;
    setLoading(true);
    api
      .history(range)
      .then((evs) => alive && setEvents(evs))
      .catch((e) => alive && setError(errText(e)))
      .finally(() => alive && setLoading(false));
    return () => {
      alive = false;
    };
  }, [range]);

  useEffect(() => load(), [load]);

  const clear = async () => {
    if (!window.confirm('Очистить всю историю прослушивания? Это действие нельзя отменить.')) return;
    try {
      await api.clearHistory();
      setEvents([]);
      notify('История очищена');
      load();
    } catch (e) {
      notify(errText(e));
    }
  };

  const currentRef = snap?.current?.refId;
  const totalSec = events.reduce((a, e) => a + e.listened, 0);

  return (
    <div>
      <h1 className="page-title">История прослушивания</h1>
      <p className="page-sub">
        {loading ? 'Загружаю…' : `${events.length} треков · ${fmtLong(totalSec)} прослушивания`}
      </p>

      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', flexWrap: 'wrap', gap: 12 }}>
        <div className="tabs" style={{ marginBottom: 0 }}>
          {RANGES.map((r) => (
            <button key={r.key} className={`chip${range === r.key ? ' on' : ''}`} onClick={() => setRange(r.key)}>
              {r.label}
            </button>
          ))}
        </div>
        <button className="btn btn-danger" onClick={() => void clear()} disabled={events.length === 0 && !loading}>
          <Trash2 size={15} /> Очистить историю
        </button>
      </div>

      <div style={{ marginTop: 20 }}>
        {loading && <Spinner text="Загружаю историю…" />}
        {error && <div className="error-box">{error}</div>}
        {!loading && events.length === 0 && !error && (
          <EmptyState
            title="История пустая"
            text="Включите любой трек — он появится здесь и будет учтён в статистике."
          />
        )}
        <div className="rows">
          {events.map((e, i) => {
            const t = eventToTrack(e);
            return (
              <TrackRow
                key={`${e.ts}-${e.refId}-${i}`}
                track={t}
                index={i}
                current={t.refId === currentRef}
                playing={t.refId === currentRef && !!snap && !snap.paused}
                liked={isLiked(snap, t)}
                rightMeta={`${fmtDateTime(e.ts)} · ${fmtLong(e.listened)}`}
                onPlay={() => px.playQueue([t], 0, 'history')}
                onLike={() => px.like(t)}
              />
            );
          })}
        </div>
      </div>
    </div>
  );
}
