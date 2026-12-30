#!/usr/bin/env bash
# Build a Debian package for Lecturo Desktop (Rust + GPUI).
#
# The package installs under /usr:
#   /usr/bin/lecturo                              launcher wrapper
#   /usr/bin/lecturo-desktop -> lecturo           alias
#   /usr/lib/lecturo/lecturo-desktop              release binary
#   /usr/lib/lecturo/pdfium/libpdfium.so          bundled PDFium
#   /usr/share/applications/lecturo.desktop       application-menu entry
#   /usr/share/icons/hicolor/scalable/apps/lecturo.svg
#
# Install the result with: sudo apt install ./lecturo-desktop/dist/lecturo_*_amd64.deb
set -euo pipefail

usage() {
  cat <<'EOF'
Build a Debian .deb package for Lecturo Desktop.

Usage:
  scripts/build-deb.sh [options]

Options:
  --release          Build the optimized release profile (default)
  --debug            Build the debug profile instead
  --skip-build       Package an already-built target/<profile>/lecturo-desktop
  --output DIR       Write the .deb to DIR (default: lecturo-desktop/dist)
  -h, --help         Show this help

Requires dpkg-deb (dpkg-dev also enables accurate shared-library Depends via
dpkg-shlibdeps). The package installs system-wide under /usr; use
scripts/install-local.sh for a per-user ~/.local install.
EOF
}

die() {
  printf 'error: %s\n' "$*" >&2
  exit 1
}

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/../.." && pwd)"
# shellcheck source=linker-shim.sh
source "$SCRIPT_DIR/linker-shim.sh"
PKGROOT=""
cleanup_build_temps() {
  cleanup_linker_shim
  if [[ -n "${PKGROOT:-}" ]]; then
    rm -rf -- "$PKGROOT" || true
  fi
}
trap cleanup_build_temps EXIT
PROFILE="release"
SKIP_BUILD=0
OUTPUT_DIR="$REPO_ROOT/lecturo-desktop/dist"

while (($#)); do
  case "$1" in
    -h|--help) usage; exit 0 ;;
    --release) PROFILE="release" ;;
    --debug) PROFILE="debug" ;;
    --skip-build) SKIP_BUILD=1 ;;
    --output)
      (($# >= 2)) || die "--output needs a directory"
      OUTPUT_DIR="$2"
      shift
      ;;
    --output=*) OUTPUT_DIR="${1#*=}" ;;
    *) die "unknown option: $1 (try --help)" ;;
  esac
  shift
done

command -v dpkg-deb >/dev/null 2>&1 || die "dpkg-deb not found; install dpkg-dev or build the .deb on Debian/Ubuntu"
case "$(uname -s)" in
  Linux) ;;
  *) die "building a Debian package requires Linux" ;;
esac

VERSION="$(awk -F'"' '/^version = / {print $2; exit}' "$REPO_ROOT/lecturo-desktop/Cargo.toml")"
[[ -n "$VERSION" ]] || die "could not read the Lecturo version from Cargo.toml"
DEB_VERSION="${LECTURO_DEB_VERSION:-${VERSION}-1}"
if command -v dpkg >/dev/null 2>&1; then
  ARCH="$(dpkg --print-architecture)"
else
  case "$(uname -m)" in
    x86_64|amd64) ARCH="amd64" ;;
    aarch64|arm64) ARCH="arm64" ;;
    i386|i686) ARCH="i386" ;;
    *) die "unsupported architecture: $(uname -m)" ;;
  esac
fi

