import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { usePolling } from '../usePolling';
import { api } from '../api';
import { BriefPanel } from '../components/BriefPanel';
import { SparkChart, type SeriesConfig } from '../components/SparkChart';
import { fmtBytes, fmtPct as pct, fmtTemp, fmtTime, fmtWatts, fmtWh, t } from '../i18n';
import type { Diagnosis, Lang, TimelineBundle, TimelinePoint } from '../types';

type Range = [number, number]; // Two tick boundaries: [start, end).
const MINUTE_HISTORY = 48 * 3600;
// The parent keeps the selection tuple across replay. Keep only its plot, not
// the statistics: returning to the same tuple re-queries the exact interval.
type PinnedPlot = Pick<TimelineBundle, 'points' | 'from_ts'> & { hours: number };
const pinnedPlots = new WeakMap<Range, PinnedPlot>();

interface Props {
  lang: Lang;
  refreshTick: number;
  onReplay: (ts: number) => void;
  initialHours?: number;
  onHoursChange?: (hours: number) => void;
  initialBrush?: Range | null;
  onBrush?: (range: Range | null) => void;
}

const RANGES = [
  { label: '15m', hours: 0.25 },
  { label: '1h', hours: 1 },
  { label: '6h', hours: 6 },
  { label: '24h', hours: 24 },
  { label: '7d', hours: 168 },
];

interface SelectionResult {
  range: Range;
  tick: number;
  queriedAt: number;
  data?: Awaited<ReturnType<typeof api.getWindowSummary>>;
  error?: string;
}

const day = (ts: number) => fmtTime(ts, true).slice(0, 5);
const stamp = (ts: number) => `${day(ts)} ${fmtTime(ts)}`;
function interval([from, to]: Range, brushed: boolean) {
  const end = day(from) === day(to) ? fmtTime(to) : stamp(to);
  return brushed ? `[${stamp(from)}, ${end})` : `${stamp(from)} – ${end}`;
}
const columns = 'grid grid-cols-[12rem_minmax(0,1fr)] items-center gap-4';
const GiB = 2 ** 30;
const MiB = 2 ** 20;
const memory = (value: number) => fmtBytes(value * GiB);
const rate = (value: number) => `${fmtBytes(value * MiB)}/s`;

interface Trace extends SeriesConfig {
  legend: string;
  format: (value: number) => string;
}

function makeTracks(points: TimelinePoint[], lang: Lang) {
  const text = (en: string, zh: string) => t(lang, en, zh);
  const line = (legend: string, unit: string, color: string, format: Trace['format'],
    value: (point: TimelinePoint) => number | null | undefined): Trace => ({
    legend, label: `${legend} (${unit})`, color, format, values: points.map(value),
  });
  return [
    { title: text('System CPU', '整机 CPU'), max: 100, series: [
      line('CPU', '%', 'var(--teal)', pct, (p) => p.cpu_total),
    ] },
    { title: text('Memory', '内存占用'), series: [
      line(text('RAM', '物理内存'), 'GiB', 'var(--blue)', memory, (p) => p.mem_used / GiB),
      line(text('Page file', '分页文件'), 'GiB', 'var(--amber)', memory, (p) => p.pagefile_available ? p.swap_used / GiB : null),
    ] },
    { title: text('Power & temperature', '功耗与温度'), series: [
      line(text('Power', '功耗'), 'W', 'var(--vermilion)', fmtWatts, (p) => p.power_watts),
      line(text('GPU temp', '显卡温度'), '°C', 'var(--blue)', fmtTemp, (p) => p.gpu_temp_c),
    ] },
    { title: text('Throughput', '吞吐速率'), series: [
      line(text('Disk R+W', '物理盘读写'), 'MiB/s', 'var(--amber)', rate,
        (p) => p.physical_disk_available ? (p.disk_read_bps + p.disk_write_bps) / MiB : null),
      line(text('Net in+out', '网络收发'), 'MiB/s', 'var(--teal)', rate, (p) => (p.net_in_bps + p.net_out_bps) / MiB),
    ] },
  ];
}

