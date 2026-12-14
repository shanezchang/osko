import React, { useState } from 'react';
import { Database, Play, Square, Terminal } from 'lucide-react';
import { api } from '../api';
import { fmtBytes, fmtDuration, fmtTimestamp, t } from '../i18n';
import type { Doctor, Lang, LiveSnapshot, ThemeMode } from '../types';

interface Props {
  lang: Lang;
  theme: ThemeMode;
  snapshot: LiveSnapshot | null;
  onLangChange: (lang: Lang) => void;
  onThemeChange: (theme: ThemeMode) => void;
  onRefresh: () => void;
}

const issues: Record<string, [string, string]> = {
  daemon_offline: ['Recorder offline. Check whether oskod has stopped or is not responding.', '采集器离线，请确认 oskod 是否已停机或无响应。'],
  probe_unavailable: ['The recorder cannot report health. Older versions lack this check.', '采集器未返回健康数据，旧版可能不支持只读自检。'],
  version_mismatch: ['Recorder and desktop versions differ. Use a matching pair.', '采集器与桌面端版本不匹配，请使用配套版本。'],
  database_missing: ['No history database found. Check that the recorder has run.', '未找到历史库，请确认采集器已运行过。'],
  database_unreadable: ['Cannot read history. Check file permissions.', '历史库不可读，请检查文件权限。'],
  empty_history: ['No high-frequency samples. Check again after the next write.', '暂无高频样本，请在下次写入后重新检查。'],
  clock_skew: ['Last write is in the future. Check the system clock.', '最近写入时间在未来，请检查系统时钟。'],
  stale_writes: ['Writes are behind. Recent history may be incomplete.', '采样落库滞后，最近的历史数据可能不完整。'],
  write_failures: ['Writes have failed since startup. Check free space and write permissions.', '本次启动以来出现写入错误，请检查磁盘空间和写入权限。'],
  minute_rollup_stale: ['Minute summaries are behind. Recent timeline data may be incomplete.', '分钟汇总滞后，时间线近期数据可能不完整。'],
};

function RecorderCheck({ lang, live }: { lang: Lang; live: boolean }) {
  const text = (en: string, zh: string) => t(lang, en, zh);
  const [state, setState] = useState<Doctor | 'pending' | 'failed'>();
  const report = typeof state === 'object' ? state : undefined;
  const check = async () => {
    if (state === 'pending') return;
    setState('pending');
    try {
      const result = await api.doctor();
      setState(result.schema === 'osko.doctor.v1' ? result : 'failed');
    } catch { setState('failed'); }
  };
  const status = report?.status === 'ok' ? text('Healthy', '自检正常') : report?.status === 'warning' ? text('Warning', '需留意') : text('Error', '自检异常');
  return <section className="hairline-t pt-3 space-y-2 text-xs">
    <div className="flex flex-wrap items-center gap-2">
      <button className="action" disabled={state === 'pending'} onClick={check}>
        {state ? text('Check again', '重新检查') : text('Check recorder', '采集自检')}
      </button>
      <span role="status">
        {state === 'pending' ? text('Checking recorder and history…', '正在检查采集器和历史库…') :
          state === 'failed' ? text('Check failed. Please retry.', '无法完成自检，请重试。') : report && <>
            <strong className={report.status === 'ok' ? 'text-(--teal)' : 'text-(--vermilion)'}>{status}</strong>
            {' · '}{text('Checked', '检查时间')} <time className="font-mono-num">{fmtTimestamp(report.checked_ts)}</time>
          </>}
      </span>
      <span className="hint ml-auto">{text('Read-only. Does not start or stop oskod.', '只读检查，不会启停服务。')}</span>
    </div>
    {report && <>
      {!!report.issues.length && <ul className="list-disc pl-4 space-y-1 text-(--ink-secondary)" aria-live="polite">
        {report.issues.map((id) => <li key={id}>{issues[id] ? text(...issues[id]) : text('Unrecognized recorder issue.', '采集器报告了未知问题。')}</li>)}
      </ul>}
      {report.daemon_online && !live && <p>{text('The recorder responded to the check, but live readings are stale or unavailable.', '自检时采集器在线，但当前前台数据滞后或不可用。')}</p>}
      <dl className="grid grid-cols-2 lg:grid-cols-4 gap-x-3 gap-y-2 select-text">
        {[
          ['oskod', `${report.daemon_online ? text('Online', '在线') : text('Offline', '离线')} · ${report.daemon_version ?? '—'}`],
          [text('History database', '历史库'), report.db_readable ? text('Readable', '可读') : text('Unavailable', '不可用')],
          [text('Last write', '最近写入'), fmtTimestamp(report.last_write_ts)],
          [text('Age at check', '自检时距上次写入'), report.age_secs == null ? '—' : `${report.age_secs} s`],
          [text('Interval / samples', '采样间隔 / 样本数'), `${report.sample_interval_secs == null ? '—' : `${report.sample_interval_secs} s`} / ${report.total_samples ?? '—'}`],
          [text('Write failures since start', '启动以来写入失败'), report.write_failures],
          [text('Last minute bucket', '最近分钟汇总'), fmtTimestamp(report.last_minute_ts)],
          [text('Minute rows · 24h', '近 24 小时分钟记录数'), report.minutes_24h],
        ].map(([label, value]) => <div key={label} className="min-w-0">
          <dt className="hint">{label}</dt><dd className="font-mono-num break-words">{value ?? '—'}</dd>
        </div>)}
      </dl>
      <p className="hint">{text('— means unknown, not zero. Check again for an updated result.', '— 表示未知，不等于零。再次检查可更新结果。')}</p>
    </>}
  </section>;
}

