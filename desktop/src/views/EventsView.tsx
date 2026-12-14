import { useCallback, useEffect, useRef, useState } from 'react';
import { Bookmark, ChevronLeft, ChevronRight, Copy, History } from 'lucide-react';
import { api } from '../api';
import { BriefPanel } from '../components/BriefPanel';
import { SparkChart } from '../components/SparkChart';
import { episodeLabel, fmtBytes, fmtDuration, fmtPct as pct, fmtTime, fmtTimestamp, fmtWatts, localInput, t } from '../i18n';
import type { Episode, Lang, Replay, SystemEvent } from '../types';
import { usePolling } from '../usePolling';

interface Props {
  lang: Lang;
  target: number | null;
  onTarget: (ts: number | null) => void;
  refreshTick: number;
}

export function EventsView({ lang, target, onTarget, refreshTick }: Props) {
  const [days, setDays] = useState(7);
  const [filter, setFilter] = useState<'all' | 'critical' | 'bookmark'>('all');
  const [episodes, setEpisodes] = useState<Episode[] | null>(null);
  const [show, setShow] = useState(40);
  const [error, setError] = useState('');
  const [time, setTime] = useState(() => localInput(target ?? Math.floor(Date.now() / 1000)));
  const request = useRef(0);
  const text = (en: string, zh: string) => t(lang, en, zh);
  usePolling(useCallback(async () => {
    const id = ++request.current;
    try {
      const rows = await api.getEpisodes(days);
      if (request.current === id) { setEpisodes(rows); setError(''); }
    } catch (e) { if (request.current === id) setError(String(e)); }
  }, [days, refreshTick]), 30000);
  useEffect(() => { if (target != null) setTime(localInput(target)); }, [target]);
  const rows = episodes?.filter((e) => filter === 'all' || (filter === 'critical' ? e.severity === 'critical' : e.kind === 'bookmark')) ?? [];
  const ts = Date.parse(time) / 1000;
  const valid = Number.isInteger(ts) && ts >= 0 && ts <= Date.now() / 1000;
  const active = episodes?.find((e) => e.start_ts === target);
  return <div className="space-y-4">
    <form className="flex flex-wrap items-center justify-between gap-3" onSubmit={(e) => { e.preventDefault(); if (valid) onTarget(ts); }}>
      <h1 className="font-semibold text-lg">{text('Events & replay', '事件与回放')}</h1>
      <div className="flex items-center gap-2">
        <label className="hint" htmlFor="replay-time">{text('Local time', '本地时间')}</label>
        <input id="replay-time" className="field" type="datetime-local" step="1" required value={time} onChange={(e) => setTime(e.target.value)} />
        <button className="action" disabled={!valid}><History size={14} />{text('Replay', '回放现场')}</button>
      </div>
    </form>
    {target != null && <Scene key={`${target}:${refreshTick}`} lang={lang} ts={target} onTarget={onTarget} episode={active} />}
    <section className="panel overflow-hidden">
      <div className="flex flex-wrap gap-2 items-center p-3 hairline-b">
        {[1, 7, 30, 365].map((d) => <button key={d} className="action" aria-pressed={days === d} onClick={() => {
          if (days !== d) { ++request.current; setDays(d); setEpisodes(null); setError(''); setShow(40); }
        }}>{d}{text('d', ' 天')}</button>)}
        <div className="ml-auto flex gap-1.5" role="group" aria-label={text('Event filter', '筛选事件')}>
          {([['all', 'All', '全部'], ['critical', 'Critical', '严重'], ['bookmark', 'Bookmarks', '手动标记']] as const).map(([id, en, zh]) =>
            <button className="action" key={id} aria-pressed={filter === id} onClick={() => { setFilter(id); setShow(40); }}>
              {id === 'bookmark' && <Bookmark size={13} />}{text(en, zh)}
            </button>)}
        </div>
      </div>
      <div className="flex gap-4 items-center justify-between px-4 py-2 hint hairline-b">
        <span>{episodes ? text(`${rows.length} groups`, `${rows.length} 组记录`) : '—'}</span>
        <span>{text('Similar events within 5 min are grouped', '同类事件间隔不超过 5 分钟时合并')}</span>
      </div>
      {error ? <p className="p-4 hint" role="alert">{error}</p> : !rows.length ? <p className="p-5 hint">{episodes === null ? text('Loading…', '读取中…') : text('No matching records. Record a moment or pick a time above.', '此区间没有匹配记录。可以记录刚才，或按上方时间直接回放。')}</p> :
        rows.slice(0, show).map((item) => <button key={item.id} type="button" aria-pressed={item === active}
          onClick={(e) => { onTarget(item.start_ts); e.currentTarget.closest('main')?.scrollTo(0, 0); }}
          className="event-row w-full grid grid-cols-[152px_minmax(140px,1fr)_minmax(140px,1.6fr)_60px] items-center gap-3 px-4 py-3 hairline-b text-left text-xs hover:bg-[var(--surface)] aria-pressed:bg-[var(--teal-soft)]">
          <time className="font-mono-num" dateTime={new Date(item.start_ts * 1000).toISOString()}>{localInput(item.start_ts).slice(5).replace('T', ' ')}</time>
          <span className="font-medium" style={{ color: item.severity === 'critical' ? 'var(--vermilion)' : 'var(--ink)' }}>{episodeLabel(lang, item)}{item.count > 1 ? ` × ${item.count}` : ''}</span>
          <span className="hint truncate" title={item.kind === 'bookmark' ? item.summary : item.title}>{item.kind === 'bookmark' ? item.summary : item.primary_app_name ?? item.title}</span>
          <span className="font-mono-num text-right">{item.kind === 'bookmark' ? '—' : fmtDuration(item.end_ts - item.start_ts)}</span>
        </button>)}
      {rows.length > show && <button className="action m-3" onClick={() => setShow(show + 40)}>{text('Show more', '更多记录')}</button>}
    </section>
  </div>;
}

