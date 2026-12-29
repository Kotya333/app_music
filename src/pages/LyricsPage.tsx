import { useEffect, useRef, useState } from 'react';
import {
  Copy,
  Crosshair,
  Maximize,
  Minimize,
  Pause,
  Play,
  SkipBack,
  SkipForward,
  SlidersHorizontal,
  X,
} from 'lucide-react';
import { api, errText } from '../tauri';
import type { LyricLine, PlayerActions, PlayerSnapshot, TrackLyrics } from '../types';
import { Cover, EmptyState, Spinner, fmtTime } from '../components';

type LyrMode = 'synced' | 'reading';

interface LyrSettings {
  font: number;
  lineHeight: number;
  intensity: number;
  darkness: number;
  animSpeed: number;
  preset: string;
}

const LYR_KEY = 'ymr-lyrics-space';
const LYR_DEFAULTS: LyrSettings = {
  font: 21,
  lineHeight: 1.55,
  intensity: 0.6,
  darkness: 0.18,
  animSpeed: 1,
  preset: 'minimal',
};

function loadLyrSettings(): LyrSettings {
  try {
    const raw = localStorage.getItem(LYR_KEY);
    if (raw) {
      const p = JSON.parse(raw) as Partial<LyrSettings>;
      return { ...LYR_DEFAULTS, ...p };
    }
  } catch {
    /* corrupted storage — defaults */
  }
  return LYR_DEFAULTS;
}

