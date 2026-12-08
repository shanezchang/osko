#!/usr/bin/env bash
set -euo pipefail

project="$(cd -- "$(dirname -- "$0")/.." && pwd)"
destination="${1:-$project/.build/app}"
mkdir -p "$destination"
destination="$(cd "$destination" && pwd)"
app="$destination/Osko.app"

# 1. Build Rust daemon & CLI (release)
cd "$project/daemon"
cargo build --release
rust_bin="$project/daemon/target/release"

# 2. Build SwiftUI client (release, linked against host macOS SDK so native Liquid Glass & split-view chrome align properly)
cd "$project"
sdk_ver="$(xcrun --show-sdk-version)"
swift build -c release \
    -Xlinker -platform_version -Xlinker macos -Xlinker 14.0 -Xlinker "$sdk_ver"
swift_bin="$(swift build -c release --show-bin-path)"

# 3. Assemble self-contained Osko.app with embedded helpers
scratch="$(mktemp -d "$destination/.osko-bundle.XXXXXXXX")"
trap 'rm -rf -- "$scratch"' EXIT
bundle="$scratch/Osko.app"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources" "$bundle/Contents/Helpers"

install -m 755 "$swift_bin/Osko" "$bundle/Contents/MacOS/Osko"
install -m 755 "$rust_bin/oskod" "$bundle/Contents/Helpers/oskod"
install -m 755 "$rust_bin/osko" "$bundle/Contents/Helpers/osko"
install -m 644 Resources/Info.plist "$bundle/Contents/Info.plist"
install -m 644 Resources/AppIcon.icns "$bundle/Contents/Resources/AppIcon.icns"

# 4. Ad-hoc sign nested helpers first, then app bundle
/usr/bin/codesign --force --sign - "$bundle/Contents/Helpers/oskod"
/usr/bin/codesign --force --sign - "$bundle/Contents/Helpers/osko"
/usr/bin/codesign --force --sign - "$bundle"
/usr/bin/codesign --verify --strict "$bundle"

rm -rf -- "$app"
mv -- "$bundle" "$app"
printf '%s\n' "$app"
