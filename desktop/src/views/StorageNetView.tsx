import React from 'react';
import { HardDrive, Network, ShieldCheck } from 'lucide-react';
import { fmtBytes, fmtRate, fmtTemp, t } from '../i18n';
import type { Lang, LiveSnapshot } from '../types';

interface Props {
  lang: Lang;
  snapshot: LiveSnapshot;
}

export const StorageNetView: React.FC<Props> = ({ lang, snapshot }) => {
  const { hardware, host, groups } = snapshot;
  const diskPct = host.disk_total_bytes > 0 ? (host.disk_used_bytes / host.disk_total_bytes) * 100 : 0;
  const diskAvailable = host.physical_disk_available === true;
  const topDisk = [...groups]
    .sort((a, b) => b.disk_read_bps + b.disk_write_bps - (a.disk_read_bps + a.disk_write_bps))
    .filter((g) => g.disk_read_bps + g.disk_write_bps > 1024)
    .slice(0, 10);

  return (
    <div className="space-y-4">
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-3.5">
        <div className="panel p-4 space-y-3">
          <div className="flex items-center justify-between">
            <span className="flex items-center gap-2 text-sm font-semibold">
              <HardDrive className="w-4 h-4" style={{ color: 'var(--amber)' }} />
              {hardware.disk_model}
            </span>
            <span className="text-xs font-mono-num" style={{ color: 'var(--ink-muted)' }}>
              SMART {hardware.disk_smart_status} · {fmtTemp(host.ssd_temp_c)}
            </span>
          </div>

          <div className="flex items-baseline justify-between font-mono-num">
            <span className="text-2xl font-bold">{diskPct.toFixed(1)}%</span>
            <span className="text-xs" style={{ color: 'var(--ink-muted)' }}>
              {fmtBytes(host.disk_used_bytes)} / {fmtBytes(host.disk_total_bytes)} ({t(lang, 'Free', '剩余')} {fmtBytes(host.disk_avail_bytes)})
            </span>
          </div>

          <div className="h-2.5 rounded overflow-hidden" style={{ backgroundColor: 'var(--surface)' }}>
            <div
              className="h-full"
              style={{
                width: `${Math.min(100, diskPct)}%`,
                backgroundColor: diskPct >= 90 ? 'var(--vermilion)' : 'var(--amber)',
              }}
            />
          </div>

          <div className="grid grid-cols-2 gap-2 text-xs font-mono-num pt-1">
            <div className="panel-subtle p-2.5">
              <div style={{ color: 'var(--ink-muted)' }}>{t(lang, 'Physical read', '物理盘读取')}</div>
              <div className="font-semibold mt-0.5">{diskAvailable ? fmtRate(host.disk_read_bps) : '—'}</div>
            </div>
            <div className="panel-subtle p-2.5">
              <div style={{ color: 'var(--ink-muted)' }}>{t(lang, 'Physical write', '物理盘写入')}</div>
              <div className="font-semibold mt-0.5">{diskAvailable ? fmtRate(host.disk_write_bps) : '—'}</div>
            </div>
          </div>
        </div>

        <div className="panel p-4 space-y-3">
          <div className="flex items-center justify-between">
            <span className="flex items-center gap-2 text-sm font-semibold">
              <Network className="w-4 h-4" style={{ color: 'var(--teal)' }} />
              {host.net_interface ?? t(lang, 'Network', '网络接口')}
            </span>
            <div className="flex items-center gap-2 text-xs font-mono-num">
              {host.net_vpn_active && (
                <span
                  className="px-2 py-0.5 rounded flex items-center gap-1"
                  style={{ backgroundColor: 'var(--teal-soft)', color: 'var(--teal)' }}
                >
                  <ShieldCheck className="w-3 h-3" /> VPN
                </span>
              )}
              <span style={{ color: 'var(--ink-muted)' }}>{host.net_ipv4 ?? '—'}</span>
            </div>
          </div>

          <div className="grid grid-cols-2 gap-2 text-xs font-mono-num">
            <div className="panel-subtle p-2.5">
              <div style={{ color: 'var(--ink-muted)' }}>{t(lang, 'Download Live', '实时下行')}</div>
              <div className="text-lg font-bold mt-0.5">↓ {fmtRate(host.net_in_bps)}</div>
              <div className="text-[11px] mt-1" style={{ color: 'var(--ink-muted)' }}>
                {t(lang, 'Since Boot', '开机累计')}: {fmtBytes(host.net_in_total_bytes)}
              </div>
            </div>
            <div className="panel-subtle p-2.5">
              <div style={{ color: 'var(--ink-muted)' }}>{t(lang, 'Upload Live', '实时上行')}</div>
              <div className="text-lg font-bold mt-0.5">↑ {fmtRate(host.net_out_bps)}</div>
              <div className="text-[11px] mt-1" style={{ color: 'var(--ink-muted)' }}>
                {t(lang, 'Since Boot', '开机累计')}: {fmtBytes(host.net_out_total_bytes)}
              </div>
            </div>
          </div>
        </div>
      </div>

      <div className="panel p-4">
        <div className="text-xs font-semibold uppercase tracking-wide mb-3" style={{ color: 'var(--ink-secondary)' }}>
          {t(lang, 'Process I/O · not physical disk activity', '应用逻辑 I/O · 不代表物理盘吞吐')}
          {host.logical_read_bps != null && host.logical_write_bps != null && (
            <span className="ml-4 font-mono-num">R {fmtRate(host.logical_read_bps)} · W {fmtRate(host.logical_write_bps)}</span>
          )}
        </div>
        {topDisk.length === 0 ? (
          <div className="text-xs py-4 text-center" style={{ color: 'var(--ink-muted)' }}>
            {t(lang, 'No significant process I/O sampled.', '当前未观测到显著的进程 I/O。')}
          </div>
        ) : (
          <table className="w-full text-xs">
            <thead>
              <tr className="hairline-b text-left" style={{ color: 'var(--ink-muted)' }}>
                <th className="py-1.5 font-medium">{t(lang, 'App', '应用')}</th>
                <th className="py-1.5 text-right font-medium">{t(lang, 'Read', '读取')}</th>
                <th className="py-1.5 text-right font-medium">{t(lang, 'Write', '写入')}</th>
              </tr>
            </thead>
            <tbody className="font-mono-num">
              {topDisk.map((g) => (
                <tr key={g.key} className="hairline-b last:border-0">
                  <td className="py-2 font-sans font-medium">{g.name}</td>
                  <td className="py-2 text-right">{fmtRate(g.disk_read_bps)}</td>
                  <td className="py-2 text-right">{fmtRate(g.disk_write_bps)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
};