/** Last line whose timestamp <= pos (binary search over timed lines). */
function findActiveIdx(lines: LyricLine[], pos: number): number {
  let lo = 0;
  let hi = lines.length - 1;
  let ans = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const t = lines[mid].time;
    if (t == null) {
      hi = mid - 1;
      continue;
    }
    if (t <= pos + 0.25) {
      ans = mid;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  return ans;
}

/**
 * YMR Lyrical Space: the lyrics page as an immersive, minimal space.
 * Centered typography over the global Dynamic Ambient Background,
 * soft active-line glow, Synced/Reading modes, floating glass controls.
 * Rust remains the source of truth for playback position; the active
 * line is derived here (binary search + interpolation between polls).
 */
export default function LyricsPage({
  snap,
  px,
  notify,
  onExit,
}: {
  snap: PlayerSnapshot | null;
  px: PlayerActions;
  notify: (t: string) => void;
  onExit: () => void;
}) {
  const track = snap?.current ?? null;
  const trackId = track?.id ?? null;
  const [lyrics, setLyrics] = useState<TrackLyrics | null>(null);
  const [forTrackId, setForTrackId] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [retryKey, setRetryKey] = useState(0);
  const [mode, setMode] = useState<LyrMode>('synced');
  const [activeIdx, setActiveIdx] = useState(-1);
  const [userHold, setUserHold] = useState(false);
  const [showReturn, setShowReturn] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settings, setSettings] = useState<LyrSettings>(loadLyrSettings);
  const [isFs, setIsFs] = useState(false);
  const [idle, setIdle] = useState(false);
  const [reduceMotion] = useState(
    () =>
      typeof window !== 'undefined' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches,
  );

  const rootRef = useRef<HTMLDivElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const lineRefs = useRef<(HTMLDivElement | null)[]>([]);
  const cacheRef = useRef<Map<string, TrackLyrics>>(new Map());
  const posRef = useRef({ pos: 0, at: Date.now(), paused: true, dur: 0 });
  const activeIdxRef = useRef(-1);
  const modeRef = useRef<LyrMode>('synced');
  const programmaticRef = useRef(false);
  const idleTimerRef = useRef<number | null>(null);

  useEffect(() => {
    activeIdxRef.current = activeIdx;
  }, [activeIdx]);
  useEffect(() => {
    modeRef.current = mode;
  }, [mode]);

  useEffect(() => {
    try {
      localStorage.setItem(LYR_KEY, JSON.stringify(settings));
    } catch {
      /* storage blocked — settings just won't persist */
    }
  }, [settings]);

  // ---- lyrics fetch (cached per track) ----
  useEffect(() => {
    if (!trackId) return;
    const cached = cacheRef.current.get(trackId);
    if (cached) {
      setLyrics(cached);
      setForTrackId(trackId);
      setError(null);
      setMode(cached.timed ? 'synced' : 'reading');
      setActiveIdx(-1);
      setUserHold(false);
      setShowReturn(false);
      return;
    }
    let alive = true;
    setLoading(true);
    setError(null);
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
        setForTrackId(trackId);
        // Plain lyrics are never presented as synced.
        setMode(l.timed ? 'synced' : 'reading');
        setActiveIdx(-1);
        setUserHold(false);
        setShowReturn(false);
      })
      .catch((e) => alive && setError(errText(e)))
      .finally(() => alive && setLoading(false));
    return () => {
      alive = false;
    };
  }, [trackId, retryKey]);

  // ---- position anchor for interpolation between player polls ----
  useEffect(() => {
    posRef.current = {
      pos: snap?.position ?? 0,
      at: Date.now(),
      paused: snap?.paused ?? true,
      dur: snap?.duration ?? 0,
    };
  }, [snap?.position, snap?.paused, snap?.duration, trackId]);

  const lines = lyrics && forTrackId === trackId ? lyrics.lines : [];
  const timed = !!lyrics?.timed && forTrackId === trackId;

  // ---- active-line ticker (200 ms, cheap binary search) ----
  useEffect(() => {
    if (!timed) return;
    const compute = () => {
      const r = posRef.current;
      const extra = r.paused ? 0 : (Date.now() - r.at) / 1000;
      const eff = r.dur > 0 ? Math.min(r.dur, r.pos + extra) : r.pos + extra;
      const idx = findActiveIdx(lines, eff);
      setActiveIdx((prev) => (prev === idx ? prev : idx));
    };
    compute();
    const id = window.setInterval(compute, 200);
    return () => window.clearInterval(id);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [timed, forTrackId]);

  // ---- synced auto-scroll (pauses while user is reading elsewhere) ----
  useEffect(() => {
    if (mode !== 'synced' || userHold || activeIdx < 0) return;
    const el = lineRefs.current[activeIdx];
    if (!el) return;
    programmaticRef.current = true;
    el.scrollIntoView({ block: 'center', behavior: reduceMotion ? 'auto' : 'smooth' });
    window.setTimeout(() => {
      programmaticRef.current = false;
    }, 650);
  }, [activeIdx, mode, userHold, reduceMotion]);

  useEffect(() => {
    const onFs = () => setIsFs(!!document.fullscreenElement);
    document.addEventListener('fullscreenchange', onFs);
    return () => document.removeEventListener('fullscreenchange', onFs);
  }, []);

  useEffect(
    () => () => {
      if (idleTimerRef.current) window.clearTimeout(idleTimerRef.current);
    },
    [],
  );

  const poke = () => {
    setIdle(false);
    if (idleTimerRef.current) window.clearTimeout(idleTimerRef.current);
    idleTimerRef.current = window.setTimeout(() => setIdle(true), 3000);
  };

  const returnToCurrent = () => {
    setMode('synced');
    setUserHold(false);
    setShowReturn(false);
    const el = lineRefs.current[activeIdxRef.current];
    if (el) {
      programmaticRef.current = true;
      el.scrollIntoView({ block: 'center', behavior: reduceMotion ? 'auto' : 'smooth' });
      window.setTimeout(() => {
        programmaticRef.current = false;
      }, 650);
    }
  };
  const returnRef = useRef(returnToCurrent);
  returnRef.current = returnToCurrent;

  // ---- keyboard: Escape exit, Enter return, arrows scroll ----
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        if (settingsOpen) {
          setSettingsOpen(false);
          return;
        }
        onExit();
        return;
      }
      const t = e.target as HTMLElement | null;
      if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable)) {
        return;
      }
      if (e.key === 'Enter') {
        e.preventDefault();
        returnRef.current();
      } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        poke();
        scrollRef.current?.scrollBy({
          top: e.key === 'ArrowDown' ? 90 : -90,
          behavior: reduceMotion ? 'auto' : 'smooth',
        });
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [settingsOpen, onExit, reduceMotion]);

  const onScroll = () => {
    if (programmaticRef.current) return;
    const c = scrollRef.current;
    const el = lineRefs.current[activeIdxRef.current];
    if (!c || !el || activeIdxRef.current < 0) return;
    const cr = c.getBoundingClientRect();
    const er = el.getBoundingClientRect();
    const dist = Math.abs(er.top + er.height / 2 - (cr.top + cr.height / 2));
    const far = dist > c.clientHeight * 0.32;
    setShowReturn(far);
    if (modeRef.current === 'synced') setUserHold(far);
  };

  const scrollToActive = () => {
    const el = lineRefs.current[activeIdxRef.current];
    if (el) {
      programmaticRef.current = true;
      el.scrollIntoView({ block: 'center', behavior: reduceMotion ? 'auto' : 'smooth' });
      window.setTimeout(() => {
        programmaticRef.current = false;
      }, 650);
    }
  };

  const toggleFullscreen = async () => {
    try {
      if (document.fullscreenElement) {
        await document.exitFullscreen();
      } else {
        await rootRef.current?.requestFullscreen();
      }
    } catch (e) {
      notify(errText(e));
    }
  };

  const copyText = async () => {
    try {
      await navigator.clipboard.writeText(lines.map((l) => l.text).join('\n'));
      notify('Текст скопирован в буфер обмена');
    } catch (e) {
      notify(`Не удалось скопировать: ${errText(e)}`);
    }
  };

  const upd = (patch: Partial<LyrSettings>) => setSettings((s) => ({ ...s, ...patch }));

  const duration = snap?.duration ?? 0;
  const position = snap?.position ?? 0;
  const playing = !!snap && snap.hasPlayer && !snap.paused;
  const seekPct = duration > 0 ? Math.min(100, (position / duration) * 100) : 0;

  const rootVars = {
    '--lyr-fs': `${settings.font}px`,
    '--lyr-lh': settings.lineHeight,
    '--lyr-glow': settings.intensity,
    '--lyr-dur': `${Math.round(360 * settings.animSpeed)}ms`,
    '--lyr-dark': settings.darkness,
  } as React.CSSProperties;

  return (
    <div
      ref={rootRef}
      className={`lyrical-space preset-${settings.preset} mode-${mode}${idle ? ' idle' : ''}`}
      style={rootVars}
      onPointerMove={poke}
      onPointerDown={poke}
    >
      <div className="lyr-scrim" aria-hidden />

      {/* ---------- top glass bar ---------- */}
      <header className="lyr-topbar">
        {track?.coverUrl ? (
          <Cover url={track.coverUrl} size={36} className="lyr-top-cover" />
        ) : (
          <div className="lyr-top-cover lyr-top-cover-empty" />
        )}
        <div className="lyr-top-meta">
          <div className="lyr-top-title">{track ? track.title : 'YMR — Lyrical Space'}</div>
          <div className="lyr-top-artist">{track ? track.artistsName : 'Ничего не играет'}</div>
        </div>
        {track && snap?.paused && <span className="lyr-paused-chip">Пауза</span>}
        <div className="lyr-segmented" role="tablist" aria-label="Режим текста">
          <button
            role="tab"
            aria-selected={mode === 'synced'}
            className={mode === 'synced' ? 'on' : ''}
            disabled={!timed}
            title={timed ? 'Текст следует за воспроизведением' : 'Для этого трека нет синхронизированного текста'}
            onClick={() => {
              setMode('synced');
              setUserHold(false);
              setShowReturn(false);
              scrollToActive();
            }}
          >
            Синхронно
          </button>
          <button
            role="tab"
            aria-selected={mode === 'reading'}
            className={mode === 'reading' ? 'on' : ''}
            title="Свободное чтение без автопрокрутки"
            onClick={() => setMode('reading')}
          >
            Чтение
          </button>
        </div>
        <button
          className={`icon-btn lyr-icon${settingsOpen ? ' on' : ''}`}
          title="Настройки отображения"
          aria-label="Настройки отображения"
          onClick={() => setSettingsOpen((o) => !o)}
        >
          <SlidersHorizontal size={16} />
        </button>
        <button
          className="icon-btn lyr-icon"
          title="Скопировать текст"
          aria-label="Скопировать текст"
          disabled={lines.length === 0}
          onClick={() => void copyText()}
        >
          <Copy size={15} />
        </button>
        <button
          className="icon-btn lyr-icon"
          title={isFs ? 'Выйти из полноэкранного режима' : 'Полноэкранный режим'}
          aria-label="Полноэкранный режим"
          onClick={() => void toggleFullscreen()}
        >
          {isFs ? <Minimize size={15} /> : <Maximize size={15} />}
        </button>
        <button className="icon-btn lyr-icon" title="Выйти (Esc)" aria-label="Выйти" onClick={onExit}>
          <X size={17} />
        </button>
      </header>

      {/* ---------- display settings popover ---------- */}
      {settingsOpen && (
        <div className="lyr-popover glass-panel">
          <div className="lyr-pop-title">Отображение</div>
          <label className="lyr-row">
            <span>Размер текста</span>
            <input type="range" min={15} max={30} step={1} value={settings.font}
              onChange={(e) => upd({ font: Number(e.target.value) })} />
            <b>{settings.font}</b>
          </label>
          <label className="lyr-row">
            <span>Интервал строк</span>
            <input type="range" min={1.25} max={2.1} step={0.05} value={settings.lineHeight}
              onChange={(e) => upd({ lineHeight: Number(e.target.value) })} />
            <b>{settings.lineHeight.toFixed(2)}</b>
          </label>
          <label className="lyr-row">
            <span>Подсветка строки</span>
            <input type="range" min={0} max={1} step={0.05} value={settings.intensity}
              onChange={(e) => upd({ intensity: Number(e.target.value) })} />
            <b>{Math.round(settings.intensity * 100)}%</b>
          </label>
          <label className="lyr-row">
            <span>Затемнение фона</span>
            <input type="range" min={0} max={0.45} step={0.01} value={settings.darkness}
              onChange={(e) => upd({ darkness: Number(e.target.value) })} />
            <b>{Math.round(settings.darkness * 100)}%</b>
          </label>
          <label className="lyr-row">
            <span>Скорость анимации</span>
            <input type="range" min={0.6} max={1.6} step={0.1} value={settings.animSpeed}
              onChange={(e) => upd({ animSpeed: Number(e.target.value) })} />
            <b>×{settings.animSpeed.toFixed(1)}</b>
          </label>
          <div className="lyr-row">
            <span>Оформление</span>
            <div className="lyr-presets">
              {[
                ['minimal', 'Minimal'],
                ['elegant', 'Elegant'],
                ['cinematic', 'Cinematic'],
              ].map(([key, label]) => (
                <button
                  key={key}
                  className={`chip${settings.preset === key ? ' on' : ''}`}
                  onClick={() => upd({ preset: key })}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>
        </div>
      )}

      {/* ---------- lyrics body ---------- */}
      <div className="lyr-scroll" ref={scrollRef} onScroll={onScroll}>
        {!track && (
          <div className="lyr-state">
            <EmptyState title="Ничего не играет" text="Включите любой трек — здесь появится его текст." />
          </div>
        )}
        {track && loading && (
          <div className="lyr-state">
            <Spinner text="Загружаю текст…" />
          </div>
        )}
        {track && !loading && error && (
          <div className="lyr-state">
            <div className="error-box">{error}</div>
            <button className="btn" onClick={() => setRetryKey((k) => k + 1)}>
              Повторить
            </button>
          </div>
        )}
        {track && !loading && !error && lines.length === 0 && (
          <div className="lyr-state">
            <EmptyState title="Текст не найден" text="Для этого трека сервис не прислал текст песни." />
          </div>
        )}
        {lines.length > 0 && (
          <div className="lyr-lines">
            {lyrics && !timed && (
              <div className="lyr-note">Текст без синхронизации — доступен режим чтения</div>
            )}
            {lines.map((l, i) => {
              if (l.text.trim() === '') return <div key={i} className="lyr-line gap" />;
              let cls = 'reading';
              if (timed && mode === 'synced') {
                const d = Math.abs(i - activeIdx);
                cls = i === activeIdx ? 'active' : d === 1 ? 'd1' : d === 2 ? 'd2' : 'd3';
              }
              const clickable = timed && mode === 'synced' && l.time != null;
              return (
                <div
                  key={i}
                  ref={(el) => {
                    lineRefs.current[i] = el;
                  }}
                  className={`lyr-line ${cls}${clickable ? ' clickable' : ''}`}
                  onClick={() => {
                    if (clickable) px.seek(l.time as number);
                  }}
                  title={clickable ? 'Перейти к этому месту' : undefined}
                >
                  {l.text}
                </div>
              );
            })}
          </div>
        )}
      </div>

      {showReturn && timed && activeIdx >= 0 && (
        <button className="lyr-return" onClick={returnToCurrent}>
          <Crosshair size={14} /> Вернуться к текущей строке
        </button>
      )}

      {/* ---------- bottom glass player ---------- */}
      <footer className="lyr-bottombar">
        <button className="icon-btn lyr-icon" title="Предыдущий" aria-label="Предыдущий" disabled={!track} onClick={px.prev}>
          <SkipBack size={18} fill="currentColor" />
        </button>
        <button
          className="lyr-play"
          title={playing ? 'Пауза (Space)' : 'Играть (Space)'}
          aria-label={playing ? 'Пауза' : 'Играть'}
          disabled={!track}
          onClick={px.toggle}
        >
          {playing ? <Pause size={19} fill="currentColor" /> : <Play size={19} fill="currentColor" />}
        </button>
        <button className="icon-btn lyr-icon" title="Следующий" aria-label="Следующий" disabled={!track} onClick={px.next}>
          <SkipForward size={18} fill="currentColor" />
        </button>
        <span className="lyr-time">{fmtTime(position)}</span>
        <input
          type="range"
          className="lyr-seek"
          min={0}
          max={Math.max(0.1, duration)}
          step={0.1}
          value={Math.min(position, duration || 0)}
          disabled={!track}
          aria-label="Позиция воспроизведения"
          style={{
            background: `linear-gradient(90deg, var(--accent) ${seekPct}%, rgba(255,255,255,0.16) ${seekPct}%)`,
          }}
          onChange={(e) => px.seek(Number(e.target.value))}
        />
        <span className="lyr-time">{fmtTime(duration)}</span>
      </footer>
    </div>
  );
}
