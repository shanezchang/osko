#!/usr/bin/env bash
set -euo pipefail

project="$(cd -- "$(dirname -- "$0")/.." && pwd)"
src_dir="${1:-$project/daemon/target/release}"

if [[ ! -x "$src_dir/oskod" ]]; then
  echo "Building oskod release binary..." >&2
  (cd "$project/daemon" && cargo build --release)
  src_dir="$project/daemon/target/release"
fi

app_support="$HOME/Library/Application Support/Osko"
bin_dir="$app_support/bin"
plist_dir="$HOME/Library/LaunchAgents"
plist_path="$plist_dir/local.osko.daemon.plist"
uid="$(id -u)"

mkdir -p "$bin_dir" "$plist_dir"

# Stop any running agent before replacing binary and wait briefly for launchd teardown
if /bin/launchctl bootout "gui/$uid/local.osko.daemon" >/dev/null 2>&1; then
  sleep 1
fi

install -m 755 "$src_dir/oskod" "$bin_dir/oskod"
if [[ -x "$src_dir/osko" ]]; then
  install -m 755 "$src_dir/osko" "$bin_dir/osko"
fi
/usr/bin/codesign --force --sign - "$bin_dir/oskod" >/dev/null 2>&1 || true
if [[ -x "$bin_dir/osko" ]]; then
  /usr/bin/codesign --force --sign - "$bin_dir/osko" >/dev/null 2>&1 || true
fi

cat > "$plist_path" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>local.osko.daemon</string>
  <key>ProgramArguments</key>
  <array>
    <string>$bin_dir/oskod</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <true/>
  <key>ProcessType</key>
  <string>Background</string>
  <key>ThrottleInterval</key>
  <integer>5</integer>
  <key>StandardOutPath</key>
  <string>$app_support/oskod.log</string>
  <key>StandardErrorPath</key>
  <string>$app_support/oskod.log</string>
</dict>
</plist>
EOF

/bin/launchctl bootstrap "gui/$uid" "$plist_path"
/bin/launchctl kickstart -k "gui/$uid/local.osko.daemon"

# Optionally expose `osko` CLI in ~/.local/bin if that directory exists
if [[ -d "$HOME/.local/bin" && -x "$bin_dir/osko" ]]; then
  ln -sf "$bin_dir/osko" "$HOME/.local/bin/osko"
fi

echo "Installed and started LaunchAgent: $plist_path"
echo "Binary: $bin_dir/oskod"
echo "Data:   $app_support/telemetry.sqlite"
