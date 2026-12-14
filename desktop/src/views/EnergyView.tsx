import { memo, useCallback, useRef, useState } from 'react';
import { Calendar, ChevronLeft, ChevronRight, Zap } from 'lucide-react';
import { api } from '../api';
import { SparkChart } from '../components/SparkChart';
import { fmtDuration, fmtTime, fmtWatts, t } from '../i18n';
import type { EnergyLedger, Lang, LiveSnapshot, MonthlyEnergyRow } from '../types';
import { usePolling } from '../usePolling';

interface Props {
  lang: Lang;
  snapshot: LiveSnapshot | null;
  refreshTick: number;
}

type Period = 'day' | 'month' | 'year';
type Reading = Omit<MonthlyEnergyRow, 'month' | 'days'>;
type Bill = Pick<Reading, 'energy_wh' | 'measured_secs' | 'estimated_secs'>;
const LENGTH = { day: 10, month: 7, year: 4 };
const MAX_DAYS = 3650; // get_energy_ledger caps daily rows; monthly rows span the full archive.

export function localDay(date: Date) {
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;
}

// Ledger keys are local calendar dates. Shift their fields in UTC to avoid DST and month-end rollover.
function shift(key: string, step: number) {
  const [year, month = 1, day = 1] = key.split('-').map(Number);
  const date = new Date(Date.UTC(year, month - 1, day));
  if (key.length === LENGTH.year) date.setUTCFullYear(year + step);
  else if (key.length === LENGTH.month) date.setUTCMonth(month - 1 + step);
  else date.setUTCDate(day + step);
  return date.toISOString().slice(0, key.length);
}

function timestamp(ts?: number | null) {
  return ts == null ? '—' : `${localDay(new Date(ts * 1000))} ${fmtTime(ts)}`;
}

function amount(n: number | null | undefined, places: number) {
  if (n == null || !Number.isFinite(n)) return '—';
  const min = 10 ** -places;
  return n > 0 && n < min ? `<${min.toFixed(places)}` : n.toFixed(places);
}

function wh(value?: number | null) {
  return value == null ? '—' : `${amount(value, 1)} Wh`;
}

function delta(value: number, places: number) {
  const rounded = Number(value.toFixed(places));
  return `${rounded > 0 ? '+' : ''}${rounded.toFixed(places)}`;
}

function coverage(row?: Bill) {
  return row ? row.measured_secs + row.estimated_secs : 0;
}

export function wallKwh(row?: Bill) {
  const seconds = coverage(row);
  return row && seconds > 0 ? (row.energy_wh + 30 * seconds / 3600) / 0.87 / 1000 : null;
}

function measuredWh(row?: Reading) {
  return row && row.measured_secs > 0 ? Math.max(0, row.energy_wh - row.estimated_wh) : null;
}

function averageW(row?: Reading) {
  const value = measuredWh(row);
  return row && value != null ? value * 3600 / row.measured_secs : null;
}

function yearReading(ledger: EnergyLedger, year: string): Reading | undefined {
  const rows = ledger.monthly.filter((r) => r.month.startsWith(`${year}-`));
  if (!rows.length) return undefined;
  const sum = (field: 'energy_wh' | 'estimated_wh' | 'active_secs' | 'measured_secs' | 'estimated_secs' | 'idle_secs' | 'busy_secs') =>
    rows.reduce((total, row) => total + row[field], 0);
  // A missing channel differs from one that measured zero, also when an entire year is missing it.
  const channel = (field: 'cpu_wh' | 'gpu_wh' | 'idle_wh' | 'active_wh') =>
    rows.reduce<number | null>((total, row) => row[field] == null ? total : (total ?? 0) + row[field], null);
  const peak = rows.reduce((best, row) => (row.power_peak_w ?? -1) > (best.power_peak_w ?? -1) ? row : best);
  return {
    energy_wh: sum('energy_wh'), estimated_wh: sum('estimated_wh'),
    active_secs: sum('active_secs'), measured_secs: sum('measured_secs'), estimated_secs: sum('estimated_secs'),
    cpu_wh: channel('cpu_wh'), gpu_wh: channel('gpu_wh'),
    idle_wh: channel('idle_wh'), active_wh: channel('active_wh'),
    idle_secs: sum('idle_secs'), busy_secs: sum('busy_secs'),
    power_peak_w: peak.power_peak_w, peak_ts: peak.peak_ts,
  };
}

