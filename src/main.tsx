import React, { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { getVersion } from '@tauri-apps/api/app';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { AnimatePresence, motion, MotionConfig } from 'framer-motion';
import { Activity, ArrowLeft, ArrowRight, ChevronUp, Cloud, Globe2, RefreshCw, SlidersHorizontal } from 'lucide-react';
import '@fontsource-variable/geist';
import '@fontsource-variable/geist-mono';
import './style.css';

type Settings = { scope: 'focused' | 'broad'; domains: string; exclusions: string; strategy: string; mode: 'doh' | 'warp'; autostart: boolean; updates: boolean; language: 'en' | 'ru' };
type Status = { dpi: boolean; strategy_checked_at: number | null; dns: boolean; dns_address: string | null; warp: 'off' | 'connecting' | 'connected'; warp_supported: boolean; latency: number | null; preset: string | null; presets: string[]; settings: Settings; error: string | null };
type UpdateInfo = { installed: string; latest: string; available: boolean; notes: string };
const initial: Status = {
  dpi: false, strategy_checked_at: null, dns: false, dns_address: null, warp: 'off', warp_supported: false, latency: null, preset: null, presets: [], error: null,
  settings: { scope: 'focused', domains: '', exclusions: '', strategy: 'auto', mode: 'doh', autostart: false, updates: true, language: 'en' },
};
const native = isTauri();
if (native) document.documentElement.dataset.desktop = 'true';
const spring = { type: 'spring', stiffness: 465, damping: 32 } as const;

function App() {
  const [status, setStatus] = useState(initial);
  const [ready, setReady] = useState(!native);
  const [settingsOpen, openSettings] = useState(false);
  const [detailsOpen, openDetails] = useState(false);
  const [version, setVersion] = useState('');
  const [release, setRelease] = useState<UpdateInfo | null>(null);
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [updateError, setUpdateError] = useState(false);
  const overlayOpen = settingsOpen || detailsOpen;
  const [draft, setDraft] = useState(initial.settings);
  const [busy, setBusy] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [error, setError] = useState('');
  const warpMode = status.settings.mode === 'warp';
  const ru = status.settings.language === 'ru';
  const t = (en: string, russian: string) => ru ? russian : en;
  const notice = error || status.error;
  const noticeText = notice === 'WARP_INSTALL_REQUIRED'
    ? t('Install the official Cloudflare WARP client and complete its first launch.', 'Установите официальный клиент Cloudflare WARP и завершите его настройку при первом запуске.')
    : notice === 'WARP_NOT_CONNECTED'
      ? t('WARP has not connected yet. Check the connection in the Cloudflare app.', 'WARP пока не подключился. Проверьте подключение в приложении Cloudflare.')
      : notice;
  const warpLabel = status.warp === 'connected' ? t('Tunnel connected', 'Туннель подключён')
    : status.warp === 'connecting' ? t('Connecting…', 'Подключение…') : t('System-wide tunnel', 'Системный туннель');
  const active = status.dpi || status.dns;
  const settingsText = (en: string, russian: string) => draft.language === 'ru' ? russian : en;
  const routingChanged = draft.scope !== status.settings.scope || draft.strategy !== status.settings.strategy
    || draft.domains !== status.settings.domains || draft.exclusions !== status.settings.exclusions;
  const rescanDisabled = busy || !native || routingChanged || draft.strategy !== 'auto';

  useEffect(() => {
    document.documentElement.lang = status.settings.language;
  }, [status.settings.language]);

  useEffect(() => {
    if (!native) return;
    void getVersion().then(setVersion).catch(() => undefined);
    let mounted = true;
    const refresh = () => {
      invoke<Status>('status').then(value => {
        if (mounted) setStatus(value);
      }).catch(reason => {
        if (mounted) setError(String(reason));
      }).finally(() => {
        if (mounted) setReady(true);
      });
    };
    refresh();
    const timer = window.setInterval(refresh, 1500);
    return () => { mounted = false; clearInterval(timer); };
  }, []);

  useEffect(() => {
    if (!overlayOpen) return;
    const close = (event: KeyboardEvent) => {
      if (event.key === 'Escape') { openSettings(false); openDetails(false); }
    };
    window.addEventListener('keydown', close);
    return () => window.removeEventListener('keydown', close);
  }, [overlayOpen]);

  async function act(command: string, args?: Record<string, unknown>, preview?: Status) {
    setBusy(true);
    setScanning(native && status.settings.strategy === 'auto' &&
      (command === 'rescan' || (args?.feature === 'dpi' && args.enabled === true)));
    setError('');
    try {
      if (native) setStatus(await invoke<Status>(command, args));
      else if (preview) setStatus(preview);
      return true;
    } catch (reason) {
      setError(String(reason));
      return false;
    } finally {
      setBusy(false);
      setScanning(false);
    }
  }

  async function checkUpdates() {
    setCheckingUpdates(true);
    setUpdateError(false);
    setRelease(null);
    try {
      setRelease(await invoke<UpdateInfo>('check_updates'));
    } catch {
      setUpdateError(true);
    } finally {
      setCheckingUpdates(false);
    }
  }

  const unchecked = t('No recent check', 'Нет недавней проверки');
  const checkedAt = status.strategy_checked_at === null ? unchecked
    : new Date(status.strategy_checked_at * 1000).toLocaleString(ru ? 'ru-RU' : 'en', {
        dateStyle: 'medium', timeStyle: 'short',
      });

  function update<K extends keyof Settings>(key: K, value: Settings[K]) {
    setDraft(current => ({ ...current, [key]: value }));
  }

  return <MotionConfig reducedMotion="user">
    <main className="shell" data-active={active} data-scanning={scanning}>
      <header className="titlebar" inert={overlayOpen}>
        <div className="brand"><span className={active ? 'ring on' : 'ring'} />void<span className="brand-dot">.</span></div>
        {ready && <button className="icon-button" aria-label={t('Settings', 'Настройки')} title={t('Settings', 'Настройки')} onClick={() => { setDraft(status.settings); openSettings(true); }}><SlidersHorizontal size={16} /></button>}
      </header>

      {!ready ? <div className="loading"><span className="ring pulse" /> <strong>void.</strong><p>{t('Starting VOID…', 'Запускаем VOID…')}</p><div className="loading-track" /></div> : <>
        <section className="main-panel" aria-label="VOID" inert={overlayOpen}>
          <div className="hero">
            <div className="section-head">
              <span className="hero-symbol" aria-hidden="true"><Activity size={75} strokeWidth={0.8}/></span>
              <h1>{t('Connection', 'Подключение')}</h1>
              <p>{warpMode ? t('DPI bypass and WARP tunnel', 'Обход DPI и туннель WARP') : t('DPI bypass and encrypted DNS', 'Обход DPI и зашифрованный DNS')}</p>
            </div>
          </div>
          <div className="features">
            <Feature icon={<Globe2 size={19} strokeWidth={1.6} />} title={t("Bypass DPI", "Обход DPI")} sub="YouTube · Discord" checked={status.dpi} disabled={busy}
            onChange={() => void act('toggle', { feature: 'dpi', enabled: !status.dpi }, { ...status, dpi: !status.dpi })} />
          <Feature icon={<Cloud size={20} strokeWidth={1.6} />} title={warpMode ? "Cloudflare WARP" : "Cloudflare 1.1.1.1"} sub={warpMode ? warpLabel : t("Encrypted DNS over HTTPS", "Шифрование DNS через HTTPS")} checked={status.dns} disabled={busy}
            onChange={() => void act('toggle', { feature: 'dns', enabled: !status.dns }, { ...status, dns: !status.dns })} />
          </div>
          {status.dns_address && <p className="resolver-address"><span>{t("Local DNS", "Локальный DNS")}</span><code>{status.dns_address}</code></p>}
          {noticeText && <div className="notice" role="alert">{noticeText}</div>}
        </section>

        <footer inert={overlayOpen}>
          <button type="button" className="status" aria-label={t('Connection details', 'Подробности подключения')}
            aria-haspopup="dialog" onClick={() => openDetails(true)}>
          {scanning ? <Activity size={15} className="scan-icon" aria-hidden="true" /> : <span className={active ? 'indicator active' : 'indicator'} />}
          <span>{scanning ? t(`Testing profiles (${status.presets.length})…`, `Проверка профилей (${status.presets.length})…`) : busy ? t('Applying…', 'Применяем…') : active ? t('Active', 'Активно') : t('Ready', 'Готово')}</span>
          {status.latency !== null && !scanning && <span className="latency">{status.latency} {t("ms", "мс")}</span>}
          {status.preset && !scanning && <span className="preset">{status.preset}</span>}
          {!native && <span className="preview-label">{t('preview', 'предпросмотр')}</span>}
          <ChevronUp size={15} className="status-chevron" aria-hidden="true" />
          </button>
        </footer>
      </>}

      <AnimatePresence>
        {detailsOpen && <motion.section key="details" role="dialog" aria-modal="true" aria-labelledby="details-title" className="sheet"
          initial={{ y: '100%' }} animate={{ y: 0 }} exit={{ y: '100%' }} transition={spring}>
          <div className="sheet-header">
            <button autoFocus className="icon-button" aria-label={t('Back', 'Назад')} onClick={() => openDetails(false)}><ArrowLeft size={16} /></button>
            <h2 id="details-title">{t('Connection details', 'Подробности подключения')}</h2>
          </div>
          <div className="details-body">
            <dl className="details-list">
              <div><dt>{t('DPI strategy', 'Стратегия обхода')}</dt><dd>{status.preset ?? '—'}</dd></div>
              <div><dt>{t('YouTube and Discord', 'YouTube и Discord')}</dt><dd>{status.strategy_checked_at ? t('Passed last check', 'Последняя проверка успешна') : unchecked}</dd></div>
              <div><dt>{t('Strategy checked', 'Время проверки')}</dt><dd>{checkedAt}</dd></div>
              {warpMode
                ? <div><dt>Cloudflare WARP</dt><dd>{status.warp === 'off' ? t('Off', 'Выключен') : warpLabel}</dd></div>
                : <div><dt>{t('Local DNS', 'Локальный DNS')}</dt><dd>{status.dns_address ?? t('Off', 'Выключен')}</dd></div>}
            </dl>
            {noticeText && <div className="notice" role="alert">{noticeText}</div>}
          </div>
        </motion.section>}

        {settingsOpen && <motion.section key="settings" role="dialog" aria-modal="true" aria-labelledby="settings-title" className="sheet" lang={draft.language}
          initial={{ y: '100%' }} animate={{ y: 0 }} exit={{ y: '100%' }} transition={spring}>
          <div className="sheet-header">
            <button autoFocus className="icon-button" aria-label={settingsText('Back', 'Назад')} onClick={() => openSettings(false)}><ArrowLeft size={16} /></button>
            <h2 id="settings-title">{settingsText('Settings', 'Настройки')}</h2>
          </div>
          <form onSubmit={async event => { event.preventDefault(); if (await act('save_settings', { settings: draft }, { ...status, settings: draft })) openSettings(false); }}>
            <div className="form-scroll">
              <fieldset className="settings-group">
                <legend>{settingsText('Bypass DPI', 'Обход DPI')}</legend>
                <label>{settingsText('Sites and services', 'Сайты и сервисы')}
                  <select value={draft.scope} onChange={event => update('scope', event.target.value as Settings['scope'])}>
                    <option value="focused">YouTube, Discord</option>
                    <option value="broad">{settingsText('Extended site list', 'Расширенный список сайтов')}</option>
                  </select>
                </label>
                <div className="settings-columns">
                  <label>{settingsText('Extra domains', 'Дополнительные домены')}
                    <textarea value={draft.domains} onChange={event => update('domains', event.target.value)} placeholder="example.com" />
                  </label>
                  <label>{settingsText('Excluded domains', 'Исключённые домены')}
                    <textarea value={draft.exclusions} onChange={event => update('exclusions', event.target.value)} placeholder="example.org" />
                  </label>
                </div>
                <label>{settingsText('Strategy', 'Стратегия обхода')}
                  <select value={draft.strategy} onChange={event => update('strategy', event.target.value)}>
                    <option value="auto">{settingsText('Auto · fastest available', 'Авто · самая быстрая')}</option>
                    {status.presets.map(preset => <option key={preset} value={preset}>{preset}</option>)}
                  </select>
                </label>
                <button type="button" className="secondary-button" disabled={rescanDisabled} onClick={() => void act('rescan')}>
                  <RefreshCw size={13} className={scanning ? 'rotating' : undefined} />{settingsText('Test strategies again', 'Повторить проверку стратегий')}
                </button>
                {routingChanged && <p className="setting-hint">{settingsText('Save your routing changes before testing.', 'Сохраните изменения, чтобы проверить новые настройки.')}</p>}
              </fieldset>
              <fieldset className="settings-group">
                <legend>Cloudflare</legend>
                <label>{settingsText('Connection mode', 'Режим подключения')}
                  <select value={draft.mode} onChange={event => update('mode', event.target.value as Settings['mode'])}>
                    <option value="doh">{settingsText('DoH · encrypted DNS', 'DoH · шифрование DNS')}</option>
                    <option value="warp" disabled={!status.warp_supported}>{settingsText('WARP · system-wide tunnel', 'WARP · системный туннель')}</option>
                  </select>
                </label>
                {draft.mode === 'warp' && status.warp_supported && <>
                  <p className="setting-hint">{settingsText('Requires the official Cloudflare client. Enable WARP before testing DPI profiles together.', 'Нужен официальный клиент Cloudflare. Подключите WARP перед проверкой профилей, если используете их вместе.')}</p>
                  <button type="button" className="secondary-button" onClick={() => void act('open_warp_install')}>
                    {settingsText('Cloudflare setup guide', 'Инструкция по установке Cloudflare')} <ArrowRight size={13} />
                  </button>
                </>}
              </fieldset>
              <fieldset className="settings-group">
                <legend>{settingsText('Application', 'Приложение')}</legend>
                <label>{settingsText('Language', 'Язык интерфейса')}
                  <select value={draft.language} onChange={event => update('language', event.target.value as Settings['language'])}>
                    <option value="en" lang="en">English</option><option value="ru" lang="ru">Русский</option>
                  </select>
                </label>
                <label className="check"><input type="checkbox" checked={draft.autostart} onChange={event => update('autostart', event.target.checked)} />{settingsText('Launch at sign-in', 'Запускать при входе в систему')}</label>
                <label className="check"><input type="checkbox" checked={draft.updates} onChange={event => update('updates', event.target.checked)} />{settingsText('Update site lists in the background', 'Обновлять списки сайтов в фоне')}</label>
              </fieldset>
              <fieldset className="settings-group">
                <legend>{settingsText('Updates', 'Обновления')}</legend>
                {(release?.installed || version) && <p className="setting-hint">{settingsText('Installed version', 'Установленная версия')} · {release?.installed || version}</p>}
                <button type="button" className="secondary-button" disabled={!native || checkingUpdates} onClick={() => void checkUpdates()}>
                  <RefreshCw size={13} className={checkingUpdates ? 'rotating' : undefined} />
                  {checkingUpdates ? settingsText('Checking…', 'Проверяем…') : settingsText('Check for updates', 'Проверить обновления')}
                </button>
                {updateError && <p className="notice" role="alert">{settingsText('GitHub did not return release information.', 'Не удалось получить сведения о релизе с GitHub.')}</p>}
                {release && <div className="update-result" role="status">
                  <p>{release.available ? settingsText('Update available', 'Доступно обновление') : settingsText('No newer release', 'Новых релизов нет')} · {release.latest}</p>
                  {release.available && release.notes && <pre>{release.notes}</pre>}
                  <button type="button" className="secondary-button" onClick={() => void invoke('open_releases').catch(() => setUpdateError(true))}>
                    {settingsText('Open GitHub releases', 'Открыть релизы на GitHub')} <ArrowRight size={13} />
                  </button>
                </div>}
              </fieldset>
              {error && <div className="notice" role="alert">{error}</div>}
            </div>
            <div className="sheet-footer"><button className="save" disabled={busy} type="submit">{settingsText('Save changes', 'Сохранить изменения')}<ArrowRight size={14} /></button></div>
          </form>
        </motion.section>}
      </AnimatePresence>
    </main>
  </MotionConfig>;
}

function Feature({ icon, title, sub, checked, disabled, onChange }: { icon: React.ReactNode; title: string; sub: string; checked: boolean; disabled: boolean; onChange: () => void }) {
  return <button className="feature" type="button" role="switch" aria-label={title} aria-checked={checked} disabled={disabled} onClick={onChange}>
    <span className="feature-icon">{icon}</span>
    <span className="feature-text"><strong>{title}</strong><small>{sub}</small></span>
    <span className="switch"><motion.span layout transition={spring} /></span>
  </button>;
}

createRoot(document.getElementById('root')!).render(<App />);