function Scene({ ts, lang, episode, onTarget }: { ts: number; lang: Lang; episode?: Episode; onTarget: Props['onTarget'] }) {
  const [scene, setScene] = useState<Replay>();
  const [logs, setLogs] = useState<SystemEvent[]>();
  const [error, setError] = useState('');
  const [logError, setLogError] = useState('');
  const [hover, setHover] = useState<number | null>(null);
  const [showBrief, setShowBrief] = useState(false);
  const text = (en: string, zh: string) => t(lang, en, zh);
  useEffect(() => {
    let current = true;
    api.replayAt(ts).then((v) => { if (current) setScene(v); }).catch((e) => { if (current) setError(String(e)); });
    api.getSystemEvents(ts).then((v) => { if (current) setLogs(v); }).catch((e) => { if (current) setLogError(String(e)); });
    return () => { current = false; };
  }, [ts]);
  const points = scene?.points ?? [];
  const step = scene?.resolution_secs || 60;
  const nearest = points.findIndex((p) => p.ts === scene?.brief.sample_ts);
  const point = points[hover ?? nearest];
  return <section className="panel p-4 space-y-3">
    <div className="flex flex-wrap gap-2 items-center">
      <strong className="font-mono-num text-sm">{fmtTimestamp(ts)}</strong>
      {scene?.saved && <span className="text-xs text-[var(--teal)]">{text('Saved samples', '已保存现场')}</span>}
      {!!point && <span className="hint">{text('Resolution', '采样粒度')} · {fmtDuration(step)}</span>}
      <div className="ml-auto flex items-center gap-1">
        <button className="action" aria-label={text('Earlier', '前一时段')} disabled={ts < step} onClick={() => onTarget(ts - step)}><ChevronLeft size={14} /></button>
        <button className="action" aria-label={text('Later', '后一时段')} disabled={ts + step > Date.now() / 1000} onClick={() => onTarget(ts + step)}><ChevronRight size={14} /></button>
        {scene && <button className="action" aria-expanded={showBrief} aria-controls="brief" onClick={() => setShowBrief(!showBrief)}>
          <Copy size={13} />{text('Diagnostic brief', '诊断摘要')}
        </button>}
        <button className="action" onClick={() => onTarget(null)}>{text('Close', '关闭回放')}</button>
      </div>
    </div>
    {showBrief && scene && <div id="brief"><BriefPanel key={lang} brief={scene.brief} lang={lang} /></div>}
    {episode && <p className="hint break-words select-text">{episodeLabel(lang, episode)} · {episode.kind === 'bookmark' ? episode.summary : `${episode.title} · ${fmtDuration(episode.end_ts - episode.start_ts)}`}</p>}
    {error ? <p role="alert" className="hint">{error}</p> : !scene ? <p className="hint">{text('Loading…', '正在读取现场…')}</p> : !point ?
      <p className="hint">{text('No samples cover this time. No activity inferred.', '没有覆盖这一时刻的采样，不能据此判断电脑处于空闲状态。')}</p> : <>
        <div className="flex flex-wrap items-baseline gap-x-5 gap-y-1 font-mono-num text-xs">
          <strong className="text-xl text-[var(--teal)]">CPU {pct(point.cpu_total)}</strong>
          <span>{fmtTime(point.ts, true)}:{String(new Date(point.ts * 1000).getSeconds()).padStart(2, '0')}</span>
          <span>GPU {pct(point.gpu_pct ?? null)}</span><span>{fmtBytes(point.mem_used)}</span><span>{fmtWatts(point.power_watts)}</span>
        </div>
        <SparkChart height={100} max={100} maxGapSeconds={Math.max(step * 1.5, 10)} timestamps={points.map((p) => p.ts)} hoverIndex={hover ?? nearest} onHoverIndex={setHover}
          cursorLabel={`${fmtTime(point.ts, true)} · CPU ${pct(point.cpu_total)}`}
          series={[{ label: 'CPU %', values: points.map((p) => p.cpu_total), color: 'var(--teal)', fill: false }]} />
        <div className="hint flex flex-wrap gap-4 font-mono-num">
          <span>{text('Mean CPU before', '之前 CPU 均值')} {pct(scene.before_cpu)}</span>
          <span>{text('After', '之后')} {pct(scene.after_cpu)}</span>
          <span>{text('Previous 7d baseline', '此前 7 天基线')} {pct(scene.baseline_cpu)}</span>
        </div>
        <p className="hint">{step < 60 ? text('Top sampled apps within 30s of the selected time', '选定时刻前后 30 秒内的主要应用') : text('Top sampled apps for the containing bucket', '所在聚合时段的主要应用')} · {text('100% = one core, not proof of cause', '单核 100%，相关性不代表因果')}</p>
        {scene.apps.length > 0 && <table className="readings"><thead><tr><th>{text('Application', '应用')}</th><th>CPU</th><th>{text('Peak memory', '内存峰值')}</th><th>{text('Logical I/O', '逻辑 I/O')}</th></tr></thead>
          <tbody>{scene.apps.slice(0, 6).map((app) => <tr key={app.app_key}><td>{app.name}</td><td>{pct(app.cpu_avg)}</td><td>{fmtBytes(app.mem_peak)}</td><td>{fmtBytes(app.disk_bytes)}</td></tr>)}</tbody>
        </table>}
      </>}
    <details className="text-xs">
      <summary className="cursor-pointer">{text('Windows events · ±5 min', 'Windows 系统事件 · 前后 5 分钟')} ({logs?.length ?? '—'})</summary>
      <div className="mt-2 space-y-1 select-text hint">
        {logError || (logs?.length === 0 ? text('No matching records.', '未找到相关记录。') : logs?.map((log, i) => <p key={i}>{fmtTime(log.ts)} · {log.provider} #{log.event_id} · {log.summary}</p>))}
      </div>
    </details>
  </section>;
}
