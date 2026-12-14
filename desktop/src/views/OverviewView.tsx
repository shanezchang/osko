import React from 'react';
import { Activity, AlertTriangle, Cpu, HardDrive, MemoryStick, Zap } from 'lucide-react';
import { SparkChart } from '../components/SparkChart';
import { episodeLabel, fmtBytes, fmtDeltaBytes, fmtRate, fmtTemp, fmtTime, fmtWatts, t } from '../i18n';
import type {
  Lang,
  Episode,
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
  episodes: Episode[] | null;
  onReplay: (ts: number) => void;
}

export const OverviewView: React.FC<Props> = ({
  lang,
  snapshot,
  timeline15m,
  growth1h,
  onNavigate,
  episodes,
  onReplay,
}) => {
  const { host, hardware, groups, dev_services, daemon } = snapshot;
  const writing = daemon.last_persisted_ts != null && host.ts - daemon.last_persisted_ts <= 10;
  const memPct = host.mem_physical > 0 ? (host.mem_used / host.mem_physical) * 100 : 0;
  const diskPct = host.disk_total_bytes > 0 ? (host.disk_used_bytes / host.disk_total_bytes) * 100 : 0;
  const listeningCount = dev_services.filter((s) => s.ports.length > 0).length;

  const pts = timeline15m?.points ?? [];
  const cpuSeries = pts.map((p) => p.cpu_total);
  const memSeries = pts.map((p) => (p.mem_physical > 0 ? (p.mem_used / p.mem_physical) * 100 : 0));
  const powerSeries = pts.map((p) => p.power_watts ?? null);
  const gpuSeries = pts.map((p) => p.gpu_pct ?? null);

  const healthOk = writing && host.mem_pressure < 2 && host.thermal_level < 2 && host.cpu_total < 80;
  const estWallWatts = host.power_watts != null && host.cpu_power_watts != null && host.gpu_power_watts != null
    ? Math.round((host.power_watts + 30) / 0.87) : null;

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
              {!writing ? t(lang, 'No recent database write confirmed', '尚未确认近期样本落库') : healthOk
                ? t(lang, 'Normal load · recording', '当前负载平稳 · 正在记录')
                : t(lang, 'Elevated system load', '当前系统负载较高')}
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

      {daemon.recent && <div className="flex items-center flex-wrap gap-x-5 gap-y-1 text-xs text-[var(--ink-secondary)] px-1">
        <button className="hover:underline" onClick={() => onNavigate('timeline')}>
          {t(lang, '24h · minutes with samples', '近 24 小时 · 有记录的分钟')} <strong className="font-mono-num">{daemon.recent.minutes} / 1440</strong>
        </button>
        {daemon.recent.mean_cpu != null && <span>{t(lang, 'Mean CPU', '平均 CPU')} <strong className="font-mono-num">{daemon.recent.mean_cpu.toFixed(1)}%</strong></span>}
        {daemon.recent.mean_ram != null && <span>{t(lang, 'Mean RAM', '平均内存')} <strong className="font-mono-num">{fmtBytes(daemon.recent.mean_ram)}</strong></span>}
        {daemon.recent.max_pressure != null && daemon.recent.max_pressure >= 2 && <button className="text-[var(--amber)] hover:underline" onClick={() => onNavigate('events')}>{t(lang, 'Memory pressure observed', '曾出现内存压力')}</button>}
        {!!daemon.write_failures && <button className="text-[var(--vermilion)] hover:underline" onClick={() => onNavigate('settings')}>{t(lang, 'Write failures', '写入失败')} × {daemon.write_failures}</button>}
      </div>}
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
              {estWallWatts != null ? `${t(lang, 'Est. Wall', '估算墙插')} ~${estWallWatts} W` : t(lang, 'Incomplete power data', '功耗数据不完整')}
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
              {t(lang, 'Memory & page file', '内存与分页文件')}
            </span>
            <span className="text-xs font-mono-num" style={{ color: 'var(--ink-muted)' }}>
              {t(lang, 'Page file', '分页文件')} {host.pagefile_available ? fmtBytes(host.swap_used) : '—'}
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
              <div className="font-semibold">R {host.physical_disk_available ? fmtRate(host.disk_read_bps) : '—'}</div>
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
              {t(lang, 'CPU · 30s · per core', 'CPU · 30 秒 · 单核 100%')}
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
              {episodes?.some((e) => e.severity === 'critical') ? <AlertTriangle size={14} color="var(--vermilion)" /> : <Activity size={14} color="var(--teal)" />}
              <button className="hover:underline" onClick={() => onNavigate('events')}>{t(lang, 'Events · 24h', '近 24 小时事件')} ({episodes?.length ?? '—'})</button>
            </span>
            <button className="text-xs hover:underline text-[var(--teal)]" onClick={() => onNavigate('developer')}>
              {listeningCount} {t(lang, 'listeners', '监听服务')}
            </button>
          </div>
          {episodes?.length === 0 && <p className="hint">{t(lang, 'No events recorded.', '暂无事件记录。')}</p>}
          {episodes?.slice(0, 5).map((item) => (
            <button key={item.id} onClick={() => onReplay(item.start_ts)} className="w-full flex items-center gap-2 text-xs text-left py-1 hover:underline">
              <span className="truncate flex-1">{episodeLabel(lang, item)} {item.count > 1 ? `× ${item.count}` : item.primary_app_name}</span>
              <span className="font-mono-num text-[var(--ink-muted)]">{fmtTime(item.start_ts)}</span>
            </button>
          ))}
        </div>
      </div>
    </div>
  );
};
