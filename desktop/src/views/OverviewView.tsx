import React from 'react';
import { Activity, AlertTriangle, Cpu, HardDrive, MemoryStick, Zap } from 'lucide-react';
import { SparkChart } from '../components/SparkChart';
import { fmtBytes, fmtDeltaBytes, fmtRate, fmtTemp, fmtTime, fmtWatts, t } from '../i18n';
import type {
  Lang,
  LiveSnapshot,
  MemoryGrowthEntry,
  NavTab,
  TimelineBundle,
} from '../types';

interface Props {
  lang: Lang;
  snapshot: LiveSnapshot;
  timeline15m: TimelineBundle | null;
  growth1h: MemoryGrowthEntry[];
  onNavigate: (tab: NavTab) => void;
}

export const OverviewView: React.FC<Props> = ({
  lang,
  snapshot,
  timeline15m,
  growth1h,
  onNavigate,
}) => {
  const { host, hardware, groups, dev_services, recent_incidents } = snapshot;
  const memPct = host.mem_physical > 0 ? (host.mem_used / host.mem_physical) * 100 : 0;
  const diskPct = host.disk_total_bytes > 0 ? (host.disk_used_bytes / host.disk_total_bytes) * 100 : 0;
  const listeningCount = dev_services.filter((s) => s.ports.length > 0).length;

  const pts = timeline15m?.points ?? [];
  const cpuSeries = pts.map((p) => p.cpu_total);
  const memSeries = pts.map((p) => (p.mem_physical > 0 ? (p.mem_used / p.mem_physical) * 100 : 0));
  const powerSeries = pts.map((p) => p.power_watts ?? null);
  const gpuSeries = pts.map((p) => p.gpu_pct ?? null);

  const healthOk = host.mem_pressure < 2 && host.thermal_level < 2 && host.cpu_total < 80;
  const estWallWatts = host.power_watts != null ? Math.round((host.power_watts + 30) / 0.87) : null;

  return (
    <div className="space-y-4">
      {/* Health Verdict Banner */}
      <div className="panel px-4 py-3 flex items-center justify-between gap-4">
        <div className="flex items-center gap-3 min-w-0">
          <span
            className="w-2.5 h-2.5 rounded-full shrink-0"
            style={{ backgroundColor: healthOk ? 'var(--teal)' : 'var(--vermilion)' }}
          />
          <div className="min-w-0">
            <div className="text-sm font-semibold truncate">
              {healthOk
                ? t(lang, 'System Nominal — Telemetry Recording Active', '系统运行平稳 — 后台遥测记录中')
                : t(lang, 'Elevated System Load Detected', '检测到较高系统负载')}
            </div>
            <div className="text-xs font-mono-num truncate" style={{ color: 'var(--ink-muted)' }}>
              {hardware.chip_name} · {hardware.model_id} · {hardware.gpu_name ?? 'GPU'} · {hardware.os_version}
            </div>
          </div>
        </div>
        <div className="flex items-center gap-2 shrink-0 text-xs font-mono-num">
          <span className="panel-subtle px-2.5 py-1">
            {t(lang, 'Procs', '进程')} {snapshot.coverage.total_processes}
          </span>
          <span className="panel-subtle px-2.5 py-1">
            {t(lang, 'Sample', '采集')} {snapshot.coverage.sample_ms.toFixed(1)} ms
          </span>
        </div>
      </div>

      {/* 2x2 Subsystem Cockpits */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-3.5">
        {/* CPU Card */}
        <button
          type="button"
          onClick={() => onNavigate('hardware')}
          className="panel p-4 text-left hover:border-[var(--rule-strong)] transition-colors cursor-pointer"
        >
          <div className="flex items-center justify-between mb-2">
            <span className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wide" style={{ color: 'var(--ink-secondary)' }}>
              <Cpu className="w-3.5 h-3.5" style={{ color: 'var(--teal)' }} />
              {t(lang, 'Processor', '处理器')}
            </span>
            <span className="text-xs font-mono-num" style={{ color: 'var(--ink-muted)' }}>
              {host.cores_total} {t(lang, 'threads', '线程')} · {fmtTemp(host.cpu_temp_c)}
            </span>
          </div>
          <div className="flex items-baseline justify-between mb-2">
            <span className="text-3xl font-bold font-mono-num">{host.cpu_total.toFixed(1)}%</span>
            <span className="text-xs font-mono-num" style={{ color: 'var(--ink-muted)' }}>
              {t(lang, 'User', '用户')} {host.cpu_user.toFixed(1)}% · {t(lang, 'Sys', '系统')} {host.cpu_system.toFixed(1)}%
            </span>
          </div>
          <SparkChart
            height={72}
            max={100}
            series={[{ label: 'CPU', values: cpuSeries, color: 'var(--teal)' }]}
          />
        </button>

        {/* Power & Energy Card */}
        <button
          type="button"
          onClick={() => onNavigate('power')}
          className="panel p-4 text-left hover:border-[var(--rule-strong)] transition-colors cursor-pointer"
        >
          <div className="flex items-center justify-between mb-2">
            <span className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wide" style={{ color: 'var(--ink-secondary)' }}>
              <Zap className="w-3.5 h-3.5" style={{ color: 'var(--vermilion)' }} />
              {t(lang, 'Power & Energy', '功耗与电量')}
            </span>
            <span className="text-xs font-mono-num" style={{ color: 'var(--ink-muted)' }}>
              {estWallWatts != null ? `${t(lang, 'Est. Wall', '估算墙插')} ~${estWallWatts} W` : t(lang, 'AC Power', '外接电源')}
            </span>
          </div>
          <div className="flex items-baseline justify-between mb-1">
            <span className="text-3xl font-bold font-mono-num">{fmtWatts(host.power_watts)}</span>
            <span className="text-xs font-mono-num" style={{ color: 'var(--ink-muted)' }}>
              CPU {fmtWatts(host.cpu_power_watts)} · GPU {fmtWatts(host.gpu_power_watts)}
            </span>
          </div>
          {host.cpu_energy_wh != null && (
            <div className="text-[11px] font-mono-num mb-1.5" style={{ color: 'var(--ink-muted)' }}>
              {t(lang, 'CPU Since Boot:', '开机 CPU 累计:')} {host.cpu_energy_wh.toFixed(1)} Wh ({(host.cpu_energy_wh / 1000).toFixed(3)} {t(lang, 'kWh', '度')})
            </div>
          )}
          <SparkChart
            height={60}
            series={[{ label: 'Power', values: powerSeries, color: 'var(--vermilion)' }]}
          />
        </button>

        {/* Memory Card */}
        <button
          type="button"
          onClick={() => onNavigate('memory')}
          className="panel p-4 text-left hover:border-[var(--rule-strong)] transition-colors cursor-pointer"
        >
          <div className="flex items-center justify-between mb-2">
            <span className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wide" style={{ color: 'var(--ink-secondary)' }}>
              <MemoryStick className="w-3.5 h-3.5" style={{ color: 'var(--blue)' }} />
              {t(lang, 'Memory & Swap', '内存与交换')}
            </span>
            <span className="text-xs font-mono-num" style={{ color: 'var(--ink-muted)' }}>
              Swap {fmtBytes(host.swap_used)}
            </span>
          </div>
          <div className="flex items-baseline justify-between mb-2">
            <span className="text-3xl font-bold font-mono-num">{memPct.toFixed(1)}%</span>
            <span className="text-xs font-mono-num" style={{ color: 'var(--ink-muted)' }}>
              {fmtBytes(host.mem_used)} / {fmtBytes(host.mem_physical)}
            </span>
          </div>
          <SparkChart
            height={72}
            max={100}
            series={[{ label: 'Memory', values: memSeries, color: 'var(--blue)' }]}
          />
        </button>

        {/* GPU / Storage / Network Card */}
        <button
          type="button"
          onClick={() => onNavigate('storage')}
          className="panel p-4 text-left hover:border-[var(--rule-strong)] transition-colors cursor-pointer"
        >
          <div className="flex items-center justify-between mb-2">
            <span className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wide" style={{ color: 'var(--ink-secondary)' }}>
              <HardDrive className="w-3.5 h-3.5" style={{ color: 'var(--amber)' }} />
              {t(lang, 'GPU · Storage · Net', '显卡 · 存储 · 网络')}
            </span>
            <span className="text-xs font-mono-num" style={{ color: 'var(--ink-muted)' }}>
              GPU {host.gpu_pct != null ? `${host.gpu_pct.toFixed(0)}%` : '—'} · {fmtTemp(host.gpu_temp_c)}
            </span>
          </div>
          <div className="grid grid-cols-3 gap-2 mb-2 text-xs font-mono-num">
            <div>
              <div style={{ color: 'var(--ink-muted)' }}>{t(lang, 'VRAM', '显存')}</div>
              <div className="font-semibold">{host.gpu_mem != null ? fmtBytes(host.gpu_mem) : '—'}</div>
            </div>
            <div>
              <div style={{ color: 'var(--ink-muted)' }}>{t(lang, 'Disk', '磁盘')} ({diskPct.toFixed(0)}%)</div>
              <div className="font-semibold">R {fmtRate(host.disk_read_bps)}</div>
            </div>
            <div>
              <div style={{ color: 'var(--ink-muted)' }}>{host.net_interface ?? 'Net'}</div>
              <div className="font-semibold">↓{fmtRate(host.net_in_bps)}</div>
            </div>
          </div>
          <SparkChart
            height={56}
            max={100}
            series={[{ label: 'GPU', values: gpuSeries, color: 'var(--amber)' }]}
          />
        </button>
      </div>

      {/* Bottom 3-Column Diagnostics Row */}
      <div className="grid grid-cols-1 lg:grid-cols-3 gap-3.5">
        {/* Top Consumers */}
        <div className="panel p-4">
          <div className="flex items-center justify-between mb-3">
            <span className="text-xs font-semibold uppercase tracking-wide" style={{ color: 'var(--ink-secondary)' }}>
              {t(lang, 'Top Apps (30s CPU)', '主要应用（30s CPU）')}
            </span>
            <button
              type="button"
              onClick={() => onNavigate('processes')}
              className="text-xs cursor-pointer hover:underline"
              style={{ color: 'var(--teal)' }}
            >
              {t(lang, 'All', '全部')} →
            </button>
          </div>
          <div className="space-y-2">
            {groups.slice(0, 6).map((g) => (
              <div key={g.key} className="flex items-center justify-between text-xs gap-2">
                <span className="truncate font-medium">{g.name}</span>
                <span className="font-mono-num shrink-0" style={{ color: 'var(--ink-muted)' }}>
                  {g.cpu_30s.toFixed(1)}% · {fmtBytes(g.mem_bytes)}
                </span>
              </div>
            ))}
          </div>
        </div>

        {/* 1h Memory Growth */}
        <div className="panel p-4">
          <div className="flex items-center justify-between mb-3">
            <span className="text-xs font-semibold uppercase tracking-wide" style={{ color: 'var(--ink-secondary)' }}>
              {t(lang, '1h Memory Growth', '近 1 小时内存净增长')}
            </span>
            <button
              type="button"
              onClick={() => onNavigate('memory')}
              className="text-xs cursor-pointer hover:underline"
              style={{ color: 'var(--teal)' }}
            >
              {t(lang, 'Leaks', '详情')} →
            </button>
          </div>
          {growth1h.length === 0 ? (
            <div className="text-xs py-4 text-center" style={{ color: 'var(--ink-muted)' }}>
              {t(lang, 'Collecting baseline samples…', '正在积累基线样本…')}
            </div>
          ) : (
            <div className="space-y-2">
              {growth1h.slice(0, 6).map((m) => (
                <div key={m.app_key} className="flex items-center justify-between text-xs gap-2">
                  <span className="truncate font-medium">{m.name}</span>
                  <span
                    className="font-mono-num shrink-0"
                    style={{ color: m.delta_bytes > 50 * 1048576 ? 'var(--vermilion)' : 'var(--teal)' }}
                  >
                    {fmtDeltaBytes(m.delta_bytes)}
                  </span>
                </div>
              ))}
            </div>
          )}
        </div>

        {/* Incidents & Active Listeners */}
        <div className="panel p-4">
          <div className="flex items-center justify-between mb-3">
            <span className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wide" style={{ color: 'var(--ink-secondary)' }}>
              {recent_incidents.length > 0 ? (
                <AlertTriangle className="w-3.5 h-3.5" style={{ color: 'var(--vermilion)' }} />
              ) : (
                <Activity className="w-3.5 h-3.5" style={{ color: 'var(--teal)' }} />
              )}
              {t(lang, 'Recent Incidents', '近期异常事件')} ({recent_incidents.length})
            </span>
            <button
              type="button"
              onClick={() => onNavigate('power')}
              className="text-xs font-mono-num cursor-pointer hover:underline"
              style={{ color: 'var(--teal)' }}
            >
              {listeningCount} {t(lang, 'ports', '端口')}
            </button>
          </div>
          {recent_incidents.length === 0 ? (
            <div className="text-xs py-4 text-center" style={{ color: 'var(--ink-muted)' }}>
              {t(lang, 'No anomalies recorded in the last 24h.', '过去 24 小时无异常波动记录。')}
            </div>
          ) : (
            <div className="space-y-2">
              {recent_incidents.slice(0, 5).map((inc) => (
                <div key={inc.id} className="text-xs">
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-medium truncate">{inc.title}</span>
                    <span className="font-mono-num shrink-0" style={{ color: 'var(--ink-muted)' }}>
                      {fmtTime(inc.start_ts)}
                    </span>
                  </div>
                  <div className="truncate text-[11px]" style={{ color: 'var(--ink-muted)' }}>
                    {inc.summary}
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
