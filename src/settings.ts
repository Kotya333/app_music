// Personalization settings (UI-only, persisted in localStorage).
// Secrets (OAuth token) are NEVER stored here — they live in Rust only.

export interface YmrSettings {
  accent: string;
  sidebarWidth: number; // px
  cardMin: number; // px, grid minimum
  radius: number; // px
  glassEnabled: boolean;
  glassBlur: number; // px
  glassOpacity: number; // 0..1
  glassSaturation: number; // %
  miniDefault: 'expanded' | 'compact';
  miniLastMode: 'expanded' | 'compact' | null;
  ambientEnabled: boolean;
  ambientBlur: number; // px, requested blur (perf mode may cap it)
  ambientDarkness: number; // 0..1 scrim alpha over the artwork
  ambientDuration: number; // ms crossfade duration
  ambientSource: 'context' | 'track';
  perfMode: 'quality' | 'balanced' | 'performance';
  sidebarBlur: number; // px
  sidebarOpacity: number; // 0..1
  miniAutoExpand: boolean;
  miniAlwaysOnTop: boolean;
  dynArtwork: boolean;
  statsEnabled: boolean;
}

export const DEFAULT_SETTINGS: YmrSettings = {
  accent: '#f28c45',
  sidebarWidth: 236,
  cardMin: 178,
  radius: 14,
  glassEnabled: true,
  glassBlur: 24,
  glassOpacity: 0.78,
  glassSaturation: 145,
  miniDefault: 'expanded',
  miniLastMode: null,
  ambientEnabled: true,
  ambientBlur: 76,
  ambientDarkness: 0.68,
  ambientDuration: 900,
  ambientSource: 'context',
  perfMode: 'quality',
  sidebarBlur: 38,
  sidebarOpacity: 0.68,
  miniAutoExpand: true,
  miniAlwaysOnTop: true,
  dynArtwork: true,
  statsEnabled: true,
};

const KEY = 'ymr-settings';

export function loadSettings(): YmrSettings {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return { ...DEFAULT_SETTINGS };
    const parsed = JSON.parse(raw) as Partial<YmrSettings>;
    const merged = { ...DEFAULT_SETTINGS, ...parsed };
    // One-time migration: previous sidebar defaults read as opaque; move
    // untouched users to the lighter frosted-glass defaults.
    if (parsed.sidebarOpacity === 0.78 && parsed.sidebarBlur === 32) {
      merged.sidebarOpacity = DEFAULT_SETTINGS.sidebarOpacity;
      merged.sidebarBlur = DEFAULT_SETTINGS.sidebarBlur;
    }
    if (merged.sidebarOpacity === 0.72 && merged.sidebarBlur === 36) {
      merged.sidebarOpacity = DEFAULT_SETTINGS.sidebarOpacity;
      merged.sidebarBlur = DEFAULT_SETTINGS.sidebarBlur;
    }
    return merged;
  } catch {
    return { ...DEFAULT_SETTINGS };
  }
}

export function saveSettings(patch: Partial<YmrSettings>): YmrSettings {
  const next = { ...loadSettings(), ...patch };
  try {
    localStorage.setItem(KEY, JSON.stringify(next));
  } catch {
    /* storage unavailable */
  }
  applySettingsVars(next);
  try {
    window.dispatchEvent(new Event('ymr-settings'));
  } catch {
    /* window unavailable */
  }
  return next;
}

/** Effective ambient blur after the performance-mode cap. */
export function effectiveAmbientBlur(s: YmrSettings): number {
  if (s.perfMode === 'performance') return Math.min(s.ambientBlur, 20);
  if (s.perfMode === 'balanced') return Math.min(s.ambientBlur, 48);
  return s.ambientBlur;
}

export function applySettingsVars(s: YmrSettings) {
  const root = document.documentElement.style;
  root.setProperty('--accent', s.accent);
  root.setProperty('--accent-hover', s.accent);
  root.setProperty('--sidebar-w', `${s.sidebarWidth}px`);
  root.setProperty('--card-min', `${s.cardMin}px`);
  root.setProperty('--radius', `${s.radius}px`);
  root.setProperty('--card-blur', s.perfMode === 'performance' ? '0px' : s.perfMode === 'balanced' ? '4px' : '8px');
  root.setProperty('--sidebar-blur', `${s.sidebarBlur}px`);
  root.setProperty('--sidebar-opacity', String(s.sidebarOpacity));
  if (s.glassEnabled) {
    root.setProperty('--glass-blur', `${s.glassBlur}px`);
    root.setProperty('--glass-opacity', String(s.glassOpacity));
    root.setProperty('--glass-sat', `${s.glassSaturation}%`);
  } else {
    root.setProperty('--glass-blur', '0px');
    root.setProperty('--glass-opacity', '0.97');
    root.setProperty('--glass-sat', '100%');
  }
}
