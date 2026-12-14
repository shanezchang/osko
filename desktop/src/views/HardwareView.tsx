import React from 'react';
import { Cpu, Fan, Gauge, Thermometer } from 'lucide-react';
import { fmtBytes, fmtTemp, fmtWatts, t } from '../i18n';
import type { Lang, LiveSnapshot } from '../types';

interface Props {
  lang: Lang;
  snapshot: LiveSnapshot;
}

export const HardwareView: React.FC<Props> = ({ lang, snapshot }) => {
  const { hardware, host } = snapshot;
  const vramPct =
    host.gpu_mem != null && host.gpu_alloc_mem && host.gpu_alloc_mem > 0
      ? (host.gpu_mem / host.gpu_alloc_mem) * 100
      : null;

  return (
    <div className="space-y-4">
      {/* Per-Core CPU Utilization Grid */}
      <div className="panel p-4">
        <div className="flex items-center justify-between mb-3">
          <div className="flex items-center gap-2">
            <Cpu className="w-4 h-4" style={{ color: 'var(--teal)' }} />
            <span className="text-sm font-semibold">{hardware.chip_name}</span>
          </div>
          <span className="text-xs font-mono-num" style={{ color: 'var(--ink-muted)' }}>
            {t(lang, 'Total', '总计')} {host.cpu_total.toFixed(1)}% · {t(lang, 'User', '用户')} {host.cpu_user.toFixed(1)}% · {t(lang, 'Sys', '系统')} {host.cpu_system.toFixed(1)}% · {fmtWatts(host.cpu_power_watts)}
          </span>
        </div>

        <div className="grid grid-cols-2 sm:grid-cols-4 lg:grid-cols-8 gap-2">
          {host.per_core.map((c) => (
            <div key={c.index} className="panel-subtle p-2.5">
              <div className="flex items-center justify-between text-[11px] font-mono-num mb-1.5">
                <span style={{ color: 'var(--ink-muted)' }}>C{c.index}</span>
                <span className="font-semibold">{c.total.toFixed(0)}%</span>
              </div>
              <div className="h-14 flex items-end rounded overflow-hidden" style={{ backgroundColor: 'var(--ground)' }}>
                <div
                  className="w-full transition-[height] duration-150 ease-out"
                  style={{
                    height: `${Math.max(0, Math.min(100, c.total))}%`,
                    backgroundColor: c.total >= 80 ? 'var(--vermilion)' : 'var(--teal)',
                  }}
                />
              </div>
            </div>
          ))}
        </div>
      </div>

      {/* GPU + Thermal & Fan Row */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-3.5">
        <div className="panel p-4 space-y-3">
          <div className="flex items-center justify-between">
            <span className="flex items-center gap-2 text-sm font-semibold">
              <Gauge className="w-4 h-4" style={{ color: 'var(--amber)' }} />
              {hardware.gpu_name ?? t(lang, 'Graphics Processor', '图形处理器')}
            </span>
            <span className="text-xs font-mono-num" style={{ color: 'var(--ink-muted)' }}>
              {fmtWatts(host.gpu_power_watts)} · {fmtTemp(host.gpu_temp_c)}
            </span>
          </div>

          <div className="grid grid-cols-2 gap-3 text-xs font-mono-num">
            <div className="panel-subtle p-3">
              <div style={{ color: 'var(--ink-muted)' }}>{t(lang, 'GPU Load', 'GPU 占用')}</div>
              <div className="text-2xl font-bold mt-1">
                {host.gpu_pct != null ? `${host.gpu_pct.toFixed(0)}%` : '—'}
              </div>
            </div>
            <div className="panel-subtle p-3">
              <div style={{ color: 'var(--ink-muted)' }}>{t(lang, 'VRAM Usage', '显存占用')}</div>
              <div className="text-base font-bold mt-1">
                {host.gpu_mem != null ? fmtBytes(host.gpu_mem) : '—'}
              </div>
              <div className="text-[11px]" style={{ color: 'var(--ink-muted)' }}>
                / {host.gpu_alloc_mem != null ? fmtBytes(host.gpu_alloc_mem) : '—'}
                {vramPct != null ? ` (${vramPct.toFixed(0)}%)` : ''}
              </div>
            </div>
          </div>
        </div>

        <div className="panel p-4 space-y-3">
          <div className="flex items-center justify-between">
            <span className="flex items-center gap-2 text-sm font-semibold">
              <Thermometer className="w-4 h-4" style={{ color: 'var(--vermilion)' }} />
              {t(lang, 'Thermals & Fans', '温度与风扇')}
            </span>
            <span className="text-xs font-mono-num" style={{ color: 'var(--ink-muted)' }}>
              {hardware.model_id}
            </span>
          </div>

          <div className="grid grid-cols-3 gap-2 text-xs font-mono-num">
            <div className="panel-subtle p-2.5">
              <div style={{ color: 'var(--ink-muted)' }}>CPU</div>
              <div className="text-lg font-bold mt-0.5">{fmtTemp(host.cpu_temp_c)}</div>
            </div>
            <div className="panel-subtle p-2.5">
              <div style={{ color: 'var(--ink-muted)' }}>GPU</div>
              <div className="text-lg font-bold mt-0.5">{fmtTemp(host.gpu_temp_c)}</div>
            </div>
            <div className="panel-subtle p-2.5">
              <div style={{ color: 'var(--ink-muted)' }}>SSD</div>
              <div className="text-lg font-bold mt-0.5">{fmtTemp(host.ssd_temp_c)}</div>
            </div>
          </div>

          {host.fans.length > 0 && (host.cpu_temp_c == null || host.ssd_temp_c == null) && (
            <p className="hint">{t(lang, 'Missing temperatures are not zero. CPU and SSD readings require HWiNFO shared memory.', '横线表示温度未采集。CPU、SSD 温度需要 HWiNFO 共享内存。')}</p>
          )}
          <div className="space-y-1.5">
            {host.fans.length === 0 ? (
              <div className="text-xs" style={{ color: 'var(--ink-muted)' }}>
                {t(
                  lang,
                  'No fan RPM sensors active. Run HWiNFO (Shared Memory) for full motherboard/CPU fan & temp telemetry.',
                  '未检测到活跃转速传感器；开启 HWiNFO 共享内存模式即可自动同步主板风扇与 CPU/SSD 温度。'
                )}
              </div>
            ) : (
              host.fans.map((f) => (
                <div key={f.index} className="flex items-center justify-between text-xs font-mono-num">
                  <span className="flex items-center gap-1.5">
                    <Fan className="w-3.5 h-3.5" style={{ color: 'var(--teal)' }} />
                    {f.name}
                  </span>
                  <span>{Math.round(f.rpm)} RPM</span>
                </div>
              ))
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