function reading(ledger: EnergyLedger, key: string): Reading | undefined {
  if (key.length === LENGTH.year) return yearReading(ledger, key);
  if (key.length === LENGTH.month) return ledger.monthly.find((r) => r.month === key);
  return ledger.daily.find((r) => r.day === key);
}

// A manual refresh or a change of date range can replace the polling task while an IPC is pending.
function useReading<T>(query: () => Promise<T>, interval: number) {
  const [state, setState] = useState<{ data?: T; failed: boolean }>({ failed: false });
  const latest = useRef(0);
  const task = useCallback(async () => {
    const id = ++latest.current;
    try {
      const data = await query();
      if (latest.current === id) setState({ data, failed: false });
    } catch {
      if (latest.current === id) setState((old) => ({ ...old, failed: true }));
    }
  }, [query]);
  usePolling(task, interval);
  return state;
}

function LivePower({ lang, snapshot, refreshTick }: Props) {
  const host = snapshot?.host;
  const watts = host?.power_watts;
  const load = useCallback(async () => (await api.getTimeline(24, 180)).points, [refreshTick]);
  const { data: points, failed } = useReading(load, 60_000);
  const [index, setIndex] = useState<number | null>(null);
  const last = (points?.length ?? 0) - 1;
  const cursor = Math.min(index ?? last, last);
  const point = points?.[cursor];
  const value = point ? `${fmtTime(point.ts, true)} · ${fmtWatts(point.power_watts)}` : '—';
  const chartLabel = t(lang, 'Core power · 24h', '核心功耗 · 24 小时');

  return (
    <section className="panel min-w-0 p-4 space-y-2">
      <div className="flex flex-wrap items-center justify-between gap-1">
        <h2 className="flex items-center gap-2 text-sm font-semibold">
          <Zap aria-hidden className="size-4 text-(--vermilion)" />{t(lang, 'Live power', '实时功耗')}
        </h2>
        <span className="font-mono-num text-(--ink-muted)">
          {host ? fmtTime(host.ts) : t(lang, 'No snapshot', '暂无快照')}
          {host?.battery_pct != null && ` · ${t(lang, 'Battery', '电池')} ${host.battery_pct.toFixed(0)}%`}
          {host?.battery_pct == null && host?.external_power && ` · ${t(lang, 'AC', '市电')}`}
        </span>
      </div>
      <div className="flex flex-wrap items-baseline justify-between gap-x-2">
        <strong className="font-mono-num text-2xl tracking-tight">{fmtWatts(watts)}</strong>
        <span className="text-(--ink-muted)">{t(lang, 'Est. wall', '估算墙插')} {fmtWatts(watts == null ? null : (watts + 30) / 0.87)}</span>
      </div>
      <dl className="flex flex-wrap justify-between gap-2 text-[11px]">
        {[
          ['CPU', fmtWatts(host?.cpu_power_watts)], ['GPU', fmtWatts(host?.gpu_power_watts)],
          [t(lang, 'CPU since boot', '开机 CPU 累计'), wh(host?.cpu_energy_wh)],
        ].map(([label, n]) => (
          <div key={label}><dt className="text-(--ink-muted)">{label}</dt><dd className="font-mono-num font-semibold">{n}</dd></div>
        ))}
      </dl>
      <figure className="hairline-t pt-2">
        <figcaption className="flex flex-wrap justify-between gap-1 text-[11px] text-(--ink-muted)">
          <span>{chartLabel}</span><span className="font-mono-num text-(--teal)">{value}</span>
        </figcaption>
        {failed && <p role="status">{t(lang, 'Could not refresh the chart.', '曲线刷新失败。')}</p>}
        {points?.some((p) => p.power_watts != null) ? (
          <SparkChart height={58} timestamps={points.map((p) => p.ts)} hoverIndex={index == null ? null : cursor}
            onHoverIndex={setIndex} series={[{ label: chartLabel, color: 'var(--teal)', fill: false, values: points.map((p) => p.power_watts) }]} />
        ) : !failed && <p className="py-4 text-(--ink-muted)">{points ? t(lang, 'No power samples.', '暂无功耗样本。') : t(lang, 'Loading…', '读取中…')}</p>}
      </figure>
    </section>
  );
}

