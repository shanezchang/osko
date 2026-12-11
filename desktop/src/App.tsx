import React, { useCallback, useEffect, useState } from 'react';
import {
  Activity,
  Cpu,
  HardDrive,
  LayoutDashboard,
  ListTree,
  MemoryStick,
  Moon,
  RefreshCw,
  Settings,
  Sun,
  Zap,
} from 'lucide-react';
import { api } from './api';
import { fmtTemp, fmtWatts, t } from './i18n';
import type {
  Lang,
  LiveSnapshot,
  MemoryGrowthEntry,
  NavTab,
  ThemeMode,
  TimelineBundle,
} from './types';
import { HardwareView } from './views/HardwareView';
import { MemoryView } from './views/MemoryView';
import { OverviewView } from './views/OverviewView';
import { PowerPortsView } from './views/PowerPortsView';
import { ProcessesView } from './views/ProcessesView';
import { SettingsView } from './views/SettingsView';
import { StorageNetView } from './views/StorageNetView';
import { TimelineView } from './views/TimelineView';

export const App: React.FC = () => {
  const [tab, setTab] = useState<NavTab>('overview');
  const [lang, setLang] = useState<Lang>(() =>
    localStorage.getItem('osko.lang') === 'en' ? 'en' : 'zh'
  );
  const [theme, setTheme] = useState<ThemeMode>(() =>
    localStorage.getItem('osko.theme') === 'dark' ? 'dark' : 'light'
  );
  const [snapshot, setSnapshot] = useState<LiveSnapshot | null>(null);
  const [connected, setConnected] = useState<boolean>(false);
  const [lastUpdatedTs, setLastUpdatedTs] = useState<number | null>(null);
  const [refreshTick, setRefreshTick] = useState<number>(0);
  const [timeline15m, setTimeline15m] = useState<TimelineBundle | null>(null);
  const [timeline24h, setTimeline24h] = useState<TimelineBundle | null>(null);
  const [growth1h, setGrowth1h] = useState<MemoryGrowthEntry[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    localStorage.setItem('osko.lang', lang);
  }, [lang]);

  useEffect(() => {
    localStorage.setItem('osko.theme', theme);
    document.documentElement.classList.toggle('dark', theme === 'dark');
  }, [theme]);

  const pollLive = useCallback(async () => {
    try {
      const snap = await api.getLiveSnapshot();
      setSnapshot(snap);
      setConnected(true);
      setLastUpdatedTs(snap.host.ts);
      setError(null);
    } catch (e) {
      setConnected(false);
      setError(String(e));
    }
  }, []);

  const pollHistory = useCallback(async () => {
    try {
      const [t15, t24, g1] = await Promise.all([
        api.getTimeline(0.25, 120),
        api.getTimeline(24, 180),
        api.getMemoryGrowth(1, 10),
      ]);
      setTimeline15m(t15);
      setTimeline24h(t24);
      setGrowth1h(g1);
    } catch {
      // history DB may still be warming up
    }
  }, []);

  useEffect(() => {
    pollLive();
    pollHistory();
    const liveTimer = setInterval(pollLive, 2000);
    const histTimer = setInterval(pollHistory, 10000);
    return () => {
      clearInterval(liveTimer);
      clearInterval(histTimer);
    };
  }, [pollLive, pollHistory]);

  const navItems: { id: NavTab; icon: React.ReactNode; label: string }[] = [
    { id: 'overview', icon: <LayoutDashboard className="w-4 h-4" />, label: t(lang, 'Overview', '总览') },
    { id: 'timeline', icon: <Activity className="w-4 h-4" />, label: t(lang, 'Timeline', '历史曲线') },
    { id: 'hardware', icon: <Cpu className="w-4 h-4" />, label: t(lang, 'Hardware', '硬件监测') },
    { id: 'memory', icon: <MemoryStick className="w-4 h-4" />, label: t(lang, 'Memory', '内存泄漏') },
    { id: 'storage', icon: <HardDrive className="w-4 h-4" />, label: t(lang, 'Storage & Net', '磁盘与网络') },
    { id: 'power', icon: <Zap className="w-4 h-4" />, label: t(lang, 'Power & Ports', '功耗与端口') },
    { id: 'processes', icon: <ListTree className="w-4 h-4" />, label: t(lang, 'Processes', '进程分组') },
    { id: 'settings', icon: <Settings className="w-4 h-4" />, label: t(lang, 'Settings', '设置') },
  ];

  return (
    <div className="h-full flex overflow-hidden">
      {/* Left Precision Sidebar */}
      <aside className="w-52 shrink-0 flex flex-col hairline-r" style={{ backgroundColor: 'var(--surface)' }}>
        <div className="h-12 px-4 flex items-center gap-2.5 hairline-b">
          <span className="w-2.5 h-2.5 rounded-full" style={{ backgroundColor: 'var(--vermilion)' }} />
          <span className="font-bold tracking-tight text-sm">OSKO</span>
          <span className="text-[10px] font-mono-num ml-auto px-1.5 py-0.5 rounded" style={{ backgroundColor: 'var(--ground)', color: 'var(--ink-muted)' }}>
            WIN
          </span>
        </div>

        <nav className="flex-1 p-2 space-y-0.5 overflow-y-auto">
          {navItems.map((item) => {
            const active = tab === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setTab(item.id)}
                className="w-full flex items-center gap-2.5 px-3 py-2 rounded-md text-xs font-medium cursor-pointer transition-colors"
                style={{
                  backgroundColor: active ? 'var(--surface-elevated)' : 'transparent',
                  color: active ? 'var(--ink)' : 'var(--ink-secondary)',
                  border: active ? '1px solid var(--rule)' : '1px solid transparent',
                }}
              >
                <span style={{ color: active ? 'var(--vermilion)' : 'var(--ink-muted)' }}>{item.icon}</span>
                <span>{item.label}</span>
              </button>
            );
          })}
        </nav>

        <div className="p-3 hairline-t text-[11px] font-mono-num space-y-1" style={{ color: 'var(--ink-muted)' }}>
          <div className="flex items-center justify-between">
            <span>oskod</span>
            <span style={{ color: connected && snapshot ? 'var(--teal)' : 'var(--vermilion)' }}>
              {connected && snapshot ? `● #${snapshot.daemon.pid}` : '○ offline'}
            </span>
          </div>
          {snapshot && (
            <div className="flex items-center justify-between">
              <span>{t(lang, 'Core Power', '核心功耗')}</span>
              <span>{fmtWatts(snapshot.host.power_watts)}</span>
            </div>
          )}
        </div>
      </aside>

      {/* Main Content Area */}
      <div className="flex-1 flex flex-col min-w-0 overflow-hidden">
        {/* Top Live Vitals HUD Bar */}
        <header className="h-12 px-5 shrink-0 flex items-center justify-between gap-3 hairline-b" style={{ backgroundColor: 'var(--surface-elevated)' }}>
          <div className="flex items-center gap-4 text-xs font-mono-num overflow-x-auto">
            {snapshot ? (
              <>
                <span>
                  CPU <strong>{snapshot.host.cpu_total.toFixed(1)}%</strong>
                </span>
                <span>
                  GPU <strong>{snapshot.host.gpu_pct != null ? `${snapshot.host.gpu_pct.toFixed(0)}%` : '—'}</strong> ({fmtTemp(snapshot.host.gpu_temp_c)})
                </span>
                <span style={{ color: 'var(--vermilion)' }}>
                  ⚡ <strong>{fmtWatts(snapshot.host.power_watts)}</strong>
                </span>
                {snapshot.host.cpu_energy_wh != null && (
                  <span style={{ color: 'var(--ink-muted)' }}>
                    {snapshot.host.cpu_energy_wh.toFixed(1)} Wh
                  </span>
                )}
              </>
            ) : (
              <span style={{ color: 'var(--ink-muted)' }}>
                {t(lang, 'Connecting to oskod…', '正在连接后台采集服务 oskod…')}
              </span>
            )}
          </div>

          <div className="flex items-center gap-1.5 shrink-0">
            <button
              type="button"
              onClick={() => {
                pollLive();
                pollHistory();
                setRefreshTick((n) => n + 1);
              }}
              className="p-1.5 rounded cursor-pointer hover:opacity-75"
              style={{ border: '1px solid var(--rule)' }}
              title={t(lang, 'Refresh Now', '立即刷新')}
            >
              <RefreshCw className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={() => setLang(lang === 'zh' ? 'en' : 'zh')}
              className="px-2 py-1 rounded text-xs font-mono-num cursor-pointer"
              style={{ border: '1px solid var(--rule)' }}
            >
              {lang === 'zh' ? 'EN' : '中文'}
            </button>
            <button
              type="button"
              onClick={() => setTheme(theme === 'light' ? 'dark' : 'light')}
              className="p-1.5 rounded cursor-pointer hover:opacity-75"
              style={{ border: '1px solid var(--rule)' }}
            >
              {theme === 'light' ? <Moon className="w-3.5 h-3.5" /> : <Sun className="w-3.5 h-3.5" />}
            </button>
          </div>
        </header>

        {/* Scrollable Module Stage */}
        <main className="flex-1 overflow-y-auto p-5">
          {error && !snapshot && tab !== 'settings' ? (
            <div className="panel p-6 max-w-xl mx-auto mt-10 space-y-3">
              <div className="text-sm font-semibold" style={{ color: 'var(--vermilion)' }}>
                {t(lang, 'Background Daemon Not Reachable', '无法连接后台采集服务 oskod')}
              </div>
              <div className="text-xs font-mono-num break-all" style={{ color: 'var(--ink-muted)' }}>
                {error}
              </div>
              <button
                type="button"
                onClick={() => setTab('settings')}
                className="px-3 py-1.5 rounded text-xs font-medium cursor-pointer"
                style={{ backgroundColor: 'var(--ink)', color: 'var(--ground)' }}
              >
                {t(lang, 'Open Daemon Settings', '前往设置启动服务')}
              </button>
            </div>
          ) : (
            <div className="max-w-6xl mx-auto">
              {!connected && snapshot && (
                <div
                  className="mb-3 px-4 py-2.5 rounded-lg text-xs flex items-center justify-between gap-3"
                  style={{
                    backgroundColor: 'var(--vermilion-soft)',
                    color: 'var(--vermilion)',
                    border: '1px solid var(--vermilion)',
                  }}
                >
                  <span>
                    {t(
                      lang,
                      `Daemon disconnected — showing stale snapshot (${lastUpdatedTs ? new Date(lastUpdatedTs * 1000).toLocaleTimeString() : '—'}). Process actions disabled.`,
                      `后台服务已断开 — 当前展示旧快照（${lastUpdatedTs ? new Date(lastUpdatedTs * 1000).toLocaleTimeString() : '—'}），进程操作已禁用。`
                    )}
                  </span>
                  <button
                    type="button"
                    onClick={() => setTab('settings')}
                    className="underline font-medium shrink-0 cursor-pointer"
                  >
                    {t(lang, 'Settings', '前往设置')}
                  </button>
                </div>
              )}
              {tab === 'overview' && snapshot && (
                <OverviewView
                  lang={lang}
                  snapshot={snapshot}
                  timeline15m={timeline15m}
                  growth1h={growth1h}
                  onNavigate={setTab}
                />
              )}
              {tab === 'timeline' && <TimelineView lang={lang} />}
              {tab === 'hardware' && snapshot && <HardwareView lang={lang} snapshot={snapshot} />}
              {tab === 'memory' && snapshot && (
                <MemoryView lang={lang} snapshot={snapshot} refreshTick={refreshTick} />
              )}
              {tab === 'storage' && snapshot && <StorageNetView lang={lang} snapshot={snapshot} />}
              {tab === 'power' && snapshot && (
                <PowerPortsView
                  lang={lang}
                  snapshot={snapshot}
                  connected={connected}
                  timeline24h={timeline24h}
                  onRefresh={pollLive}
                />
              )}
              {tab === 'processes' && snapshot && (
                <ProcessesView
                  lang={lang}
                  snapshot={snapshot}
                  connected={connected}
                  onRefresh={pollLive}
                />
              )}
              {tab === 'settings' && (
                <SettingsView
                  lang={lang}
                  theme={theme}
                  snapshot={connected ? snapshot : null}
                  onLangChange={setLang}
                  onThemeChange={setTheme}
                  onRefresh={pollLive}
                />
              )}
            </div>
          )}
        </main>
      </div>
    </div>
  );
};
