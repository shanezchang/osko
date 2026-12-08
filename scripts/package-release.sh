#!/usr/bin/env bash
set -euo pipefail

project="$(cd -- "$(dirname -- "$0")/.." && pwd)"
cd "$project"

# Determine version tag (e.g., v1.1.0) from argument, env, or Resources/Info.plist
raw_ver="${1:-${VERSION:-$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' Resources/Info.plist)}}"
tag="${raw_ver#v}"
tag="v${tag}"
arch="$(uname -m)"
dist_dir="$project/dist"
mkdir -p "$dist_dir"

# 1. Build signed self-contained Osko.app (with embedded oskod & osko CLI)
./scripts/build-app.sh "$project/.build/app"
app_path="$project/.build/app/Osko.app"
/usr/bin/codesign --verify --strict "$app_path"

zip_name="Osko-${tag}-${arch}.zip"
dmg_name="Osko-${tag}-${arch}.dmg"
zip_path="$dist_dir/$zip_name"
dmg_path="$dist_dir/$dmg_name"

rm -f "$zip_path" "$dmg_path" "$dist_dir/SHA256SUMS.txt"

# 2. Create macOS-safe .zip archive (preserves bundle permissions & code signatures)
/usr/bin/ditto -c -k --sequesterRsrc --keepParent "$app_path" "$zip_path"

# 3. Create drag-to-Applications .dmg installer
staging="$(mktemp -d "$dist_dir/.dmg-staging.XXXXXXXX")"
trap 'rm -rf -- "$staging"' EXIT
/usr/bin/ditto "$app_path" "$staging/Osko.app"
ln -s /Applications "$staging/Applications"

/usr/bin/hdiutil create \
  -volname "Osko ${tag}" \
  -srcfolder "$staging" \
  -ov \
  -format UDZO \
  -imagekey zlib-level=9 \
  "$dmg_path" >/dev/null

# 4. Generate SHA-256 checksums
(
  cd "$dist_dir"
  /usr/bin/shasum -a 256 "$dmg_name" "$zip_name" > SHA256SUMS.txt
)

echo "Packaged release artifacts in $dist_dir:"
ls -lh "$dmg_path" "$zip_path" "$dist_dir/SHA256SUMS.txt"
cat "$dist_dir/SHA256SUMS.txt"