TARGET_DIR="${CARGO_TARGET_DIR:-$REPO_ROOT/target}"
case "$TARGET_DIR" in
  /*) ;;
  *) TARGET_DIR="$REPO_ROOT/$TARGET_DIR" ;;
esac
BUILT_BIN="$TARGET_DIR/$PROFILE/lecturo-desktop"
PDFIUM_SRC="$REPO_ROOT/lecturo-desktop/assets/pdfium/libpdfium.so"
ICON_SRC="$REPO_ROOT/lecturo-desktop/assets/lecturo.svg"
LICENSE_SRC="$REPO_ROOT/LICENSE"

[[ -f "$PDFIUM_SRC" ]] || die "bundled PDFium is missing: $PDFIUM_SRC"
[[ -f "$ICON_SRC" ]] || die "application icon is missing: $ICON_SRC"
[[ -f "$LICENSE_SRC" ]] || die "repository LICENSE is missing: $LICENSE_SRC"

if (( ! SKIP_BUILD )); then
  build_args=(build --locked -p lecturo-desktop)
  if [[ "$PROFILE" == "release" ]]; then
    build_args+=(--release)
  fi
  prepare_linker_shim
  printf 'Building lecturo-desktop (%s)…\n' "$PROFILE"
  (cd -- "$REPO_ROOT" && cargo "${build_args[@]}")
fi
[[ -x "$BUILT_BIN" ]] || die "built binary not found at $BUILT_BIN (run without --skip-build, or build target/$PROFILE/lecturo-desktop first)"

OUTPUT_DIR="${OUTPUT_DIR%/}"
case "$OUTPUT_DIR" in
  /*) ;;
  *) OUTPUT_DIR="$PWD/$OUTPUT_DIR" ;;
esac
mkdir -p -- "$OUTPUT_DIR"
OUTPUT_DIR="$(cd -- "$OUTPUT_DIR" && pwd)"

MAINTAINER_NAME="${MAINTAINER_NAME:-$(git -C "$REPO_ROOT" config user.name 2>/dev/null || true)}"
MAINTAINER_EMAIL="${MAINTAINER_EMAIL:-$(git -C "$REPO_ROOT" config user.email 2>/dev/null || true)}"
[[ -n "$MAINTAINER_NAME" ]] || MAINTAINER_NAME="Lecturo contributors"
[[ -n "$MAINTAINER_EMAIL" ]] || MAINTAINER_EMAIL="lecturo@localhost"

PKGROOT="$(mktemp -d "${TMPDIR:-/tmp}/lecturo-deb.XXXXXX")"

install -d -m 755 -- \
  "$PKGROOT/DEBIAN" \
  "$PKGROOT/usr/bin" \
  "$PKGROOT/usr/lib/lecturo/pdfium" \
  "$PKGROOT/usr/share/applications" \
  "$PKGROOT/usr/share/icons/hicolor/scalable/apps" \
  "$PKGROOT/usr/share/doc/lecturo"
install -m 755 -- "$BUILT_BIN" "$PKGROOT/usr/lib/lecturo/lecturo-desktop"
install -m 644 -- "$PDFIUM_SRC" "$PKGROOT/usr/lib/lecturo/pdfium/libpdfium.so"
install -m 644 -- "$ICON_SRC" "$PKGROOT/usr/share/icons/hicolor/scalable/apps/lecturo.svg"
install -m 644 -- "$LICENSE_SRC" "$PKGROOT/usr/share/doc/lecturo/LICENSE"

cat > "$PKGROOT/usr/bin/lecturo" <<'EOF'
#!/usr/bin/env sh
if [ -z "${LECTURO_PDFIUM_PATH:-}" ]; then
  export LECTURO_PDFIUM_PATH="/usr/lib/lecturo/pdfium/libpdfium.so"
fi
exec "/usr/lib/lecturo/lecturo-desktop" "$@"
EOF
chmod 755 -- "$PKGROOT/usr/bin/lecturo"
ln -s lecturo "$PKGROOT/usr/bin/lecturo-desktop"

cat > "$PKGROOT/usr/share/applications/lecturo.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Version=1.0
Name=Lecturo
GenericName=PDF and EPUB Reader
Comment=Read PDF and EPUB documents, select passages, and ask AI
TryExec=/usr/bin/lecturo
Exec="/usr/bin/lecturo" %F
Icon=lecturo
Terminal=false
Categories=Office;Education;Viewer;
MimeType=application/pdf;application/epub+zip;
StartupWMClass=lecturo
EOF
chmod 644 -- "$PKGROOT/usr/share/applications/lecturo.desktop"

cat > "$PKGROOT/usr/share/doc/lecturo/copyright" <<EOF
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: Lecturo
Source: https://github.com/adipginting/lecturo

Files: *
Copyright: 2026 ${MAINTAINER_NAME}
License: AGPL-3.0-only
 The full license text is installed at /usr/share/doc/lecturo/LICENSE.
 On Debian systems the common AGPL-3 text may be found at
 /usr/share/common-licenses/AGPL-3.
EOF
chmod 644 -- "$PKGROOT/usr/share/doc/lecturo/copyright"

cat > "$PKGROOT/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t /usr/share/icons/hicolor || true
fi
exit 0
EOF
cat > "$PKGROOT/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = "remove" ] || [ "$1" = "purge" ]; then
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
  fi
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t /usr/share/icons/hicolor || true
  fi
fi
exit 0
EOF
chmod 755 -- "$PKGROOT/DEBIAN/postinst" "$PKGROOT/DEBIAN/postrm"

DEPENDS=""
if command -v dpkg-shlibdeps >/dev/null 2>&1; then
  mkdir -p "$PKGROOT/.shlibs/debian"
  cat > "$PKGROOT/.shlibs/debian/control" <<'EOF'
Source: lecturo
Section: office
Priority: optional
Maintainer: placeholder <placeholder@localhost>
Standards-Version: 4.6.2

Package: lecturo
Architecture: any
Description: placeholder
EOF
  if deps="$(cd -- "$PKGROOT/.shlibs" && dpkg-shlibdeps -O "$PKGROOT/usr/lib/lecturo/lecturo-desktop" 2>/dev/null)"; then
    DEPENDS="$(printf '%s\n' "$deps" | sed -n 's/^shlibs:Depends=//p' | head -n 1)"
  fi
  rm -rf -- "$PKGROOT/.shlibs"
fi
if [[ -z "$DEPENDS" ]]; then
  DEPENDS="libc6, libgcc-s1, libgtk-3-0 | libgtk-3-0t64, libdbus-1-3, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libwayland-cursor0, libwayland-egl1, libx11-6, libxext6, libxcursor1, libxi6, libxinerama1, libxrandr2, libxcomposite1, libxdamage1, libxfixes3, libxrender1, libxcb1, libfontconfig1, libfreetype6, libvulkan1, libegl1, libgl1"
fi

INSTALLED_SIZE="$(du -sk -- "$PKGROOT/usr" | cut -f1)"
cat > "$PKGROOT/DEBIAN/control" <<EOF
Package: lecturo
Version: ${DEB_VERSION}
Section: office
Priority: optional
Architecture: ${ARCH}
Maintainer: ${MAINTAINER_NAME} <${MAINTAINER_EMAIL}>
Installed-Size: ${INSTALLED_SIZE}
Depends: ${DEPENDS}
Description: PDF/EPUB reader with passage-based AI conversations
 Lecturo reads PDF and EPUB documents, turns a selected passage or
 screenshot into a draft, and lets the first AI reply turn that draft into
 a conversation with the excerpt as its frozen context.
EOF
chmod 644 -- "$PKGROOT/DEBIAN/control"
find "$PKGROOT" -type d -exec chmod 755 {} +

DEB_PATH="$OUTPUT_DIR/lecturo_${DEB_VERSION}_${ARCH}.deb"
rm -f -- "$DEB_PATH"
if dpkg-deb --help 2>/dev/null | grep -q -- '--root-owner-group'; then
  dpkg-deb --root-owner-group --build "$PKGROOT" "$DEB_PATH" >/dev/null
else
  dpkg-deb --build "$PKGROOT" "$DEB_PATH" >/dev/null
fi

printf 'Built %s\n' "$DEB_PATH"
printf 'Install with: sudo apt install %s\n' "$DEB_PATH"
