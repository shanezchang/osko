import { useCallback, useState } from 'react';
import { ChevronRight, CircleAlert, Bookmark, ArrowUpRight } from 'lucide-react';
import { api } from '../api';
import { SparkChart } from '../components/SparkChart';
import { episodeLabel, fmtBytes, fmtDeltaBytes, fmtDuration, fmtRate, fmtTemp, fmtTime, fmtWatts, t } from '../i18n';
import type { DailyEnergyRow, Episode, Lang, LiveSnapshot, MemoryGrowthEntry, NavTab, TimelineBundle } from '../types';
import { usePolling } from '../usePolling';
import { initialTariff, localDay, wallKwh } from './EnergyView';

interface Props {
  lang: Lang;
  snapshot: LiveSnapshot;
  timeline15m: TimelineBundle | null;
  growth1h: MemoryGrowthEntry[];
  onNavigate: (tab: NavTab) => void;
  episodes: Episode[] | null;
  onReplay: (ts: number) => void;
  refreshTick: number;
}

const percent = (n?: number | null) => n == null ? '—' : `${n.toFixed(1)}%`;
const ram = (used: number, total: number) => total > 0 ? used / total * 100 : null;

function Today({ lang, refreshTick, onOpen }: { lang: Lang; refreshTick: number; onOpen: () => void }) {
  const [row, setRow] = useState<DailyEnergyRow>();
  const [failed, setFailed] = useState(false);
  const [tariff] = useState(initialTariff);
  usePolling(useCallback(async () => {
    try {
      const ledger = await api.getEnergyLedger(1);
      setRow(ledger.daily.find((d) => d.day === localDay(new Date())));
      setFailed(false);
    } catch { setFailed(true); }
  }, [refreshTick]), 60_000);
  const kwh = failed ? null : wallKwh(row);
  return <button className="today" onClick={onOpen}>
    <span className="inline-flex items-center gap-1">{t(lang, 'Today · est. wall', '今日用电估算')} <ArrowUpRight size={14} /></span>
    <span className="font-mono-num text-sm font-semibold">{kwh == null ? '—' : `${kwh.toFixed(3)} kWh`}</span>
    <span className="hint font-mono-num">{kwh == null ? t(lang, 'View ledger', '查看账单') : `≈ ¥${(kwh * tariff).toFixed(2)}`}</span>
  </button>;
}

