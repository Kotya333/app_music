import { useState } from 'react';
import { LogIn, LogOut, PictureInPicture2, Trash2 } from 'lucide-react';
import { api, errText } from '../tauri';
import type { AuthDto } from '../types';
import { effectiveAmbientBlur, loadSettings, saveSettings, type YmrSettings } from '../settings';
import { clearArtworkCache } from '../artwork';
import { GlassModal } from '../components';

const ACCENTS: { label: string; value: string }[] = [
  { label: 'Тёплый оранжевый', value: '#f28c45' },
  { label: 'Оранжевый SoundCloud', value: '#ff5700' },
  { label: 'Небо', value: '#38bdf8' },
  { label: 'Лайм', value: '#a3e635' },
  { label: 'Фиолет', value: '#a78bfa' },
  { label: 'Роза', value: '#f472b6' },
];

function Toggle({
  on,
  onChange,
  label,
  hint,
}: {
  on: boolean;
  onChange: (v: boolean) => void;
  label: string;
  hint?: string;
}) {
  return (
    <div className="setting-row">
      <div style={{ flex: 1 }}>
        <div className="setting-label">{label}</div>
        {hint && <div className="hint">{hint}</div>}
      </div>
      <button className={`chip${on ? ' on' : ''}`} onClick={() => onChange(!on)}>
        {on ? 'Включено' : 'Выключено'}
      </button>
    </div>
  );
}

function SliderRow({
  label,
  value,
  min,
  max,
  step = 1,
  display,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  display: string;
  onChange: (v: number) => void;
}) {
  return (
    <div className="setting-row">
      <div className="setting-label" style={{ width: 230, flex: 'none' }}>{label}</div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        style={{ flex: 1, maxWidth: 320 }}
      />
      <div className="setting-val">{display}</div>
    </div>
  );
}

