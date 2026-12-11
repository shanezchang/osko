import React, { useEffect, useState } from 'react';
import { Calendar, Square, Terminal, Zap } from 'lucide-react';
import { api } from '../api';
import { SparkChart } from '../components/SparkChart';
import { fmtBytes, fmtDuration, fmtWatts, t } from '../i18n';
import type { EnergyLedger, Lang, LiveSnapshot, TimelineBundle } from '../types';

interface Props {
  lang: Lang;
  snapshot: LiveSnapshot;
  connected: boolean;
  timeline24h: TimelineBundle | null;
  onRefresh: () => void;
}

const RUNTIMES = ['all', 'listening', 'node', 'python', 'rust', 'docker', 'db', 'server'] as const;

function estWallKwh(coreWh: number, activeSecs: number): number {
  const boardWh = 30.0 * (activeSecs / 3600.0);
  return (coreWh + boardWh) / 0.87 / 1000.0;
}

export const PowerPortsView: React.FC<Props> = ({
  lang,
  snapshot,
  connected,
  timeline24h,
  onRefresh,
}) => {
  const { host, dev_services } = snapshot;
  const [filter, setFilter] = useState<string>('all');
  const [ledgerMode, setLedgerMode] = useState<'daily' | 'monthly'>('daily');
  const [tariff, setTariff] = useState<number>(() => {
    const raw = localStorage.getItem('osko.tariff');
    if (raw == null || raw === '') return 0.55;
    const saved = Number(raw);
    return Number.isFinite(saved) && saved >= 0 && saved <= 10 ? saved : 0.55;
  });
  const [ledger, setLedger] = useState<EnergyLedger | null>(null);
  const [stoppingPid, setStoppingPid] = useState<number | null>(null);

  useEffect(() => {
    localStorage.setItem('osko.tariff', String(tariff));
  }, [tariff]);

  useEffect(() => {
    let active = true;
    const load = () => {
      api
        .getEnergyLedger(30)
        .then((res) => {
          if (active) setLedger(res);
        })
        .catch(() => {});
    };
    load();
    const timer = setInterval(load, 10000);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, []);

  const coreW = host.power_watts ?? 0;
  const estWallW = host.power_watts != null ? (coreW + 30) / 0.87 : null;
  const powerSeries = (timeline24h?.points ?? []).map((p) => p.power_watts ?? null);

  const filteredServices = dev_services.filter((svc) => {
    if (filter === 'all') return true;
    if (filter === 'listening') return svc.ports.length > 0;
    return svc.runtime === filter;
  });

  const handleStop = async (pid: number, startedUs: number) => {
    if (!connected) return;
    setStoppingPid(pid);
    try {
      await api.terminateProcess(pid, startedUs, false);
      setTimeout(onRefresh, 500);
    } catch {
      // ignored
    } finally {
      setStoppingPid(null);
    }
  };

  const summaryCards = ledger
    ? [
        {
          label: t(lang, 'Today', '今日累计'),
          wh: ledger.today_wh,
          secs: ledger.today_active_secs,
          accent: false,
        },
        {
          label: t(lang, 'This Month', '本月累计'),
          wh: ledger.month_wh,
          secs: ledger.month_active_secs,
          accent: false,
        },
        {
          label: t(lang, 'This Year', '今年累计'),
          wh: ledger.year_wh,
          secs: ledger.year_active_secs,
          accent: false,
        },
        {
          label: t(lang, 'All-Time (Permanent)', '历史总计（永不过期）'),
          wh: ledger.all_time_wh,
          secs: ledger.all_time_active_secs,
          accent: true,
        },
      ]
    : [];

  const bars =
    ledgerMode === 'daily'
      ? (ledger?.daily ?? []).map((d) => ({
          key: d.day,
          shortLabel: d.day.slice(5),
          wallKwh: estWallKwh(d.energy_wh, d.active_secs),
          coreWh: d.energy_wh,
          secs: d.active_secs,
          peakW: d.power_peak_w ?? null,
        }))
      : (ledger?.monthly ?? []).map((m) => ({
          key: m.month,
          shortLabel: m.month,
          wallKwh: estWallKwh(m.energy_wh, m.active_secs),
          coreWh: m.energy_wh,
          secs: m.active_secs,
          peakW: m.power_peak_w ?? null,
        }));

  const maxBarKwh = Math.max(0.01, ...bars.map((b) => b.wallKwh));

  return (
    <div className="space-y-4">
      {/* Live Power + Permanent Energy Summary */}
      <div className="grid grid-cols-1 lg:grid-cols-12 gap-3.5">
        <div className="lg:col-span-5 panel p-4 space-y-3">
          <div className="flex items-center justify-between">
            <span className="flex items-center gap-2 text-sm font-semibold">
              <Zap className="w-4 h-4" style={{ color: 'var(--vermilion)' }} />
              {t(lang, 'Live Hardware Power', '硬件实时功耗')}
            </span>
            <span className="text-xs font-mono-num" style={{ color: 'var(--ink-muted)' }}>
              {host.battery_pct != null
                ? `${t(lang, 'Battery', '电池')} ${host.battery_pct.toFixed(0)}%`
                : t(lang, 'Desktop AC', '台式市电')}
            </span>
          </div>

          <div className="flex items-baseline justify-between gap-2">
            <span className="text-3xl font-bold font-mono-num">{fmtWatts(host.power_watts)}</span>
            <span className="text-xs font-mono-num" style={{ color: 'var(--ink-muted)' }}>
              {estWallW != null ? `${t(lang, 'Est. Wall', '估算墙插')} ~${estWallW.toFixed(0)} W` : '—'}
            </span>
          </div>

          <div className="grid grid-cols-3 gap-2 text-xs font-mono-num">
            <div className="panel-subtle p-2">
              <div style={{ color: 'var(--ink-muted)' }}>CPU (RAPL)</div>
              <div className="font-bold mt-0.5">{fmtWatts(host.cpu_power_watts)}</div>
            </div>
            <div className="panel-subtle p-2">
              <div style={{ color: 'var(--ink-muted)' }}>GPU (NVML)</div>
              <div className="font-bold mt-0.5">{fmtWatts(host.gpu_power_watts)}</div>
            </div>
            <div className="panel-subtle p-2">
              <div style={{ color: 'var(--ink-muted)' }}>{t(lang, 'CPU Boot', '开机 CPU')}</div>
              <div className="font-bold mt-0.5">
                {host.cpu_energy_wh != null ? `${host.cpu_energy_wh.toFixed(0)} Wh` : '—'}
              </div>
            </div>
          </div>

          <SparkChart
            height={68}
            series={[{ label: 'Power', values: powerSeries, color: 'var(--vermilion)' }]}
          />
        </div>

        {/* Permanent Energy Ledger Card */}
        <div className="lg:col-span-7 panel p-4 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="flex items-center gap-2 text-sm font-semibold">
              <Calendar className="w-4 h-4" style={{ color: 'var(--teal)' }} />
              {t(lang, 'Permanent Energy Ledger', '永久累计耗电与电费账单')}
            </span>
            <label className="flex items-center gap-1.5 text-xs font-mono-num" style={{ color: 'var(--ink-muted)' }}>
              <span>{t(lang, 'Tariff', '电价')}</span>
              <input
                type="number"
                step="0.05"
                min="0"
                max="10"
                value={tariff}
                onChange={(e) => {
                  const val = e.target.value;
                  if (val === '') {
                    setTariff(0);
                    return;
                  }
                  const parsed = Number(val);
                  if (Number.isFinite(parsed)) {
                    setTariff(Math.max(0, Math.min(10, parsed)));
                  }
                }}
                className="w-16 px-1.5 py-0.5 rounded text-right"
                style={{
                  backgroundColor: 'var(--surface)',
                  border: '1px solid var(--rule)',
                  color: 'var(--ink)',
                }}
              />
              <span>¥/kWh</span>
            </label>
          </div>

          <div className="grid grid-cols-2 sm:grid-cols-4 gap-2 text-xs font-mono-num">
            {summaryCards.map((c) => {
              const wallKwh = estWallKwh(c.wh, c.secs);
              const cost = wallKwh * tariff;
              return (
                <div key={c.label} className="panel-subtle p-2.5 space-y-0.5">
                  <div className="font-sans text-[11px] truncate" style={{ color: 'var(--ink-muted)' }}>
                    {c.label}
                  </div>
                  <div
                    className="text-base font-bold"
                    style={{ color: c.accent ? 'var(--vermilion)' : 'var(--ink)' }}
                  >
                    {wallKwh.toFixed(3)} {t(lang, 'kWh', '度')}
                  </div>
                  <div className="text-[11px]" style={{ color: 'var(--teal)' }}>
                    ≈ ¥{cost.toFixed(2)}
                  </div>
                  <div className="text-[10px]" style={{ color: 'var(--ink-muted)' }}>
                    {c.wh.toFixed(1)} Wh · {fmtDuration(c.secs)}
                  </div>
                </div>
              );
            })}
          </div>

          {/* Daily / Monthly Bar Chart */}
          <div className="space-y-2 pt-1">
            <div className="flex items-center justify-between text-xs">
              <span style={{ color: 'var(--ink-muted)' }}>
                {t(
                  lang,
                  'Wall-plug estimate (CPU+GPU + ~30W board @ 87% PSU efficiency · Never pruned)',
                  '估算墙插口径（CPU+GPU + ~30W 外围 ÷ 87% 电源效率 · 永久保存永不过期）'
                )}
              </span>
              <div className="flex items-center gap-1 shrink-0">
                {(['daily', 'monthly'] as const).map((m) => (
                  <button
                    key={m}
                    type="button"
                    onClick={() => setLedgerMode(m)}
                    className="px-2 py-0.5 rounded text-[11px] cursor-pointer"
                    style={{
                      backgroundColor: ledgerMode === m ? 'var(--ink)' : 'var(--surface)',
                      color: ledgerMode === m ? 'var(--ground)' : 'var(--ink-secondary)',
                      border: '1px solid var(--rule)',
                    }}
                  >
                    {m === 'daily' ? t(lang, 'Daily', '按日') : t(lang, 'Monthly', '按月')}
                  </button>
                ))}
              </div>
            </div>

            {bars.length === 0 ? (
              <div className="text-xs py-6 text-center" style={{ color: 'var(--ink-muted)' }}>
                {t(lang, 'Accumulating energy records…', '正在累计首批耗电记录…')}
              </div>
            ) : (
              <div className="panel-subtle p-3">
                <div className="h-24 flex items-end gap-1.5">
                  {bars.map((b) => {
                    const pct = Math.max(8, (b.wallKwh / maxBarKwh) * 100);
                    return (
                      <div
                        key={b.key}
                        className="flex-1 min-w-[14px] max-w-[44px] flex flex-col items-center gap-1 h-full justify-end"
                        title={`${b.key}\n${t(lang, 'Wall', '墙插')}: ${b.wallKwh.toFixed(3)} kWh (¥${(b.wallKwh * tariff).toFixed(2)})\n${t(lang, 'Core', '核心')}: ${b.coreWh.toFixed(1)} Wh\n${t(lang, 'Active', '时长')}: ${fmtDuration(b.secs)}\n${t(lang, 'Peak', '峰值')}: ${fmtWatts(b.peakW)}`}
                      >
                        <div className="text-[10px] font-mono-num" style={{ color: 'var(--ink-muted)' }}>
                          {b.wallKwh >= 0.1 ? b.wallKwh.toFixed(2) : b.wallKwh.toFixed(3)}
                        </div>
                        <div
                          className="w-full rounded-t transition-all"
                          style={{
                            height: `${pct}%`,
                            backgroundColor: 'var(--vermilion)',
                            opacity: 0.85,
                          }}
                        />
                        <div className="text-[10px] font-mono-num truncate w-full text-center" style={{ color: 'var(--ink-muted)' }}>
                          {b.shortLabel}
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Local Dev Services & Listening Ports */}
      <div className="panel p-4">
        <div className="flex flex-wrap items-center justify-between gap-2 mb-3">
          <span className="flex items-center gap-2 text-sm font-semibold">
            <Terminal className="w-4 h-4" style={{ color: 'var(--teal)' }} />
            {t(lang, 'Local Dev Services & Listening Ports', '本地开发服务与监听端口')} ({filteredServices.length})
          </span>
          <div className="flex flex-wrap items-center gap-1">
            {RUNTIMES.map((rt) => (
              <button
                key={rt}
                type="button"
                onClick={() => setFilter(rt)}
                className="px-2.5 py-0.5 rounded text-xs cursor-pointer"
                style={{
                  backgroundColor: filter === rt ? 'var(--ink)' : 'var(--surface)',
                  color: filter === rt ? 'var(--ground)' : 'var(--ink-secondary)',
                  border: '1px solid var(--rule)',
                }}
              >
                {rt === 'all'
                  ? t(lang, 'All', '全部')
                  : rt === 'listening'
                    ? t(lang, 'Listening', '仅监听端口')
                    : rt}
              </button>
            ))}
          </div>
        </div>

        <div className="overflow-x-auto">
          <table className="w-full text-xs">
            <thead>
              <tr className="hairline-b text-left" style={{ color: 'var(--ink-muted)' }}>
                <th className="py-1.5 font-medium">PID</th>
                <th className="py-1.5 font-medium">{t(lang, 'Process', '进程')}</th>
                <th className="py-1.5 font-medium">{t(lang, 'Runtime', '类型')}</th>
                <th className="py-1.5 font-medium">{t(lang, 'Ports', '端口')}</th>
                <th className="py-1.5 text-right font-medium">{t(lang, 'Memory', '内存')}</th>
                <th className="py-1.5 pl-3 font-medium">{t(lang, 'Working Directory', '工作目录')}</th>
                <th className="py-1.5 text-right font-medium">{t(lang, 'Action', '操作')}</th>
              </tr>
            </thead>
            <tbody className="font-mono-num">
              {filteredServices.slice(0, 35).map((svc) => (
                <tr key={svc.pid} className="hairline-b last:border-0">
                  <td className="py-2" style={{ color: 'var(--ink-muted)' }}>{svc.pid}</td>
                  <td className="py-2 font-sans font-medium">{svc.name}</td>
                  <td className="py-2">
                    <span className="px-1.5 py-0.5 rounded text-[11px]" style={{ backgroundColor: 'var(--surface)' }}>
                      {svc.runtime}
                    </span>
                  </td>
                  <td className="py-2" style={{ color: 'var(--teal)' }}>
                    {svc.ports.length > 0 ? svc.ports.map((p) => `:${p}`).join(', ') : '—'}
                  </td>
                  <td className="py-2 text-right">{fmtBytes(svc.mem_bytes)}</td>
                  <td className="py-2 pl-3 max-w-xs truncate font-sans" style={{ color: 'var(--ink-muted)' }} title={svc.cwd ?? svc.path ?? ''}>
                    {svc.cwd ?? svc.path ?? '—'}
                  </td>
                  <td className="py-2 text-right">
                    <button
                      type="button"
                      disabled={!connected || stoppingPid === svc.pid}
                      onClick={() => handleStop(svc.pid, svc.started_us)}
                      className="inline-flex items-center gap-1 px-2 py-0.5 rounded text-[11px] cursor-pointer hover:opacity-80 disabled:opacity-40 disabled:cursor-not-allowed"
                      style={{ backgroundColor: 'var(--vermilion-soft)', color: 'var(--vermilion)' }}
                    >
                      <Square className="w-2.5 h-2.5" />
                      {t(lang, 'Stop', '停止')}
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
};
