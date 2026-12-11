import React, { useEffect, useState } from 'react';
import { api } from '../api';
import { SparkChart } from '../components/SparkChart';
import { fmtBytes, fmtDeltaBytes, t } from '../i18n';
import type { Lang, LiveSnapshot, MemoryGrowthEntry } from '../types';

interface Props {
  lang: Lang;
  snapshot: LiveSnapshot;
  refreshTick: number;
}

const WINDOWS = [
  { label: '15m', hours: 0.25 },
  { label: '1h', hours: 1 },
  { label: '6h', hours: 6 },
  { label: '24h', hours: 24 },
];

export const MemoryView: React.FC<Props> = ({ lang, snapshot, refreshTick }) => {
  const { host } = snapshot;
  const [hours, setHours] = useState(1);
  const [growth, setGrowth] = useState<MemoryGrowthEntry[]>([]);

  useEffect(() => {
    let cancelled = false;
    let seq = 0;
    const load = () => {
      const reqId = ++seq;
      api
        .getMemoryGrowth(hours, 20)
        .then((res) => {
          if (!cancelled && reqId === seq) setGrowth(res);
        })
        .catch(() => {});
    };
    load();
    const timer = setInterval(load, 10000);
    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, [hours, refreshTick]);

  const usedPct = host.mem_physical > 0 ? (host.mem_used / host.mem_physical) * 100 : 0;

  return (
    <div className="space-y-4">
      <div className="panel p-4 space-y-3">
        <div className="flex items-baseline justify-between">
          <div>
            <div className="text-xs font-semibold uppercase tracking-wide" style={{ color: 'var(--ink-secondary)' }}>
              {t(lang, 'Physical Memory Composition', '物理内存占用构成')}
            </div>
            <div className="text-2xl font-bold font-mono-num mt-1">
              {fmtBytes(host.mem_used)} <span className="text-sm font-normal" style={{ color: 'var(--ink-muted)' }}>/ {fmtBytes(host.mem_physical)} ({usedPct.toFixed(1)}%)</span>
            </div>
          </div>
          <div className="text-xs font-mono-num text-right" style={{ color: 'var(--ink-muted)' }}>
            <div>Swap: {fmtBytes(host.swap_used)} / {fmtBytes(host.swap_total)}</div>
            <div>{t(lang, 'Available', '可用')}: {fmtBytes(host.mem_cached)}</div>
          </div>
        </div>

        <div className="h-3 rounded overflow-hidden" style={{ backgroundColor: 'var(--surface)' }}>
          <div
            className="h-full transition-all"
            style={{
              width: `${Math.min(100, usedPct)}%`,
              backgroundColor: usedPct >= 88 ? 'var(--vermilion)' : 'var(--blue)',
            }}
          />
        </div>
      </div>

      <div className="panel p-4">
        <div className="flex flex-wrap items-center justify-between gap-2 mb-3">
          <div className="text-xs font-semibold uppercase tracking-wide" style={{ color: 'var(--ink-secondary)' }}>
            {t(lang, 'Sustained Net Memory Growth (Leak Detector)', '持续内存净增长排行（泄漏监测）')}
          </div>
          <div className="flex items-center gap-1.5">
            {WINDOWS.map((w) => (
              <button
                key={w.label}
                type="button"
                onClick={() => setHours(w.hours)}
                className="px-2.5 py-1 rounded text-xs font-mono-num cursor-pointer"
                style={{
                  backgroundColor: hours === w.hours ? 'var(--ink)' : 'var(--surface)',
                  color: hours === w.hours ? 'var(--ground)' : 'var(--ink-secondary)',
                  border: '1px solid var(--rule)',
                }}
              >
                {w.label}
              </button>
            ))}
          </div>
        </div>

        {growth.length === 0 ? (
          <div className="text-xs py-6 text-center" style={{ color: 'var(--ink-muted)' }}>
            {t(lang, 'No sustained growth detected in this window yet.', '该时间窗口内暂未检测到显著持续内存增长。')}
          </div>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-xs">
              <thead>
                <tr className="hairline-b text-left" style={{ color: 'var(--ink-muted)' }}>
                  <th className="py-1.5 font-medium">{t(lang, 'App', '应用')}</th>
                  <th className="py-1.5 text-right font-medium">{t(lang, 'Start → Now', '起始 → 当前')}</th>
                  <th className="py-1.5 text-right font-medium">{t(lang, 'Net Delta', '净增长')}</th>
                  <th className="py-1.5 text-right font-medium">{t(lang, 'Monotonicity', '单调性')}</th>
                  <th className="py-1.5 w-32 text-right font-medium">{t(lang, 'Trend', '趋势')}</th>
                </tr>
              </thead>
              <tbody className="font-mono-num">
                {growth.map((g) => (
                  <tr key={g.app_key} className="hairline-b last:border-0">
                    <td className="py-2 font-sans font-medium">{g.name}</td>
                    <td className="py-2 text-right" style={{ color: 'var(--ink-muted)' }}>
                      {fmtBytes(g.start_bytes)} → {fmtBytes(g.end_bytes)}
                    </td>
                    <td
                      className="py-2 text-right font-semibold"
                      style={{ color: g.delta_bytes > 100 * 1048576 ? 'var(--vermilion)' : 'var(--teal)' }}
                    >
                      {fmtDeltaBytes(g.delta_bytes)}
                    </td>
                    <td className="py-2 text-right">{(g.growth_ratio * 100).toFixed(0)}%</td>
                    <td className="py-1 pl-4">
                      <SparkChart
                        height={28}
                        series={[{ label: g.name, values: g.sample_points, color: 'var(--blue)' }]}
                      />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>
    </div>
  );
};
