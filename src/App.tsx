import { Fragment, useEffect, useRef, useState } from 'react';
import {
  Activity,
  FileText,
  Heart,
  History,
  Home,
  Library,
  ListMusic,
  Maximize2,
  PanelLeftClose,
  PanelLeftOpen,
  Pause,
  PictureInPicture2,
  Play,
  Repeat,
  Repeat1,
  Search,
  Settings,
  Shuffle,
  SkipBack,
  User,
  SkipForward,
  Sparkles,
  Volume2,
  VolumeX,
} from 'lucide-react';
import { api, errText, isTauri, onPlayerState, withTimeout } from './tauri';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type {
  AuthDto,
  Detail,
  Page,
  PlayerActions,
  PlayerSnapshot,
} from './types';
import { isLiked } from './types';
import { Cover, ErrorBoundary, GlassDrawer, TrackRow, YmrLogo, fmtTime } from './components';
import HomePage from './pages/Home';
import SearchPage, { AlbumDetail, ArtistDetail } from './pages/SearchPage';
import LibraryPage, { LikedPage, PlaylistDetail } from './pages/Library';
import HistoryPage from './pages/HistoryPage';
import AnalyticsPage from './pages/AnalyticsPage';
import LyricsPage from './pages/LyricsPage';
import SettingsPage from './pages/SettingsPage';
import ListeningPage from './pages/ListeningPage';
import IdentityPage from './pages/IdentityPage';
import CommandPalette, { type PaletteAction } from './CommandPalette';
import AmbientBackground from './AmbientBackground';
import FloatingLyrics from './FloatingLyrics';
import { applySettingsVars, loadSettings } from './settings';
import { applyPalette, extractPalette } from './artwork';

const NAV: { key: Page; label: string; Icon: typeof Home; group: string }[] = [
  { key: 'home', label: 'Главная', Icon: Home, group: 'Слушать' },
  { key: 'search', label: 'Поиск', Icon: Search, group: 'Слушать' },
  { key: 'liked', label: 'Мне нравится', Icon: Heart, group: 'Коллекция' },
  { key: 'history', label: 'История', Icon: History, group: 'Коллекция' },
  { key: 'analytics', label: 'Статистика', Icon: Activity, group: 'Ещё' },
  { key: 'identity', label: 'Музыкальный профиль', Icon: User, group: 'Ещё' },
  { key: 'lyrics', label: 'Тексты песен', Icon: FileText, group: 'Ещё' },
  { key: 'settings', label: 'Настройки', Icon: Settings, group: 'Ещё' },
];

const PAGE_TITLES: Record<Page, string> = {
  home: 'Главная',
  search: 'Поиск',
  library: 'Коллекция',
  liked: 'Мне нравится',
  history: 'История',
  analytics: 'Статистика',
  identity: 'Музыкальный профиль',
  listening: 'Listening Experience',
  lyrics: 'Текст песни',
  settings: 'Настройки',
};