export function initialTariff() {
  const raw = localStorage.getItem('osko.tariff');
  const saved = Number(raw);
  return raw?.trim() && Number.isFinite(saved) && saved >= 0 && saved <= 10 ? saved : 0.55;
}

function Tariff({ lang, value, onChange }: { lang: Lang; value: number; onChange: (n: number) => void }) {
  const [draft, setDraft] = useState(String(value));
  const invalid = draft === '' || !Number.isFinite(Number(draft)) || Number(draft) < 0 || Number(draft) > 10;
  return (
    <form onSubmit={(e) => { e.preventDefault(); setDraft(String(value)); }}>
      <label className="flex flex-wrap items-center gap-1.5 text-(--ink-muted)">
        {t(lang, 'Tariff', '电价')}
        <input type="number" inputMode="decimal" min={0} max={10} step="any" required value={draft}
          className="field w-24 text-right font-mono-num" aria-invalid={invalid}
          onChange={(e) => {
            const input = e.currentTarget;
            setDraft(input.value);
            if (input.validity.valid) {
              onChange(input.valueAsNumber);
              localStorage.setItem('osko.tariff', input.value);
            }
          }}
          onBlur={() => setDraft(String(value))} />
        ¥/kWh
      </label>
      {invalid && <p role="status" className="text-(--vermilion)">{t(lang, 'Enter a rate from 0 to 10.', '请输入 0 到 10 之间的电价。')}</p>}
    </form>
  );
}

const Totals = memo(function Totals({ lang, ledger, today, tariff }: { lang: Lang; ledger: EnergyLedger; today: string; tariff: number }) {
  const totals: [string, Bill | undefined][] = [
    [t(lang, 'Today', '今日'), reading(ledger, today)],
    [t(lang, 'This month', '本月'), reading(ledger, today.slice(0, 7))],
    [t(lang, 'This year', '今年'), yearReading(ledger, today.slice(0, 4))],
    [t(lang, 'All time', '历史累计'), {
      energy_wh: ledger.all_time_wh, measured_secs: ledger.all_time_measured_secs, estimated_secs: ledger.all_time_estimated_secs,
    }],
  ];
  return (
    <>
      <dl className="grid grid-cols-2 gap-x-3 gap-y-4 @2xl:grid-cols-4">
        {totals.map(([label, row]) => {
          const kwh = wallKwh(row);
          return (
            <div key={label} className="min-w-0 space-y-1">
              <dt className="text-(--ink-muted)">{label}</dt>
              <dd className="font-mono-num text-lg font-bold tracking-tight break-words">
                {amount(kwh, 3)} <span className="text-xs font-normal">kWh</span>
              </dd>
              <dd className="font-mono-num text-(--teal)">{kwh == null ? '—' : `≈ ¥${amount(kwh * tariff, 2)}`}</dd>
              <dd className="font-mono-num text-[11px] text-(--ink-muted)">
                {row && kwh != null ? `${wh(row.energy_wh)} · ${fmtDuration(coverage(row))}` : '—'}
              </dd>
            </div>
          );
        })}
      </dl>
      <div className="hairline-t flex flex-wrap justify-between gap-x-3 gap-y-1 pt-2 text-[11px] text-(--ink-muted)">
        <span>{t(lang, 'Since', '起始日期')} {ledger.first_record_ts == null ? '—' : localDay(new Date(ledger.first_record_ts * 1000))}</span>
        <span>{t(lang, 'Record peak', '历史峰值')} {fmtWatts(ledger.peak_power_watts)} · {timestamp(ledger.peak_ts)}</span>
        {ledger.all_time_estimated_secs > 0 && <span>
          {t(lang, 'All-time total includes legacy estimates', '历史累计含旧账估值')} {wh(ledger.all_time_estimated_wh)} · {fmtDuration(ledger.all_time_estimated_secs)}
        </span>}
      </div>
    </>
  );
});

