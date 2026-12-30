#!/usr/bin/env bash
# Build Lecturo Desktop (Rust + GPUI) and install it for the current user.
#
# Default layout under ~/.local:
#   bin/lecturo                              launcher wrapper
#   lib/lecturo/lecturo-desktop              release binary
#   lib/lecturo/pdfium/libpdfium.so          bundled PDFium
#   share/applications/lecturo.desktop       application-menu entry
#   share/icons/hicolor/scalable/apps/lecturo.svg
#
# Run with --help for options. Nothing in the repository is modified.
set -euo pipefail

usage() {
  cat <<'EOF'
Install Lecturo Desktop locally for the current user.

Usage:
  scripts/install-local.sh [options]

Options:
  --release          Build the optimized release profile (default)
  --debug            Build the debug profile instead (faster builds, slower app)
  --skip-build       Install an already-built target/<profile>/lecturo-desktop
  --prefix DIR       Install under DIR instead of ~/.local
  --uninstall        Remove the installed files (user data is left untouched)
  -h, --help         Show this help

The default install places a `lecturo` launcher in ~/.local/bin and a
Lecturo desktop entry in ~/.local/share/applications. The wrapper points
PDFium at the bundled library, so the app works outside the repository.
For a system-wide Debian .deb package, use scripts/build-deb.sh.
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
trap cleanup_linker_shim EXIT
PROFILE="release"
SKIP_BUILD=0
UNINSTALL=0
PREFIX="${HOME}/.local"

while (($#)); do
  case "$1" in
    -h|--help) usage; exit 0 ;;
    --release) PROFILE="release" ;;
    --debug) PROFILE="debug" ;;
    --skip-build) SKIP_BUILD=1 ;;
    --uninstall) UNINSTALL=1 ;;
    --prefix)
      (($# >= 2)) || die "--prefix needs a directory"
      PREFIX="$2"
      shift
      ;;
    --prefix=*) PREFIX="${1#*=}" ;;
    *) die "unknown option: $1 (try --help)" ;;
  esac
  shift
done

[[ -n "$PREFIX" ]] || die "prefix cannot be empty"
case "$PREFIX" in
  /*) ;;
  *) PREFIX="$PWD/$PREFIX" ;;
esac
PREFIX="${PREFIX%/}"

BIN_DIR="$PREFIX/bin"
LIB_DIR="$PREFIX/lib/lecturo"
PDFIUM_DIR="$LIB_DIR/pdfium"
DATA_DIR="${XDG_DATA_HOME:-$PREFIX/share}"
APPS_DIR="$DATA_DIR/applications"
ICON_DIR="$DATA_DIR/icons/hicolor/scalable/apps"
WRAPPER="$BIN_DIR/lecturo"
WRAPPER_ALIAS="$BIN_DIR/lecturo-desktop"
DESKTOP_FILE="$APPS_DIR/lecturo.desktop"
ICON_FILE="$ICON_DIR/lecturo.svg"
BINARY_DEST="$LIB_DIR/lecturo-desktop"
PDFIUM_SRC="$REPO_ROOT/lecturo-desktop/assets/pdfium/libpdfium.so"
ICON_SRC="$REPO_ROOT/lecturo-desktop/assets/lecturo.svg"

refresh_caches() {
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APPS_DIR" >/dev/null 2>&1 || true
  fi
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t "$DATA_DIR/icons/hicolor" >/dev/null 2>&1 || true
  fi
}

if (( UNINSTALL )); then
  rm -f -- "$WRAPPER" "$WRAPPER_ALIAS" "$DESKTOP_FILE" "$ICON_FILE" "$BINARY_DEST"
  rm -f -- "$PDFIUM_DIR/libpdfium.so"
  rmdir --ignore-fail-on-non-empty -- "$PDFIUM_DIR" "$LIB_DIR" "$ICON_DIR" "$APPS_DIR" 2>/dev/null || true
  refresh_caches
  printf 'Uninstalled Lecturo Desktop from %s\n' "$PREFIX"
  printf 'User data was left untouched (normally ~/.local/share/lecturo-gpui).\n'
  exit 0
fi

command -v cargo >/dev/null 2>&1 || die "cargo not found; install the Rust toolchain first (rust-toolchain.toml pins it)"
[[ -f "$PDFIUM_SRC" ]] || die "bundled PDFium is missing: $PDFIUM_SRC"
[[ -f "$ICON_SRC" ]] || die "application icon is missing: $ICON_SRC"

TARGET_DIR="${CARGO_TARGET_DIR:-$REPO_ROOT/target}"
case "$TARGET_DIR" in
  /*) ;;
  *) TARGET_DIR="$REPO_ROOT/$TARGET_DIR" ;;
esac
BUILT_BIN="$TARGET_DIR/$PROFILE/lecturo-desktop"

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

install -d -m 755 -- "$BIN_DIR" "$LIB_DIR" "$PDFIUM_DIR" "$APPS_DIR" "$ICON_DIR"
install -m 755 -- "$BUILT_BIN" "$BINARY_DEST"
install -m 644 -- "$PDFIUM_SRC" "$PDFIUM_DIR/libpdfium.so"
install -m 644 -- "$ICON_SRC" "$ICON_FILE"

cat > "$WRAPPER" <<EOF
#!/usr/bin/env sh
# Installed by lecturo-desktop/scripts/install-local.sh
if [ -z "\${LECTURO_PDFIUM_PATH:-}" ]; then
  export LECTURO_PDFIUM_PATH="$PDFIUM_DIR/libpdfium.so"
fi
exec "$BINARY_DEST" "\$@"
EOF
chmod 755 -- "$WRAPPER"
ln -sfn -- lecturo "$WRAPPER_ALIAS"

cat > "$DESKTOP_FILE" <<EOF
[Desktop Entry]
Type=Application
Version=1.0
Name=Lecturo
GenericName=PDF and EPUB Reader
Comment=Read PDF and EPUB documents, select passages, and ask AI
TryExec=$WRAPPER
Exec="$WRAPPER" %F
Icon=lecturo
Terminal=false
Categories=Office;Education;Viewer;
MimeType=application/pdf;application/epub+zip;
StartupWMClass=lecturo
EOF
chmod 644 -- "$DESKTOP_FILE"
refresh_caches

printf '\nInstalled Lecturo Desktop.\n'
printf '  binary:  %s\n' "$BINARY_DEST"
printf '  pdfium:  %s\n' "$PDFIUM_DIR/libpdfium.so"
printf '  command: %s\n' "$WRAPPER"
printf '  menu:    %s\n' "$DESKTOP_FILE"
printf '\nLaunch it from your application menu, or run: %s\n' "$WRAPPER"
case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *) printf 'Note: %s is not on PATH; add it or use the full path above.\n' "$BIN_DIR" ;;
esac
printf 'Uninstall with: %s --uninstall\n' "$REPO_ROOT/lecturo-desktop/scripts/install-local.sh"
