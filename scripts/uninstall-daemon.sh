#!/usr/bin/env bash
set -euo pipefail

purge_data=false
for arg in "$@"; do
  case "$arg" in
    --purge-data)
      purge_data=true
      ;;
    -h|--help)
      echo "Usage: $0 [--purge-data]"
      echo "  Stops and removes the local.osko.daemon LaunchAgent."
      echo "  Pass --purge-data to also delete ~/Library/Application Support/Osko and ~/.local/bin/osko."
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      echo "Usage: $0 [--purge-data]" >&2
      exit 2
      ;;
  esac
done

app_support="$HOME/Library/Application Support/Osko"
plist_path="$HOME/Library/LaunchAgents/local.osko.daemon.plist"
uid="$(id -u)"

if /bin/launchctl bootout "gui/$uid/local.osko.daemon" >/dev/null 2>&1; then
  for _ in $(seq 1 20); do
    if ! /bin/launchctl print "gui/$uid/local.osko.daemon" >/dev/null 2>&1; then
      break
    fi
    sleep 0.25
  done
fi

rm -f -- "$plist_path" "$app_support/oskod.sock"

if [[ "$purge_data" == true ]]; then
  if [[ -L "$HOME/.local/bin/osko" ]]; then
    link_target="$(readlink "$HOME/.local/bin/osko" || true)"
    if [[ "$link_target" == "$app_support/bin/osko" ]]; then
      rm -f -- "$HOME/.local/bin/osko"
    fi
  fi
  rm -rf -- "$app_support"
  echo "Removed LaunchAgent and purged all Osko telemetry data."
else
  echo "Stopped and removed LaunchAgent: $plist_path"
  echo "Telemetry history preserved at: $app_support/telemetry.sqlite"
  echo "Pass --purge-data to delete historical SQLite data as well."
fi
