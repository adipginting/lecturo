# Shared by install-local.sh and build-deb.sh.
# Some Linux installs have the libxkbcommon-x11 runtime library but not the
# unversioned `libxkbcommon-x11.so` development symlink. Cargo needs `-lxkbcommon-x11`
# at link time, so provide a temporary linker directory containing that symlink.

LINKER_SHIM_DIR=""

prepare_linker_shim() {
  command -v cc >/dev/null 2>&1 || return 0
  local multiarch shim_dir="" name runtime dir known_missing=0
  multiarch="$(cc -print-multiarch 2>/dev/null || true)"

  for name in xkbcommon-x11 xkbcommon; do
    if [[ "$(cc -print-file-name="lib${name}.so" 2>/dev/null || true)" != "lib${name}.so" ]]; then
      continue
    fi
    runtime=""
    if command -v ldconfig >/dev/null 2>&1; then
      runtime="$(ldconfig -p 2>/dev/null | awk -v lib="lib${name}.so.0" '$1 == lib { print $NF; exit }')"
    fi
    if [[ -z "$runtime" ]]; then
      for dir in "${multiarch:+/usr/lib/$multiarch}" "${multiarch:+/lib/$multiarch}" /usr/lib64 /usr/lib /lib; do
        [[ -n "$dir" ]] || continue
        if [[ -e "$dir/lib${name}.so.0" ]]; then
          runtime="$dir/lib${name}.so.0"
          break
        fi
      done
    fi
    if [[ -n "$runtime" && -e "$runtime" ]]; then
      if [[ -z "$shim_dir" ]]; then
        shim_dir="$(mktemp -d "${TMPDIR:-/tmp}/lecturo-linker.XXXXXX")"
      fi
      ln -sfn -- "$runtime" "$shim_dir/lib${name}.so"
      known_missing=1
    fi
  done

  if (( known_missing )) && [[ -n "$shim_dir" ]]; then
    LINKER_SHIM_DIR="$shim_dir"
    export LIBRARY_PATH="$LINKER_SHIM_DIR${LIBRARY_PATH:+:$LIBRARY_PATH}"
    printf 'linker shim: using %s for missing libxkbcommon dev symlinks\n' "$LINKER_SHIM_DIR" >&2
  fi
}

cleanup_linker_shim() {
  if [[ -n "${LINKER_SHIM_DIR:-}" && -d "$LINKER_SHIM_DIR" ]]; then
    rm -rf -- "$LINKER_SHIM_DIR" || true
  fi
}
