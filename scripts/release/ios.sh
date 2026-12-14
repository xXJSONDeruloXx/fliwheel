#!/bin/bash
# Build the iOS app, unsigned, on a Mac with Xcode. An iPhone build is an .ipa to install with a
# sideloading tool (AltStore, SideStore, Sideloadly), which signs it with the player's Apple ID.
#   TARGET  aarch64 (an iPhone, the default) or aarch64-sim (the simulator on an Apple silicon Mac)
#   OUT     where to write the .ipa, or the simulator's .app (default: fliwheel.ipa / fliwheel.app)
# The Xcode project (src-tauri/gen/apple) is generated on first use; Info.ios.plist adds
# fliwheel's own keys to it at build time.
set -euo pipefail
cd "$(dirname "$0")/../../app"
# The workspace keeps debug info in release builds for profiling; the app does not want it.
export CARGO_PROFILE_RELEASE_DEBUG=false CARGO_PROFILE_RELEASE_STRIP=true
TARGET=${TARGET:-aarch64}
if [ ! -d src-tauri/gen/apple ]; then
  npx tauri ios init --ci
fi
# `tauri ios init` makes Tauri's own icon: use fliwheel's.
ICONS=$(find src-tauri/gen/apple -type d -name AppIcon.appiconset | head -1)
[ -n "$ICONS" ] && cp src-tauri/icons/ios/*.png "$ICONS/"
npx tauri ios build --ci --no-sign --target "$TARGET"
if [ "$TARGET" = aarch64-sim ]; then
  BUILT=$(find src-tauri/gen/apple/build -type d -name '*.app' -path '*sim*' | head -1)
  OUT=${OUT:-fliwheel.app}
  rm -rf "$OUT" && cp -R "$BUILT" "$OUT"
else
  BUILT=$(find src-tauri/gen/apple/build -type f -name '*.ipa' | head -1)
  OUT=${OUT:-fliwheel.ipa}
  cp "$BUILT" "$OUT"
fi
echo "built: $OUT"