interface ReportProps {
  lang: Lang;
  ledger: EnergyLedger;
  period: Period;
  date: string;
  today: string;
  tariff: number;
  onSelect: (period: Period, key: string) => void;
}

function PeriodPicker({ lang, ledger, period, date, today, onSelect }: ReportProps) {
  const key = date.slice(0, LENGTH[period]);
  const first = ledger.first_record_ts == null ? today : localDay(new Date(ledger.first_record_ts * 1000));
  const options = [...new Set([key, today.slice(0, key.length), ...ledger.monthly.map((r) => r.month.slice(0, key.length))])].sort().reverse();
  const labels = { day: t(lang, 'Day', '日'), month: t(lang, 'Month', '月'), year: t(lang, 'Year', '年') };
  return (
    <div className="flex flex-wrap items-center gap-2">
      <div className="flex gap-1" role="group" aria-label={t(lang, 'Report period', '报告周期')}>
        {(['day', 'month', 'year'] as const).map((unit) => (
          <button type="button" key={unit} className="action" aria-pressed={period === unit}
            onClick={() => onSelect(unit, date < first ? first : date)}>{labels[unit]}</button>
        ))}
      </div>
      <div className="flex items-center gap-1">
        <button type="button" className="action" disabled={key <= first.slice(0, key.length)}
          aria-label={t(lang, 'Previous period', '上一期')} onClick={() => onSelect(period, shift(key, -1))}>
          <ChevronLeft aria-hidden className="size-3.5" />
        </button>
        {period === 'day' ? (
          <input type="date" aria-label={labels.day} className="field font-mono-num" min={first} max={today} value={key}
            onChange={(e) => { if (e.target.value && e.target.validity.valid) onSelect('day', e.target.value); }} />
        ) : (
          <select aria-label={labels[period]} className="field font-mono-num" value={key} onChange={(e) => onSelect(period, e.target.value)}>
            {options.map((item) => <option key={item} value={item}>{item}</option>)}
          </select>
        )}
        <button type="button" className="action" disabled={key >= today.slice(0, key.length)}
          aria-label={t(lang, 'Next period', '下一期')} onClick={() => onSelect(period, shift(key, 1))}>
          <ChevronRight aria-hidden className="size-3.5" />
        </button>
      </div>
    </div>
  );
}

