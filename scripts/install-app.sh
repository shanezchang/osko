#!/usr/bin/env bash
set -euo pipefail

project="$(cd -- "$(dirname -- "$0")/.." && pwd)"
cd "$project"

# 1. Build signed release Osko.app + embedded oskod & osko CLI
./scripts/build-app.sh "$project/.build/app"

# 2. Install into /Applications/Osko.app
pkill -x Osko 2>/dev/null || true
sleep 0.5
rm -rf /Applications/Osko.app
/usr/bin/ditto "$project/.build/app/Osko.app" /Applications/Osko.app
/usr/bin/codesign --verify --strict /Applications/Osko.app

# 3. Install / hot-upgrade background LaunchAgent & ~/.local/bin/osko CLI
./scripts/install-daemon.sh "$project/daemon/target/release"

# 4. Launch from /Applications
open /Applications/Osko.app
echo "Installed and launched /Applications/Osko.app"
