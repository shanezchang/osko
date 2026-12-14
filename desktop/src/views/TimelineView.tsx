import React, { useCallback, useEffect, useState } from 'react';
import { usePolling } from '../usePolling';
import { api } from '../api';
import { SparkChart } from '../components/SparkChart';
import { fmtBytes, fmtRate, fmtTemp, fmtTime, fmtWatts, t } from '../i18n';
import type { Lang, RangeAppSummary, TimelineBundle } from '../types';

interface Props {
  lang: Lang;
  refreshTick: number;
  onReplay: (ts: number) => void;
}

const RANGES = [
  { label: '15m', hours: 0.25 },
  { label: '1h', hours: 1 },
  { label: '6h', hours: 6 },
  { label: '24h', hours: 24 },
  { label: '7d', hours: 168 },
];

export const TimelineView: React.FC<Props> = ({ lang, refreshTick, onReplay }) => {
  const [hours, setHours] = useState(1);
  const [bundle, setBundle] = useState<TimelineBundle | null>(null);
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);
  const [brushTs, setBrushTs] = useState<[number, number] | null>(null);
  const [brushedApps, setBrushedApps] = useState<RangeAppSummary[] | null>(null);

  const request = React.useRef(0);
  const [error, setError] = useState('');
  usePolling(useCallback(async () => {
    const id = ++request.current;
    try {
      const data = await api.getTimeline(hours, 240);
      if (request.current === id) { setBundle(data); setError(''); }
    } catch (e) {
      if (request.current === id) setError(String(e));
    }
  }, [hours, refreshTick]), 5000);

  useEffect(() => {
    if (!brushTs) {
      setBrushedApps(null);
      return;
    }
    let cancelled = false;
    setBrushedApps(null);
    const timer = window.setTimeout(() => {
      api.getWindowApps(brushTs[0], brushTs[1], 12)
        .then((res) => { if (!cancelled) setBrushedApps(res); })
        .catch((e) => { if (!cancelled) setError(String(e)); });
    }, 120);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [brushTs]);

  const pts = bundle?.points ?? [];
  const timestamps = React.useMemo(() => pts.map((p) => p.ts), [pts]);
  const brushIndices: [number, number] | null = React.useMemo(() => {
    if (!brushTs || pts.length < 2) return null;
    let lo = pts.findIndex((p) => p.ts >= brushTs[0]);
    if (lo < 0) return null;
    let hi = pts.length - 1;
    while (hi > lo && pts[hi].ts > brushTs[1]) hi--;
    return hi > lo ? [lo, hi] : null;
  }, [brushTs, pts]);

  const handleBrushIdx = (range: [number, number] | null) => {
    if (!range || !pts[range[0]] || !pts[range[1]]) {
      setBrushTs(null);
      return;
    }
    setBrushTs([pts[range[0]].ts, pts[range[1]].ts]);
  };

  const hovered = hoverIdx != null && pts[hoverIdx] ? pts[hoverIdx] : null;
  const legacy = pts.some((p) => p.physical_disk_available == null || p.pagefile_available == null);
  const totals = bundle?.totals;
  const appsToShow = brushTs ? (brushedApps ?? []) : (bundle?.top_apps ?? []);

  return (
    <div className="space-y-4">
      {error && <p role="alert" className="hint text-[var(--vermilion)]">{error}</p>}
      <div className="flex items-center justify-between gap-3">
        <p className="hint">{t(lang, 'Drag or Shift + arrows to select. Application CPU uses 100% per core.', '拖动或用 Shift + 方向键框选。应用 CPU 按单核 100% 计。')}
          {legacy && t(lang, ' Legacy samples excluded from page file and physical disk curves.', ' 分页文件与物理盘曲线不混入旧版估算。')}</p>
        <button className="action" disabled={pts.length === 0} onClick={() => onReplay(brushTs ? Math.floor((brushTs[0] + brushTs[1]) / 2) : bundle!.to_ts)}>
          {brushTs ? t(lang, 'Replay selection', '回放选中区间') : t(lang, 'Replay latest', '回放最近现场')}
        </button>
      </div>
      <div className="panel p-3.5 flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-1.5">
          {RANGES.map((r) => (
            <button
              key={r.label}
              type="button"
              onClick={() => {
                setHours(r.hours);
                setBrushTs(null);
              }}
              className="px-3 py-1 rounded text-xs font-mono-num cursor-pointer transition-colors"
              style={{
                backgroundColor: hours === r.hours ? 'var(--ink)' : 'var(--surface)',
                color: hours === r.hours ? 'var(--ground)' : 'var(--ink-secondary)',
                border: '1px solid var(--rule)',
              }}
            >
              {r.label}
            </button>
          ))}
          {brushTs && (
            <button
              type="button"
              onClick={() => setBrushTs(null)}
              className="ml-2 px-2.5 py-1 rounded text-xs cursor-pointer"
              style={{ backgroundColor: 'var(--vermilion-soft)', color: 'var(--vermilion)' }}
            >
              {t(lang, 'Clear Selection', '清除框选')}
            </button>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-4 text-xs font-mono-num" style={{ color: 'var(--ink-secondary)' }}>
          <span>
            {t(lang, 'Full range', '全区间能耗')}: <strong>{totals && pts.some((p) => p.power_watts != null) ? `${totals.energy_wh.toFixed(1)} Wh` : '—'}</strong>
          </span>
          <span>
            {t(lang, 'Peak Power', '峰值功耗')}: <strong>{fmtWatts(totals?.peak_power_watts)}</strong>
          </span>
          <span>
            {t(lang, 'Physical R/W', '物理盘读写')}: <strong>{totals && !legacy && pts.some((p) => p.physical_disk_available) ? `${fmtBytes(totals.disk_read_bytes)} / ${fmtBytes(totals.disk_write_bytes)}` : '—'}</strong>
          </span>
          <span>
            {t(lang, 'Net ↓/↑', '网络 ↓/↑')}: <strong>{totals ? `${fmtBytes(totals.net_in_bytes)} / ${fmtBytes(totals.net_out_bytes)}` : '—'}</strong>
          </span>
        </div>
      </div>

      {/* Hover Readout Bar */}
      <div className="panel-subtle px-4 py-2 text-xs font-mono-num flex flex-wrap items-center justify-between gap-2">
        <span style={{ color: 'var(--ink-muted)' }}>
          {hovered
            ? `${t(lang, 'At', '时刻')} ${fmtTime(hovered.ts, hours > 6)}`
            : t(lang, 'Hover charts to inspect · Drag to brush a window for app attribution', '悬停查看同步数值 · 拖拽框选任意区间查看进程归因')}
        </span>
        {hovered && (
          <div className="flex flex-wrap items-center gap-3">
            <span>CPU {hovered.cpu_total.toFixed(1)}%</span>
            <span>Mem {fmtBytes(hovered.mem_used)}</span>
            <span>Power {fmtWatts(hovered.power_watts)}</span>
            <span>GPU {hovered.gpu_pct != null ? `${hovered.gpu_pct.toFixed(0)}%` : '—'} ({fmtTemp(hovered.gpu_temp_c)})</span>
          </div>
        )}
      </div>

      {/* 4 Synchronized Tracks */}
      <div className="grid grid-cols-1 gap-3">
        <div className="panel p-3.5">
          <div className="flex justify-between text-xs mb-1.5">
            <span className="font-semibold">{t(lang, 'Track 1 · CPU Utilization (%)', '轨道 1 · CPU 负载 (%)')}</span>
            <span className="font-mono-num" style={{ color: 'var(--teal)' }}>
              {hovered ? `${hovered.cpu_total.toFixed(1)}%` : `${pts.length} pts`}
            </span>
          </div>
          <SparkChart
            height={92}
            max={100}
            timestamps={timestamps}
            hoverIndex={hoverIdx}
            onHoverIndex={setHoverIdx}
            brushRange={brushIndices}
            onBrushChange={handleBrushIdx}
            series={[{ label: 'CPU', values: pts.map((p) => p.cpu_total), color: 'var(--teal)' }]}
          />
        </div>

        <div className="panel p-3.5">
          <div className="flex justify-between text-xs mb-1.5">
            <span className="font-semibold">{t(lang, 'Track 2 · Memory & page file (GiB)', '轨道 2 · 内存与分页文件 (GiB)')}</span>
            <span className="font-mono-num" style={{ color: 'var(--blue)' }}>
              {hovered ? `${fmtBytes(hovered.mem_used)} · ${t(lang, 'Page file', '分页文件')} ${hovered.pagefile_available ? fmtBytes(hovered.swap_used) : '—'}` : ''}
            </span>
          </div>
          <SparkChart
            height={92}
            timestamps={timestamps}
            hoverIndex={hoverIdx}
            onHoverIndex={setHoverIdx}
            brushRange={brushIndices}
            onBrushChange={handleBrushIdx}
            series={[
              { label: 'Mem', values: pts.map((p) => p.mem_used / 1073741824), color: 'var(--blue)' },
              { label: 'Page file', values: pts.map((p) => p.pagefile_available ? p.swap_used / 1073741824 : null), color: 'var(--amber)', fill: false },
            ]}
          />
        </div>

        <div className="panel p-3.5">
          <div className="flex justify-between text-xs mb-1.5">
            <span className="font-semibold">{t(lang, 'Track 3 · Power (W) & GPU Temp (°C)', '轨道 3 · 功耗 (W) 与显卡温度 (°C)')}</span>
            <span className="font-mono-num" style={{ color: 'var(--vermilion)' }}>
              {hovered ? `${fmtWatts(hovered.power_watts)} · GPU ${fmtTemp(hovered.gpu_temp_c)}` : ''}
            </span>
          </div>
          <SparkChart
            height={92}
            timestamps={timestamps}
            hoverIndex={hoverIdx}
            onHoverIndex={setHoverIdx}
            brushRange={brushIndices}
            onBrushChange={handleBrushIdx}
            series={[
              { label: 'Watts', values: pts.map((p) => p.power_watts ?? null), color: 'var(--vermilion)' },
              { label: 'GPU °C', values: pts.map((p) => p.gpu_temp_c ?? null), color: 'var(--blue)', fill: false },
            ]}
          />
        </div>

        <div className="panel p-3.5">
          <div className="flex justify-between text-xs mb-1.5">
            <span className="font-semibold">{t(lang, 'Track 4 · Disk & Network Throughput (MB/s)', '轨道 4 · 磁盘与网络吞吐 (MB/s)')}</span>
            <span className="font-mono-num" style={{ color: 'var(--ink-muted)' }}>
              {hovered
                ? `Disk ${hovered.physical_disk_available ? fmtRate(hovered.disk_read_bps + hovered.disk_write_bps) : '—'} · Net ${fmtRate(hovered.net_in_bps + hovered.net_out_bps)}`
                : ''}
            </span>
          </div>
          <SparkChart
            height={92}
            timestamps={timestamps}
            hoverIndex={hoverIdx}
            onHoverIndex={setHoverIdx}
            brushRange={brushIndices}
            onBrushChange={handleBrushIdx}
            series={[
              { label: 'Disk', values: pts.map((p) => p.physical_disk_available ? (p.disk_read_bps + p.disk_write_bps) / 1048576 : null), color: 'var(--amber)' },
              { label: 'Net', values: pts.map((p) => (p.net_in_bps + p.net_out_bps) / 1048576), color: 'var(--teal)', fill: false },
            ]}
          />
        </div>
      </div>

      {/* Window App Attribution Table */}
      <div className="panel p-4">
        <div className="text-xs font-semibold uppercase tracking-wide mb-3" style={{ color: 'var(--ink-secondary)' }}>
          {brushTs
            ? t(lang, 'Brushed Window Attribution', '框选时间窗进程归因')
            : t(lang, 'Window Top Consumers', '当前区间主要消耗排行')}
        </div>
        {appsToShow.length === 0 ? (
          <div className="text-xs py-4 text-center" style={{ color: 'var(--ink-muted)' }}>
            {t(lang, 'Not enough recorded history yet — let oskod collect for 1–2 minutes.', '历史数据正在积累中，等待 1–2 分钟即可展现完整归因。')}
          </div>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-xs">
              <thead>
                <tr className="hairline-b text-left" style={{ color: 'var(--ink-muted)' }}>
                  <th className="py-1.5 font-medium">{t(lang, 'App', '应用')}</th>
                  <th className="py-1.5 text-right font-medium">CPU Avg / Peak</th>
                  <th className="py-1.5 text-right font-medium">{t(lang, 'Memory Peak', '内存峰值')}</th>
                  <th className="py-1.5 text-right font-medium">{t(lang, 'Logical I/O', '逻辑 I/O')}</th>
                </tr>
              </thead>
              <tbody className="font-mono-num">
                {appsToShow.map((a) => (
                  <tr key={a.app_key} className="hairline-b last:border-0">
                    <td className="py-2 font-sans font-medium">{a.name}</td>
                    <td className="py-2 text-right">
                      {a.cpu_avg.toFixed(1)}% / {a.cpu_peak.toFixed(1)}%
                    </td>
                    <td className="py-2 text-right">{fmtBytes(a.mem_peak)}</td>
                    <td className="py-2 text-right">{fmtBytes(a.disk_bytes)}</td>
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
