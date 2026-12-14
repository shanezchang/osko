import { memo, useRef, useState } from 'react';
import { Copy } from 'lucide-react';
import { fmtBytes, fmtPct as pct, fmtTimestamp as stamp, fmtWatts, fmtWh, t } from '../i18n';
import type { Diagnosis, Lang, ReplayBrief } from '../types';

type Brief = ReplayBrief | Diagnosis;
const interval = ({ from_ts, to_ts }: Diagnosis['gaps'][number]) => `[${stamp(from_ts)}, ${stamp(to_ts)})`;
const seconds = (n: number | null) => n == null ? '—' : `${n} s`;

function rangeLines(d: Diagnosis, lang: Lang) {
  const text = (en: string, zh: string) => t(lang, en, zh);
  const tier = (id: string) => id === 'hot' ? text('samples', '高频') : id === 'minute' ? text('minute', '分钟') : id === 'hour' ? text('hour', '小时') : id;
  const source = (id: string | null) => id ? ` (${tier(id)})` : '';
  const bucketMemory = d.memory_peak_tier === 'minute' || d.memory_peak_tier === 'hour';
  const truncated = d.gap_count > d.gaps.length ? text(` (first ${d.gaps.length} shown)`, `（仅列前 ${d.gaps.length} 段）`) : '';
  return [
    `${text('Observed', '观测覆盖')} ${seconds(d.covered_secs)} · ${text('Legacy estimate', '旧版估算')} ${seconds(d.estimated_secs)} · ${text('Unknown', '盲区')} ${seconds(d.unknown_secs)}`,
    `${text('Source tiers', '来源层')} ${d.tiers.map(tier).join(' / ') || '—'} · ${text('Incidents', '事件数')} ${d.incident_count} · ${text('Located gaps', '可定位缺口')} ${d.gap_count}${truncated}`,
    d.covered_secs === 0 && (d.estimated_secs > 0 ? text('Coverage is estimated only.', '仅有旧版覆盖估算。') :
      d.tiers.length ? text('Isolated readings do not establish continuous coverage.', '零散读数不能证明连续覆盖。') : text('No system observations. Load unknown.', '整段无系统观测，负载未知。')),
    `${text('Host CPU mean', '整机 CPU 均值')} ${pct(d.host_cpu_avg_pct)} · ${text('Peak', '峰值')} ${pct(d.host_cpu_peak_pct)}${source(d.host_cpu_peak_tier)} · ${text('Prior 7d baseline', '此前 7 天基线')} ${pct(d.baseline_cpu_pct)}`,
    `${text('CPU in adjacent equal windows, before / after', '前 / 后等长窗口 CPU')} ${pct(d.before_cpu_pct)} / ${pct(d.after_cpu_pct)}`,
    `${bucketMemory ? text('Highest bucket mean memory', '内存分桶均值最高值') : text('Peak memory', '内存峰值')} ${d.memory_peak_bytes == null ? '—' : fmtBytes(d.memory_peak_bytes)}${source(d.memory_peak_tier)}`,
    `${text('Peak component power', '核心功耗峰值')} ${fmtWatts(d.power_peak_w)}${source(d.power_peak_tier)} · ${text('Peak time', '峰值时间')} ${stamp(d.power_peak_ts)}`,
    `${text('Component energy', '核心能耗')} ${fmtWh(d.energy_wh)} · ${text('Of which estimated', '其中旧版估算')} ${fmtWh(d.estimated_wh)} · ${text('Power measured for', '功耗实测时长')} ${seconds(d.measured_secs)}`,
    text('Legacy estimates are not measurements. Unknown time can include unlocated gaps within buckets.', '旧版估算不是实测。盲区时长可能含分桶内无法定位的缺测。'),
  ];
}

