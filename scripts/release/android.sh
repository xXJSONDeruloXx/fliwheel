#!/bin/bash
# Build, align and sign the Android APK (arm64).
#   ANDROID_HOME, NDK_HOME  the SDK and NDK
#   FLIWHEEL_KS             the release keystore (kept outside the repository)
#   FLIWHEEL_KS_PASS        its password (store and key)
#   FLIWHEEL_KS_ALIAS       the key's alias (default fliwheel)
#   OUT                     where to write the signed APK (default fliwheel.apk)
set -euo pipefail
cd "$(dirname "$0")/../../app"
# The workspace keeps debug info in release builds for profiling; an APK does not want it.
export CARGO_PROFILE_RELEASE_DEBUG=false CARGO_PROFILE_RELEASE_STRIP=true
npx tauri android build --apk --target aarch64
IN=src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release-unsigned.apk
BT=$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)
OUT=${OUT:-fliwheel.apk}
ZIPALIGN="$BT/zipalign"; [ -x "$ZIPALIGN" ] || ZIPALIGN="$BT/zipalign.exe"
APKSIGNER="$BT/apksigner"; [ -x "$APKSIGNER" ] || APKSIGNER="$BT/apksigner.bat"
"$ZIPALIGN" -f -p 4 "$IN" aligned.apk
"$APKSIGNER" sign --ks "$FLIWHEEL_KS" --ks-key-alias "${FLIWHEEL_KS_ALIAS:-fliwheel}" --ks-pass env:FLIWHEEL_KS_PASS --key-pass env:FLIWHEEL_KS_PASS --out "$OUT" aligned.apk
rm -f aligned.apk
"$APKSIGNER" verify "$OUT"
echo "signed: $(cd "$(dirname "$OUT")" && pwd)/$(basename "$OUT")"
