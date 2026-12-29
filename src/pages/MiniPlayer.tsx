import { useEffect, useRef, useState } from 'react';
import { motion, AnimatePresence } from 'framer-motion';
import {
  Heart,
  Maximize2,
  Minimize2,
  ExternalLink,
  Pause,
  Play,
  Repeat,
  Repeat1,
  Shuffle,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
  X,
} from 'lucide-react';
import { api, errText, onPlayerState, withTimeout } from '../tauri';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { PlayerSnapshot } from '../types';
import { isLiked } from '../types';
import { Cover, fmtTime } from '../components';
import { applySettingsVars, loadSettings, saveSettings } from '../settings';
import { applyPalette, extractPalette } from '../artwork';

type Mode = 'expanded' | 'compact';

// Must mirror Rust set_mini_mode / open_miniplayer sizes.
const SIZE: Record<Mode, { w: number; h: number }> = {
  expanded: { w: 420, h: 196 },
  compact: { w: 360, h: 92 },
};

export default function MiniPlayer() {
  const settingsRef = useRef(loadSettings());
  const [snap, setSnap] = useState<PlayerSnapshot | null>(null);
  const [mode, setMode] = useState<Mode>(
    () => settingsRef.current.miniLastMode ?? settingsRef.current.miniDefault,
  );
  const modeRef = useRef<Mode>(mode);
  const displaySizeRef = useRef(SIZE[mode]);
  const tweenIdRef = useRef(0);
  const leaveTimerRef = useRef<number | undefined>(undefined);
  // True only when the current expanded state came from hover auto-expand:
  // such state collapses on mouse-leave, a manual expand never does.
  const autoExpandedRef = useRef(false);
  const draggingRef = useRef(false);
  const downInfoRef = useRef<{ x: number; y: number } | null>(null);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const barRef = useRef<HTMLDivElement | null>(null);
  const scrubRef = useRef(false);
  const [scrubPct, setScrubPct] = useState<number | null>(null);
  const [vol, setVol] = useState<number>(80);
  const volDragRef = useRef(false);

  // Initial state + live sync (shared Player State owned by Rust/mpv).
  useEffect(() => {
    const st = settingsRef.current;
    applySettingsVars(st);
    let alive = true;
    let unlisten: (() => void) | undefined;
    const apply = (s: PlayerSnapshot) => {
      if (!alive) return;
      setSnap(s);
      if (!volDragRef.current) setVol(s.volume);
    };
    api.playerState().then(apply).catch(() => {});
    onPlayerState(apply)
      .then((u) => {
        if (alive) unlisten = u;
        else u();
      })
      .catch(() => {});
    // Fallback polling in case an event was missed before listen attached.
    let pollBusy = false;
    const poll = window.setInterval(() => {
      if (pollBusy) return;
      pollBusy = true;
      api
        .playerState()
        .then(apply)
        .catch(() => {})
        .finally(() => {
          pollBusy = false;
        });
    }, 3000);
    // Force native size/always-on-top to match persisted settings.
    void api.setMiniMode(modeRef.current === 'expanded').catch(() => {});
    void api.setMiniAlwaysOnTop(st.miniAlwaysOnTop).catch(() => {});
    return () => {
      alive = false;
      window.clearInterval(poll);
      unlisten?.();
    };
  }, []);

  const track = snap?.current ?? null;
  const playing = !!snap && snap.hasPlayer && !snap.paused;
  const duration = snap?.duration ?? 0;
  const livePct = duration > 0 ? Math.min(100, ((snap?.position ?? 0) / duration) * 100) : 0;
  const shownPct = scrubPct ?? livePct;

  // Mouse-up after a potential drag: distinguish a plain click (expand)
  // from a real move, and trigger auto-collapse if the cursor ended outside.
  useEffect(() => {
    const onUp = (e: MouseEvent) => {
      const wasDragging = draggingRef.current;
      draggingRef.current = false;
      const down = downInfoRef.current;
      downInfoRef.current = null;
      if (down && Math.hypot(e.clientX - down.x, e.clientY - down.y) < 6) {
        if (modeRef.current === 'compact') {
          autoExpandedRef.current = false;
          changeMode('expanded', { persist: true });
        }
        return;
      }
      if (wasDragging && autoExpandedRef.current && modeRef.current === 'expanded') {
        const el = rootRef.current;
        if (el) {
          const r = el.getBoundingClientRect();
          const outside = e.clientX < r.left || e.clientX >= r.right || e.clientY < r.top || e.clientY >= r.bottom;
          if (outside) scheduleAutoCollapse();
        }
      }
    };
    window.addEventListener('mouseup', onUp);
    return () => window.removeEventListener('mouseup', onUp);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Dynamic artwork tint for this window document.
  const coverUrl = track?.coverUrl ?? null;
  useEffect(() => {
    if (!coverUrl || !settingsRef.current.dynArtwork) return;
    let alive = true;
    extractPalette(coverUrl)
      .then((p) => alive && p && applyPalette(p))
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [coverUrl]);

  const applySnap = (p: Promise<PlayerSnapshot>) =>
    p
      .then((s) => {
        if (s && typeof s === 'object' && 'current' in s) setSnap(s);
      })
      .catch((e) => console.error(errText(e)));

  const togglePlay = () => {
    const idx = snap?.index ?? null;
    withTimeout(api.togglePause(), 15000)
      .then((s) => {
        if (s && typeof s === 'object' && 'current' in s) setSnap(s);
      })
      .catch(async () => {
        if (idx != null) {
          try {
            const s = await withTimeout(api.playAt(idx), 20000);
            if (s && typeof s === 'object' && 'current' in s) setSnap(s);
          } catch {
            /* ignore: next poll/event will resync */
          }
        }
      });
  };

  const act = (p: Promise<unknown>) => p.catch((e) => console.error(errText(e)));

  /** Animate the real native window size, then crossfade content. */
  const animateNativeSize = (target: Mode) => {
    const token = ++tweenIdRef.current;
    const from = { ...displaySizeRef.current };
    const to = SIZE[target];
    const start = performance.now();
    const dur = 240;
    const step = (now: number) => {
      if (token !== tweenIdRef.current) return;
      const t = Math.min(1, (now - start) / dur);
      const e = 1 - Math.pow(1 - t, 3); // easeOutCubic
      const w = from.w + (to.w - from.w) * e;
      const h = from.h + (to.h - from.h) * e;
      displaySizeRef.current = { w, h };
      void api.setMiniSize(w, h).catch(() => {});
      if (t < 1) requestAnimationFrame(step);
      else displaySizeRef.current = { ...to };
    };
    requestAnimationFrame(step);
  };

  const changeMode = (next: Mode, opts: { persist: boolean }) => {
    if (next === modeRef.current) return;
    modeRef.current = next;
    setMode(next);
    animateNativeSize(next);
    if (opts.persist) saveSettings({ miniLastMode: next });
  };

  const toggleModeManual = () => {
    window.clearTimeout(leaveTimerRef.current);
    autoExpandedRef.current = false;
    changeMode(modeRef.current === 'expanded' ? 'compact' : 'expanded', { persist: true });
  };

  const onEnter = () => {
    window.clearTimeout(leaveTimerRef.current);
    if (settingsRef.current.miniAutoExpand && modeRef.current === 'compact') {
      autoExpandedRef.current = true;
      changeMode('expanded', { persist: false });
    }
  };

  const scheduleAutoCollapse = () => {
    window.clearTimeout(leaveTimerRef.current);
    if (!settingsRef.current.miniAutoExpand || !autoExpandedRef.current) return;
    leaveTimerRef.current = window.setTimeout(() => {
      if (autoExpandedRef.current && modeRef.current === 'expanded' && !draggingRef.current) {
        autoExpandedRef.current = false;
        changeMode('compact', { persist: false });
      }
    }, 700);
  };

  const onLeave = () => {
    window.clearTimeout(leaveTimerRef.current);
    if (draggingRef.current) return;
    scheduleAutoCollapse();
  };

  // Manual drag of the frameless window (works everywhere except on
  // interactive children: buttons, inputs, the seek bar).
  const onDragStart = (e: React.MouseEvent) => {
    if (e.button !== 0) return;
    const t = e.target as HTMLElement;
    if (t.closest('button, input, a, .mini-seek')) return;
    downInfoRef.current = { x: e.clientX, y: e.clientY };
    draggingRef.current = true;
    void getCurrentWindow()
      .startDragging()
      .catch(() => {
        draggingRef.current = false;
      });
  };

  // --- progress scrubbing (click or drag on the bar) ---
  const pctFromClientX = (clientX: number) => {
    const el = barRef.current;
    if (!el) return 0;
    const r = el.getBoundingClientRect();
    return Math.max(0, Math.min(1, (clientX - r.left) / r.width));
  };
  const seekToPct = (pct: number) => {
    if (duration > 0) void applySnap(api.seek(pct * duration));
  };
  const onBarPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    scrubRef.current = true;
    (e.currentTarget as HTMLDivElement).setPointerCapture(e.pointerId);
    const pct = pctFromClientX(e.clientX);
    setScrubPct(pct * 100);
  };
  const onBarPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!scrubRef.current) return;
    setScrubPct(pctFromClientX(e.clientX) * 100);
  };
  const onBarPointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!scrubRef.current) return;
    scrubRef.current = false;
    seekToPct(pctFromClientX(e.clientX));
    setScrubPct(null);
  };

  const liked = !!track && isLiked(snap, track);
  const repeatMode = snap?.repeat ?? 'off';

  return (
    <div
      ref={rootRef}
      className="mini-shell"
      onMouseEnter={onEnter}
      onMouseLeave={onLeave}
      onMouseDown={onDragStart}
    >
      <div className="mini-card">
        {track?.coverUrl && (
          <img key={track.refId} src={track.coverUrl} alt="" className="mini-bg-img" />
        )}
        <div className="mini-bg-tint" />
        <div className="mini-bg-sheen" />

        <AnimatePresence mode="wait" initial={false}>
          {mode === 'compact' ? (
            <motion.div
              key="compact"
              className="mini-compact"
              initial={{ opacity: 0, scale: 0.98 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.98 }}
              transition={{ duration: 0.18, ease: 'easeOut' }}
            >
              <Cover
                key={track?.refId ?? 'none'}
                url={track?.coverUrl}
                size={56}
                className="mini-cover-sm"
              />
              <div className="mini-meta">
                <div className="mini-title">{track ? track.title : 'YMR'}</div>
                <div className="mini-artist">{track ? track.artistsName : 'Ничего не играет'}</div>
              </div>
              <button
                className="mini-play-round"
                title={playing ? 'Пауза' : 'Играть'}
                onClick={(e) => {
                  e.stopPropagation();
                  togglePlay();
                }}
              >
                {playing ? <Pause size={20} fill="currentColor" /> : <Play size={20} fill="currentColor" />}
              </button>
              <button
                className="mini-ghost-btn"
                title="Развернуть"
                onClick={(e) => {
                  e.stopPropagation();
                  toggleModeManual();
                }}
              >
                <Maximize2 size={16} />
              </button>
            </motion.div>
          ) : (
            <motion.div
              key="expanded"
              className="mini-expanded"
              initial={{ opacity: 0, scale: 0.98 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.98 }}
              transition={{ duration: 0.18, ease: 'easeOut' }}
              onClick={() => {
                autoExpandedRef.current = false;
              }}
            >
              <div className="mini-top">
                <Cover
                  key={track?.refId ?? 'none'}
                  url={track?.coverUrl}
                  size={72}
                  className="mini-cover"
                />
                <div className="mini-meta">
                  <div className="mini-title big">{track ? track.title : 'YMR'}</div>
                  <div className="mini-artist">
                    {track ? track.artistsName : 'Ничего не играет'}
                  </div>
                </div>
                <button
                  className={`mini-ghost-btn${liked ? ' on' : ''}`}
                  title="Нравится"
                  onClick={() => track && void act(api.likeToggle(track).then(() => api.playerState()).then((s) => setSnap(s)))}
                >
                  <Heart size={18} fill={liked ? 'currentColor' : 'none'} />
                </button>
                <button
                  className="mini-ghost-btn"
                  title="Открыть основное окно"
                  onClick={(e) => {
                    e.stopPropagation();
                    void act(api.showMain());
                  }}
                >
                  <ExternalLink size={15} />
                </button>
                <button className="mini-ghost-btn" title="Свернуть" onClick={toggleModeManual}>
                  <Minimize2 size={15} />
                </button>
                <button
                  className="mini-ghost-btn"
                  title="Закрыть мини-плеер (музыка продолжит играть)"
                  onClick={() => void act(api.closeMiniplayer())}
                >
                  <X size={16} />
                </button>
              </div>

              <div className="mini-progress-row">
                <span className="mini-time">{fmtTime(snap?.position ?? 0)}</span>
                <div
                  ref={barRef}
                  className="mini-seek"
                  title={duration > 0 ? 'Клик — перейти к месту' : undefined}
                  onPointerDown={onBarPointerDown}
                  onPointerMove={onBarPointerMove}
                  onPointerUp={onBarPointerUp}
                >
                  <div className="mini-seek-fill" style={{ width: `${shownPct}%` }}>
                    <div className="mini-seek-thumb" />
                  </div>
                </div>
                <span className="mini-time">{fmtTime(duration)}</span>
              </div>

              <div className="mini-controls-row">
                <div className="mini-vol" title="Громкость">
                  <button
                    className="mini-ghost-btn sm"
                    onClick={() => {
                      const v = vol === 0 ? 80 : 0;
                      setVol(v);
                      void applySnap(api.setVolume(v));
                    }}
                  >
                    {vol === 0 ? <VolumeX size={16} /> : <Volume2 size={16} />}
                  </button>
                  <input
                    type="range"
                    min={0}
                    max={100}
                    value={vol}
                    onPointerDown={() => {
                      volDragRef.current = true;
                    }}
                    onPointerUp={() => {
                      volDragRef.current = false;
                    }}
                    onChange={(e) => {
                      const v = Number(e.target.value);
                      setVol(v);
                      void applySnap(api.setVolume(v));
                    }}
                  />
                </div>

                <div className="mini-transport">
                  <button
                    className="mini-ghost-btn"
                    title="Предыдущий"
                    onClick={() => void applySnap(api.prev())}
                  >
                    <SkipBack size={19} fill="currentColor" />
                  </button>
                  <button
                    className="mini-play-round lg"
                    title={playing ? 'Пауза' : 'Играть'}
                    onClick={togglePlay}
                  >
                    {playing ? <Pause size={22} fill="currentColor" /> : <Play size={22} fill="currentColor" />}
                  </button>
                  <button
                    className="mini-ghost-btn"
                    title="Следующий"
                    onClick={() => void applySnap(api.next())}
                  >
                    <SkipForward size={19} fill="currentColor" />
                  </button>
                </div>

                <div className="mini-modes">
                  <button
                    className={`mini-ghost-btn sm${snap?.shuffle ? ' on' : ''}`}
                    title="Случайный порядок"
                    onClick={() => void act(api.setShuffle(!(snap?.shuffle ?? false)).then(() => api.playerState()).then((s) => setSnap(s)))}
                  >
                    <Shuffle size={15} />
                  </button>
                  <button
                    className={`mini-ghost-btn sm${repeatMode !== 'off' ? ' on' : ''}`}
                    title={`Повтор: ${repeatMode === 'one' ? 'один трек' : repeatMode === 'all' ? 'все' : 'выкл'}`}
                    onClick={() =>
                      void applySnap(
                        api.setRepeat(repeatMode === 'off' ? 'all' : repeatMode === 'all' ? 'one' : 'off'),
                      )
                    }
                  >
                    {repeatMode === 'one' ? <Repeat1 size={15} /> : <Repeat size={15} />}
                  </button>
                </div>
              </div>
            </motion.div>
          )}
        </AnimatePresence>
      </div>
    </div>
  );
}