function Breakdown({ lang, row, previous, previousKey, tariff }: {
  lang: Lang; row: Reading; previous?: Reading; previousKey: string; tariff: number;
}) {
  const kwh = wallKwh(row);
  const priorKwh = wallKwh(previous);
  const difference = kwh != null && priorKwh != null ? kwh - priorKwh : null;
  const average = averageW(row);
  const baseline = averageW(previous);
  const pct = average != null && baseline != null && baseline > 0 ? (average / baseline - 1) * 100 : null;
  const change = pct == null ? '—' : `${delta(pct, 1)}%`;
  const unclassified = Math.max(0, row.active_secs - row.idle_secs - row.busy_secs);
  const classified = row.idle_secs + row.busy_secs > 0;
  const cells = [
    [t(lang, 'Est. wall', '估算墙插'), kwh == null ? '—' : `${amount(kwh, 3)} kWh`, kwh == null ? '—' : `≈ ¥${amount(kwh * tariff, 2)}`],
    [t(lang, 'Measured core', '核心实测'), wh(measuredWh(row)), `${t(lang, 'Coverage', '实测覆盖')} ${fmtDuration(row.measured_secs)}`],
    [t(lang, 'Mean power', '实测均功耗'), fmtWatts(average), `${t(lang, 'vs', '较')} ${previousKey} · ${change}`],
    [t(lang, 'Peak power', '峰值功耗'), fmtWatts(row.power_peak_w), timestamp(row.peak_ts)],
    ['CPU', wh(row.cpu_wh)], ['GPU', wh(row.gpu_wh)],
    [t(lang, 'Active', '活跃'), wh(row.active_wh), classified ? fmtDuration(row.busy_secs) : '—'],
    [t(lang, 'Idle', '闲置'), wh(row.idle_wh), classified ? fmtDuration(row.idle_secs) : '—'],
  ];
  return (
    <div className="space-y-3">
      <dl className="grid grid-cols-2 gap-x-4 gap-y-3 @2xl:grid-cols-4">
        {cells.map(([label, value, detail]) => (
          <div key={label} className="min-w-0 space-y-0.5">
            <dt className="text-(--ink-muted)">{label}</dt>
            <dd className="font-mono-num text-sm font-semibold break-words">{value}</dd>
            {detail && <dd className="font-mono-num text-[11px] text-(--ink-secondary)">{detail}</dd>}
          </div>
        ))}
      </dl>
      <div className="flex flex-wrap gap-x-4 gap-y-1 text-(--ink-secondary)">
        <span>{t(lang, 'Telemetry coverage', '采集时长')} {fmtDuration(row.active_secs)}</span>
        {row.estimated_secs > 0 && <span>{t(lang, 'Legacy estimate included', '另含旧账估值')} {wh(row.estimated_wh)} · {fmtDuration(row.estimated_secs)}</span>}
        {unclassified > 0 && <span>{t(lang, 'Unclassified input', '输入状态未知')} {fmtDuration(unclassified)}</span>}
        {row.active_secs > coverage(row) && <span>{t(lang, 'Without power data', '无功耗样本')} {fmtDuration(row.active_secs - coverage(row))}</span>}
      </div>
      {difference != null && (
        <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
          <span>{t(lang, 'Wall total vs', '累计墙插电量较')} {previousKey}</span>
          <strong className="font-mono-num">{delta(difference, 3)} kWh · {delta(difference * tariff, 2)} {t(lang, 'CNY', '元')}</strong>
          <span className="text-(--ink-muted)">{t(lang, 'Power coverage: current / prior', '功耗覆盖：本期 / 上期')} {fmtDuration(coverage(row))} / {fmtDuration(coverage(previous))}</span>
        </div>
      )}
      <p className="hint">
        {t(lang, 'Idle starts after 5 minutes without input. Durations track input state; only recorded power counts toward energy. Totals are not extrapolated to fill gaps.',
          '连续 5 分钟无输入后计为闲置。时长按输入状态统计，耗电仅累计有功耗记录的部分，不外推缺失时段。')}
      </p>
    </div>
  );
}