function TimeAxis({ timestamps, lang }: { timestamps: number[]; lang: Lang }) {
  const start = timestamps[0];
  const end = timestamps[timestamps.length - 1];
  const span = end - start;
  const ticks = span === 0 ? [0] : span < 4 ? [0, 1] : [0, 0.25, 0.5, 0.75, 1];
  return <div className={`${columns} h-7 text-[var(--ink-muted)]`}>
    <span>{t(lang, 'Local time', '本地时间')}</span>
    <div className="relative h-4 font-mono-num whitespace-nowrap">
      {ticks.map((fraction) => {
        const ts = start + Math.round(fraction * span);
        const time = span < 3600 ? fmtTime(ts) : day(start) !== day(end) ? fmtTime(ts, true) : fmtTime(ts).slice(0, 5);
        return <span key={fraction} className="absolute" style={{ left: `${fraction * 100}%`, transform: `translateX(${fraction === 0 ? 0 : fraction === 1 ? -100 : -50}%)` }}>{time}</span>;
      })}
    </div>
  </div>;
}

// Keyed by the selection and refresh below. A late reply can only reach the old panel,
// and neither brushing, polling nor returning from a point replay runs a diagnosis.
function SelectionDiagnosis({ range, lang }: { range: Range; lang: Lang }) {
  const text = (en: string, zh: string) => t(lang, en, zh);
  const [state, setState] = useState<Diagnosis | 'pending' | 'failed'>();
  const report = typeof state === 'object' ? state : undefined;
  const panel = useRef<HTMLDivElement>(null);
  useEffect(() => { if (report) panel.current?.scrollIntoView({ block: 'nearest' }); }, [report]);
  const run = async () => {
    if (state === 'pending') return;
    if (report) { setState(undefined); return; }
    setState('pending');
    try {
      const data = await api.diagnose(...range);
      setState(data.schema === 'osko.diagnose.v1' && data.from_ts === range[0] && data.to_ts === range[1] ? data : 'failed');
    } catch { setState('failed'); }
  };
  return <div ref={panel} className="hairline-t py-2 scroll-my-3">
    <div className="flex flex-wrap items-center gap-2">
      <button className="action" onClick={run} disabled={state === 'pending'} aria-expanded={!!report} aria-controls="range-brief">
        {report ? text('Close diagnosis', '收起诊断') : text('Diagnose selection', '诊断整段')}
      </button>
      <span className="font-mono-num">{interval(range, true)}</span>
      <span className="ml-auto hint" role="status">
        {state === 'pending' ? text('Checking coverage…', '核对采样覆盖中…') :
          state === 'failed' ? text('Cannot read this interval. Check the recorder and retry.', '无法读取此区间，请在设置中自检后重试。') :
          report ? text(`Observed ${report.covered_secs} s · Estimated ${report.estimated_secs} s · Unknown ${report.unknown_secs} s`,
            `观测 ${report.covered_secs} 秒 · 旧版估算 ${report.estimated_secs} 秒 · 盲区 ${report.unknown_secs} 秒`) :
          text('Check coverage and the prior 7d baseline. Replay shows only the midpoint.', '核对覆盖、盲区和此前 7 天基线。中点回放仅查看单个时刻。')}
      </span>
    </div>
    <div id="range-brief">{report && <div className="mt-2"><BriefPanel key={lang} brief={report} lang={lang} /></div>}</div>
  </div>;
}

