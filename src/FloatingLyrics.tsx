import { useEffect, useRef, useState } from 'react';
import { Maximize2, X } from 'lucide-react';
import { api, errText } from './tauri';
import type { PlayerSnapshot, TrackLyrics } from './types';
import { Cover, Spinner } from './components';

/**
 * Draggable glass lyrics panel (L4 surface). Syncs with playback,
 * click a timed line to seek. Drag by the header; expand button opens
 * the full lyrics page.
 */
export default function FloatingLyrics({
  snap,
  notify,
  onClose,
  onExpand,
}: {
  snap: PlayerSnapshot;
  notify: (t: string) => void;
  onClose: () => void;
  onExpand: () => void;
}) {
  const track = snap.current;
  const trackId = track?.id ?? null;
  const [lyrics, setLyrics] = useState<TrackLyrics | null>(null);
  const [forId, setForId] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [pos, setPos] = useState(() => ({
    x: Math.max(8, window.innerWidth - 356),
    y: Math.max(8, window.innerHeight - 580),
  }));
  const dragRef = useRef<{ dx: number; dy: number } | null>(null);
  const lineRefs = useRef<(HTMLDivElement | null)[]>([]);
  const cacheRef = useRef(new Map<string, TrackLyrics>());

  useEffect(() => {
    if (!trackId) return;
    const cached = cacheRef.current.get(trackId);
    if (cached) {
      setLyrics(cached);
      setForId(trackId);
      return;
    }
    let alive = true;
    setLoading(true);
    api
      .lyrics(trackId)
      .then((l) => {
        if (!alive) return;
        cacheRef.current.set(trackId, l);
        if (cacheRef.current.size > 200) {
          const first = cacheRef.current.keys().next().value;
          if (first) cacheRef.current.delete(first);
        }
        setLyrics(l);
        setForId(trackId);
      })
      .catch((e) => alive && notify(errText(e)))
      .finally(() => alive && setLoading(false));
    return () => {
      alive = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [trackId]);

  const lines = lyrics && forId === trackId ? lyrics.lines : [];
  let activeIdx = -1;
  if (lyrics?.timed) {
    lines.forEach((l, i) => {
      if (l.time != null && l.time <= snap.position + 0.3) activeIdx = i;
    });
  }

  useEffect(() => {
    if (activeIdx < 0) return;
    lineRefs.current[activeIdx]?.scrollIntoView({ block: 'center', behavior: 'smooth' });
  }, [activeIdx]);

  if (!track) return null;

  const onHeaderPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if ((e.target as HTMLElement).closest('button')) return;
    dragRef.current = { dx: e.clientX - pos.x, dy: e.clientY - pos.y };
    e.currentTarget.setPointerCapture(e.pointerId);
  };
  const onHeaderPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const d = dragRef.current;
    if (!d) return;
    const x = Math.max(0, Math.min(e.clientX - d.dx, window.innerWidth - 330));
    const y = Math.max(0, Math.min(e.clientY - d.dy, window.innerHeight - 60));
    setPos({ x, y });
  };
  const onHeaderPointerUp = () => {
    dragRef.current = null;
  };

  return (
    <div className="float-lyrics glass-panel" style={{ left: pos.x, top: pos.y }}>
      <div
        className="float-lyrics-head"
        onPointerDown={onHeaderPointerDown}
        onPointerMove={onHeaderPointerMove}
        onPointerUp={onHeaderPointerUp}
      >
        <Cover url={track.coverUrl} size={30} className="float-lyrics-cover" />
        <div className="float-lyrics-meta">
          <div className="float-lyrics-title">{track.title}</div>
          <div className="float-lyrics-artist">{track.artistsName}</div>
        </div>
        <button className="icon-btn" title="Текст на всю страницу" onClick={onExpand}>
          <Maximize2 size={15} />
        </button>
        <button className="icon-btn" title="Закрыть (Esc)" onClick={onClose}>
          <X size={16} />
        </button>
      </div>
      <div className="float-lyrics-body">
        {loading && <Spinner text="Загружаю текст…" />}
        {!loading && lines.length === 0 && (
          <div className="hint">Текст не найден для этого трека.</div>
        )}
        {lines.map((l, i) =>
          l.text.trim() === '' ? (
            <div key={i} className="lyric-line gap" />
          ) : (
            <div
              key={i}
              ref={(el) => {
                lineRefs.current[i] = el;
              }}
              className={`lyric-line${i === activeIdx ? ' active' : ''}`}
              onClick={() => {
                if (l.time != null) void api.seek(l.time).catch(() => {});
              }}
              title={l.time != null ? 'Перейти к этому месту' : undefined}
            >
              {l.text}
            </div>
          ),
        )}
      </div>
    </div>
  );
}
