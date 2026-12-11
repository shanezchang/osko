import type { Lang } from './types';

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

export function fmtWatts(w?: number | null): string {
  return w != null && Number.isFinite(w) ? `${w.toFixed(1)} W` : '—';
}

export function fmtTemp(c?: number | null): string {
  return c != null && Number.isFinite(c) ? `${c.toFixed(1)}°C` : '—';
}
