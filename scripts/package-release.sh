#!/usr/bin/env bash
set -euo pipefail

project="$(cd -- "$(dirname -- "$0")/.." && pwd)"
cd "$project"

# Determine version tag (e.g., v1.3.0) from argument, env, or Resources/Info.plist
raw_ver="${1:-${VERSION:-$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' Resources/Info.plist)}}"
ver="${raw_ver#v}"
tag="v${ver}"
if [[ ! "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.]+)?$ ]]; then
  echo "Invalid version tag: '$raw_ver' (expected vX.Y.Z)" >&2
  exit 1
fi
plist_ver="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' Resources/Info.plist)"
cargo_ver="$(sed -nE 's/^version = "([^"]+)"/\1/p' daemon/Cargo.toml | head -n1)"
if [[ "$plist_ver" != "$ver" || "$cargo_ver" != "$ver" ]]; then
  echo "Version mismatch: requested $tag, Info.plist=$plist_ver, Cargo.toml=$cargo_ver" >&2
  exit 1
fi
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
