#!/usr/bin/env bash
# Empacota o RepoDeck para Linux (tar.gz portátil + .deb opcional).
#
# Uso:
#   packaging/linux/package.sh [caminho-do-binario]
#
# Variáveis:
#   VERSION   sobrescreve a versão (padrão: workspace.package.version do Cargo.toml)
#   OUT_DIR   diretório de saída (padrão: <repo>/dist)
#   ARCH      arquitetura (padrão: uname -m)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BINARY="${1:-$ROOT/target/release/repodeck}"
VERSION="${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)}"
OUT_DIR="${OUT_DIR:-$ROOT/dist}"
ARCH="${ARCH:-$(uname -m)}"
NAME="repodeck-${VERSION}-linux-${ARCH}"
STAGE="$OUT_DIR/$NAME"

if [ ! -x "$BINARY" ]; then
  echo "Binário não encontrado ou sem permissão de execução: $BINARY" >&2
  echo "Rode antes: cargo build --release -p repodeck-desktop" >&2
  exit 1
fi

rm -rf "$STAGE"
mkdir -p "$STAGE/usr/bin" "$STAGE/usr/share/applications" \
  "$STAGE/usr/share/icons/hicolor/180x180/apps" "$STAGE/usr/share/doc/repodeck"
install -m 0755 "$BINARY" "$STAGE/usr/bin/repodeck"
SERVER="$(dirname "$BINARY")/repodeck-server"
if [ -x "$SERVER" ]; then
  install -m 0755 "$SERVER" "$STAGE/usr/bin/repodeck-server"
fi
install -m 0644 "$ROOT/packaging/linux/repodeck.desktop" \
  "$STAGE/usr/share/applications/repodeck.desktop"
install -m 0644 "$ROOT/static/icon-180.png" \
  "$STAGE/usr/share/icons/hicolor/180x180/apps/repodeck.png"
install -m 0644 "$ROOT/LICENSE" "$STAGE/usr/share/doc/repodeck/LICENSE"

mkdir -p "$OUT_DIR"
TARBALL="$OUT_DIR/$NAME.tar.gz"
tar -C "$STAGE" -czf "$TARBALL" usr
echo "Pacote Linux: $TARBALL"

if command -v dpkg-deb >/dev/null 2>&1; then
  DEB_ARCH="$(case "$ARCH" in x86_64|amd64) echo amd64;; aarch64|arm64) echo arm64;; *) echo "$ARCH";; esac)"
  DEB_VERSION="$(printf '%s' "$VERSION" | tr '-' '~')"
  DEB_ROOT="$OUT_DIR/$NAME-deb"
  rm -rf "$DEB_ROOT"
  mkdir -p "$DEB_ROOT/DEBIAN"
  cp -a "$STAGE/usr" "$DEB_ROOT/usr"
  cat > "$DEB_ROOT/DEBIAN/control" <<EOF
Package: repodeck
Version: $DEB_VERSION
Section: utils
Priority: optional
Architecture: $DEB_ARCH
Maintainer: yanhenrique-dev <yanhenrique-dev@users.noreply.github.com>
Description: Atualizador local de repositórios do GitHub baixados em ZIP
 Interface desktop nativa (GPUI Kit) e servidor Rust compatível com a API v1.
Depends: libc6, libgcc-s1, libbz2-1.0, liblzma5, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libwayland-egl1, libegl1, libvulkan1
EOF
  dpkg-deb --build --root-owner-group "$DEB_ROOT" \
    "$OUT_DIR/repodeck_${DEB_VERSION}_${DEB_ARCH}.deb" >/dev/null
  echo "Pacote Debian: $OUT_DIR/repodeck_${DEB_VERSION}_${DEB_ARCH}.deb"
else
  echo "dpkg-deb não encontrado; .deb opcional não gerado (tar.gz gerado)."
fi
