import type { Episode, Lang } from './types';

export function episodeLabel(lang: Lang, item: Episode) {
  const labels: Record<string, [string, string]> = {
    bookmark: ['Bookmark', '手动记录'],
    cpu_spike: item.scope === 'app' ? ['App CPU spike', '应用 CPU 高负载'] : ['CPU spike', 'CPU 高负载'],
    memory_pressure: ['Memory pressure', '内存压力'],
    swap_surge: item.scope === 'host' ? ['Page file growth', '分页文件增长'] : ['Legacy commit over RAM', '旧版提交量变化'],
    disk_storm: item.scope === 'host' ? ['Physical I/O spike', '物理盘吞吐峰值'] : ['Legacy logical I/O', '旧版逻辑 I/O 峰值'],
    thermal_throttle: ['Thermal pressure', '温度升高'],
    wakeup_storm: ['Wakeup spike', '高频唤醒'],
  };
  const label = labels[item.kind];
  return label ? t(lang, ...label) : item.title;
}

export function t(lang: Lang, en: string, zh: string): string {
  return lang === 'zh' ? zh : en;
}

export function fmtBytes(bytes: number): string {
  const abs = Math.abs(bytes);
  const sign = bytes < 0 ? '-' : '';
  const TiB = 1099511627776;
  const GiB = 1073741824;
  const MiB = 1048576;
  if (abs >= TiB) return `${sign}${(abs / TiB).toFixed(2)} TiB`;
  if (abs >= GiB) return `${sign}${(abs / GiB).toFixed(2)} GiB`;
  if (abs >= MiB) return `${sign}${(abs / MiB).toFixed(1)} MiB`;
  if (abs >= 1024) return `${sign}${Math.round(abs / 1024)} KiB`;
  return `${sign}${Math.round(abs)} B`;
}

export function fmtDeltaBytes(delta: number): string {
  const prefix = delta >= 0 ? '+' : '';
  return `${prefix}${fmtBytes(delta)}`;
}

export function fmtRate(bps: number): string {
  const MiB = 1048576;
  const KiB = 1024;
  if (bps >= MiB) return `${(bps / MiB).toFixed(1)} MB/s`;
  if (bps >= KiB) return `${Math.round(bps / KiB)} KB/s`;
  return `${Math.round(bps)} B/s`;
}

export function fmtDuration(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const d = Math.floor(s / 86400);
  const h = Math.floor((s % 86400) / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (d > 0) return `${d}d ${h}h`;
  if (h > 0) return `${h}h ${m}m`;
  if (m > 0) return `${m}m ${s % 60}s`;
  return `${s}s`;
}

export function localInput(ts: number) {
  const d = new Date(ts * 1000);
  const local = new Date(d.getTime() - d.getTimezoneOffset() * 60000);
  return Number.isFinite(local.getTime()) ? local.toISOString().slice(0, 19) : '';
}

export function fmtTimestamp(ts: number | null) {
  return ts == null ? '—' : localInput(ts).replace('T', ' ') || '—';
}

export function fmtTime(unixTs: number, showDate = false): string {
  const d = new Date(unixTs * 1000);
  const hh = String(d.getHours()).padStart(2, '0');
  const mm = String(d.getMinutes()).padStart(2, '0');
  const ss = String(d.getSeconds()).padStart(2, '0');
  if (!showDate) return `${hh}:${mm}:${ss}`;
  const mo = String(d.getMonth() + 1).padStart(2, '0');
  const da = String(d.getDate()).padStart(2, '0');
  return `${mo}-${da} ${hh}:${mm}`;
}

export function fmtPct(value?: number | null) {
  return value == null ? '—' : `${value.toFixed(1)}%`;
}

export function fmtWh(wh: number | null | undefined) {
  return wh == null ? '—' : wh > 0 && wh < 0.01 ? '<0.01 Wh' : `${wh.toFixed(2)} Wh`;
}

export function fmtWatts(w?: number | null): string {
  return w != null && Number.isFinite(w) ? `${w.toFixed(1)} W` : '—';
}

export function fmtTemp(c?: number | null): string {
  return c != null && Number.isFinite(c) ? `${c.toFixed(1)}°C` : '—';
}
