import React, { useEffect, useState } from 'react';
import { Search, ShieldAlert, XCircle } from 'lucide-react';
import { api } from '../api';
import { fmtBytes, t } from '../i18n';
import type { AppGroup, Lang, LiveSnapshot } from '../types';

interface Props {
  lang: Lang;
  snapshot: LiveSnapshot;
  connected: boolean;
  onRefresh: () => void;
}

export const ProcessesView: React.FC<Props> = ({ lang, snapshot, connected, onRefresh }) => {
  const [query, setQuery] = useState('');
  const [sortBy, setSortBy] = useState<'cpu' | 'mem' | 'procs'>('mem');
  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  const [cmdlines, setCmdlines] = useState<Record<number, string>>({});

  const filtered = snapshot.groups
    .filter((g) => {
      if (!query.trim()) return true;
      const q = query.toLowerCase();
      return (
        g.name.toLowerCase().includes(q) ||
        (g.bundle_path ?? '').toLowerCase().includes(q) ||
        g.processes.some((p) => p.name.toLowerCase().includes(q) || String(p.pid).includes(q))
      );
    })
    .sort((a, b) => {
      if (sortBy === 'cpu') return b.cpu_30s - a.cpu_30s || b.mem_bytes - a.mem_bytes;
      if (sortBy === 'procs') return b.process_count - a.process_count || b.mem_bytes - a.mem_bytes;
      return b.mem_bytes - a.mem_bytes;
    });

  const selected: AppGroup | null =
    filtered.find((g) => g.key === selectedKey) ?? filtered[0] ?? null;

  const procIdentitySig = selected
    ? selected.processes
        .slice(0, 20)
        .map((p) => `${p.pid}:${p.started_us}`)
        .join(',')
    : '';

  useEffect(() => {
    setCmdlines({});
    if (!selected || !connected || !procIdentitySig) return;
    const pids = selected.processes.slice(0, 20).map((p) => p.pid);
    if (pids.length === 0) return;
    let cancelled = false;
    api
      .getCmdlines(pids)
      .then((res) => {
        if (!cancelled) setCmdlines(res);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [selected?.key, procIdentitySig, connected]);

  const killPid = async (pid: number, startedUs: number, force: boolean) => {
    if (!connected) return;
    try {
      await api.terminateProcess(pid, startedUs, force);
      setTimeout(onRefresh, 400);
    } catch {
      // ignored
    }
  };

  return (
    <div className="grid grid-cols-1 lg:grid-cols-12 gap-3.5">
      {/* Left Grouped Table */}
      <div className="lg:col-span-7 panel p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="relative flex-1 min-w-[200px]">
            <Search className="w-3.5 h-3.5 absolute left-2.5 top-2.5" style={{ color: 'var(--ink-muted)' }} />
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t(lang, 'Filter apps, processes or PID…', '搜索应用、进程名或 PID…')}
              className="w-full pl-8 pr-3 py-1.5 rounded text-xs outline-none"
              style={{
                backgroundColor: 'var(--surface)',
                border: '1px solid var(--rule)',
                color: 'var(--ink)',
              }}
            />
          </div>
          <div className="flex items-center gap-1 text-xs">
            {(['mem', 'cpu', 'procs'] as const).map((k) => (
              <button
                key={k}
                type="button"
                onClick={() => setSortBy(k)}
                className="px-2.5 py-1 rounded cursor-pointer"
                style={{
                  backgroundColor: sortBy === k ? 'var(--ink)' : 'var(--surface)',
                  color: sortBy === k ? 'var(--ground)' : 'var(--ink-secondary)',
                  border: '1px solid var(--rule)',
                }}
              >
                {k === 'mem' ? t(lang, 'Memory', '内存') : k === 'cpu' ? 'CPU' : t(lang, 'Count', '进程数')}
              </button>
            ))}
          </div>
        </div>

        <div className="max-h-[580px] overflow-y-auto">
          <table className="w-full text-xs">
            <thead className="sticky top-0" style={{ backgroundColor: 'var(--surface-elevated)' }}>
              <tr className="hairline-b text-left" style={{ color: 'var(--ink-muted)' }}>
                <th className="py-1.5 font-medium">{t(lang, 'Application Group', '应用分组')}</th>
                <th className="py-1.5 text-right font-medium">CPU(30s)</th>
                <th className="py-1.5 text-right font-medium">{t(lang, 'Memory', '内存')}</th>
                <th className="py-1.5 text-right font-medium">{t(lang, 'Procs', '数')}</th>
              </tr>
            </thead>
            <tbody className="font-mono-num">
              {filtered.slice(0, 80).map((g) => {
                const isSel = selected?.key === g.key;
                return (
                  <tr
                    key={g.key}
                    onClick={() => setSelectedKey(g.key)}
                    className="hairline-b last:border-0 cursor-pointer transition-colors"
                    style={{ backgroundColor: isSel ? 'var(--teal-soft)' : undefined }}
                  >
                    <td className="py-2 font-sans">
                      <div className="font-medium flex items-center gap-1.5">
                        <span>{g.name}</span>
                        {g.listening_ports.length > 0 && (
                          <span className="text-[10px] font-mono-num px-1.5 rounded" style={{ backgroundColor: 'var(--surface)', color: 'var(--teal)' }}>
                            :{g.listening_ports[0]}
                            {g.listening_ports.length > 1 ? `+${g.listening_ports.length - 1}` : ''}
                          </span>
                        )}
                      </div>
                    </td>
                    <td className="py-2 text-right">{g.cpu_30s.toFixed(1)}%</td>
                    <td className="py-2 text-right">{fmtBytes(g.mem_bytes)}</td>
                    <td className="py-2 text-right" style={{ color: 'var(--ink-muted)' }}>
                      {g.process_count}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </div>

      {/* Right Inspector Drawer */}
      <div className="lg:col-span-5 panel p-4 space-y-3">
        {!selected ? (
          <div className="text-xs py-10 text-center" style={{ color: 'var(--ink-muted)' }}>
            {t(lang, 'Select an app group to inspect sub-processes.', '选择一个应用分组查看子进程明细。')}
          </div>
        ) : (
          <>
            <div className="hairline-b pb-3">
              <div className="flex items-center justify-between gap-2">
                <div className="text-base font-bold truncate">{selected.name}</div>
                <span className="text-[11px] font-mono-num px-2 py-0.5 rounded" style={{ backgroundColor: 'var(--surface)' }}>
                  {selected.category}
                </span>
              </div>
              {selected.bundle_path && (
                <div className="text-[11px] font-mono-num mt-1 break-all" style={{ color: 'var(--ink-muted)' }}>
                  {selected.bundle_path}
                </div>
              )}
              <div className="flex items-center gap-4 mt-2 text-xs font-mono-num">
                <span>CPU {selected.cpu_instant.toFixed(1)}% · {t(lang, '100% per core', '单核 100%')}</span>
                <span>Mem {fmtBytes(selected.mem_bytes)}</span>
                <span>{selected.process_count} {t(lang, 'procs', '子进程')}</span>
              </div>
            </div>

            {!selected.can_terminate && (
              <div className="flex items-center gap-2 text-[11px] px-2.5 py-1.5 rounded" style={{ backgroundColor: 'var(--surface)', color: 'var(--ink-muted)' }}>
                <ShieldAlert className="w-3.5 h-3.5 shrink-0" />
                {t(lang, 'Protected system group — termination disabled.', '受保护的系统进程分组，已禁止终止操作。')}
              </div>
            )}

            <div className="space-y-2 max-h-[460px] overflow-y-auto pr-1">
              {selected.processes.slice(0, 30).map((p) => (
                <div key={p.pid} className="panel-subtle p-2.5 text-xs space-y-1">
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-mono-num font-semibold">
                      {p.name} <span style={{ color: 'var(--ink-muted)' }}>#{p.pid}</span>
                    </span>
                    <div className="flex items-center gap-2 font-mono-num">
                      <span>{(p.cpu_pct ?? 0).toFixed(1)}%</span>
                      <span>{fmtBytes(p.mem_bytes ?? 0)}</span>
                      {selected.can_terminate && connected && (
                        <button
                          type="button"
                          onClick={() => killPid(p.pid, p.started_us, true)}
                          title={t(lang, 'Force Quit Process', '强制结束进程')}
                          className="cursor-pointer hover:opacity-75"
                          style={{ color: 'var(--vermilion)' }}
                        >
                          <XCircle className="w-3.5 h-3.5" />
                        </button>
                      )}
                    </div>
                  </div>
                  {cmdlines[p.pid] && (
                    <div className="text-[11px] font-mono-num break-all line-clamp-2" style={{ color: 'var(--ink-muted)' }}>
                      {cmdlines[p.pid]}
                    </div>
                  )}
                </div>
              ))}
            </div>
          </>
        )}
      </div>
    </div>
  );
};
