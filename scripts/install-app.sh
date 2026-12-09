#!/usr/bin/env bash
set -euo pipefail

project="$(cd -- "$(dirname -- "$0")/.." && pwd)"
cd -- "$project"

if [[ ! -w /Applications ]]; then
  echo "Error: /Applications is not writable by $(id -un)." >&2
  exit 1
fi

# 1. Build signed release Osko.app + embedded oskod & osko CLI
./scripts/build-app.sh "$project/.build/app"

# 2. Stop running user instance cleanly and stage replacement bundle before swapping
uid="$(id -u)"
pkill -u "$uid" -x Osko 2>/dev/null || true
for _ in $(seq 1 20); do
  if ! pgrep -u "$uid" -x Osko >/dev/null 2>&1; then
    break
  fi
  sleep 0.25
done

staged_app="/Applications/.Osko.app.staging.$$"
backup_app="/Applications/.Osko.app.backup.$$"
cleanup() {
  rm -rf -- "$staged_app"
}
trap cleanup EXIT

/usr/bin/ditto "$project/.build/app/Osko.app" "$staged_app"
/usr/bin/codesign --verify --strict "$staged_app"

if [[ -e /Applications/Osko.app ]]; then
  mv -- /Applications/Osko.app "$backup_app"
fi
if mv -- "$staged_app" /Applications/Osko.app; then
  rm -rf -- "$backup_app"
else
  if [[ -e "$backup_app" && ! -e /Applications/Osko.app ]]; then
    mv -- "$backup_app" /Applications/Osko.app || true
  fi
  exit 1
fi

# 3. Install / hot-upgrade background LaunchAgent & ~/.local/bin/osko CLI
./scripts/install-daemon.sh "$project/daemon/target/release"

# 4. Launch from /Applications
open /Applications/Osko.app
echo "Installed and launched /Applications/Osko.app"
