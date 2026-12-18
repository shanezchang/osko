/// <reference types="vite/client" />
import { useEffect } from 'react';
import { listen } from '@tauri-apps/api/event';
import { invoke, isTauri } from '@tauri-apps/api/core';

// WebView2 may still report 'visible' when the native window is hidden in the tray,
// and does not pause polling when unfocused behind other apps.
let inTray = false;
let focused = typeof document === 'undefined' ? true : document.hasFocus();
const changes = new EventTarget();

function emit(detail: 'visibility' | 'focus') {
  changes.dispatchEvent(new CustomEvent('change', { detail }));
}

const ready: Promise<void> = isTauri()
  ? (async () => {
      const unsubVis = listen<boolean>('osko-visibility', ({ payload }) => {
        if (inTray === !payload) return;
        inTray = !payload;
        emit('visibility');
      });
      const unsubFocus = listen<boolean>('osko-focus', ({ payload }) => {
        if (focused === payload) return;
        focused = payload;
        emit('focus');
      });
      if (import.meta.hot) {
        import.meta.hot.dispose(() => {
          void unsubVis.then((off) => off());
          void unsubFocus.then((off) => off());
        });
      }
      try {
        const [visible, isFocused] = await invoke<[boolean, boolean]>('get_window_state');
        inTray = !visible;
        focused = isFocused;
      } catch {
        // Keep defaults if the command is unavailable.
      }
    })()
  : Promise.resolve();

if (!isTauri() && typeof window !== 'undefined') {
  window.addEventListener('focus', () => { focused = true; emit('focus'); });
  window.addEventListener('blur', () => { focused = false; emit('focus'); });
}

export function usePolling(
  task: () => Promise<void>,
  intervalMs: number,
  enabled = true,
  backgroundIntervalMs?: number,
) {
  useEffect(() => {
    if (!enabled) return;
    let disposed = false;
    let busy = false;
    let lastRunAt = 0;
    let timer: number | undefined;
    const isVisible = () => !disposed && !document.hidden && !inTray;
    const currentDelay = () =>
      focused || backgroundIntervalMs == null ? intervalMs : backgroundIntervalMs;
    const schedule = () => {
      window.clearTimeout(timer);
      if (!isVisible() || busy) return;
      const delay = currentDelay();
      const elapsed = lastRunAt > 0 ? Date.now() - lastRunAt : delay;
      const wait = Math.max(0, delay - elapsed);
      timer = window.setTimeout(run, wait);
    };
    const run = async () => {
      window.clearTimeout(timer);
      if (!isVisible() || busy) return;
      busy = true;
      try {
        await task();
        lastRunAt = Date.now();
      } finally {
        busy = false;
        if (isVisible()) {
          timer = window.setTimeout(run, currentDelay());
        }
      }
    };
    const onStateChange = (event: Event) => {
      if (!isVisible()) {
        window.clearTimeout(timer);
        return;
      }
      const detail = event instanceof CustomEvent ? event.detail : 'visibility';
      if (detail === 'visibility' || (detail === 'focus' && focused)) {
        if (Date.now() - lastRunAt >= intervalMs) {
          void run();
          return;
        }
      }
      // On blur (or fresh focus within interval), just stretch/re-arm the timer.
      schedule();
    };
    document.addEventListener('visibilitychange', onStateChange);
    changes.addEventListener('change', onStateChange);
    void ready.then(() => {
      if (isVisible()) void run();
    });
    return () => {
      disposed = true;
      window.clearTimeout(timer);
      document.removeEventListener('visibilitychange', onStateChange);
      changes.removeEventListener('change', onStateChange);
    };
  }, [task, intervalMs, enabled, backgroundIntervalMs]);
}
