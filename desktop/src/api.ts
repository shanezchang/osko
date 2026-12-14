import { invoke } from '@tauri-apps/api/core';
import type {
  EnergyLedger,
  Episode,
  Profile,
  Replay,
  SystemEvent,
  LiveSnapshot,
  MemoryGrowthEntry,
  RangeAppSummary,
  TimelineBundle,
} from './types';

export const api = {
  getLiveSnapshot: () => invoke<LiveSnapshot>('get_live_snapshot'),
  getProfiles: (days: number) => invoke<Profile[]>('get_profiles', { days }),
  getEpisodes: (days: number) => invoke<Episode[]>('get_episodes', { days }),
  replayAt: (ts: number) => invoke<Replay>('replay_at', { ts }),
  getSystemEvents: (ts: number) => invoke<SystemEvent[]>('get_system_events', { ts }),
  markRecent: (note: string) => invoke<number>('mark_recent', { note }),
  getTimeline: (hours: number, maxPoints = 240) =>
    invoke<TimelineBundle>('get_timeline', { hours, maxPoints }),
  getWindowApps: (fromTs: number, toTs: number, limit = 15) =>
    invoke<RangeAppSummary[]>('get_window_apps', { fromTs, toTs, limit }),
  getMemoryGrowth: (hours: number, limit = 20) =>
    invoke<MemoryGrowthEntry[]>('get_memory_growth', { hours, limit }),
  getEnergyLedger: (days = 30) => invoke<EnergyLedger>('get_energy_ledger', { days }),
  getCmdlines: (pids: number[]) => invoke<Record<number, string>>('get_cmdlines', { pids }),
  terminateProcess: (pid: number, startedUs: number, force: boolean) =>
    invoke<void>('terminate_process', { pid, startedUs, force }),
  startDaemon: () => invoke<string>('start_daemon'),
  stopDaemon: () => invoke<string>('stop_daemon'),
};