export default function SettingsPage({
  auth,
  onAuth,
  notify,
}: {
  auth: AuthDto | null;
  onAuth: (a: AuthDto) => void;
  notify: (t: string) => void;
}) {
  const [token, setToken] = useState('');
  const [busy, setBusy] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  const [s, setS] = useState<YmrSettings>(() => loadSettings());

  const update = (patch: Partial<YmrSettings>) => {
    setS(saveSettings(patch));
  };

  const saveToken = async () => {
    setBusy(true);
    try {
      const a = await api.setToken(token.trim());
      onAuth(a);
      setToken('');
      notify(`Вы вошли как ${a.login || a.uid}`);
    } catch (e) {
      notify(errText(e));
    } finally {
      setBusy(false);
    }
  };

  const logout = async () => {
    try {
      const a = await api.logout();
      onAuth(a);
      notify('Токен удалён, вы в гостевом режиме');
    } catch (e) {
      notify(errText(e));
    }
  };

  const toggleStats = (v: boolean) => {
    update({ statsEnabled: v });
    void api.setStatsEnabled(v).catch((e) => notify(errText(e)));
  };

  const toggleAlwaysOnTop = (v: boolean) => {
    update({ miniAlwaysOnTop: v });
    void api
      .setMiniAlwaysOnTop(v)
      .catch((e) => notify(errText(e)));
  };

  return (
    <div style={{ maxWidth: 820 }}>
      <h1 className="page-title">Настройки</h1>
      <p className="page-sub">Аккаунт, персонализация интерфейса и приватность.</p>

      <div className="stat-cards" style={{ gridTemplateColumns: '1fr', maxWidth: 640 }}>
        <div className="stat-card">
          <div style={{ fontWeight: 700, fontSize: 16, marginBottom: 4 }}>
            {auth?.loggedIn ? `Вы вошли: ${auth.login || auth.uid}` : 'Гостевой режим'}
          </div>
          <div className="stat-label">
            {auth?.loggedIn
              ? 'Доступны «Моя волна», «Мне нравится», плейлисты и лайки.'
              : 'Без токена работают поиск и воспроизведение, но не персональные разделы.'}
          </div>
        </div>
      </div>

      <div className="field-label">OAuth-токен Яндекс Музыки</div>
      <textarea
        className="token-input"
        placeholder="Вставьте токен (y0_AgAAA…)"
        value={token}
        onChange={(e) => setToken(e.target.value)}
        spellCheck={false}
      />
      <div style={{ display: 'flex', gap: 10, marginTop: 12, flexWrap: 'wrap' }}>
        <button className="btn btn-primary" disabled={busy || token.trim().length < 8} onClick={() => void saveToken()}>
          <LogIn size={16} /> {busy ? 'Проверяю…' : 'Сохранить и войти'}
        </button>
        {auth?.loggedIn && (
          <button className="btn btn-danger" onClick={() => void logout()}>
            <LogOut size={16} /> Выйти (удалить токен)
          </button>
        )}
      </div>
      <p className="hint" style={{ marginTop: 12 }}>
        Токен хранится только на этом компьютере (файл token.txt в папке конфигурации приложения),
        не передаётся в JavaScript и не попадает в localStorage. Как получить токен — см. README
        в корне проекта (OAuth-приложение Яндекса, response_type=token).
      </p>

      <div className="section-title">Внешний вид</div>
      <div className="field-label" style={{ marginTop: 4 }}>Акцентный цвет</div>
      <div className="accent-row">
        {ACCENTS.map((a) => (
          <button
            key={a.value}
            className={`accent-dot${s.accent === a.value ? ' on' : ''}`}
            style={{ background: a.value }}
            title={a.label}
            onClick={() => update({ accent: a.value })}
          />
        ))}
      </div>
      <div className="hint" style={{ marginTop: 8 }}>{ACCENTS.find((a) => a.value === s.accent)?.label}</div>

      <SliderRow label="Ширина сайдбара" value={s.sidebarWidth} min={200} max={300} step={4} display={`${s.sidebarWidth}px`} onChange={(v) => update({ sidebarWidth: v })} />
      <SliderRow label="Минимальная ширина карточек" value={s.cardMin} min={150} max={240} step={2} display={`${s.cardMin}px`} onChange={(v) => update({ cardMin: v })} />
      <SliderRow label="Скругление углов" value={s.radius} min={6} max={24} step={1} display={`${s.radius}px`} onChange={(v) => update({ radius: v })} />

      <div className="section-title">Стеклянные эффекты</div>
      <Toggle label="Включить glass-эффекты" hint="Размытие фона у плеера, очереди, уведомлений и мини-плеера" on={s.glassEnabled} onChange={(v) => update({ glassEnabled: v })} />
      <SliderRow label="Сила размытия (blur)" value={s.glassBlur} min={0} max={40} display={`${s.glassBlur}px`} onChange={(v) => update({ glassBlur: v })} />
      <SliderRow label="Прозрачность фона" value={Math.round(s.glassOpacity * 100)} min={50} max={98} display={`${Math.round(s.glassOpacity * 100)}%`} onChange={(v) => update({ glassOpacity: v / 100 })} />
      <SliderRow label="Насыщенность (saturate)" value={s.glassSaturation} min={100} max={200} step={5} display={`${s.glassSaturation}%`} onChange={(v) => update({ glassSaturation: v })} />
      <SliderRow label="Стекло сайдбара: размытие" value={s.sidebarBlur} min={0} max={48} display={`${s.sidebarBlur}px`} onChange={(v) => update({ sidebarBlur: v })} />
      <SliderRow label="Стекло сайдбара: непрозрачность" value={Math.round(s.sidebarOpacity * 100)} min={45} max={95} display={`${Math.round(s.sidebarOpacity * 100)}%`} onChange={(v) => update({ sidebarOpacity: v / 100 })} />

      <div className="section-title">Мини-плеер</div>
      <div className="setting-row">
        <div style={{ flex: 1 }}>
          <div className="setting-label">Режим по умолчанию</div>
        </div>
        <button className={`chip${s.miniDefault === 'expanded' ? ' on' : ''}`} onClick={() => update({ miniDefault: 'expanded' })}>Развёрнутый</button>
        <button className={`chip${s.miniDefault === 'compact' ? ' on' : ''}`} onClick={() => update({ miniDefault: 'compact' })}>Компактный</button>
      </div>
      <Toggle label="Авто-раскрытие при наведении" hint="Навели курсор на компактный мини-плеер — он раскроется; убрали — свернётся обратно" on={s.miniAutoExpand} onChange={(v) => update({ miniAutoExpand: v })} />
      <Toggle label="Всегда поверх других окон" on={s.miniAlwaysOnTop} onChange={toggleAlwaysOnTop} />
      <div style={{ marginTop: 10 }}>
        <button className="btn" onClick={() => void api.openMiniplayer().catch((e) => notify(errText(e)))}>
          <PictureInPicture2 size={16} /> Открыть мини-плеер
        </button>
      </div>
      <p className="hint" style={{ marginTop: 10 }}>
        Позиция и размер окна запоминаются между запусками автоматически.
      </p>

      <div className="section-title">Динамический фон</div>
      <Toggle label="Фон на всю страницу" hint="Размытая обложка занимает весь раздел под контентом и сайдбаром. Источник — текущий трек или контекст открытой страницы" on={s.ambientEnabled} onChange={(v) => update({ ambientEnabled: v })} />
      <SliderRow label="Сила размытия фона" value={s.ambientBlur} min={0} max={120} display={`${s.ambientBlur}px`} onChange={(v) => update({ ambientBlur: v })} />
      <SliderRow label="Затемнение фона" value={Math.round(s.ambientDarkness * 100)} min={40} max={90} display={`${Math.round(s.ambientDarkness * 100)}%`} onChange={(v) => update({ ambientDarkness: v / 100 })} />
      <SliderRow label="Длительность перехода" value={s.ambientDuration} min={0} max={2000} step={100} display={`${s.ambientDuration} мс`} onChange={(v) => update({ ambientDuration: v })} />
      <div className="setting-row">
        <div style={{ flex: 1 }}>
          <div className="setting-label">Источник фона</div>
          <div className="hint">Контекст: альбом/исполнитель/плейлист показывают свою обложку</div>
        </div>
        <button className={`chip${s.ambientSource === 'context' ? ' on' : ''}`} onClick={() => update({ ambientSource: 'context' })}>Контекст страницы</button>
        <button className={`chip${s.ambientSource === 'track' ? ' on' : ''}`} onClick={() => update({ ambientSource: 'track' })}>Всегда трек</button>
      </div>
      <div className="setting-row">
        <div style={{ flex: 1 }}>
          <div className="setting-label">Режим производительности</div>
          <div className="hint">Эффективный блюр сейчас: {effectiveAmbientBlur(s)}px</div>
        </div>
        <button className={`chip${s.perfMode === 'quality' ? ' on' : ''}`} onClick={() => update({ perfMode: 'quality' })}>Качество</button>
        <button className={`chip${s.perfMode === 'balanced' ? ' on' : ''}`} onClick={() => update({ perfMode: 'balanced' })}>Баланс</button>
        <button className={`chip${s.perfMode === 'performance' ? ' on' : ''}`} onClick={() => update({ perfMode: 'performance' })}>Производительность</button>
      </div>
      <Toggle label="Цвета интерфейса от обложки" hint="Акцентные градиенты hero, деталей и мини-плеера берутся из палитры текущей обложки" on={s.dynArtwork} onChange={(v) => update({ dynArtwork: v })} />

      <div className="section-title">Приватность</div>
      <Toggle label="Локальная статистика и история" hint="Когда выключено, прослушивания не записываются в listens.json. Ранее записанное можно очистить ниже" on={s.statsEnabled} onChange={toggleStats} />
      <div style={{ display: 'flex', gap: 10, marginTop: 14, flexWrap: 'wrap' }}>
        <button
          className="btn btn-danger"
          onClick={() => setConfirmClear(true)}
        >
          <Trash2 size={15} /> Очистить историю
        </button>
        <button
          className="btn"
          onClick={() => {
            clearArtworkCache();
            notify('Кэш цветов обложек очищен');
          }}
        >
          Очистить кэш цветов обложек
        </button>
      </div>

      <div className="section-title">О приложении</div>
      <p className="hint" style={{ maxWidth: 640 }}>
        YMR v0.1.0 — Tauri 2 + React (frontend) / Rust (backend): неофициальный
        API Яндекс Музыки, «Моя волна» (Rotor), воспроизведение через внешний mpv по IPC.
        История прослушивания хранится локально в файле listens.json рядом с токеном
        и никуда не отправляется.
      </p>

      <GlassModal
        open={confirmClear}
        title="Очистить историю?"
        onClose={() => setConfirmClear(false)}
      >
        <p className="hint" style={{ margin: '0 0 18px' }}>
          Вся локальная история прослушивания будет удалена. Это действие нельзя отменить.
        </p>
        <div style={{ display: 'flex', gap: 10, justifyContent: 'flex-end' }}>
          <button className="btn" onClick={() => setConfirmClear(false)}>
            Отмена
          </button>
          <button
            className="btn btn-danger"
            onClick={async () => {
              try {
                await api.clearHistory();
                notify('История очищена');
              } catch (e) {
                notify(errText(e));
              } finally {
                setConfirmClear(false);
              }
            }}
          >
            <Trash2 size={15} /> Очистить
          </button>
        </div>
      </GlassModal>
    </div>
  );
}