export const TimelineView: React.FC<Props> = ({
  lang, refreshTick, onReplay, initialHours = 1, onHoursChange, initialBrush = null, onBrush,
}) => {
  const text = (en: string, zh: string) => t(lang, en, zh);
  const [hours, setHours] = useState(() => RANGES.some((r) => r.hours === initialHours) ? initialHours : 1);
  const [bundle, setBundle] = useState<TimelineBundle | null>(null);
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);
  const [highlight, setHighlight] = useState<string | null>(null);
  const [brush, setBrush] = useState<Range | null>(initialBrush);
  const [result, setResult] = useState<SelectionResult | null>(null);
  const [error, setError] = useState('');
  const request = useRef(0);
  const dragging = useRef(false);

  // Unknown ranges must match a fresh plot before any summary is requested.
  const [restored] = useState(() => initialBrush && pinnedPlots.get(initialBrush));
  const plot = bundle ?? (brush && restored?.hours === hours ? restored : null);
  usePolling(useCallback(async () => {
    if (dragging.current) return;
    const id = ++request.current;
    try {
      const data = await api.getTimeline(hours, 240);
      if (id !== request.current) return;
      setBundle(data);
      setError('');
    } catch (e) {
      if (id !== request.current) return;
      setBundle(null);
      setError(String(e));
    }
  }, [hours, refreshTick]), 5000, !brush || !plot);

  const pts = plot?.points ?? [];
  // The database rounds bucket starts down, including the first partial bucket.
  const timestamps = useMemo(() => plot?.points.map((p) => Math.max(p.ts, plot.from_ts)) ?? [], [plot]);
  const lo = brush ? timestamps.indexOf(brush[0]) : -1;
  const hi = brush ? timestamps.indexOf(brush[1]) : -1;
  const indices: Range | null = lo >= 0 && hi > lo ? [lo, hi] : null;
  const selection = indices ? brush : null;

  const changeBrush = useCallback((next: Range | null) => {
    if (next?.[0] === brush?.[0] && next?.[1] === brush?.[1]) return;
    if (next) ++request.current;
    setBrush(next);
    onBrush?.(next);
  }, [brush, onBrush]);

  useEffect(() => {
    if (!plot || !brush) return;
    if (!selection) { changeBrush(null); return; }
    pinnedPlots.set(selection, { hours, points: plot.points, from_ts: plot.from_ts });
  }, [plot, hours, brush, selection, changeBrush]);

  useEffect(() => {
    if (!selection) return;
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      const key = { range: selection, tick: refreshTick, queriedAt: Math.floor(Date.now() / 1000) };
      try {
        const data = await api.getWindowSummary(selection[0], selection[1], 12);
        if (!cancelled) setResult({ ...key, data });
      } catch (e) {
        if (!cancelled) setResult({ ...key, error: String(e) });
      }
    }, 150);
    return () => { cancelled = true; window.clearTimeout(timer); };
  }, [selection, refreshTick]);

  const changeHours = (next: number) => {
    if (next === hours) return;
    ++request.current;
    dragging.current = false;
    setBundle(null);
    setError('');
    setHoverIdx(null);
    setHighlight(null);
    changeBrush(null);
    setHours(next);
    onHoursChange?.(next);
  };

  // Match the request itself, not just its numbers: reselecting A after B must
  // not flash the older result for A, even before effect cleanup has run.
  const current = result?.range === selection && result.tick === refreshTick ? result : null;
  const data = current?.data;
  const summary = data && data.from_ts === selection?.[0] && data.to_ts === selection?.[1] ? data : null;
  const failure = error || current?.error || (data && !summary ? text('The returned time range did not match.', '返回的时间范围与选区不符。') : '');
  const pending = !failure && (!plot || (!!selection && !summary));
  const scope: Range | null = selection ?? (bundle && [bundle.from_ts, bundle.to_ts]);
  const scopeLabel = scope && interval(scope, !!selection);
  const replayTs = selection ? Math.floor((selection[0] + selection[1]) / 2) : timestamps.at(-1);
  const totals = selection ? summary?.totals : bundle?.totals;
  const apps = selection ? summary?.apps : bundle?.top_apps;
  // Short app queries use minute data. They may cover only the recent part of
  // a selection that straddles the retention cutoff, even if system totals exist.
  const minuteCutoff = (current?.queriedAt ?? 0) - MINUTE_HISTORY;
  const oldShortWindow = selection && selection[0] < minuteCutoff && selection[1] - selection[0] <= MINUTE_HISTORY;
  const samples = selection ? pts.slice(lo, hi) : pts;
  const power = samples.some((p) => Number.isFinite(p.power_watts));
  const disk = samples.length > 0 && samples.every((p) => p.physical_disk_available === true);
  const network = samples.some((p) => Number.isFinite(p.net_in_bps) && Number.isFinite(p.net_out_bps));
  const wh = power ? totals?.energy_wh : null;
  const metrics = [
    [text('Energy', '能耗'), fmtWh(wh)],
    [text('Peak power', '峰值功耗'), power ? fmtWatts(totals?.peak_power_watts) : '—'],
    [text('Physical read / write', '物理盘读 / 写'), totals && disk ? `${fmtBytes(totals.disk_read_bytes)} / ${fmtBytes(totals.disk_write_bytes)}` : '—'],
    [text('Network in / out', '网络接收 / 发送'), totals && network ? `${fmtBytes(totals.net_in_bytes)} / ${fmtBytes(totals.net_out_bytes)}` : '—'],
  ];

  const stepSeconds = Math.max(hours <= 0.25 ? 5 : hours <= 48 ? 60 : 3600, Math.floor(hours * 3600 / 240));
  const cursor = hoverIdx != null && pts[hoverIdx] ? hoverIdx : indices?.[1] ?? pts.length - 1;
  const point = pts[cursor];
  const tracks = useMemo(() => makeTracks(plot?.points ?? [], lang), [plot, lang]);
  const endDrag = () => { dragging.current = false; };

  return <div className="space-y-3 text-xs tabular-nums" onKeyDownCapture={(e) => {
    if (e.key === 'Escape' && brush) { e.stopPropagation(); changeBrush(null); setHoverIdx(null); }
  }}>
    <header className="flex items-center gap-3 flex-wrap">
      <h1 className="text-lg font-semibold">{text('Timeline', '时间线')}</h1>
      <div className="flex gap-1" role="group" aria-label={text('Time range', '时间跨度')}>
        {RANGES.map((r) => <button key={r.label} className="action" aria-pressed={hours === r.hours} onClick={() => changeHours(r.hours)}>{r.label}</button>)}
      </div>
      <div className="ml-auto flex gap-1.5">
        {brush && <button className="action" onClick={() => changeBrush(null)}>{text('Clear selection', '清除框选')}</button>}
        <button className="action" disabled={replayTs == null} onClick={() => replayTs != null && onReplay(replayTs)}>
          {selection ? text('Replay midpoint', '回放选区中点') : text('Replay last point', '回放末次采样')}
          {replayTs != null && <span className="font-mono-num">{stamp(replayTs)}</span>}
        </button>
      </div>
    </header>

    <section className="panel" aria-busy={pending}>
      <div className="flex items-center flex-wrap gap-x-3 gap-y-1 px-3 py-2 hairline-b">
        <h2 className={selection ? 'font-semibold text-[var(--teal)]' : 'font-semibold'}>{selection ? text('Selection', '选区合计') : text('Full range', '全区间合计')}</h2>
        {scopeLabel && <span className="font-mono-num">{scopeLabel}</span>}
        {selection && <span className="text-[var(--ink-muted)]">{text('Start included, end excluded', '左闭右开，含起点、不含终点')}</span>}
        <span className="ml-auto text-[var(--ink-muted)]" role="status">
          {pending ? text('Reading history…', '读取历史中…') : failure ? text('Read failed', '读取失败') :
            samples.length && !disk ? text('Physical disk counters incomplete', '物理盘计数不完整') :
            selection ? text('Time axis pinned', '已固定时间轴') : text('Updates every 5 s', '每 5 秒刷新')}
        </span>
      </div>
      <dl className="grid grid-cols-[1fr_1fr_1.8fr_1.8fr]">
        {metrics.map(([label, value]) => <div key={label} className="px-3 py-2 hairline-r last:border-r-0">
          <dt className="text-[var(--ink-muted)]">{label}</dt>
          <dd className="font-mono-num font-semibold whitespace-nowrap mt-1">{value}</dd>
        </div>)}
      </dl>
    </section>
    {failure && <p className="text-[var(--vermilion)] select-text break-words" role="alert">{failure}</p>}

    {point ? <section className="panel px-3" aria-label={text('Synchronized history', '同步历史曲线')}>
      <div className="flex flex-wrap gap-x-3 items-center py-2 hairline-b text-[var(--ink-muted)]">
        <span>{selection && cursor === hi ? text('End tick (excluded)', '右端刻度（不计入）') : hoverIdx != null ? text('Cursor', '光标') : text('Latest', '末次采样')}</span>
        <span className="font-mono-num text-[var(--ink)]">{stamp(timestamps[cursor])}</span>
        <span>GPU {pct(point.gpu_pct)}</span>
        <span className="ml-auto">{text('Drag or Shift + ←/→ to select · Esc to clear', '拖动或 Shift + ←/→ 框选 · Esc 清除')}</span>
      </div>
      {tracks.map(({ title, max, series }) => {
        const readings = series.map(({ values, format }) => {
          const value = values[cursor];
          return value == null || !Number.isFinite(value) ? '—' : format(value);
        });
        const emphasized = series.some((s) => s.label === highlight);
        const lines = emphasized ? series.map((s) => s.label === highlight ? s : { ...s, color: 'var(--rule-strong)' }) : series;
        const cursorLabel = series.map((s, i) => `${s.legend}: ${readings[i]}`).join(', ');
        return <figure key={title} className={`${columns} hairline-b`}>
          <figcaption className="space-y-1">
            <div className="flex items-center justify-between font-semibold">{title}{max && <span className="font-normal text-[var(--ink-muted)]">0–{max}%</span>}</div>
            {series.map(({ label, legend, color }, i) => series.length === 1 ?
              <strong key={label} className="block text-lg font-mono-num" style={{ color }}>{readings[i]}</strong> :
              <span key={label} tabIndex={0} onFocus={() => setHighlight(label)} onBlur={() => setHighlight(null)}
                onPointerEnter={() => setHighlight(label)} onPointerLeave={() => setHighlight(null)}
                className="flex gap-2 items-center whitespace-nowrap text-[var(--ink-secondary)] focus-visible:outline-2 focus-visible:outline-[var(--teal)]">
                <span aria-hidden="true" className="w-4 border-t-2" style={{ borderColor: color, borderStyle: i ? 'dashed' : 'solid' }} />
                {legend}<span className="ml-auto font-mono-num text-[var(--ink)]">{readings[i]}</span>
              </span>)}
          </figcaption>
          <div className="relative [&>svg]:relative" onPointerDownCapture={(e) => {
            if (e.isPrimary && e.button === 0) { ++request.current; dragging.current = true; }
          }} onPointerUpCapture={endDrag} onPointerCancelCapture={endDrag} onLostPointerCapture={endDrag}>
            {[25, 50, 75].map((x) => <span key={x} aria-hidden="true" className="absolute inset-y-0 hairline-r pointer-events-none" style={{ left: `${x}%` }} />)}
            <SparkChart series={lines} height={76} max={max} timestamps={timestamps} hoverIndex={hoverIdx ?? indices?.[1]} onHoverIndex={setHoverIdx}
              maxGapSeconds={Math.max(15, stepSeconds * 1.5)}
              cursorLabel={`${stamp(timestamps[cursor])}, ${cursorLabel}`} brushRange={indices}
              onBrushChange={(range) => changeBrush(range ? [timestamps[range[0]], timestamps[range[1]]] : null)} />
          </div>
        </figure>;
      })}
      <TimeAxis timestamps={timestamps} lang={lang} />
      {selection && <SelectionDiagnosis key={`${selection[0]}:${selection[1]}:${refreshTick}`} range={selection} lang={lang} />}
    </section> : bundle && <p className="panel p-4 hint">{text('No system samples in this period. Try a longer range.', '该时段没有系统采样，可切换到更长时间范围。')}</p>}

    {plot && <section className="panel px-3" aria-busy={pending}>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1 py-2 hairline-b">
        <h2 className="font-semibold">{selection ? text('Apps in selection', '选区内应用') : text('Apps in range', '区间内应用')}</h2>
        {scopeLabel && <span className="font-mono-num">{scopeLabel}</span>}
        <span className="ml-auto text-[var(--ink-muted)]">{text('App CPU: 100% = one core', '应用 CPU 按单核 100% 计')}</span>
      </div>
      {oldShortWindow && selection[1] > minuteCutoff && !!apps?.length && <p className="hint py-2 hairline-b">
        {text('App rows cover only the part within the last 48 hours.', '应用排行仅覆盖选区中最近 48 小时内的部分。')}
      </p>}
      {apps?.length ? <table className="readings table-fixed">
        <thead><tr>
          <th className="w-[34%]">{text('Application', '应用')}</th>
          <th>{text('CPU avg / peak', 'CPU 均值 / 峰值')}</th>
          <th>{text('Peak memory', '内存峰值')}</th>
          <th>{text('Logical I/O', '逻辑 I/O')}</th>
        </tr></thead>
        <tbody>{apps.map((app) => <tr key={app.app_key}>
          <td className="font-medium truncate" title={app.name}>{app.name}</td>
          <td>{pct(app.cpu_avg)} / {pct(app.cpu_peak)}</td>
          <td>{fmtBytes(app.mem_peak)}</td>
          <td>{fmtBytes(app.disk_bytes)}</td>
        </tr>)}</tbody>
      </table> : <p className="py-4 hint">
        {pending ? text('Reading app samples…', '读取应用采样中…') :
          failure ? text('Refresh to retry this selection.', '点击刷新以重试选区统计。') :
          oldShortWindow ? text('Only hourly aggregates remain beyond 48 hours. Select more than 48 hours to see the hourly app ranking.',
            '48 小时前只保留小时汇总。请框选超过 48 小时，查看按小时汇总的应用排行。') :
          text('No app samples in this interval.', '此区间没有应用采样。')}
      </p>}
    </section>}
  </div>;
};
