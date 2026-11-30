import React, { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { AnimatePresence, motion, MotionConfig } from 'framer-motion';
import { ArrowLeft, ArrowRight, Cloud, Globe2, Minus, RefreshCw, SlidersHorizontal, X } from 'lucide-react';
import '@fontsource-variable/geist';
import '@fontsource-variable/geist-mono';
import './style.css';

type Settings = { scope: 'focused' | 'broad'; domains: string; exclusions: string; strategy: string; mode: 'doh' | 'warp'; autostart: boolean; updates: boolean; language: 'en' | 'ru' };
type Status = { dpi: boolean; dns: boolean; dns_address: string | null; latency: number | null; preset: string | null; settings: Settings; error: string | null };
const initial: Status = {
  dpi: false, dns: false, dns_address: null, latency: null, preset: null, error: null,
  settings: { scope: 'focused', domains: '', exclusions: '', strategy: 'auto', mode: 'doh', autostart: false, updates: true, language: 'en' },
};
const native = isTauri();
if (native) document.documentElement.dataset.desktop = 'true';
const spring = { type: 'spring', stiffness: 465, damping: 32 } as const;

function App() {
  const [status, setStatus] = useState(initial);
  const [ready, setReady] = useState(!native);
  const [settingsOpen, openSettings] = useState(false);
  const [draft, setDraft] = useState(initial.settings);
  const [busy, setBusy] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [error, setError] = useState('');
  const ru = status.settings.language === 'ru';
  const t = (en: string, russian: string) => ru ? russian : en;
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
    if (!settingsOpen) return;
    const close = (event: KeyboardEvent) => {
      if (event.key === 'Escape') openSettings(false);
    };
    window.addEventListener('keydown', close);
    return () => window.removeEventListener('keydown', close);
  }, [settingsOpen]);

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

  const windowAction = (action: 'minimize' | 'close') => {
    if (native) void getCurrentWindow()[action]().catch(reason => setError(String(reason)));
  };

  function update<K extends keyof Settings>(key: K, value: Settings[K]) {
    setDraft(current => ({ ...current, [key]: value }));
  }

  return <MotionConfig reducedMotion="user">
    <main className="shell" data-active={active} data-scanning={scanning}>
      <header className="titlebar" data-tauri-drag-region>
        <div className="brand" data-tauri-drag-region><span className={active ? 'ring on' : 'ring'} />void<span className="brand-dot">.</span></div>
        <div className="window-actions">
          <button title={t('Minimize', 'Свернуть')} aria-label={t('Minimize', 'Свернуть')} disabled={!native} onClick={() => windowAction('minimize')}><Minus size={14} /></button>
          <button title={t('Close to tray', 'Свернуть в трей')} aria-label={t('Close to tray', 'Свернуть в трей')} disabled={!native} onClick={() => windowAction('close')}><X size={14} /></button>
        </div>
      </header>

      {!ready ? <div className="loading"><span className="ring pulse" /> <strong>void.</strong><p>{t('Starting VOID…', 'Запускаем VOID…')}</p><div className="loading-track" /></div> : <>
        <section className="main-panel" aria-label="VOID" inert={settingsOpen}>
          <div className="hero">
            <div className="signal" aria-hidden="true">
              <span className="signal-grid" />
              <span className="signal-disk" />
              <span className="signal-orbit" />
              <span className="signal-dot" />
            </div>
            <div className="section-head">
              <h1>{t('Connection', 'Подключение')}</h1>
              <button className="icon-button" aria-label={t('Settings', 'Настройки')} title={t('Settings', 'Настройки')} onClick={() => { setDraft(status.settings); openSettings(true); }}><SlidersHorizontal size={16} /></button>
            </div>
          </div>
          <Feature icon={<Globe2 size={19} strokeWidth={1.6} />} title={t("Bypass DPI", "Обход DPI")} sub="YouTube · Discord · Telegram Web" checked={status.dpi} disabled={busy}
            onChange={() => void act('toggle', { feature: 'dpi', enabled: !status.dpi }, { ...status, dpi: !status.dpi })} />
          <Feature icon={<Cloud size={20} strokeWidth={1.6} />} title="Cloudflare 1.1.1.1" sub={t("Encrypted DNS over HTTPS", "Шифрование DNS через HTTPS")} checked={status.dns} disabled={busy}
            onChange={() => void act('toggle', { feature: 'dns', enabled: !status.dns }, { ...status, dns: !status.dns })} />
          {status.dns_address && <p className="resolver-address"><span>{t("Local DNS", "Локальный DNS")}</span><code>{status.dns_address}</code></p>}
          {(error || status.error) && <div className="notice" role="alert">{error || status.error}</div>}
        </section>

        <footer className="status" role="status" inert={settingsOpen}>
          <span className={active ? 'indicator active' : 'indicator'} />
          <span>{scanning ? t('Comparing strategies…', 'Сравниваем стратегии…') : busy ? t('Applying…', 'Применяем…') : active ? t('Active', 'Активно') : t('Ready', 'Готово')}</span>
          {status.latency !== null && !scanning && <span className="latency">{status.latency} {t("ms", "мс")}</span>}
          {status.preset && !scanning && <span className="preset">{status.preset}</span>}
          {!native && <span className="preview-label">{t('preview', 'предпросмотр')}</span>}
        </footer>
      </>}

      <AnimatePresence>
        {settingsOpen && <motion.section role="dialog" aria-modal="true" aria-labelledby="settings-title" className="sheet" lang={draft.language}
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
                    <option value="focused">YouTube, Discord, Telegram Web</option>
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
                    <option value="v4-general">v4-general</option><option value="v4-split">v4-split</option>
                  </select>
                </label>
                <button type="button" className="secondary-button" disabled={rescanDisabled} onClick={() => void act('rescan')}>
                  <RefreshCw size={13} className={scanning ? 'rotating' : undefined} />{settingsText('Test strategies again', 'Повторить проверку стратегий')}
                </button>
                {routingChanged && <p className="setting-hint">{settingsText('Save your routing changes before testing.', 'Сохраните изменения, чтобы проверить новые настройки.')}</p>}
              </fieldset>
              <fieldset className="settings-group">
                <legend>Cloudflare DNS</legend>
                <label>{settingsText('Connection mode', 'Режим подключения')}
                  <select value={draft.mode} onChange={event => update('mode', event.target.value as Settings['mode'])}>
                    <option value="doh">{settingsText('DoH · encrypted DNS', 'DoH · шифрование DNS')}</option>
                    <option value="warp" disabled>{settingsText('WARP · unavailable in this build', 'WARP · недоступен в этой версии')}</option>
                  </select>
                </label>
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