export const SettingsView: React.FC<Props> = ({
  lang,
  theme,
  snapshot,
  onLangChange,
  onThemeChange,
  onRefresh,
}) => {
  const [msg, setMsg] = useState<string | null>(null);
  const d = snapshot?.daemon;

  const runAction = async (fn: () => Promise<string>) => {
    try {
      const res = await fn();
      setMsg(res);
      setTimeout(onRefresh, 800);
    } catch (e) {
      setMsg(String(e));
    }
  };

  return (
    <div className="space-y-4">
      {/* Preferences */}
      <div className="panel p-4 flex flex-wrap items-center justify-between gap-4">
        <div>
          <div className="text-sm font-semibold">{t(lang, 'Interface Preferences', '界面偏好设置')}</div>
          <div className="text-xs mt-0.5" style={{ color: 'var(--ink-muted)' }}>
            {t(lang, 'Instant language and appearance switching with zero restart.', '支持无刷新即时切换语言与明暗外观。')}
          </div>
        </div>
        <div className="flex items-center gap-3 text-xs">
          <div className="flex items-center gap-1">
            {(['en', 'zh'] as const).map((l) => (
              <button
                key={l}
                type="button"
                onClick={() => onLangChange(l)}
                className="px-3 py-1 rounded cursor-pointer"
                style={{
                  backgroundColor: lang === l ? 'var(--ink)' : 'var(--surface)',
                  color: lang === l ? 'var(--ground)' : 'var(--ink-secondary)',
                  border: '1px solid var(--rule)',
                }}
              >
                {l === 'en' ? 'English' : '简体中文'}
              </button>
            ))}
          </div>
          <div className="flex items-center gap-1">
            {(['light', 'dark'] as const).map((m) => (
              <button
                key={m}
                type="button"
                onClick={() => onThemeChange(m)}
                className="px-3 py-1 rounded cursor-pointer"
                style={{
                  backgroundColor: theme === m ? 'var(--ink)' : 'var(--surface)',
                  color: theme === m ? 'var(--ground)' : 'var(--ink-secondary)',
                  border: '1px solid var(--rule)',
                }}
              >
                {m === 'light' ? t(lang, 'Light', '浅色') : t(lang, 'Dark', '深色')}
              </button>
            ))}
          </div>
        </div>
      </div>

      {/* Daemon Control & SQLite Storage */}
      <div className="panel p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span className="flex items-center gap-2 text-sm font-semibold">
            <Database className="w-4 h-4" style={{ color: 'var(--teal)' }} />
            {t(lang, 'Background Collector (oskod) & SQLite WAL', '后台采集守护进程 (oskod) 与 SQLite WAL')}
          </span>
          <div className="flex items-center gap-2 text-xs">
            <button
              type="button"
              onClick={() => runAction(api.startDaemon)}
              className="inline-flex items-center gap-1 px-3 py-1 rounded cursor-pointer"
              style={{ backgroundColor: 'var(--teal-soft)', color: 'var(--teal)' }}
            >
              <Play className="w-3 h-3" /> {t(lang, 'Start Daemon', '启动服务')}
            </button>
            <button
              type="button"
              onClick={() => runAction(api.stopDaemon)}
              className="inline-flex items-center gap-1 px-3 py-1 rounded cursor-pointer"
              style={{ backgroundColor: 'var(--vermilion-soft)', color: 'var(--vermilion)' }}
            >
              <Square className="w-3 h-3" /> {t(lang, 'Stop Daemon', '停止服务')}
            </button>
          </div>
        </div>

        {msg && (
          <div className="text-xs font-mono-num px-3 py-1.5 rounded" style={{ backgroundColor: 'var(--surface)' }}>
            {msg}
          </div>
        )}

        {d ? (
          <div className="grid grid-cols-2 lg:grid-cols-4 gap-2.5 text-xs font-mono-num">
            <div className="panel-subtle p-2.5">
              <div style={{ color: 'var(--ink-muted)' }}>Daemon PID / Ver</div>
              <div className="font-semibold mt-0.5">#{d.pid} · v{d.version}</div>
            </div>
            <div className="panel-subtle p-2.5">
              <div style={{ color: 'var(--ink-muted)' }}>{t(lang, 'Uptime / Self', '运行 / 自身占用')}</div>
              <div className="font-semibold mt-0.5">
                {fmtDuration(d.uptime_secs)} · {fmtBytes(d.self_mem_bytes)}
              </div>
            </div>
            <div className="panel-subtle p-2.5">
              <div style={{ color: 'var(--ink-muted)' }}>SQLite Size</div>
              <div className="font-semibold mt-0.5">{fmtBytes(d.db_size_bytes)}</div>
            </div>
            <div className="panel-subtle p-2.5">
              <div style={{ color: 'var(--ink-muted)' }}>Hot / Min / Hour</div>
              <div className="font-semibold mt-0.5">
                {d.hot_rows} / {d.minute_rows} / {d.hour_rows}
              </div>
            </div>
            <div className="col-span-2 lg:col-span-4 text-[11px] break-all space-y-0.5" style={{ color: 'var(--ink-muted)' }}>
              <div>DB: {d.db_path}</div>
              <div>{t(lang, 'Last system write', '最近系统样本落库')} · {d.last_persisted_ts ? new Date(d.last_persisted_ts * 1000).toLocaleString() : '—'} · {t(lang, 'Write failures since start', '启动以来写入失败')} {d.write_failures ?? '—'}</div>
              <div>
                {t(
                  lang,
                  '2–5s system samples (25m) · minute history (48h) · hours, bills, events and saved scenes retained locally',
                  '系统采样 2–5 秒（保留 25 分钟）· 分钟明细保留 48 小时 · 小时历史、账单、事件和已保存现场长期保留'
                )}
              </div>
            </div>
          </div>
        ) : (
          <div className="text-xs" style={{ color: 'var(--vermilion)' }}>
            {t(lang, 'Live readings are stale or unavailable. Check the recorder below.', '前台数据滞后或不可用，可通过下方自检确认采集器状态。')}
          </div>
        )}
        <RecorderCheck key={msg} lang={lang} live={!!d} />
      </div>

      {/* CLI Quick Reference */}
      <div className="panel p-4 space-y-2">
        <div className="flex items-center gap-2 text-sm font-semibold">
          <Terminal className="w-4 h-4" />
          {t(lang, 'Native CLI Reference', '命令行工具速查')}
        </div>
        <pre
          className="text-xs font-mono-num p-3 rounded overflow-x-auto leading-relaxed"
          style={{ backgroundColor: 'var(--code-ground)', color: 'var(--code-ink)' }}
        >{`osko status --lang zh      # 实时硬件、功耗与开机累计电量
osko energy --lang zh      # 永久日/月/年累计耗电与电费账单
osko top --by mem          # 当前内存占用前 15 应用分组
osko leaks --hours 6       # 近 6 小时持续内存增长排行
osko dev --lang zh         # 本地开发服务与 TCP 监听端口
osko why --hours 24        # 过去 24 小时异常与高负载归因
osko mark --note "stutter" # 保留最近五分钟
osko why --at 2026-12-14T10:00 --brief --json
osko incidents --hours 24  # 合并相近事件
osko app --days 7          # 应用与项目画像
osko report --days 30      # 运行报告
osko doctor --json         # ${t(lang, 'Passive recorder check', '被动采集自检')}
osko diagnose --from 2026-12-13T10:10 --to 2026-12-13T10:20 --json
osko mcp                   # ${t(lang, 'Read-only stdio server for local agents', '供本地 Agent 连接的只读 stdio 服务')}`}</pre>
      </div>
    </div>
  );
};
