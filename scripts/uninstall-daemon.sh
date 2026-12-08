#!/usr/bin/env bash
set -euo pipefail

app_support="$HOME/Library/Application Support/Osko"
plist_path="$HOME/Library/LaunchAgents/local.osko.daemon.plist"
uid="$(id -u)"

/bin/launchctl bootout "gui/$uid/local.osko.daemon" >/dev/null 2>&1 || true
rm -f "$plist_path" "$app_support/oskod.sock"

if [[ "${1:-}" == "--purge-data" ]]; then
  rm -rf "$app_support"
  echo "Removed LaunchAgent and purged all Osko telemetry data."
else
  echo "Stopped and removed LaunchAgent: $plist_path"
  echo "Telemetry history preserved at: $app_support/telemetry.sqlite"
  echo "Pass --purge-data to delete historical SQLite data as well."
fi
