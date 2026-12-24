#!/usr/bin/env bash
# Empacota o GithubRepo-sync para macOS (.app + .tar.gz; DMG quando hdiutil existe).
#
# Uso:
#   packaging/macos/package.sh [caminho-do-binario]
#
# Variáveis:
#   VERSION   sobrescreve a versão (padrão: workspace.package.version do Cargo.toml)
#   OUT_DIR   diretório de saída (padrão: <repo>/dist)
#   ARCH      arquitetura (padrão: uname -m)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BINARY="${1:-$ROOT/target/release/githubreposync}"
VERSION="${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)}"
OUT_DIR="${OUT_DIR:-$ROOT/dist}"
ARCH="${ARCH:-$(uname -m)}"
NAME="githubreposync-${VERSION}-macos-${ARCH}"
STAGE="$OUT_DIR/$NAME"
APP_NAME="GithubRepo-sync.app"
APP="$STAGE/$APP_NAME"
BUNDLE_ID="br.dev.yanhenrique.githubreposync"

if [ ! -x "$BINARY" ]; then
  echo "Binário não encontrado ou sem permissão de execução: $BINARY" >&2
  echo "Rode antes: cargo build --release -p ghs-desktop -p ghs-server" >&2
  exit 1
fi

rm -rf "$STAGE"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$OUT_DIR"
install -m 0755 "$BINARY" "$APP/Contents/MacOS/githubreposync"
SERVER="$(dirname "$BINARY")/githubreposync-server"
if [ -x "$SERVER" ]; then
  install -m 0755 "$SERVER" "$APP/Contents/MacOS/githubreposync-server"
fi
install -m 0644 "$ROOT/LICENSE" "$APP/Contents/Resources/LICENSE"

ICON_SRC="$ROOT/static/icon-180.png"
if command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
  ICONSET="$STAGE/githubreposync.iconset"
  mkdir -p "$ICONSET"
  for spec in \
    "16 icon_16x16.png" \
    "32 icon_16x16@2x.png" \
    "32 icon_32x32.png" \
    "64 icon_32x32@2x.png" \
    "128 icon_128x128.png" \
    "256 icon_128x128@2x.png" \
    "256 icon_256x256.png" \
    "512 icon_256x256@2x.png" \
    "512 icon_512x512.png" \
    "1024 icon_512x512@2x.png"; do
    size="${spec%% *}"
    name="${spec#* }"
    sips -z "$size" "$size" "$ICON_SRC" --out "$ICONSET/$name" >/dev/null
  done
  iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/githubreposync.icns"
  rm -rf "$ICONSET"
else
  # Sem ferramentas do macOS (ex.: validação do layout no Linux): guarda o PNG.
  install -m 0644 "$ICON_SRC" "$APP/Contents/Resources/githubreposync.png"
fi

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>GithubRepo-sync</string>
  <key>CFBundleDisplayName</key><string>GithubRepo-sync</string>
  <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
  <key>CFBundleExecutable</key><string>githubreposync</string>
  <key>CFBundleIconFile</key><string>githubreposync</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

TARBALL="$OUT_DIR/$NAME.tar.gz"
tar -C "$STAGE" -czf "$TARBALL" "$APP_NAME"
echo "App macOS: $APP"
echo "Pacote macOS: $TARBALL"

if command -v hdiutil >/dev/null 2>&1; then
  DMG_ROOT="$STAGE/dmg"
  mkdir -p "$DMG_ROOT"
  cp -R "$APP" "$DMG_ROOT/$APP_NAME"
  ln -s /Applications "$DMG_ROOT/Applications"
  DMG="$OUT_DIR/$NAME.dmg"
  rm -f "$DMG"
  hdiutil create -volname "GithubRepo-sync" -srcfolder "$DMG_ROOT" \
    -ov -format UDZO "$DMG" >/dev/null
  echo "DMG macOS: $DMG"
else
  echo "hdiutil não encontrado (fora do macOS); DMG opcional não gerado."
fi