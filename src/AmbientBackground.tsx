import { memo, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import {
  bigCoverUrl,
  getAmbientContext,
  subscribeAmbientContext,
} from './artwork';
import { effectiveAmbientBlur, loadSettings } from './settings';
import type { Page } from './types';

interface Layer {
  id: number;
  url: string;
  visible: boolean;
}

const loadedCache = new Set<string>();

/**
 * Global page background: a blurred, darkened artwork layer that lives
 * behind the whole window (content, topbar, player) and crossfades on
 * track/context changes. Source resolution:
 *  - source mode "context": open page's own cover (album/artist/playlist/
 *    identity via the ambient-context store) wins over the playing track;
 *  - source mode "track": always the currently playing track;
 *  - no track yet: neutral branded gradient (no images).
 * The layer never intercepts input (pointer-events: none).
 */
function AmbientBackgroundInner({
  trackCover,
  page,
}: {
  trackCover: string | null;
  page: Page;
}) {
  const contextUrl = useSyncExternalStore(
    subscribeAmbientContext,
    getAmbientContext,
  );
  const [, setTick] = useState(0);
  useEffect(() => {
    const bump = () => setTick((t) => t + 1);
    window.addEventListener('ymr-settings', bump);
    return () => window.removeEventListener('ymr-settings', bump);
  }, []);

  const st = loadSettings();
  const rawSource =
    st.ambientSource === 'context' && contextUrl ? contextUrl : trackCover;
  const source = st.ambientEnabled && rawSource ? bigCoverUrl(rawSource) : null;

  const [layers, setLayers] = useState<Layer[]>([]);
  const currentRef = useRef<string | null>(null);
  const tokenRef = useRef(0);
  const idRef = useRef(0);

  useEffect(() => {
    if (!source) {
      tokenRef.current += 1;
      currentRef.current = null;
      setLayers([]);
      return;
    }
    if (source === currentRef.current) return;
    const token = ++tokenRef.current;
    const dur = st.ambientDuration;
    let alive = true;

    const apply = () => {
      if (!alive || token !== tokenRef.current) return;
      currentRef.current = source;
      const id = ++idRef.current;
      setLayers((prev) => [...prev.slice(-1), { id, url: source, visible: false }]);
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          if (!alive || token !== tokenRef.current) return;
          setLayers((prev) => prev.map((l) => (l.id === id ? { ...l, visible: true } : l)));
        }),
      );
      window.setTimeout(
        () => {
          if (!alive || token !== tokenRef.current) return;
          setLayers((prev) => prev.filter((l) => l.id === id));
        },
        dur + 150,
      );
    };

    // Debounce rapid skips: only the latest source within the window applies.
    const debounce = window.setTimeout(() => {
      if (!alive || token !== tokenRef.current) return;
      if (loadedCache.has(source)) {
        apply();
        return;
      }
      const img = new Image();
      const remember = () => {
        if (loadedCache.size > 150) loadedCache.clear();
        loadedCache.add(source);
      };
      img.onload = () => {
        remember();
        apply();
      };
      img.onerror = () => {
        remember();
        apply();
      };
      img.src = source;
    }, 140);

    return () => {
      alive = false;
      window.clearTimeout(debounce);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [source]);

  const blur = effectiveAmbientBlur(st);
  const dark = Math.min(
    0.92,
    st.ambientDarkness + (page === 'settings' ? 0.14 : 0),
  );
  const dur = st.ambientDuration;

  return (
    <div className="ambient-bg" aria-hidden>
      <div className="ambient-base" />
      {layers.map((l) => (
        <div
          key={l.id}
          className="ambient-layer"
          style={{
            backgroundImage: `url("${l.url}")`,
            opacity: l.visible ? 1 : 0,
            transitionDuration: `${dur}ms`,
            filter: `blur(${blur}px) saturate(150%)`,
          }}
        />
      ))}
      <div className="ambient-tint" />
      <div
        className="ambient-scrim"
        style={{
          background: `linear-gradient(180deg, rgba(10,10,12,${Math.max(
            0,
            dark - 0.22,
          )}), rgba(10,10,12,${Math.max(0, dark - 0.05)}) 55%, rgba(10,10,12,${Math.min(0.95, dark + 0.02)}))`,
        }}
      />
    </div>
  );
}

/** Memoized: parent re-renders on every player-state tick must not
    re-render the (expensive, blurred) background subtree. Own state
    (settings changes via 'ymr-settings') still updates it. */
export default memo(AmbientBackgroundInner);