export default function App() {
  const [page, setPage] = useState<Page>('home');
  const [detail, setDetail] = useState<Detail | null>(null);
  const [snap, setSnap] = useState<PlayerSnapshot | null>(null);
  const [auth, setAuth] = useState<AuthDto | null>(null);
  const [query, setQuery] = useState('');
  const [queueOpen, setQueueOpen] = useState(false);
  const [lyricsFloat, setLyricsFloat] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [sidebarCollapsed, setSidebarCollapsed] = useState(
    () => localStorage.getItem('ymr-sidebar-collapsed') === '1',
  );
  const [toast, setToast] = useState<string | null>(null);
  const [scrubbing, setScrubbing] = useState(false);
  const [scrub, setScrub] = useState(0);
  const toastTimer = useRef<number | undefined>(undefined);
  const contentRef = useRef<HTMLDivElement>(null);

  const notify = (text: string) => {
    setToast(text);
    window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 5200);
  };

  useEffect(() => {
    applySettingsVars(loadSettings());
    let alive = true;
    let unlisten: (() => void) | undefined;
    api.authState().then((a) => alive && setAuth(a)).catch(() => {});
    api.playerState().then((s) => alive && setSnap(s)).catch(() => {});
    onPlayerState((s) => alive && setSnap(s))
      .then((u) => {
        if (alive) unlisten = u;
        else u();
      })
      .catch(() => {});
    // Fallback poll: even if an event is ever missed, the UI resyncs.
    let pollBusy = false;
    const poll = window.setInterval(() => {
      if (!alive || pollBusy) return;
      pollBusy = true;
      api
        .playerState()
        .then((s) => alive && setSnap(s))
        .catch(() => {})
        .finally(() => {
          pollBusy = false;
        });
    }, 2500);
    return () => {
      alive = false;
      window.clearInterval(poll);
      unlisten?.();
    };
  }, []);

  // Stuck-playback watchdog: the UI says "playing" but the position is
  // frozen (mpv wedged internally). Restart the current track once.
  const stuckRef = useRef<{ refId: string; pos: number; since: number; firedAt: number } | null>(null);
  useEffect(() => {
    const cur = snap?.current;
    if (!cur || !snap || snap.paused || !snap.hasPlayer || scrubbing) {
      stuckRef.current = null;
      return;
    }
    if (snap.duration <= 0 || snap.position < 2 || snap.position >= snap.duration - 2) {
      stuckRef.current = null;
      return;
    }
    const st = stuckRef.current;
    const advanced = st != null && snap.position > st.pos + 0.05;
    const seekedBack = st != null && snap.position < st.pos - 1.0;
    if (!st || st.refId !== cur.refId || advanced || seekedBack) {
      stuckRef.current = { refId: cur.refId, pos: snap.position, since: Date.now(), firedAt: 0 };
      return;
    }
    if (Date.now() - st.since > 4500 && Date.now() - st.firedAt > 15000) {
      st.firedAt = Date.now();
      const idx = snap.index ?? null;
      notify('Плеер завис на месте — перезапускаю трек…');
      if (idx != null) {
        withTimeout(api.playAt(idx), 20000)
          .then(setSnap)
          .catch((e) => notify(errText(e)));
      }
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [snap, scrubbing]);

  const snapRef = useRef(snap);
  useEffect(() => {
    snapRef.current = snap;
  }, [snap]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setPaletteOpen((o) => !o);
        return;
      }
      const t = e.target as HTMLElement | null;
      const typing =
        !!t &&
        (t.tagName === 'INPUT' ||
          t.tagName === 'TEXTAREA' ||
          t.tagName === 'SELECT' ||
          t.tagName === 'BUTTON' ||
          t.isContentEditable);
      if (typing) return;
      const cur = snapRef.current;
      if ((e.key === 'f' || e.key === 'F') && !e.ctrlKey && !e.metaKey && !e.altKey) {
        setDetail(null);
        setPage((pg) => (pg === 'listening' ? 'home' : 'listening'));
        return;
      }
      if (e.code === 'Space') {
        e.preventDefault();
        const idx = snapRef.current?.index ?? null;
        withTimeout(api.togglePause(), 15000)
          .then(setSnap)
          .catch(async (err) => {
            notify(`${errText(err)} — пробую перезапустить текущий трек…`);
            if (idx != null) {
              try {
                setSnap(await withTimeout(api.playAt(idx), 20000));
              } catch (e2) {
                notify(errText(e2));
              }
            }
          });
      } else if (e.key === 'ArrowRight' && cur && cur.duration > 0) {
        void api.seek(Math.min(cur.duration, cur.position + 5)).then(setSnap).catch(() => {});
      } else if (e.key === 'ArrowLeft' && cur) {
        void api.seek(Math.max(0, cur.position - 5)).then(setSnap).catch(() => {});
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  // Listening Experience uses the real Windows fullscreen when available
  // (best-effort: denied in preview/browser, caught silently).
  useEffect(() => {
    if (!isTauri) return;
    const win = getCurrentWindow();
    if (page === 'listening') {
      void win.setFullscreen(true).catch(() => {});
    } else {
      void win.setFullscreen(false).catch(() => {});
    }
  }, [page]);

  // Dynamic artwork palette (hero / listening / mini tint), cached per cover.
  const currentCoverUrl = snap?.current?.coverUrl ?? null;
  useEffect(() => {
    if (!currentCoverUrl || !loadSettings().dynArtwork) return;
    let alive = true;
    extractPalette(currentCoverUrl)
      .then((pal) => alive && pal && applyPalette(pal))
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [currentCoverUrl]);

  const toggleSidebar = () => {
    setSidebarCollapsed((c) => {
      localStorage.setItem('ymr-sidebar-collapsed', c ? '0' : '1');
      return !c;
    });
  };

  const nav = (p: Page, d?: Detail) => {
    setPage(p);
    setDetail(d ?? null);
    contentRef.current?.scrollTo({ top: 0 });
  };

  const px: PlayerActions = {
    toggle: () => {
      const idx = snapRef.current?.index ?? null;
      withTimeout(api.togglePause(), 15000)
        .then(setSnap)
        .catch(async (e) => {
          notify(`${errText(e)} — пробую перезапустить текущий трек…`);
          if (idx != null) {
            try {
              setSnap(await withTimeout(api.playAt(idx), 20000));
            } catch (e2) {
              notify(errText(e2));
            }
          }
        });
    },
    next: () => void withTimeout(api.next(), 25000).then(setSnap).catch((e) => notify(errText(e))),
    prev: () => void withTimeout(api.prev(), 25000).then(setSnap).catch((e) => notify(errText(e))),
    seek: (s) => void withTimeout(api.seek(s), 20000).then(setSnap).catch((e) => notify(errText(e))),
    setVolume: (v) => void withTimeout(api.setVolume(v), 10000).then(setSnap).catch((e) => notify(errText(e))),
    toggleShuffle: () =>
      void api.setShuffle(!(snap?.shuffle ?? false)).then(setSnap).catch((e) => notify(errText(e))),
    cycleRepeat: () => {
      const cur = snap?.repeat ?? 'off';
      const nxt = cur === 'off' ? 'all' : cur === 'all' ? 'one' : 'off';
      void api.setRepeat(nxt).then(setSnap).catch((e) => notify(errText(e)));
    },
    like: (track) => void api.likeToggle(track).catch((e) => notify(errText(e))),
    playQueue: (tracks, index, source) =>
      void api.playQueue(tracks, index, source).then(setSnap).catch((e) => notify(errText(e))),
    playAt: (index) =>
      void api.playAt(index).then(setSnap).catch((e) => notify(errText(e))),
    waveStart: (mood, discover) =>
      void api.waveStart(mood, discover).then(setSnap).catch((e) => notify(errText(e))),
  };

  const paletteActions: PaletteAction[] = [
    ...NAV.filter((n) => n.key !== 'listening').map((n) => ({
      id: `nav:${n.key}`,
      label: n.label,
      hint: 'Раздел',
      run: () => nav(n.key),
    })),
    {
      id: 'wave',
      label: 'Включить «Мою волну»',
      hint: 'Rotor',
      run: () => px.waveStart(null, false),
    },
    {
      id: 'toggle',
      label: snap?.paused ? 'Играть' : 'Пауза',
      hint: 'Плеер',
      run: () => px.toggle(),
    },
    { id: 'next', label: 'Следующий трек', hint: 'Плеер', run: () => px.next() },
    { id: 'prev', label: 'Предыдущий трек', hint: 'Плеер', run: () => px.prev() },
    {
      id: 'listening',
      label: 'Listening Experience',
      hint: 'Иммерсивный режим',
      run: () => nav('listening'),
    },
    {
      id: 'mini',
      label: 'Открыть мини-плеер',
      hint: 'Поверх окон',
      run: () => void api.openMiniplayer().catch((e) => notify(errText(e))),
    },
    {
      id: 'clear-history',
      label: 'Очистить историю прослушивания',
      hint: 'Действие',
      run: () =>
        void api
          .clearHistory()
          .then(() => notify('История очищена'))
          .catch((e) => notify(errText(e))),
    },
  ];

  const submitSearch = () => {
    nav('search');
  };

  const isListening = page === 'listening' && !detail;
  const current = snap?.current ?? null;
  const playing = !!snap && snap.hasPlayer && !snap.paused;
  const position = scrubbing ? scrub : (snap?.position ?? 0);
  const duration = snap?.duration ?? 0;
  const seekPct = duration > 0 ? Math.min(100, (Math.min(position, duration) / duration) * 100) : 0;

  if (!isTauri) {
    return (
      <div className="browser-warn">
        <div className="browser-warn-card">
          <h2>Приложение открыто в браузере — бэкенд недоступен</h2>
          <p>
            Эта страница — только фронтенд (Vite). Команды к Rust-бэкенду
            (поиск, волна, плеер mpv) работают лишь внутри окна Tauri.
          </p>
          <p>Запустите приложение правильно, в папке проекта:</p>
          <pre>{`npm install
npx tauri dev`}</pre>
          <p>
            Команда <code>npm run dev</code> поднимает только веб-страницу —
            в браузере она не сможет ничего воспроизвести.
          </p>
          <p>
            Если <code>npx tauri dev</code> ругается на компиляцию Rust —
            пришлите последние строки ошибки из терминала, починим.
          </p>
        </div>
      </div>
    );
  }

  return (
    <div className="app">
      <AmbientBackground trackCover={currentCoverUrl} page={page} />
      <div className="app-body">
        {!isListening && (
        <aside className={`sidebar${sidebarCollapsed ? ' collapsed' : ''}`}>
          <div className="brand">
            <YmrLogo size={34} />
            <div className={`brand-eq${playing ? '' : ' paused'}`} aria-hidden>
              <span />
              <span />
              <span />
              <span />
              <span />
            </div>
          </div>
          {NAV.map(({ key, label, Icon, group }, i) => (
            <Fragment key={key}>
              {(i === 0 || NAV[i - 1].group !== group) && (
                <div className="nav-group-label">{group}</div>
              )}
              <button
                className={`nav-item${page === key && !detail ? ' active' : ''}`}
                onClick={() => nav(key)}
                title={label}
              >
                <Icon size={19} />
                <span>{label}</span>
              </button>
              {key === 'home' && (
                <button
                  className={`nav-item wave-item${snap?.queueIsWave ? ' active' : ''}`}
                  onClick={() => px.waveStart(null, false)}
                  title="Моя волна: персональная подборка под вас"
                >
                  <Sparkles size={19} />
                  <span>Моя волна</span>
                  {snap?.queueIsWave && <span className="nav-wave-dot" aria-hidden />}
                </button>
              )}
            </Fragment>
          ))}
          <div className="sidebar-foot">
            <button className="nav-item" onClick={toggleSidebar} title={sidebarCollapsed ? 'Развернуть сайдбар' : 'Свернуть сайдбар'}>
              {sidebarCollapsed ? <PanelLeftOpen size={19} /> : <PanelLeftClose size={19} />}
              <span>{sidebarCollapsed ? 'Развернуть' : 'Свернуть'}</span>
            </button>
            <div className="account-line">
              {auth?.loggedIn ? (
                <>
                  <div className="account-avatar">
                    {(auth.login || 'U').slice(0, 1).toUpperCase()}
                  </div>
                  <span className="name">{auth.login || `uid ${auth.uid}`}</span>
                </>
              ) : (
                <>
                  <span className="guest-chip">Гость</span>
                  <button className="btn btn-primary" style={{ padding: '6px 12px' }} onClick={() => nav('settings')}>
                    Войти
                  </button>
                </>
              )}
            </div>
          </div>
        </aside>
        )}

        <div className="main">
          {!isListening && (
          <div className="topbar">
            <div className="topbar-title">{detail ? 'Детали' : PAGE_TITLES[page]}</div>
            <form
              className="search-box"
              onSubmit={(e) => {
                e.preventDefault();
                submitSearch();
              }}
            >
              <input
                className="search-input"
                placeholder="Поиск треков, артистов, альбомов…"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onFocus={() => page !== 'search' && setQuery(query)}
              />
              <button type="submit" className="btn btn-primary">
                <Search size={16} /> Найти
              </button>
            </form>
            <div style={{ flex: 1 }} />
            <button
              className="icon-btn"
              title="Мини-плеер (поверх окон)"
              onClick={() => void api.openMiniplayer().catch((e) => notify(errText(e)))}
            >
              <PictureInPicture2 size={19} />
            </button>
          </div>
          )}

          <div className={`content${isListening ? ' content-listening' : ''}`} ref={contentRef}>
            <ErrorBoundary key={page + JSON.stringify(detail)}>
            {detail?.type === 'album' ? (
              <AlbumDetail id={detail.id} snap={snap} px={px} onBack={() => setDetail(null)} />
            ) : detail?.type === 'artist' ? (
              <ArtistDetail id={detail.id} snap={snap} px={px} onBack={() => setDetail(null)} />
            ) : detail?.type === 'playlist' ? (
              <PlaylistDetail
                uid={detail.uid}
                kind={detail.kind}
                snap={snap}
                px={px}
                onBack={() => setDetail(null)}
              />
            ) : page === 'listening' ? (
              <ListeningPage snap={snap} px={px} nav={nav} onQueue={() => setQueueOpen(true)} />
            ) : page === 'identity' ? (
              <IdentityPage snap={snap} px={px} login={auth?.login ?? ''} loggedIn={!!auth?.loggedIn} notify={notify} nav={nav} />
            ) : page === 'home' ? (
              <HomePage snap={snap} px={px} nav={nav} notify={notify} login={auth?.login ?? ''} loggedIn={!!auth?.loggedIn} />
            ) : page === 'search' ? (
              <SearchPage query={query} snap={snap} px={px} nav={nav} onSuggest={(q) => setQuery(q)} />
            ) : page === 'library' ? (
              <LibraryPage snap={snap} px={px} nav={nav} loggedIn={!!auth?.loggedIn} />
            ) : page === 'liked' ? (
              <LikedPage snap={snap} px={px} nav={nav} />
            ) : page === 'history' ? (
              <HistoryPage snap={snap} px={px} notify={notify} />
            ) : page === 'analytics' ? (
              <AnalyticsPage px={px} notify={notify} />
            ) : page === 'lyrics' ? (
              <LyricsPage snap={snap} px={px} notify={notify} onExit={() => nav('home')} />
            ) : (
              <SettingsPage auth={auth} onAuth={setAuth} notify={notify} />
            )}
            </ErrorBoundary>
          </div>
        </div>
      </div>

      {/* Bottom player — redesigned glass panel (ambient artwork tint) */}
      {!isListening && page !== 'lyrics' && (
      <div className="player glass-panel player-v2">
        {current?.coverUrl && (
          <img key={current.refId} src={current.coverUrl} alt="" className="player-ambient" />
        )}
        <div className="player-left">
          <Cover key={current?.refId ?? 'none'} url={current?.coverUrl} size={60} className="player-cover" />
          <div className="player-meta">
            <div className="player-title">{current ? current.title : 'Ничего не играет'}</div>
            <div className="player-artist">{current ? current.artistsName : 'Включите волну или выберите трек'}</div>
          </div>
          {current && (
            <button
              className={`icon-btn${isLiked(snap, current) ? ' on' : ''}`}
              data-tip="Нравится"
              aria-label="Нравится"
              onClick={() => px.like(current)}
            >
              <Heart size={18} fill={isLiked(snap, current) ? 'currentColor' : 'none'} />
            </button>
          )}
        </div>

        <div className="player-center">
          <div className="player-controls">
            <button
              className={`icon-btn${snap?.shuffle ? ' on' : ''}`}
              data-tip="Случайный порядок"
              aria-label="Случайный порядок"
              onClick={px.toggleShuffle}
            >
              <Shuffle size={17} />
            </button>
            <button className="icon-btn" data-tip="Предыдущий" aria-label="Предыдущий" onClick={px.prev}>
              <SkipBack size={19} fill="currentColor" />
            </button>
            <button
              className="play-big player-play"
              title={playing ? 'Пауза (Space)' : 'Играть (Space)'}
              aria-label={playing ? 'Пауза' : 'Играть'}
              onClick={px.toggle}
            >
              {playing ? <Pause size={22} fill="currentColor" /> : <Play size={22} fill="currentColor" />}
            </button>
            <button className="icon-btn" data-tip="Следующий" aria-label="Следующий" onClick={px.next}>
              <SkipForward size={19} fill="currentColor" />
            </button>
            <button
              className={`icon-btn${snap && snap.repeat !== 'off' ? ' on' : ''}`}
              data-tip={snap?.repeat === 'one' ? 'Повтор одного' : snap?.repeat === 'all' ? 'Повтор всей очереди' : 'Повтор выключен'}
              aria-label="Повтор"
              onClick={px.cycleRepeat}
            >
              {snap?.repeat === 'one' ? <Repeat1 size={17} /> : <Repeat size={17} />}
            </button>
          </div>
          <div className="player-progress">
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
              disabled={!current}
              aria-label="Позиция воспроизведения"
              onPointerDown={() => {
                setScrubbing(true);
                setScrub(snap?.position ?? 0);
              }}
              onChange={(e) => setScrub(Number(e.target.value))}
              onPointerUp={() => {
                px.seek(scrub);
                setScrubbing(false);
              }}
              onBlur={() => {
                if (scrubbing) {
                  px.seek(scrub);
                  setScrubbing(false);
                }
              }}
            />
            <span className="time-lab right">{fmtTime(duration)}</span>
          </div>
        </div>

        <div className="player-right">
          <div className="player-tools">
            <button
              className="icon-btn"
              data-tip="Listening Experience"
              aria-label="Listening Experience"
              onClick={() => nav('listening')}
            >
              <Maximize2 size={18} />
            </button>
            <button
              className={`icon-btn${lyricsFloat ? ' on' : ''}`}
              data-tip="Плавающий текст песни"
              aria-label="Плавающий текст песни"
              onClick={() => setLyricsFloat((o) => !o)}
            >
              <FileText size={18} />
            </button>
            <button
              className={`icon-btn${queueOpen ? ' on' : ''}`}
              data-tip="Очередь"
              aria-label="Очередь"
              onClick={() => setQueueOpen(!queueOpen)}
            >
              <ListMusic size={19} />
            </button>
            <button
              className="icon-btn"
              data-tip="Мини-плеер (поверх окон)"
              aria-label="Мини-плеер"
              onClick={() => void api.openMiniplayer().catch((e) => notify(errText(e)))}
            >
              <PictureInPicture2 size={18} />
            </button>
          </div>
          <div className="player-vol">
            <button
              className="icon-btn"
              data-tip={(snap?.volume ?? 80) === 0 ? 'Включить звук' : 'Выключить звук'}
              aria-label="Громкость"
              onClick={() => px.setVolume((snap?.volume ?? 80) === 0 ? 80 : 0)}
            >
              {(snap?.volume ?? 80) === 0 ? <VolumeX size={18} /> : <Volume2 size={18} />}
            </button>
            <input
              type="range"
              className="vol"
              min={0}
              max={100}
              step={1}
              value={snap?.volume ?? 80}
              aria-label="Громкость"
              onChange={(e) => px.setVolume(Number(e.target.value))}
            />
          </div>
        </div>
      </div>
      )}

      <GlassDrawer
        open={queueOpen}
        title={`Очередь · ${snap?.queue.length ?? 0}`}
        onClose={() => setQueueOpen(false)}
      >
            {(!snap || snap.queue.length === 0) && (
              <div className="hint">Очередь пуста. Включите волну или трек из поиска.</div>
            )}
            <div className="rows">
              {(snap?.queue ?? []).map((t, i) => (
                <TrackRow
                  key={t.refId + ':' + i}
                  track={t}
                  index={i}
                  current={i === snap?.index}
                  playing={i === snap?.index && playing}
                  liked={isLiked(snap, t)}
                  onPlay={() => px.playAt(i)}
                  onLike={() => px.like(t)}
                />
              ))}
            </div>
      </GlassDrawer>

      {toast && <div className="toast glass-panel">{toast}</div>}
      {lyricsFloat && snap?.current && (
        <FloatingLyrics
          snap={snap}
          notify={notify}
          onClose={() => setLyricsFloat(false)}
          onExpand={() => {
            setLyricsFloat(false);
            nav('lyrics');
          }}
        />
      )}
      <CommandPalette
        open={paletteOpen}
        onClose={() => setPaletteOpen(false)}
        actions={paletteActions}
        px={px}
        snap={snap}
        onOpenAlbum={(id) => nav('search', { type: 'album', id })}
        onOpenArtist={(id) => nav('search', { type: 'artist', id })}
      />
    </div>
  );
}
