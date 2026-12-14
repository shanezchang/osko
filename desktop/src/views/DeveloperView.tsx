import { useEffect, useRef, useState } from 'react';
import { Square, Terminal } from 'lucide-react';
import { api } from '../api';
import { fmtBytes, t } from '../i18n';
import type { DevService, Lang, LiveSnapshot } from '../types';

interface Props {
  lang: Lang;
  snapshot: LiveSnapshot;
  connected: boolean;
  onRefresh: () => void;
}

const RUNTIMES = ['all', 'listening', 'node', 'python', 'rust', 'docker', 'db', 'server'] as const;
const PAGE_SIZE = 35;

export function DeveloperView({ lang, snapshot, connected, onRefresh }: Props) {
  const [filter, setFilter] = useState<(typeof RUNTIMES)[number]>('all');
  const [page, setPage] = useState(0);
  const [target, setTarget] = useState<DevService | null>(null);
  const [stopping, setStopping] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const dialog = useRef<HTMLDialogElement>(null);
  const services = snapshot.dev_services.filter((svc) => {
    if (filter === 'all') return true;
    if (filter === 'listening') return svc.ports.length > 0;
    return svc.runtime === filter;
  });
  const pages = Math.ceil(services.length / PAGE_SIZE);
  const current = Math.max(0, Math.min(page, pages - 1));
  const canStop = connected && !stopping && target && snapshot.dev_services.some(
    (svc) => svc.pid === target.pid && svc.started_us === target.started_us
  );

  useEffect(() => {
    if (target && !dialog.current?.open) dialog.current?.showModal();
  }, [target]);

  const handleStop = async () => {
    if (!canStop || !target) return;
    dialog.current?.close();
    setStopping(true);
    setError(null);
    try {
      await api.terminateProcess(target.pid, target.started_us, false);
      setTimeout(onRefresh, 500);
    } catch (e) {
      setError(String(e));
    } finally {
      setStopping(false);
    }
  };

  return (
    <section className="panel min-w-0 p-4 space-y-3 text-xs tabular-nums [&_:focus-visible]:outline-2 [&_:focus-visible]:outline-(--teal)">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="flex items-center gap-2 text-sm font-semibold">
          <Terminal aria-hidden className="size-4 text-(--teal)" />
          {t(lang, 'Local Dev Services & Listening Ports', '本地开发服务与监听端口')} ({services.length})
        </h2>
        <div className="flex flex-wrap gap-1" role="group" aria-label={t(lang, 'Filter services', '筛选服务')}>
          {RUNTIMES.map((rt) => (
            <button
              key={rt}
              type="button"
              aria-pressed={filter === rt}
              onClick={() => { setFilter(rt); setPage(0); }}
              className="action"
            >
              {rt === 'all' ? t(lang, 'All', '全部') : rt === 'listening' ? t(lang, 'Listening', '仅监听端口') : rt}
            </button>
          ))}
        </div>
      </div>

      {error && <p role="alert" className="break-words text-(--vermilion)">{t(lang, 'Could not stop process', '停止进程失败')}: {error}</p>}
      <div className="overflow-x-auto overscroll-contain" tabIndex={0} role="region" aria-label={t(lang, 'Service list', '服务列表')}>
        <table className="w-full min-w-[630px] text-left [&_th]:py-1.5 [&_th]:font-medium [&_td]:py-2 [&_td:not(:last-child)]:pr-3">
          <thead>
            <tr className="hairline-b text-(--ink-muted)">
              <th>PID</th>
              <th>{t(lang, 'Process', '进程')}</th>
              <th>{t(lang, 'Runtime', '类型')}</th>
              <th>{t(lang, 'Ports', '端口')}</th>
              <th className="text-right pr-3">{t(lang, 'Memory', '内存')}</th>
              <th>{t(lang, 'Working Directory', '工作目录')}</th>
              <th className="text-right">{t(lang, 'Action', '操作')}</th>
            </tr>
          </thead>
          <tbody className="font-mono-num select-text">
            {services.slice(current * PAGE_SIZE, (current + 1) * PAGE_SIZE).map((svc) => (
              <tr key={`${svc.pid}:${svc.started_us}`} className="hairline-b last:border-0">
                <td className="text-(--ink-muted)">{svc.pid}</td>
                <td className="max-w-44 break-all font-sans font-medium">{svc.name}</td>
                <td><span className="rounded bg-(--surface) px-1.5 py-0.5">{svc.runtime}</span></td>
                <td className="max-w-40 text-(--teal)">{svc.ports.map((p) => `:${p}`).join(', ') || '—'}</td>
                <td className="text-right whitespace-nowrap">{fmtBytes(svc.mem_bytes)}</td>
                <td className="max-w-xs truncate font-sans text-(--ink-muted) focus-within:whitespace-normal focus-within:break-all" title={svc.cwd ?? svc.path ?? ''}>
                  <span tabIndex={svc.cwd || svc.path ? 0 : undefined}>{svc.cwd ?? svc.path ?? '—'}</span>
                </td>
                <td className="text-right">
                  <button
                    type="button"
                    disabled={!connected || stopping}
                    aria-label={`${t(lang, 'Stop', '停止')} ${svc.name} · PID ${svc.pid}`}
                    onClick={() => setTarget(svc)}
                    className="action" style={{ color: 'var(--vermilion)' }}
                  >
                    <Square aria-hidden className="size-2.5" />
                    {t(lang, 'Stop', '停止')}
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {services.length === 0 && <p className="py-6 text-center text-(--ink-muted)">{t(lang, 'No matching services.', '没有符合条件的服务。')}</p>}
      {pages > 1 && (
        <div className="flex items-center justify-end gap-2">
          <button type="button" className="action" disabled={!current} onClick={() => setPage(current - 1)}>{t(lang, 'Previous', '上一页')}</button>
          <span className="font-mono-num">{current + 1} / {pages}</span>
          <button type="button" className="action" disabled={current + 1 >= pages} onClick={() => setPage(current + 1)}>{t(lang, 'Next', '下一页')}</button>
        </div>
      )}
      <dialog ref={dialog} aria-labelledby="stop-service" onClose={() => setTarget(null)} className="panel m-auto max-w-sm p-4 text-(--ink) backdrop:bg-black/30">
        <h3 id="stop-service" className="break-all text-sm font-medium">
          {t(lang, 'Stop process', '停止进程')} {target?.name} (PID {target?.pid})?
        </h3>
        <p className="my-3 text-(--ink-secondary)">{t(lang, 'Unsaved work may be lost.', '未保存的内容可能丢失。')}</p>
        <div className="flex justify-end gap-2">
          <button type="button" className="action" onClick={() => dialog.current?.close()}>{t(lang, 'Cancel', '取消')}</button>
          <button type="button" className="action" style={{ color: 'var(--vermilion)' }} disabled={!canStop} onClick={handleStop}>{t(lang, 'Stop', '停止')}</button>
        </div>
      </dialog>
    </section>
  );
}
