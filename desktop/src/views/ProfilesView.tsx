import { useCallback, useRef, useState } from 'react';
import { api } from '../api';
import { fmtBytes, fmtDeltaBytes, fmtDuration, fmtTime, t } from '../i18n';
import type { Lang, Profile } from '../types';
import { usePolling } from '../usePolling';

interface Props {
  lang: Lang;
  kind: Profile['kind'];
  refreshTick: number;
}

export function ProfilesView({ lang, kind, refreshTick }: Props) {
  const [days, setDays] = useState(7);
  const [sort, setSort] = useState<'cpu_avg' | 'mem_avg' | 'observed_secs' | 'io_bytes'>('mem_avg');
  const [rows, setRows] = useState<Profile[] | null>(null);
  const [selected, setSelected] = useState<string>();
  const [query, setQuery] = useState('');
  const [error, setError] = useState('');
  const [page, setPage] = useState(0);
  const req = useRef(0);
  const text = (en: string, zh: string) => t(lang, en, zh);
  const project = kind === 'project';
  usePolling(useCallback(async () => {
    const id = ++req.current;
    try {
      const profiles = await api.getProfiles(days);
      if (id === req.current) {
        setRows(profiles.filter((p) => p.kind === kind));
        setError('');
      }
    } catch (e) { if (id === req.current) setError(String(e)); }
  }, [days, kind, refreshTick]), 60000);
  const list = (rows ?? []).filter((r) => `${r.name} ${r.key}`.toLowerCase().includes(query.trim().toLowerCase()))
    .sort((a, b) => b[sort] - a[sort] || a.name.localeCompare(b.name));
  const pages = Math.max(1, Math.ceil(list.length / 25));
  const cursor = Math.min(page, pages - 1);
  const visible = list.slice(cursor * 25, (cursor + 1) * 25);
  const item = visible.find((r) => r.key === selected) ?? visible[0];
  return <section className="space-y-3">
    <div className="flex flex-wrap gap-2 items-center">
      <input type="search" aria-label={text('Filter', '筛选')} className="field flex-1" placeholder={project ? text('Project directory', '搜索项目目录') : text('Application or path', '搜索应用或路径')}
        value={query} onChange={(e) => { setQuery(e.target.value); setPage(0); }} />
      {[1, 7, 30, 365].map((d) => <button key={d} className="action" aria-pressed={days === d} onClick={() => { if (d !== days) { setDays(d); setPage(0); setRows(null); } }}>{d}{text('d', ' 天')}</button>)}
      <select className="field" value={sort} aria-label={text('Rank by', '排序')} onChange={(e) => { setSort(e.target.value as typeof sort); setPage(0); setSelected(undefined); }}>
        <option value="mem_avg">{text('Mean memory', '平均内存')}</option><option value="cpu_avg">{text('Mean CPU', '平均 CPU')}</option>
        <option value="observed_secs">{text('Observed duration', '观测时长')}</option><option value="io_bytes">{text('Logical I/O', '逻辑 I/O')}</option>
      </select>
    </div>
    <p className="hint">{project ? text('Grouped by observed developer working directory. Not the entire repository.', '按开发进程可见的工作目录归组，不代表整个仓库。') : text('Group starts, not individual workers. A running app at collector startup is not counted as a launch.', '统计应用组启动，不重复计算子进程。采集器启动时已在运行的应用不计新启动。')} {text('CPU: 100% per core. Only observed periods count.', 'CPU 单核为 100%，仅统计实际观测区间。')}</p>
    {error ? <p className="hint" role="alert">{error}</p> : !item ? <p className="panel p-5 hint">{!rows ? text('Loading…', '读取中…') : query ? text('No matches.', '没有匹配结果。') : text('Profiles start with the upgraded collector. Wait for a completed minute; older Top lists are not usage records.', '画像从新版采集器启动后开始积累，请等待首个完整分钟。旧版排行不能还原运行时长。')}</p> : <>
      <div className="panel p-4 space-y-2">
        <div className="flex gap-3 items-baseline justify-between">
          <h2 className="text-lg font-semibold break-all">{item.name}</h2>
          <span className="hint shrink-0">{text('Last seen', '最近观测')} · {fmtTime(item.last_ts, true)}</span>
        </div>
        <p className="hint break-all select-text">{item.key}</p>
        <div className="flex flex-wrap gap-x-6 gap-y-2 text-xs font-mono-num">
          <span>{text('CPU peak', 'CPU 峰值')} <strong>{item.cpu_peak.toFixed(1)}%</strong></span>
          <span>{text('Peak memory', '内存峰值')} <strong>{fmtBytes(item.mem_peak)}</strong></span>
          <span>{text('Observed starts', '启动次数')} <strong>{item.starts}</strong></span>
          {!project && <span>{text('Version', '版本')} <strong>{item.version ?? '—'}</strong> · {text('Changes', '变更')} {item.version_changes}</span>}
        </div>
        <div className="hint hairline-t pt-2 flex flex-wrap gap-x-5 gap-y-1">
          <span>{text(`vs previous ${days}d`, `对比此前 ${days} 天`)}</span>
          {item.previous_cpu_avg == null || item.previous_mem_avg == null ? <span>{text('No comparable observation yet', '暂无可对比的上一周期记录')}</span> : <>
            <span>CPU {item.cpu_avg > item.previous_cpu_avg ? '+' : ''}{(item.cpu_avg - item.previous_cpu_avg).toFixed(1)} {text('pp', '个百分点')}</span>
            <span>{text('Memory', '平均内存')} {fmtDeltaBytes(item.mem_avg - item.previous_mem_avg)}</span>
            {item.previous_version && item.version && item.previous_version !== item.version && <span>{item.previous_version} → {item.version}</span>}
          </>}
        </div>
      </div>
      <div className="panel p-2 overflow-x-auto">
        <table className="readings">
          <thead><tr><th>{project ? text('Project', '项目') : text('App', '应用')}</th><th>{text('Observed', '观测时长')}</th><th>{text('Mean CPU', '平均 CPU')}</th><th>{text('Mean memory', '平均内存')}</th><th>{text('Logical I/O', '逻辑 I/O')}</th></tr></thead>
          <tbody>{visible.map((p) => <tr key={p.key} className="cursor-pointer" onClick={() => setSelected(p.key)} style={{ backgroundColor: p.key === item.key ? 'var(--teal-soft)' : undefined }}>
            <td><button className="text-left truncate block max-w-[16rem]" title={p.key} aria-pressed={p.key === item.key} onClick={() => setSelected(p.key)}>{p.name}</button></td>
            <td>{fmtDuration(p.observed_secs)}</td><td>{p.cpu_avg.toFixed(1)}%</td><td>{fmtBytes(p.mem_avg)}</td><td>{fmtBytes(p.io_bytes)}</td>
          </tr>)}</tbody>
        </table>
        {pages > 1 && <div className="flex gap-3 items-center justify-end mt-3">
          <button className="action" disabled={!cursor} onClick={() => setPage(cursor - 1)}>{text('Previous', '上一页')}</button>
          <span className="hint font-mono-num">{cursor + 1} / {pages}</span>
          <button className="action" disabled={cursor + 1 >= pages} onClick={() => setPage(cursor + 1)}>{text('Next', '下一页')}</button>
        </div>}
      </div>
    </>}
  </section>;
}
