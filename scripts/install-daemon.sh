#!/usr/bin/env bash
set -euo pipefail

xml_escape() {
  local s="$1"
  s="${s//&/&amp;}"
  s="${s//</&lt;}"
  s="${s//>/&gt;}"
  s="${s//\"/&quot;}"
  s="${s//\'/&apos;}"
  printf '%s' "$s"
}

project="$(cd -- "$(dirname -- "$0")/.." && pwd)"
src_dir="${1:-$project/daemon/target/release}"

if [[ ! -x "$src_dir/oskod" ]]; then
  echo "Building oskod release binary..." >&2
  (cd -- "$project/daemon" && cargo build --release)
  src_dir="$project/daemon/target/release"
fi

src_dir="$(cd -- "$src_dir" && pwd)"
app_support="$HOME/Library/Application Support/Osko"
bin_dir="$app_support/bin"
plist_dir="$HOME/Library/LaunchAgents"
plist_path="$plist_dir/local.osko.daemon.plist"
uid="$(id -u)"

mkdir -p -- "$bin_dir" "$plist_dir"
chmod 700 "$app_support"
bin_dir_real="$(cd -- "$bin_dir" && pwd)"

# Stop any running agent before replacing binary and wait for launchd teardown
if /bin/launchctl bootout "gui/$uid/local.osko.daemon" >/dev/null 2>&1; then
  for _ in $(seq 1 20); do
    if ! /bin/launchctl print "gui/$uid/local.osko.daemon" >/dev/null 2>&1; then
      break
    fi
    sleep 0.25
  done
fi

if [[ "$src_dir" != "$bin_dir_real" ]]; then
  install -m 755 "$src_dir/oskod" "$bin_dir/oskod"
  if [[ -x "$src_dir/osko" ]]; then
    install -m 755 "$src_dir/osko" "$bin_dir/osko"
  fi
fi

/usr/bin/codesign --force --sign - "$bin_dir/oskod"
/usr/bin/codesign --verify --strict "$bin_dir/oskod"
if [[ -x "$bin_dir/osko" ]]; then
  /usr/bin/codesign --force --sign - "$bin_dir/osko"
  /usr/bin/codesign --verify --strict "$bin_dir/osko"
fi

escaped_bin="$(xml_escape "$bin_dir/oskod")"
escaped_log="$(xml_escape "$app_support/oskod.log")"

tmp_plist="$(mktemp "$plist_dir/.local.osko.daemon.plist.XXXXXXXX")"
trap 'rm -f -- "$tmp_plist"' EXIT

cat > "$tmp_plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>local.osko.daemon</string>
  <key>ProgramArguments</key>
  <array>
    <string>${escaped_bin}</string>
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
  <string>${escaped_log}</string>
  <key>StandardErrorPath</key>
  <string>${escaped_log}</string>
</dict>
</plist>
EOF

/usr/bin/plutil -lint "$tmp_plist" >/dev/null
mv -f -- "$tmp_plist" "$plist_path"

/bin/launchctl enable "gui/$uid/local.osko.daemon" >/dev/null 2>&1 || true
if ! /bin/launchctl bootstrap "gui/$uid" "$plist_path" >/dev/null 2>&1; then
  /bin/launchctl kickstart -k "gui/$uid/local.osko.daemon"
fi

# Optionally expose `osko` CLI in ~/.local/bin if that directory exists
if [[ -d "$HOME/.local/bin" && -x "$bin_dir/osko" ]]; then
  ln -sf "$bin_dir/osko" "$HOME/.local/bin/osko"
fi

echo "Installed and started LaunchAgent: $plist_path"
echo "Binary: $bin_dir/oskod"
echo "Data:   $app_support/telemetry.sqlite"
