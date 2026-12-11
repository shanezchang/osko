import { invoke } from '@tauri-apps/api/core';
import type {
  EnergyLedger,
  IncidentRecord,
  LiveSnapshot,
  MemoryGrowthEntry,
  RangeAppSummary,
  TimelineBundle,
} from './types';

export const api = {
  getLiveSnapshot: () => invoke<LiveSnapshot>('get_live_snapshot'),
  getTimeline: (hours: number, maxPoints = 240) =>
    invoke<TimelineBundle>('get_timeline', { hours, maxPoints }),
  getWindowApps: (fromTs: number, toTs: number, limit = 15) =>
    invoke<RangeAppSummary[]>('get_window_apps', { fromTs, toTs, limit }),
  getMemoryGrowth: (hours: number, limit = 20) =>
    invoke<MemoryGrowthEntry[]>('get_memory_growth', { hours, limit }),
  getIncidents: (hours: number, limit = 40) =>
    invoke<IncidentRecord[]>('get_incidents', { hours, limit }),
  getEnergyLedger: (days = 30) => invoke<EnergyLedger>('get_energy_ledger', { days }),
  getCmdlines: (pids: number[]) => invoke<Record<number, string>>('get_cmdlines', { pids }),
  terminateProcess: (pid: number, startedUs: number, force: boolean) =>
    invoke<void>('terminate_process', { pid, startedUs, force }),
  startDaemon: () => invoke<string>('start_daemon'),
  stopDaemon: () => invoke<string>('stop_daemon'),
};
