import React, { useState } from 'react';
import { Database, Play, Square, Terminal } from 'lucide-react';
import { api } from '../api';
import { fmtBytes, fmtDuration, t } from '../i18n';
import type { Lang, LiveSnapshot, ThemeMode } from '../types';

interface Props {
  lang: Lang;
  theme: ThemeMode;
  snapshot: LiveSnapshot | null;
  onLangChange: (lang: Lang) => void;
  onThemeChange: (theme: ThemeMode) => void;
  onRefresh: () => void;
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
            {t(lang, 'oskod is currently offline.', 'oskod 当前未运行。')}
          </div>
        )}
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
osko why --at 2026-12-14T10:00
osko incidents --hours 24  # 合并相近事件
osko app --days 7          # 应用与项目画像
osko report --days 30      # 运行报告`}</pre>
      </div>
    </div>
  );
};
