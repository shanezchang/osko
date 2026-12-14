/// <reference types="vite/client" />
import { useEffect } from 'react';
import { listen } from '@tauri-apps/api/event';
import { isTauri } from '@tauri-apps/api/core';

// WebView2 may still report 'visible' when the native window is hidden in the tray.
let inTray = false;
const changes = new EventTarget();
if (isTauri()) {
  const unsubscribe = listen<boolean>('osko-visibility', ({ payload }) => {
    if (inTray === !payload) return;
    inTray = !payload;
    changes.dispatchEvent(new Event('change'));
  });
  if (import.meta.hot) import.meta.hot.dispose(() => void unsubscribe.then((off) => off()));
}

export function usePolling(task: () => Promise<void>, intervalMs: number, enabled = true) {
  useEffect(() => {
    if (!enabled) return;
    let disposed = false;
    let busy = false;
    let timer: number | undefined;
    const visible = () => !disposed && !document.hidden && !inTray;
    const run = async () => {
      window.clearTimeout(timer);
      if (!visible() || busy) return;
      busy = true;
      try {
        await task();
      } finally {
        busy = false;
        if (visible()) timer = window.setTimeout(run, intervalMs);
      }
    };
    document.addEventListener('visibilitychange', run);
    changes.addEventListener('change', run);
    void run();
    return () => {
      disposed = true;
      window.clearTimeout(timer);
      document.removeEventListener('visibilitychange', run);
      changes.removeEventListener('change', run);
    };
  }, [task, intervalMs, enabled]);
}