function Trend({ lang, ledger, period, date, tariff, onSelect }: ReportProps) {
  const annual = period === 'year';
  const key = date.slice(0, LENGTH[period]);
  const from = period === 'day' ? shift(date, -29) : `${key}-01`;
  const rows = annual
    ? ledger.monthly.filter((r) => r.month.startsWith(`${key}-`)).map((r) => ({ label: r.month, row: r }))
    : ledger.daily.filter((r) => period === 'day' ? r.day >= from && r.day <= date : r.day.startsWith(`${key}-`))
      .map((r) => ({ label: r.day, row: r }));
  const cutoff = !annual && ledger.daily.length === MAX_DAYS && from < ledger.daily[0].day ? ledger.daily[0].day : null;
  if (!rows.length && !cutoff) return null;
  const max = Math.max(0, ...rows.map(({ row }) => wallKwh(row) ?? 0));
  const caption = annual ? t(lang, 'Monthly wall estimates', '逐月墙插估算') : t(lang, 'Daily wall estimates', '逐日墙插估算');
  return (
    <div className="hairline-t pt-3 space-y-1.5">
      <div className="flex flex-wrap justify-between gap-1">
        <h3 className="font-semibold">{period === 'day' ? `${from} – ${key}` : key} · {caption}</h3>
        {rows.length > 0 && <span className="text-[11px] text-(--ink-muted)">{t(lang, 'Recorded periods only · Select a date for details', '仅列出有记录的周期 · 选择日期查看分项')}</span>}
      </div>
      {cutoff && <p role="status">{t(lang,
        `Daily detail starts on ${cutoff} (last ${MAX_DAYS} recorded days). Monthly and yearly totals are not truncated.`,
        `日明细从 ${cutoff} 起可查（最近 ${MAX_DAYS} 个有记录日），月报和年报仍按完整历史汇总。`)}</p>}
      {rows.length > 0 && (
        <div key={key} className="max-h-72 overflow-auto overscroll-contain" tabIndex={0} role="region" aria-label={caption}>
          <table className="w-full min-w-[572px] text-right whitespace-nowrap [&_th]:font-medium [&_th]:py-1.5 [&_td]:pl-3">
            <thead className="sticky top-0 z-10 bg-(--surface-elevated) text-(--ink-muted)">
              <tr className="hairline-b">
                <th className="text-left">{t(lang, 'Date', '日期')}</th><th>kWh</th>
                <th>{t(lang, 'Cost', '估算电费')} (¥)</th><th>{t(lang, 'Core', '核心')} (Wh)</th>
                <th>{t(lang, 'Power coverage', '功耗覆盖')}</th><th>{t(lang, 'Peak', '峰值')}</th>
              </tr>
            </thead>
            <tbody className="font-mono-num">
              {rows.reverse().map(({ label, row }) => {
                const kwh = wallKwh(row);
                const active = period === 'day' && label === date;
                return (
                  <tr key={label} className="hairline-b last:border-0 hover:bg-(--surface) focus-within:bg-(--surface)">
                    <th scope="row" className="text-left">
                      <button type="button" className="cursor-pointer scroll-mt-9 rounded px-1 py-1 text-(--teal) hover:underline aria-current:bg-(--teal-soft)"
                        aria-current={active || undefined} onClick={() => onSelect(annual ? 'month' : 'day', label)}>{label}</button>
                    </th>
                    <td className="w-[32%]">
                      <div className="flex items-center gap-2">
                        <div aria-hidden className="flex-1 h-2">
                          {kwh != null && max > 0 && <div className="h-full bg-(--teal)" style={{ width: `${kwh / max * 100}%` }} />}
                        </div>
                        <span className="min-w-[9ch]">{amount(kwh, 3)}</span>
                      </div>
                    </td>
                    <td>{amount(kwh == null ? null : kwh * tariff, 2)}</td>
                    <td>{amount(kwh == null ? null : row.energy_wh, 1)}</td>
                    <td>{fmtDuration(coverage(row))}</td>
                    <td>{fmtWatts(row.power_peak_w)}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}

const Report = memo(function Report(props: ReportProps & { pending: boolean; failed: boolean }) {
  const { lang, ledger, date, period, pending, failed, tariff } = props;
  const heading = useRef<HTMLHeadingElement>(null);
  const key = date.slice(0, LENGTH[period]);
  const previous = shift(key, -1);
  const row = reading(ledger, key);
  const titles = { day: t(lang, 'Daily report', '日报'), month: t(lang, 'Monthly report', '月报'), year: t(lang, 'Annual report', '年报') };
  return (
    <section className="panel p-4 space-y-4">
      <div className="hairline-b pb-3 flex flex-wrap items-center justify-between gap-2">
        <h2 ref={heading} tabIndex={-1} className="scroll-mt-4 text-sm font-semibold" aria-live="polite">
          {key} · {titles[period]}{props.today.startsWith(key) && t(lang, ' to date', '（截至目前）')}
        </h2>
        <PeriodPicker {...props} />
      </div>
      {row ? <Breakdown lang={lang} row={row} previous={reading(ledger, previous)} previousKey={previous} tariff={tariff} />
        : !pending && <p className="hint">{t(lang, 'No records available for this period.', '本期无可用记录。')}</p>}
      {pending ? <p role="status">{failed ? t(lang, 'Details unavailable.', '无法读取明细。') : t(lang, 'Loading details…', '正在读取明细…')}</p> : (
        <Trend {...props} onSelect={(unit, value) => {
          props.onSelect(unit, value);
          heading.current?.focus();
        }} />
      )}
    </section>
  );
});

export function EnergyView({ lang, snapshot, refreshTick }: Props) {
  const [tariff, setTariff] = useState(initialTariff);
  const [period, setPeriod] = useState<Period>('month');
  const [anchor, setAnchor] = useState<string | null>(null);
  const today = localDay(new Date());
  const date = anchor ?? today;
  const startOfMonth = `${date.slice(0, 7)}-01`;
  // Fetch one month at a time, including the 30-day lookback for any day in it. Years use monthly rows.
  const daysSinceStart = (Date.parse(today) - Date.parse(startOfMonth)) / 86_400_000;
  const days = period === 'year' ? 62 : Math.min(MAX_DAYS, Math.max(62, daysSinceStart + 30));
  const load = useCallback(async () => ({ days, ledger: await api.getEnergyLedger(days) }), [days, refreshTick]);
  const { data, failed } = useReading(load, 30_000);
  const ledger = data?.ledger;
  const select = useCallback((unit: Period, key: string) => {
    const day = key.length === LENGTH.year ? `${key}-01-01` : key.length === LENGTH.month ? `${key}-01` : key;
    setPeriod(unit);
    setAnchor(today.startsWith(key) ? null : day);
  }, [today]);

  return (
    <div className="@container space-y-3.5 text-xs tabular-nums [&_:focus-visible]:outline-2 [&_:focus-visible]:outline-(--teal)">
      <div className="grid grid-cols-1 gap-3.5 @4xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <section className="panel min-w-0 p-4 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="flex items-center gap-2 text-sm font-semibold">
              <Calendar aria-hidden className="size-4 text-(--teal)" />{t(lang, 'Permanent energy ledger', '永久能耗账单')}
            </h2>
            <Tariff lang={lang} value={tariff} onChange={setTariff} />
          </div>
          {failed && <p role="alert" className="text-(--vermilion)">
            {ledger ? t(lang, 'Refresh failed. Showing the last ledger.', '刷新失败，保留上次账单。') : t(lang, 'Cannot read the ledger. Check oskod and refresh.', '无法读取账单，请检查 oskod 后刷新。')}
          </p>}
          {ledger ? <Totals lang={lang} ledger={ledger} today={today} tariff={tariff} />
            : !failed && <p role="status">{t(lang, 'Loading ledger…', '读取账单中…')}</p>}
          <p className="text-[11px] leading-relaxed text-(--ink-muted)">
            {t(lang, 'Wall estimate = (recorded core energy + 30 W × power coverage) ÷ 87%. Missing sensors are not counted as zero. Partial readings can understate consumption.',
              '墙插估算 =（核心耗电 + 外围 30 W × 功耗覆盖时长）÷ 87%。传感器缺测不计零；仅有部分读数时可能低估实际用电。')}
          </p>
        </section>
        <LivePower lang={lang} snapshot={snapshot} refreshTick={refreshTick} />
      </div>
      {data && (data.ledger.monthly.length > 0 ? (
        <Report lang={lang} ledger={data.ledger} period={period} date={date} today={today} tariff={tariff}
          onSelect={select} pending={data.days < days} failed={failed} />
      ) : (
        <p role="status" className="panel p-4 hint">{t(lang, 'No ledger entries yet. Leave oskod running to collect the first readings.', '暂无账单，请保持 oskod 运行以采集首批记录。')}</p>
      ))}
    </div>
  );
}
