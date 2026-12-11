import React, { useState } from 'react';
import { Square, Terminal, Zap } from 'lucide-react';
import { api } from '../api';
import { SparkChart } from '../components/SparkChart';
import { fmtBytes, fmtWatts, t } from '../i18n';
import type { Lang, LiveSnapshot, TimelineBundle } from '../types';

interface Props {
  lang: Lang;
  snapshot: LiveSnapshot;
  timeline24h: TimelineBundle | null;
  onRefresh: () => void;
}

const RUNTIMES = ['all', 'listening', 'node', 'python', 'rust', 'docker', 'db', 'server'] as const;

export const PowerPortsView: React.FC<Props> = ({ lang, snapshot, timeline24h, onRefresh }) => {
  const { host, dev_services } = snapshot;
  const [filter, setFilter] = useState<string>('all');
  const [tariff, setTariff] = useState<number>(0.55);
  const [stoppingPid, setStoppingPid] = useState<number | null>(null);

  const coreW = host.power_watts ?? 0;
  const estWallW = host.power_watts != null ? (coreW + 30) / 0.87 : null;
  const dailyKwhEst = estWallW != null ? (estWallW * 24) / 1000 : null;
  const monthlyCostEst = dailyKwhEst != null ? dailyKwhEst * 30 * tariff : null;

  const powerSeries = (timeline24h?.points ?? []).map((p) => p.power_watts ?? null);
  const tot24 = timeline24h?.totals;

  const filteredServices = dev_services.filter((svc) => {
    if (filter === 'all') return true;
    if (filter === 'listening') return svc.ports.length > 0;
    return svc.runtime === filter;
  });

  const handleStop = async (pid: number) => {
    setStoppingPid(pid);
    try {
      await api.terminateProcess(pid, false);
      setTimeout(onRefresh, 500);
    } catch {
      // keep UI calm; user can retry or force-kill in Processes view
    } finally {
      setStoppingPid(null);
    }
  };

  return (
    <div className="space-y-4">
      {/* Power Breakdown & Electricity Estimator */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-3.5">
        <div className="panel p-4 space-y-3">
          <div className="flex items-center justify-between">
            <span className="flex items-center gap-2 text-sm font-semibold">
              <Zap className="w-4 h-4" style={{ color: 'var(--vermilion)' }} />
              {t(lang, 'Hardware Power Breakdown', '硬件实时功耗拆解')}
            </span>
            <span className="text-xs font-mono-num" style={{ color: 'var(--ink-muted)' }}>
              {host.battery_pct != null
                ? `${t(lang, 'Battery', '电池')} ${host.battery_pct.toFixed(0)}%`
                : t(lang, 'Desktop AC Power', '台式机外接市电')}
            </span>
          </div>

          <div className="flex items-baseline gap-3">
            <span className="text-3xl font-bold font-mono-num">{fmtWatts(host.power_watts)}</span>
            <span className="text-xs font-mono-num" style={{ color: 'var(--ink-muted)' }}>
              {t(lang, 'Measured CPU + GPU Core Power', '实测 CPU + 独显核心总功耗')}
            </span>
          </div>

          <div className="grid grid-cols-3 gap-2 text-xs font-mono-num">
            <div className="panel-subtle p-2.5">
              <div style={{ color: 'var(--ink-muted)' }}>CPU (RAPL)</div>
              <div className="text-base font-bold mt-0.5">{fmtWatts(host.cpu_power_watts)}</div>
            </div>
            <div className="panel-subtle p-2.5">
              <div style={{ color: 'var(--ink-muted)' }}>GPU (NVML)</div>
              <div className="text-base font-bold mt-0.5">{fmtWatts(host.gpu_power_watts)}</div>
            </div>
            <div className="panel-subtle p-2.5">
              <div style={{ color: 'var(--ink-muted)' }}>{t(lang, 'Est. Wall', '估算墙插')}</div>
              <div className="text-base font-bold mt-0.5">
                {estWallW != null ? `~${estWallW.toFixed(0)} W` : '—'}
              </div>
            </div>
          </div>

          <SparkChart
            height={72}
            series={[{ label: 'Power', values: powerSeries, color: 'var(--vermilion)' }]}
          />
        </div>

        <div className="panel p-4 flex flex-col justify-between space-y-3">
          <div className="flex items-center justify-between">
            <span className="text-sm font-semibold">
              {t(lang, 'Cumulative Energy & Cost Projection', '累计耗电量与电费估算')}
            </span>
            <label className="flex items-center gap-1.5 text-xs font-mono-num" style={{ color: 'var(--ink-muted)' }}>
              <span>{t(lang, 'Rate', '电价')}</span>
              <input
                type="number"
                step="0.05"
                min="0.1"
                max="5"
                value={tariff}
                onChange={(e) => setTariff(Number(e.target.value) || 0.55)}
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

          <div className="grid grid-cols-2 gap-2.5 text-xs font-mono-num">
            <div className="panel-subtle p-3">
              <div style={{ color: 'var(--ink-muted)' }}>{t(lang, 'CPU Hardware Meter (Since Boot)', 'CPU 硬件表（开机累计）')}</div>
              <div className="text-lg font-bold mt-1">
                {host.cpu_energy_wh != null ? `${host.cpu_energy_wh.toFixed(1)} Wh` : '—'}
              </div>
              <div className="text-[11px]" style={{ color: 'var(--ink-muted)' }}>
                {host.cpu_energy_wh != null ? `${(host.cpu_energy_wh / 1000).toFixed(3)} kWh` : ''}
              </div>
            </div>

            <div className="panel-subtle p-3">
              <div style={{ color: 'var(--ink-muted)' }}>{t(lang, 'Recorded 24h Core Energy', '已记录 24h 核心能耗')}</div>
              <div className="text-lg font-bold mt-1">
                {tot24 ? `${tot24.energy_wh.toFixed(1)} Wh` : '—'}
              </div>
              <div className="text-[11px]" style={{ color: 'var(--ink-muted)' }}>
                {t(lang, 'Peak', '峰值')} {fmtWatts(tot24?.peak_power_watts)}
              </div>
            </div>

            <div className="panel-subtle p-3">
              <div style={{ color: 'var(--ink-muted)' }}>{t(lang, 'Projected 24h (At Current Load)', '按当前负载推算 24h')}</div>
              <div className="text-lg font-bold mt-1">
                {dailyKwhEst != null ? `${dailyKwhEst.toFixed(2)} kWh` : '—'}
              </div>
              <div className="text-[11px]" style={{ color: 'var(--ink-muted)' }}>
                {dailyKwhEst != null ? `≈ ¥${(dailyKwhEst * tariff).toFixed(2)} / ${t(lang, 'day', '天')}` : ''}
              </div>
            </div>

            <div className="panel-subtle p-3">
              <div style={{ color: 'var(--ink-muted)' }}>{t(lang, 'Projected 30d Bill', '按当前负载推算月电费')}</div>
              <div className="text-lg font-bold mt-1" style={{ color: 'var(--vermilion)' }}>
                {monthlyCostEst != null ? `¥${monthlyCostEst.toFixed(1)}` : '—'}
              </div>
              <div className="text-[11px]" style={{ color: 'var(--ink-muted)' }}>
                {t(lang, 'Incl. ~30W board + 87% PSU eff.', '含 ~30W 外围与 87% 电源效率')}
              </div>
            </div>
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
                      disabled={stoppingPid === svc.pid}
                      onClick={() => handleStop(svc.pid)}
                      className="inline-flex items-center gap-1 px-2 py-0.5 rounded text-[11px] cursor-pointer hover:opacity-80"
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
