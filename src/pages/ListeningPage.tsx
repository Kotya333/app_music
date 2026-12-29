import { useEffect, useRef, useState } from 'react';
import { motion, AnimatePresence } from 'framer-motion';
import {
  FileText,
  Heart,
  ListMusic,
  Pause,
  Play,
  SkipBack,
  SkipForward,
  Volume2,
  X,
} from 'lucide-react';
import type { Page, PlayerActions, PlayerSnapshot } from '../types';
import { isLiked } from '../types';
import { Cover, fmtTime } from '../components';

export default function ListeningPage({
  snap,
  px,
  nav,
  onQueue,
}: {
  snap: PlayerSnapshot | null;
  px: PlayerActions;
  nav: (page: Page) => void;
  onQueue?: () => void;
}) {
  const track = snap?.current ?? null;
  const playing = !!snap && snap.hasPlayer && !snap.paused;
  const [showControls, setShowControls] = useState(true);
  const [scrubbing, setScrubbing] = useState(false);
  const [scrub, setScrub] = useState(0);
  const hideTimer = useRef<number | undefined>(undefined);

  const poke = () => {
    setShowControls(true);
    window.clearTimeout(hideTimer.current);
    hideTimer.current = window.setTimeout(() => setShowControls(false), 3200);
  };

  useEffect(() => {
    poke();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') nav('home');
      if (e.key === ' ' && (e.target as HTMLElement)?.tagName !== 'INPUT') {
        e.preventDefault();
        px.toggle();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.clearTimeout(hideTimer.current);
    };
    // px/nav are stable enough for this page's lifetime
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const position = scrubbing ? scrub : (snap?.position ?? 0);
  const duration = snap?.duration ?? 0;

  const seekPct = duration > 0 ? Math.min(100, (Math.min(position, duration) / duration) * 100) : 0;

  return (
    <motion.div
      className={`listening${showControls ? '' : ' controls-hidden'}`}
      onMouseMove={poke}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      transition={{ duration: 0.35, ease: 'easeOut' }}
    >
      {/* Dynamic artwork background: blurred cover + gradient tint */}
      {track?.coverUrl && (
        <img key={track.refId} src={track.coverUrl} alt="" className="listening-bg-img" />
      )}
      <div className="listening-bg-tint" />
      <div className="listening-vignette" />

      <button className="icon-btn listening-close" title="Выйти (Esc)" onClick={() => nav('home')}>
        <X size={16} />
      </button>

      <div className="listening-center">
        <AnimatePresence mode="wait">
          {track ? (
            <motion.div
              key={track.refId}
              className="listening-art-wrap"
              initial={{ opacity: 0, scale: 0.965 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 1.015 }}
              transition={{ duration: 0.35, ease: 'easeOut' }}
            >
              <Cover url={track.coverUrl} size={300} className="listening-art" />
            </motion.div>
          ) : (
            <motion.div key="empty" initial={{ opacity: 0 }} animate={{ opacity: 1 }}>
              <Cover url={null} size={300} className="listening-art" />
            </motion.div>
          )}
        </AnimatePresence>

        <div className="listening-title">{track ? track.title : 'Ничего не играет'}</div>
        <div className="listening-artist">{track ? track.artistsName : 'Включите волну или выберите трек'}</div>
        {track?.albumTitle && <div className="listening-album">{track.albumTitle}</div>}
      </div>

      <div className={`listening-controls${showControls ? '' : ' hidden'}`}>
        <div className="listening-progress">
          <span className="time-lab">{fmtTime(position)}</span>
          <input
            type="range"
            className="seek"
            min={0}
            max={Math.max(0.1, duration)}
            step={0.1}
            value={Math.min(position, duration || 0)}
            style={{
              background: `linear-gradient(90deg, var(--accent) ${seekPct}%, rgba(255,255,255,0.16) ${seekPct}%)`,
            }}
            disabled={!track}
            onPointerDown={() => {
              setScrubbing(true);
              setScrub(snap?.position ?? 0);
            }}
            onChange={(e) => setScrub(Number(e.target.value))}
            onPointerUp={() => {
              px.seek(scrub);
              setScrubbing(false);
            }}
          />
          <span className="time-lab right">{fmtTime(duration)}</span>
        </div>

        <div className="listening-buttons">
          {track && (
            <button
              className={`icon-btn big${isLiked(snap, track) ? ' on' : ''}`}
              title="Нравится"
              onClick={() => px.like(track)}
            >
              <Heart size={17} fill={isLiked(snap, track) ? 'currentColor' : 'none'} />
            </button>
          )}
          <button className="icon-btn big" title="Предыдущий" onClick={px.prev}>
            <SkipBack size={18} fill="currentColor" />
          </button>
          <button className="play-big listening-play" title={playing ? 'Пауза' : 'Играть'} onClick={px.toggle}>
            {playing ? <Pause size={21} fill="currentColor" /> : <Play size={21} fill="currentColor" />}
          </button>
          <button className="icon-btn big" title="Следующий" onClick={px.next}>
            <SkipForward size={18} fill="currentColor" />
          </button>
          <div className="listening-vol">
            <Volume2 size={15} color="var(--text-2)" />
            <input
              type="range"
              className="vol"
              min={0}
              max={100}
              value={snap?.volume ?? 80}
              onChange={(e) => px.setVolume(Number(e.target.value))}
              title="Громкость"
            />
          </div>
          <button className="icon-btn big" title="Текст песни" onClick={() => nav('lyrics')}>
            <FileText size={16} />
          </button>
          {onQueue && (
            <button className="icon-btn big" title="Очередь" onClick={onQueue}>
              <ListMusic size={16} />
            </button>
          )}
        </div>
        {!track && (
          <div style={{ textAlign: 'center', marginTop: 6 }}>
            <button className="btn btn-primary" onClick={() => px.waveStart(null, false)}>
              Включить мою волну
            </button>
          </div>
        )}
      </div>
    </motion.div>
  );
}
