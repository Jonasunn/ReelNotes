#!/bin/sh
# Smíðar ReelNotes fyrir Mac (Apple Silicon og Intel) sem ReelNotes.app og uppsetningarskrána ReelNotes.dmg.
# Keyrt á Mac með Rust uppsettu (https://rustup.rs):  sh packaging/build-mac.sh
# Ef ffmpeg og ffprobe eru í packaging/mac-ffmpeg/ fara þau inn í forritapakkann,
# annars notar ReelNotes ffmpeg úr Homebrew (brew install ffmpeg).
set -e
cd "$(dirname "$0")/.."

rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin

# Pakkinn er settur saman á staðbundnum diski: codesign hafnar skrám á sumum netdrifum.
WORK="$(mktemp -d "${TMPDIR:-/tmp}/rynir-mac.XXXXXX")"
APP="$WORK/ReelNotes.app"
mkdir -p dist
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
lipo -create \
  target/aarch64-apple-darwin/release/rynir-desktop \
  target/x86_64-apple-darwin/release/rynir-desktop \
  -output "$APP/Contents/MacOS/rynir"
cp packaging/Info.plist "$APP/Contents/Info.plist"
# Útgáfunúmer úr GitHub-útgáfu (t.d. v0.3.0 → 0.3.0), ef það er gefið.
if [ -n "$APP_VERSION" ]; then
  plutil -replace CFBundleShortVersionString -string "$APP_VERSION" "$APP/Contents/Info.plist"
fi
printf 'APPL????' > "$APP/Contents/PkgInfo"

# Tákn: teiknað skarpt í öllum stærðum sem macOS notar.
ICONSET="$WORK/ReelNotes.iconset"
mkdir -p "$ICONSET"
cargo build --release --example make_icon
ICON=target/release/examples/make_icon
for s in 16 32 128 256 512; do
  "$ICON" $s "$ICONSET/icon_${s}x${s}.png"
  "$ICON" $((s * 2)) "$ICONSET/icon_${s}x${s}@2x.png"
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/ReelNotes.icns"

if [ -x packaging/mac-ffmpeg/ffmpeg ] && [ -x packaging/mac-ffmpeg/ffprobe ]; then
  cp packaging/mac-ffmpeg/ffmpeg packaging/mac-ffmpeg/ffprobe "$APP/Contents/Resources/"
  echo "ffmpeg fer inn í forritið."
else
  echo "ATH: ffmpeg fylgir ekki; hver Mac þarf ffmpeg úr Homebrew."
fi
cp LESTU-MIG.md "$APP/Contents/Resources/" 2>/dev/null || true

chmod 755 "$APP/Contents/MacOS/rynir" "$APP/Contents/Resources/ffmpeg" "$APP/Contents/Resources/ffprobe" 2>/dev/null || true
chmod 644 "$APP/Contents/Resources/LESTU-MIG.md" "$APP/Contents/Info.plist" 2>/dev/null || true

# Óundirritað af Apple (ad-hoc): fyrsta skiptið þarf að leyfa forritið (sjá leiðbeiningar).
codesign --force --sign - "$APP/Contents/MacOS/rynir"
codesign --force --sign - "$APP" || true

# Uppsetningarskrá: opna, draga ReelNotes yfir í Applications.
STAGE="$WORK/dmg"
mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
cp packaging/MAC-LEIDBEININGAR.md "$STAGE/Lestu mig.txt" 2>/dev/null && chmod 644 "$STAGE/Lestu mig.txt" || true
# hdiutil mistekst stundum („Resource busy“) á sjálfvirkum smíðavélum; reynt allt að 5 sinnum.
n=0
until hdiutil create -volname "ReelNotes" -srcfolder "$STAGE" -ov -format UDZO "$WORK/ReelNotes.dmg" >/dev/null; do
  n=$((n + 1))
  if [ $n -ge 5 ]; then echo "hdiutil mistókst"; exit 1; fi
  sleep 5
done
cp "$WORK/ReelNotes.dmg" dist/ReelNotes.dmg
echo "Tilbúið: dist/ReelNotes.dmg"