function briefText(brief: Brief, lang: Lang) {
  const text = (en: string, zh: string) => t(lang, en, zh);
  const range = brief.schema === 'osko.diagnose.v1';
  const title = range ? `${text('Interval diagnosis', '整段诊断')} ${interval(brief)} · ${text('start included, end excluded', '左闭右开')}`
    : `${text('Point replay', '单点回放')} ${stamp(brief.ts)}`;
  return [
    `Osko · ${title} (${Intl.DateTimeFormat().resolvedOptions().timeZone})`,
    ...(range ? rangeLines(brief, lang) : brief.sample_ts == null ? [text('No recording at this time. Load unknown.', '该时刻没有采样，负载未知。')] : [
      `${text('Sample / bucket start', '样本或聚合起点')} ${stamp(brief.sample_ts)} · ${text('Resolution', '粒度')} ${brief.resolution_secs}s`,
      `${text('Host CPU', '整机 CPU')} ${pct(brief.host_cpu_pct)} · GPU ${pct(brief.gpu_pct)} · ${text('Memory', '内存')} ${brief.memory_bytes == null ? '—' : fmtBytes(brief.memory_bytes)} · ${fmtWatts(brief.power_watts)}`,
      `${text('CPU before / after / previous 7d', 'CPU 之前 / 之后 / 此前 7 天')} ${pct(brief.before_cpu)} / ${pct(brief.after_cpu)} / ${pct(brief.baseline_cpu)}`,
      brief.apps_from_ts != null && brief.apps_to_ts != null && `${text('App window', '应用观察窗')} ${stamp(brief.apps_from_ts)} – ${stamp(brief.apps_to_ts)}`,
    ]),
    text('— means unknown, not zero.', '— 表示未知，不等于零。'),
    brief.apps.length ? text('Concurrent apps · 100% per core, not evidence of cause', '同期应用 · 单核 100%，不能据此判定原因') : text('No shareable app observations.', '无可分享的同期应用记录。'),
    ...brief.apps.map((a) => `${a.name} · ${text('Mean CPU', 'CPU 均值')} ${pct(a.cpu_avg)} · ${text('Peak memory', '内存峰值')} ${fmtBytes(a.mem_peak)}`),
    ...(range ? brief.gaps.map((gap) => `${text('Gap', '缺口')} ${interval(gap)}`) : []),
  ].filter(Boolean).join('\n');
}

// Both formats are projections of the same allowlisted Rust response, never the full scene or timeline.
export const BriefPanel = memo(function BriefPanel({ brief, lang }: { brief: Brief; lang: Lang }) {
  const [format, setFormat] = useState<'text' | 'json'>('text');
  const [result, setResult] = useState<'copying' | 'copied' | 'manual' | null>(null);
  const preview = useRef<HTMLTextAreaElement>(null);
  const text = (en: string, zh: string) => t(lang, en, zh);
  const range = brief.schema === 'osko.diagnose.v1';
  const value = format === 'json' ? JSON.stringify(brief, null, 2) : briefText(brief, lang);
  const copy = async () => {
    setResult('copying');
    try {
      await navigator.clipboard.writeText(value);
      setResult('copied');
    } catch {
      preview.current?.focus();
      preview.current?.select();
      setResult('manual');
    }
  };
  return <div className="panel-subtle p-3 space-y-2">
    <div className="flex flex-wrap gap-2 items-center">
      {(['text', 'json'] as const).map((id) => <button key={id} type="button" className="action" aria-pressed={format === id}
        disabled={result === 'copying'} onClick={() => { setFormat(id); setResult(null); }}>{id === 'text' ? text('Text', '文本') : 'JSON'}</button>)}
      <span className="hint ml-auto" role="status">{result === 'copied' ? text('Copied', '已复制') : result === 'manual' ? text('Press Ctrl+C to copy', '按 Ctrl+C 手动复制') : ''}</span>
      <button type="button" className="action primary" onClick={copy} disabled={result === 'copying'}><Copy size={14} aria-hidden />{text('Copy brief', '复制摘要')}</button>
    </div>
    <textarea key={format} ref={preview} className="field font-mono-num w-full resize-y leading-relaxed" rows={range ? 17 : 7} readOnly spellCheck={false}
      aria-label={text('Brief preview', '摘要预览')} value={value} />
    <p className="hint">{range ? text('Covers the entire selection, not just the midpoint. ', '针对整段选区，不是中点回放。') : text('Uses the selected time, not the hover cursor. ', '以选定时刻为准，不随悬停变化。')}
      {text('Includes app names, not paths, PIDs, notes or logs. Only copied on request.', '含应用名称，不含路径、PID、备注或系统日志。仅手动复制，不上传。')}</p>
  </div>;
});