export function OverviewView({ lang, snapshot, timeline15m, growth1h, onNavigate, episodes, onReplay, refreshTick }: Props) {
  const { host, hardware, groups, dev_services, daemon, coverage } = snapshot;
  const text = (en: string, zh: string) => t(lang, en, zh);
  const [channel, setChannel] = useState(0);
  const [hover, setHover] = useState<number | null>(null);
  const [growth, setGrowth] = useState(false);
  const { recent } = daemon;
  const writing = daemon.last_persisted_ts != null && Math.abs(host.ts - daemon.last_persisted_ts) <= 10;
  const concerns = [
    !writing && text('Recording delayed', '采样写入延迟'),
    host.mem_pressure >= 2 && text('Memory pressure', '内存压力升高'),
    host.thermal_level >= 2 && text('Thermal pressure', '温度升高'),
    host.cpu_total >= 80 && text('High CPU load', 'CPU 负载较高'),
  ].filter(Boolean);
  const pts = timeline15m?.points ?? [];
  const sample = hover == null ? null : pts[hover];
  const channels = [
    { label: 'CPU', color: 'var(--cpu)', value: host.cpu_total, values: pts.map((p) => p.cpu_total), format: percent, max: 100 },
    { label: text('Memory', '内存'), color: 'var(--ram)', value: ram(host.mem_used, host.mem_physical), values: pts.map((p) => ram(p.mem_used, p.mem_physical)), format: percent, max: 100 },
    { label: 'GPU', color: 'var(--gpu)', value: host.gpu_pct, values: pts.map((p) => p.gpu_pct), format: percent, max: 100 },
    { label: text('Core power', '核心功耗'), color: 'var(--power)', value: host.power_watts, values: pts.map((p) => p.power_watts), format: fmtWatts, max: undefined },
  ];
  const active = channels[channel];
  const hasTrend = active.values.filter((v) => v != null).length >= 2;
  const detail = [
    `${host.cores_total} ${text('threads', '线程')} · ${text('User', '用户')} ${percent(host.cpu_user)} · ${text('System', '系统')} ${percent(host.cpu_system)} · ${fmtTemp(host.cpu_temp_c)}`,
    `${fmtBytes(host.mem_used)} / ${fmtBytes(host.mem_physical)} · ${text('Page file', '分页文件')} ${host.pagefile_available ? fmtBytes(host.swap_used) : '—'}`,
    `${hardware.gpu_name ?? 'GPU'} · ${fmtTemp(host.gpu_temp_c)} · ${host.gpu_mem == null ? '—' : fmtBytes(host.gpu_mem)}`,
    `CPU ${fmtWatts(host.cpu_power_watts)} · GPU ${fmtWatts(host.gpu_power_watts)}`,
  ][channel];
  const timestamps = timeline15m ? pts.map((p) => Math.max(p.ts, timeline15m.from_ts)) : [];
  const events = episodes?.slice(0, 6) ?? [];
  const listeners = dev_services.filter((s) => s.ports.length).length;
  const top = growth ? growth1h.slice(0, 5) : groups.slice(0, 5);
  const chartLabel = sample && hover != null ? `${fmtTime(sample.ts)} · ${active.label} ${active.format(active.values[hover])}` : null;
  const current = text('Live', '实时');

  return <div className="overview">
    <section className="overview-heading">
      <div className="min-w-0">
        <h1 className="flex items-center gap-2.5 font-semibold text-xl tracking-tight">
          <span className="status-lamp" style={{ backgroundColor: concerns.length ? 'var(--amber)' : 'var(--teal)' }} />
          {concerns.join(' · ') || text('Normal load', '当前负载平稳')}
        </h1>
        <p className="hint mt-1.5">
          {text('Last 24h', '近 24 小时')} · {text('Mean CPU', '平均 CPU')} <b>{percent(recent?.mean_cpu)}</b> · {text('Mean RAM', '平均内存')} <b>{recent?.mean_ram == null ? '—' : fmtBytes(recent.mean_ram)}</b>
          {recent && <span title={text('Minutes with at least one sample', '至少有一个样本的分钟数')}> · {text('Recorded', '有记录')} {recent.minutes} / 1440 min</span>}
        </p>
      </div>
      <Today lang={lang} refreshTick={refreshTick} onOpen={() => onNavigate('power')} />
    </section>
    {!!daemon.write_failures && <button className="text-[var(--vermilion)] underline text-xs" onClick={() => onNavigate('settings')}>{text('Write failures since launch', '启动后写入失败')} × {daemon.write_failures}</button>}
    <div className="overview-grid">
      <section className="panel overview-chart min-w-0">
        <div className="section-title"><h2>{text('Last 15 minutes', '最近 15 分钟')}</h2><button className="text-action" onClick={() => onNavigate('timeline')}>{text('Timeline', '打开时间线')}<ChevronRight size={14} /></button></div>
        <div className="channel-strip" role="group" aria-label={text('Metric', '监测指标')}>
          {channels.map((c, i) => <button key={i} aria-pressed={channel === i} onClick={() => { setChannel(i); setHover(null); }}
            style={{ borderBottomColor: channel === i ? c.color : 'transparent' }}>
            <span>{c.label}</span>
            <strong className="font-mono-num" style={{ color: channel === i ? c.color : undefined }}>{c.format(c.value)}</strong>
          </button>)}
        </div>
        <div className="px-4 py-3">
          <div className="flex justify-between gap-3 items-baseline text-xs min-h-6">
            <span className="font-mono-num font-semibold" style={{ color: active.color }}>{chartLabel ?? `${current} · ${fmtTime(host.ts)}`}</span>
            {hasTrend && <span className="hint">{text('Click or press Enter to replay', '点击或按 Enter 回放')}</span>}
          </div>
          {hasTrend ? <>
            <SparkChart height={126} timestamps={timestamps} max={active.max} maxGapSeconds={15} hoverIndex={hover} onHoverIndex={setHover}
              onInspect={(i) => onReplay(timestamps[i])} cursorLabel={chartLabel ?? undefined}
              series={[{ label: active.label, color: active.color, values: active.values }]} />
            <div className="flex justify-between hint font-mono-num">
              <span>{fmtTime(timestamps[0])}</span><span>{fmtTime(timestamps[timestamps.length - 1])}</span>
            </div>
          </> : <p className="hint min-h-36 grid place-items-center">{timeline15m ? text('Waiting for enough readings to plot this metric.', '该指标样本还不足以绘制趋势。') : text('Waiting for history…', '等待读取历史…')}</p>}
        </div>
        <button className="w-full flex items-center justify-between text-left gap-2 hairline-t py-2.5 px-4 text-xs text-[var(--ink-secondary)] hover:bg-[var(--surface)]" onClick={() => onNavigate((['hardware', 'memory', 'hardware', 'power'] as const)[channel])}>
          <span className="truncate" title={detail}>{current} · {detail}</span><ChevronRight size={14} />
        </button>
      </section>
      <section className="panel overflow-hidden">
        <div className="section-title"><h2>{text('Events · 24h', '近 24 小时事件')} <span className="hint">{episodes?.length ?? '—'}</span></h2><button className="text-action" onClick={() => onNavigate('events')}>{text('View all', '全部事件')}<ChevronRight size={14} /></button></div>
        {events.length === 0 && <p className="p-4 hint">{episodes ? text('No recorded events. Use Record to save a moment.', '暂无事件。遇到卡顿时可用「记录刚才」保留现场。') : text('Waiting for events…', '等待读取事件…')}</p>}
        {events.map((e) => <button key={e.id} className="event-link" onClick={() => onReplay(e.start_ts)}>
          {e.kind === 'bookmark' ? <Bookmark size={15} color="var(--teal)" /> : <CircleAlert size={15} color={e.severity === 'critical' ? 'var(--vermilion)' : 'var(--amber)'} />}
          <span className="min-w-0"><span className="block truncate font-medium">{episodeLabel(lang, e)}{e.count > 1 && ` × ${e.count}`}</span>
            <span className="block truncate hint">{e.kind === 'bookmark' ? e.summary || text('Saved scene', '已保存现场') : [e.primary_app_name, fmtDuration(e.end_ts - e.start_ts)].filter(Boolean).join(' · ')}</span></span>
          <time className="font-mono-num hint" dateTime={new Date(e.start_ts * 1000).toISOString()}>{fmtTime(e.start_ts)}</time>
        </button>)}
      </section>
      <section className="panel overflow-hidden">
        <div className="section-title flex-wrap">
          <div className="flex gap-4" role="group" aria-label={text('App ranking', '应用排行')}>
            <button className="list-switch" aria-pressed={!growth} onClick={() => setGrowth(false)}>{text('Top CPU · 30s', 'CPU 占用 · 30 秒')}</button>
            <button className="list-switch" aria-pressed={growth} onClick={() => setGrowth(true)}>{text('Memory change · 1h', '内存变化 · 1 小时')}</button>
          </div>
          <button className="text-action" onClick={() => onNavigate(growth ? 'memory' : 'processes')}>{text('Details', '查看详情')}<ChevronRight size={14} /></button>
        </div>
        {top.length === 0 ? <p className="p-4 hint">{text('Not enough observations yet.', '样本还不足以比较。')}</p> : <table className="readings overview-rank">
          <thead><tr><th>{text('Application', '应用')}</th><th>{growth ? text('Current RAM', '当前内存') : text('CPU · 100% per core', 'CPU · 单核 100%')}</th><th>{growth ? text('Change', '净变化') : text('RAM', '内存')}</th></tr></thead>
          <tbody>{top.map((row) => <tr key={'key' in row ? row.key : row.app_key}>
            <td className="truncate max-w-40" title={row.name}>{row.name}</td>
            <td className="font-mono-num">{'cpu_30s' in row ? percent(row.cpu_30s) : fmtBytes(row.end_bytes)}</td>
            <td className="font-mono-num">{'mem_bytes' in row ? fmtBytes(row.mem_bytes) : fmtDeltaBytes(row.delta_bytes)}</td>
          </tr>)}</tbody>
        </table>}
      </section>
      <section className="panel overflow-hidden">
        <div className="section-title"><h2>{text('This device', '本机设备')}</h2><button className="text-action" onClick={() => onNavigate('hardware')}>{text('Hardware', '硬件详情')}<ChevronRight size={14} /></button></div>
        <div className="p-4 space-y-1">
          <p className="text-sm font-medium truncate" title={hardware.chip_name}>{hardware.chip_name}</p>
          <p className="hint truncate" title={hardware.gpu_name ?? undefined}>{hardware.gpu_name ?? '—'}</p>
          <p className="hint">{coverage.total_processes} {text('processes', '个进程')} · {text('Sample', '采集')} {coverage.sample_ms.toFixed(1)} ms</p>
        </div>
        <button className="device-link" onClick={() => onNavigate('storage')}><span>{text('Available', '磁盘剩余')}</span><b>{host.disk_total_bytes ? fmtBytes(host.disk_avail_bytes) : '—'}</b></button>
        <button className="device-link" onClick={() => onNavigate('storage')}><span>{text('Down / up', '下载 / 上传')}</span><b>{fmtRate(host.net_in_bps)} / {fmtRate(host.net_out_bps)}</b></button>
        <button className="device-link" onClick={() => onNavigate('developer')}><span>{text('Listening services', '监听服务')}</span><b>{listeners}</b></button>
      </section>
    </div>
  </div>;
}
