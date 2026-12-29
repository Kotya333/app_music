// Dynamic Artwork Background: dominant-color extraction from covers.
// Colors are cached in-memory + localStorage (metadata only, never the
// token). Extraction runs once per cover URL; position updates never
// re-trigger it. If the image host sends no CORS headers, canvas reads
// throw and we simply fall back to no palette (UI keeps the accent).

export interface ArtPalette {
  primary: string; // mid-tone dominant (rgb string)
  secondary: string;
  accent: string; // brightened/saturated variant
  bg: string; // deepened variant for gradients
}

const memCache = new Map<string, ArtPalette>();
const LS_PREFIX = 'art:';

function rgbStr(r: number, g: number, b: number): string {
  return `rgb(${Math.round(r)}, ${Math.round(g)}, ${Math.round(b)})`;
}

function shade([r, g, b]: [number, number, number], f: number): [number, number, number] {
  return [r * f, g * f, b * f];
}

function mix(
  a: [number, number, number],
  b: [number, number, number],
  t: number,
): [number, number, number] {
  return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
}

function luminance([r, g, b]: [number, number, number]): number {
  return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
}

function saturation([r, g, b]: [number, number, number]): number {
  const mx = Math.max(r, g, b);
  const mn = Math.min(r, g, b);
  return mx === 0 ? 0 : (mx - mn) / mx;
}

function paletteFromBuckets(
  buckets: Map<string, { sum: [number, number, number]; n: number }>,
): ArtPalette | null {
  const entries = [...buckets.values()]
    .map(({ sum, n }) => {
      const avg: [number, number, number] = [sum[0] / n, sum[1] / n, sum[2] / n];
      // Score: frequency, boosted for colorful pixels so grayscale covers
      // do not always produce a gray "dominant".
      const score = n * (0.55 + saturation(avg) * 1.4);
      return { avg, n, score };
    })
    .sort((a, b) => b.score - a.score);
  if (entries.length === 0) return null;

  let primary = entries[0].avg;
  // Steer luminance into a pleasant mid range for dark themes.
  const lum = luminance(primary);
  if (lum > 0.72) primary = shade(primary, 0.62);
  else if (lum < 0.16) primary = mix(primary, [150, 150, 160], 0.35);

  const secondaryEntry = entries.find((e) => {
    const d = Math.hypot(e.avg[0] - primary[0], e.avg[1] - primary[1], e.avg[2] - primary[2]);
    return d > 70 && luminance(e.avg) > 0.12 && luminance(e.avg) < 0.85;
  });
  const secondary = secondaryEntry ? secondaryEntry.avg : mix(primary, [255, 255, 255], 0.25);

  const accent = mix(shade(primary, 1.25), [255, 255, 255], 0.12);
  const bg = mix(shade(primary, 0.38), [16, 17, 19], 0.45);

  return {
    primary: rgbStr(...primary),
    secondary: rgbStr(...secondary),
    accent: rgbStr(...accent),
    bg: rgbStr(...bg),
  };
}

function loadImage(url: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error('image load failed'));
    img.src = url;
  });
}

export async function extractPalette(url: string | null | undefined): Promise<ArtPalette | null> {
  if (!url) return null;
  const hit = memCache.get(url);
  if (hit) return hit;

  const lsKey = LS_PREFIX + url;
  try {
    const raw = localStorage.getItem(lsKey);
    if (raw) {
      const parsed = JSON.parse(raw) as ArtPalette;
      memCache.set(url, parsed);
      return parsed;
    }
  } catch {
    /* ignore storage failures */
  }

  try {
    const img = await loadImage(url);
    const size = 40;
    const canvas = document.createElement('canvas');
    canvas.width = size;
    canvas.height = size;
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    if (!ctx) return null;
    ctx.drawImage(img, 0, 0, size, size);
    const data = ctx.getImageData(0, 0, size, size).data; // throws if tainted

    const buckets = new Map<string, { sum: [number, number, number]; n: number }>();
    for (let i = 0; i < data.length; i += 4) {
      const r = data[i];
      const g = data[i + 1];
      const b = data[i + 2];
      const a = data[i + 3];
      if (a < 200) continue;
      const key = `${r >> 5},${g >> 5},${b >> 5}`;
      const ent = buckets.get(key) || { sum: [0, 0, 0] as [number, number, number], n: 0 };
      ent.sum[0] += r;
      ent.sum[1] += g;
      ent.sum[2] += b;
      ent.n += 1;
      buckets.set(key, ent);
    }

    const palette = paletteFromBuckets(buckets);
    if (!palette) return null;
    memCache.set(url, palette);
    if (memCache.size > 400) {
      const first = memCache.keys().next().value;
      if (first) memCache.delete(first);
    }
    try {
      // Prune generously: artwork metadata must not grow without bound.
      const keys: string[] = [];
      for (let i = 0; i < localStorage.length; i++) {
        const k = localStorage.key(i);
        if (k && k.startsWith(LS_PREFIX)) keys.push(k);
      }
      if (keys.length > 180) {
        for (const k of keys.slice(0, keys.length - 180)) localStorage.removeItem(k);
      }
      localStorage.setItem(lsKey, JSON.stringify(palette));
    } catch {
      /* storage full/blocked — memory cache still works */
    }
    return palette;
  } catch {
    return null; // CORS or load failure: no dynamic palette for this cover
  }
}

export function applyPalette(p: ArtPalette) {
  const root = document.documentElement.style;
  root.setProperty('--art-primary', p.primary);
  root.setProperty('--art-secondary', p.secondary);
  root.setProperty('--art-accent', p.accent);
  root.setProperty('--art-bg', p.bg);
}

export function clearArtworkCache() {
  memCache.clear();
  const keys: string[] = [];
  for (let i = 0; i < localStorage.length; i++) {
    const k = localStorage.key(i);
    if (k && k.startsWith(LS_PREFIX)) keys.push(k);
  }
  for (const k of keys) localStorage.removeItem(k);
}


/** Upscale a cover URL for the ambient background layer (Yandex CDN size token). */
export function bigCoverUrl(url: string): string {
  return url.replace(/\d+x\d+/, '640x640');
}

/* Page-context ambient source (album/artist/playlist/identity detail covers).
   Detail pages register their cover here; the global AmbientBackground uses
   it over the currently playing track when the source mode is "context". */
let ambientContextUrl: string | null = null;
const ambientListeners = new Set<() => void>();

export function setAmbientContext(url: string | null) {
  if (ambientContextUrl === url) return;
  ambientContextUrl = url;
  ambientListeners.forEach((f) => f());
}

export function clearAmbientContext(url: string) {
  if (ambientContextUrl === url) setAmbientContext(null);
}

export function getAmbientContext(): string | null {
  return ambientContextUrl;
}

export function subscribeAmbientContext(listener: () => void): () => void {
  ambientListeners.add(listener);
  return () => {
    ambientListeners.delete(listener);
  };
}
