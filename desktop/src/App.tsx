import React, { useCallback, useEffect, useRef, useState } from 'react';
import { isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import {
  Activity, ArrowLeft, Bookmark, Cpu, HardDrive, History, LayoutDashboard, ListTree, Moon,
  RefreshCw, Settings, Sun, Terminal, Zap,
} from 'lucide-react';
import { api } from './api';
import { fmtTime, fmtWatts, t } from './i18n';
import { usePolling } from './usePolling';
import type { Episode, Lang, LiveSnapshot, MemoryGrowthEntry, NavTab, ThemeMode, TimelineBundle } from './types';
import { HardwareView } from './views/HardwareView';
import { MemoryView } from './views/MemoryView';
import { OverviewView } from './views/OverviewView';
import { EnergyView } from './views/EnergyView';
import { DeveloperView } from './views/DeveloperView';
import { ProcessesView } from './views/ProcessesView';
import { SettingsView } from './views/SettingsView';
import { StorageNetView } from './views/StorageNetView';
import { TimelineView } from './views/TimelineView';
import { EventsView } from './views/EventsView';
import { ProfilesView } from './views/ProfilesView';

const tabs = [
  ['overview', LayoutDashboard, 'Overview', '总览'],
  ['timeline', Activity, 'Timeline', '时间线'],
  ['events', History, 'Events & replay', '事件与回放'],
  ['hardware', Cpu, 'Hardware', '硬件'],
  ['power', Zap, 'Energy', '能耗账单'],
  ['processes', ListTree, 'Applications', '应用'],
  ['storage', HardDrive, 'Storage & network', '存储与网络'],
  ['developer', Terminal, 'Developer', '开发环境'],
  ['settings', Settings, 'Settings', '设置'],
] as const;

type AppMode = 'live' | 'app' | 'memory';

export const App: React.FC = () => {
  const [tab, setTab] = useState<NavTab>('overview');
  const [mode, setMode] = useState<AppMode>('app');
  const [projects, setProjects] = useState(false);
  const [hours, setHours] = useState(1);
  const [brush, setBrush] = useState<[number, number] | null>(null);
  const [returnTab, setReturnTab] = useState<'timeline' | 'overview' | null>(null);
  const [lang, setLang] = useState<Lang>(() => localStorage.getItem('osko.lang') === 'en' ? 'en' : 'zh');
  const [theme, setTheme] = useState<ThemeMode>(() => localStorage.getItem('osko.theme') === 'dark' ? 'dark' : 'light');
  const [snapshot, setSnapshot] = useState<LiveSnapshot | null>(null);
  const [refreshTick, setRefreshTick] = useState(0);
  const [timeline, setTimeline] = useState<TimelineBundle | null>(null);
  const [growth, setGrowth] = useState<MemoryGrowthEntry[]>([]);
  const [episodes, setEpisodes] = useState<Episode[] | null>(null);
  const [error, setError] = useState('');
  const [historyError, setHistoryError] = useState('');
  const [markError, setMarkError] = useState('');
  const [target, setTarget] = useState<number | null>(null);
  const [note, setNote] = useState('');
  const [saving, setSaving] = useState(false);
  const dialog = useRef<HTMLDialogElement>(null);
  const stage = useRef<HTMLElement>(null);
  const connected = !!snapshot && !error;
  const isHistory = ['events', 'timeline', 'power', 'settings', 'processes', 'developer'].includes(tab);
  const text = (en: string, zh: string) => t(lang, en, zh);

  useEffect(() => {
    localStorage.setItem('osko.lang', lang);
    document.documentElement.lang = lang === 'zh' ? 'zh-CN' : 'en';
  }, [lang]);
  useEffect(() => {
    localStorage.setItem('osko.theme', theme);
    document.documentElement.classList.toggle('dark', theme === 'dark');
    const ground = getComputedStyle(document.documentElement).getPropertyValue('--ground').trim();
    document.querySelector('meta[name="theme-color"]')?.setAttribute('content', ground);
  }, [theme]);
  useEffect(() => { stage.current?.scrollTo(0, 0); }, [tab, mode, projects]);

  const navigate = (next: NavTab) => {
    setTarget(null);
    setReturnTab(null);
    if (next === 'developer') setProjects(false);
    if (next === 'memory' || next === 'processes') {
      setMode(next === 'memory' ? 'memory' : 'live');
      setTab('processes');
    } else {
      setTab(next);
    }
  };
  const replay = useCallback((ts: number, from?: 'overview' | 'timeline') => {
    setReturnTab(from ?? null);
    setTarget(ts);
    setTab('events');
    setRefreshTick((n) => n + 1);
    stage.current?.scrollTo(0, 0);
  }, []);
  const changeTarget = (ts: number | null) => {
    if (ts == null && returnTab) navigate(returnTab);
    else setTarget(ts);
  };
  useEffect(() => {
    if (!isTauri()) return;
    const subscription = listen<{ Ok: number } | { Err: string }>('osko-bookmark', ({ payload }) => {
      if ('Ok' in payload) { setMarkError(''); replay(payload.Ok); }
      else setMarkError(payload.Err);
    });
    return () => { void subscription.then((off) => off()); };
  }, [replay]);

  const liveRequest = useRef(0);
  const pollLive = useCallback(async () => {
    const seq = ++liveRequest.current;
    try {
      const next = await api.getLiveSnapshot();
      if (seq !== liveRequest.current) return;
      setSnapshot(next);
      setError(Date.now() / 1000 - next.host.ts > 15 ? text('Stale sample', '采样已停滞') : '');
    } catch (e) {
      if (seq === liveRequest.current) setError(String(e));
    }
  }, [lang, refreshTick]);
  usePolling(pollLive, 2000, true, 15000);
  const historyRequest = useRef(0);
  const pollOverview = useCallback(async () => {
    const seq = ++historyRequest.current;
    const [bundle, recent, memory] = await Promise.allSettled([
      api.getTimeline(0.25, 180), api.getEpisodes(1), api.getMemoryGrowth(1, 10),
    ]);
    if (seq !== historyRequest.current) return;
    setTimeline(bundle.status === 'fulfilled' ? bundle.value : null);
    setEpisodes(recent.status === 'fulfilled' ? recent.value : null);
    setGrowth(memory.status === 'fulfilled' ? memory.value : []);
    const failure = [bundle, recent, memory].find((r) => r.status === 'rejected');
    setHistoryError(failure?.status === 'rejected' ? String(failure.reason) : '');
  }, [refreshTick]);
  usePolling(pollOverview, 15000, tab === 'overview' && connected, 60000);

  const save = async (e: React.FormEvent) => {
    e.preventDefault();
    if (saving) return;
    setSaving(true);
    try {
      const ts = await api.markRecent(note);
      dialog.current?.close();
      setNote('');
      setMarkError('');
      replay(ts);
    } catch (e) { setMarkError(String(e)); }
    finally { setSaving(false); }
  };

  return (
    <div className="h-full flex overflow-hidden">
      <aside className="workspace-rail shrink-0 flex flex-col hairline-r bg-[var(--surface)]">
        <div className="h-14 px-5 flex items-center gap-2 hairline-b">
          <span className="w-2.5 h-2.5 rounded-full bg-[var(--vermilion)]" />
          <span className="font-bold text-base tracking-tight">OSKO</span>
          <span className="hint ml-auto font-mono-num" title={text('Collector version', '采集器版本')}>{snapshot ? `v${snapshot.daemon.version}` : 'WIN'}</span>
        </div>
        <nav className="flex-1 px-2.5 py-4 overflow-y-auto" aria-label={text('Workspace', '工作台')}>
          {tabs.map(([id, Icon, en, zh]) => (
            <button key={id} className="workspace-link" aria-current={tab === id ? 'page' : undefined} onClick={() => {
              setReturnTab(null);
              setTarget(null);
              setTab(id);
            }}>
              <Icon size={16} strokeWidth={1.7} aria-hidden />{text(en, zh)}
            </button>
          ))}
        </nav>
        <div className="p-4 hairline-t hint font-mono-num">
          <div className="flex justify-between"><span>oskod</span><span style={{ color: connected ? 'var(--teal)' : 'var(--vermilion)' }}>{connected && snapshot ? `#${snapshot.daemon.pid}` : 'offline'}</span></div>
          <div className="flex justify-between mt-1"><span>{text('Last write', '最近落库')}</span><span>{snapshot?.daemon.last_persisted_ts ? fmtTime(snapshot.daemon.last_persisted_ts) : '—'}</span></div>
        </div>
      </aside>
      <div className="flex-1 flex flex-col min-w-0">
        <header className="h-14 px-5 shrink-0 flex items-center justify-between gap-3 hairline-b bg-[var(--surface-elevated)]">
          <div className="flex items-center gap-4 text-xs font-mono-num whitespace-nowrap">
            {connected && snapshot ? <>
              <span className="inline-flex items-center gap-2 text-[var(--ink-secondary)]"><span className="status-lamp bg-[var(--teal)]" />{text('Live', '实时')} {fmtTime(snapshot.host.ts)}</span>
              {tab !== 'overview' && <>
                <span>CPU <strong>{snapshot.host.cpu_total.toFixed(1)}%</strong></span>
                <span>GPU <strong>{snapshot.host.gpu_pct == null ? '—' : `${snapshot.host.gpu_pct.toFixed(0)}%`}</strong></span>
                <strong>{fmtWatts(snapshot.host.power_watts)}</strong>
              </>}
              {tab === 'overview' && <span className="hint">{text('Sampling every', '采样间隔')} {snapshot.daemon.sample_interval_secs}s</span>}
            </> : <span className="hint">{error ? text('Offline · local history', '离线 · 本地历史') : text('Connecting…', '正在连接…')}</span>}
          </div>
          <div className="flex gap-1.5">
            <button className="action primary" disabled={!connected} onClick={() => { setMarkError(''); dialog.current?.showModal(); }}><Bookmark size={14} />{text('Record last 5 min', '记录刚才')}</button>
            <button className="action" aria-label={text('Refresh', '刷新')} onClick={() => setRefreshTick((n) => n + 1)}><RefreshCw size={14} /></button>
            <button className="action" onClick={() => setLang(lang === 'zh' ? 'en' : 'zh')}>{lang === 'zh' ? 'EN' : '中文'}</button>
            <button className="action" aria-label={text('Change theme', '切换主题')} onClick={() => setTheme(theme === 'light' ? 'dark' : 'light')}>{theme === 'light' ? <Moon size={14} /> : <Sun size={14} />}</button>
          </div>
        </header>
        <main ref={stage} className="flex-1 overflow-y-auto p-5" aria-label={tabs.find(([id]) => id === tab)?.[lang === 'zh' ? 3 : 2]}>
          <div className="max-w-6xl mx-auto space-y-4">
            {error && <div role="status" className="panel p-3 text-xs text-[var(--vermilion)] break-words">
              <button className="float-right underline" onClick={() => setTab('settings')}>{text('Settings', '设置')}</button>
              {text('Live data unavailable. Saved records remain accessible.', '实时采样不可用，仍可查看本地历史。')} {snapshot && fmtTime(snapshot.host.ts, true)}
              {!isHistory && <p className="hint mt-2 select-text">{error}</p>}
            </div>}
            {markError && !dialog.current?.open && <p role="alert" className="hint">{markError}</p>}
            {!snapshot && !error && <p className="hint" role="status">{text('Connecting to the local collector…', '正在连接本地采集器…')}</p>}
            {tab === 'overview' && error && <div className="flex gap-2">
              <button className="action" onClick={() => navigate('events')}>{text('Browse history', '查看历史现场')}</button>
              <button className="action" onClick={() => navigate('power')}>{text('Energy ledger', '能耗账单')}</button>
            </div>}
            {tab === 'overview' && connected && snapshot && <>
              {historyError && <p role="alert" className="hint">{text('History unavailable', '历史读取失败')} · {historyError}</p>}
              <OverviewView lang={lang} snapshot={snapshot} timeline15m={timeline} growth1h={growth} episodes={episodes} onNavigate={navigate} refreshTick={refreshTick} onReplay={(ts) => replay(ts, 'overview')} />
            </>}
            {tab === 'timeline' && <TimelineView lang={lang} refreshTick={refreshTick} onReplay={(ts) => replay(ts, 'timeline')}
              initialHours={hours} onHoursChange={setHours} initialBrush={brush} onBrush={setBrush} />}
            {tab === 'events' && <>
              {returnTab && target != null && <button className="text-action" onClick={() => changeTarget(null)}>
                <ArrowLeft size={14} />{returnTab === 'timeline' ? text('Back to timeline', '返回时间线') : text('Back to overview', '返回总览')}
              </button>}
              <EventsView lang={lang} target={target} onTarget={changeTarget} refreshTick={refreshTick} />
            </>}
            {tab === 'hardware' && connected && snapshot && <HardwareView lang={lang} snapshot={snapshot} />}
            {tab === 'storage' && connected && snapshot && <StorageNetView lang={lang} snapshot={snapshot} />}
            {tab === 'power' && <EnergyView lang={lang} snapshot={connected ? snapshot : null} refreshTick={refreshTick} />}
            {tab === 'processes' && <>
              <div className="flex gap-1.5">{([['app', 'Profiles', '应用画像'], ['live', 'Live processes', '实时进程'], ['memory', 'Memory growth', '内存变化']] as const).map(([id, en, zh]) => (
                <button className="action" key={id} aria-pressed={mode === id} onClick={() => setMode(id)}>{text(en, zh)}</button>
              ))}</div>
              {mode === 'app' && <ProfilesView kind="app" lang={lang} refreshTick={refreshTick} />}
              {mode === 'live' && connected && snapshot && <ProcessesView lang={lang} snapshot={snapshot} connected={connected} onRefresh={pollLive} />}
              {mode === 'memory' && connected && snapshot && <MemoryView lang={lang} snapshot={snapshot} refreshTick={refreshTick} />}
            </>}
            {tab === 'developer' && <>
              <div className="flex gap-1.5">
                <button className="action" aria-pressed={!projects} onClick={() => setProjects(false)}>{text('Services & ports', '服务与端口')}</button>
                <button className="action" aria-pressed={projects} onClick={() => setProjects(true)}>{text('Projects', '项目画像')}</button>
              </div>
              {projects ? <ProfilesView kind="project" lang={lang} refreshTick={refreshTick} /> : connected && snapshot && <DeveloperView lang={lang} snapshot={snapshot} connected={connected} onRefresh={pollLive} />}
            </>}
            {tab === 'settings' && <SettingsView lang={lang} theme={theme} snapshot={connected ? snapshot : null} onLangChange={setLang} onThemeChange={setTheme} onRefresh={pollLive} />}
          </div>
        </main>
      </div>
      <dialog ref={dialog} className="panel m-auto w-[430px] text-[var(--ink)] backdrop:bg-black/30" aria-labelledby="record-title">
        <form onSubmit={save} className="p-5 space-y-4">
          <h2 className="font-semibold" id="record-title">{text('Record the last five minutes', '保留最近 5 分钟的现场')}</h2>
          <p className="hint">{text('Save available high-resolution samples and top apps locally, even after short-term history expires.', '保存已有的高频样本和主要应用。即使短期历史过期，也能从事件中回放。')}</p>
          <input className="field w-full" maxLength={200} autoFocus aria-label={text('Note', '备注')} placeholder={text('Optional note', '可选备注，例如：导出视频时出现卡顿')} value={note} onChange={(e) => setNote(e.target.value)} />
          {markError && <p role="alert" className="hint text-[var(--vermilion)]">{markError}</p>}
          <div className="flex justify-end gap-2">
            <button type="button" className="action" onClick={() => dialog.current?.close()}>{text('Cancel', '取消')}</button>
            <button className="action primary" disabled={saving}>{text('Save and replay', '保存并回放')}</button>
          </div>
        </form>
      </dialog>
    </div>
  );
};
