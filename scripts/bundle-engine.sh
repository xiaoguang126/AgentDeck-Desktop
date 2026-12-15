#!/usr/bin/env bash
# Stage the AgentDeck engine as a Tauri sidecar.
#
# Tauri looks for src-tauri/binaries/agentdeck-<target-triple> and copies it
# next to the app binary inside AgentDeck.app, so the desktop app can ship
# without asking users to install the engine separately.
#
# Usage:
#   scripts/bundle-engine.sh                          # host architecture
#   AGENTDECK_UNIVERSAL=1 scripts/bundle-engine.sh    # arm64 + x86_64
#
# Engine source, in order of preference:
#   AGENTDECK_BINARY  prebuilt binary to copy (skips the build)
#   AGENTDECK_REPO    engine checkout to build (default: ../agentdeck)
#   PATH              an already installed `agentdeck`
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out_dir="$root/src-tauri/binaries"
repo="${AGENTDECK_REPO:-$(cd "$root/.." && pwd)/agentdeck}"

die() { printf 'bundle-engine: %s\n' "$*" >&2; exit 1; }
info() { printf 'bundle-engine: %s\n' "$*"; }

host_triple() {
  if [ -n "${AGENTDECK_TARGET_TRIPLE-}" ]; then
    printf '%s' "$AGENTDECK_TARGET_TRIPLE"
    return
  fi
  if rustc --print host-tuple >/dev/null 2>&1; then
    rustc --print host-tuple
  else
    rustc -vV | sed -n 's/^host: //p'
  fi
}

goarch_for() {
  case "$1" in
    aarch64-* | arm64-*) printf 'arm64' ;;
    x86_64-* | amd64-*) printf 'amd64' ;;
    *) die "unsupported target triple: $1" ;;
  esac
}

build_into() { # $1 = destination, $2 = GOARCH (optional)
  local dest="$1" arch="${2-}"
  if [ -n "${AGENTDECK_BINARY-}" ]; then
    [ -f "$AGENTDECK_BINARY" ] || die "AGENTDECK_BINARY not found: $AGENTDECK_BINARY"
    info "copying $AGENTDECK_BINARY"
    cp "$AGENTDECK_BINARY" "$dest"
  elif [ -f "$repo/go.mod" ]; then
    info "building engine from $repo${arch:+ (GOARCH=$arch)}"
    if [ -n "$arch" ]; then
      (cd "$repo" && CGO_ENABLED=0 GOARCH="$arch" make build BIN="$dest")
    else
      (cd "$repo" && CGO_ENABLED=0 make build BIN="$dest")
    fi
  else
    local installed
    installed="$(command -v agentdeck || true)"
    [ -n "$installed" ] || die "no engine source at $repo and no agentdeck on PATH"
    info "copying installed engine $installed"
    cp "$installed" "$dest"
  fi
  chmod +x "$dest"
  # Ad-hoc sign the sidecar now: the app bundle is signed after it is copied
  # in, and an unsigned nested binary makes Gatekeeper report "damaged".
  if [ "$(uname -s)" = "Darwin" ]; then
    codesign --force --sign - "$dest" >/dev/null 2>&1 || \
      info "warning: could not ad-hoc sign $dest"
  fi
}

fat_archs() {
  [ -f "$1" ] || return 1
  lipo -archs "$1" 2>/dev/null || true
}

mkdir -p "$out_dir"

if [ "${AGENTDECK_UNIVERSAL-}" = "1" ]; then
  [ "$(uname -s)" = "Darwin" ] || die "AGENTDECK_UNIVERSAL only applies to macOS builds"
  command -v lipo >/dev/null || die "lipo not found; install the Xcode Command Line Tools"

  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT
  arm="agentdeck-aarch64-apple-darwin"
  intel="agentdeck-x86_64-apple-darwin"

  if [ -n "${AGENTDECK_BINARY-}" ]; then
    archs="$(fat_archs "$AGENTDECK_BINARY")"
    case "$archs" in
      *arm64*x86_64* | *x86_64*arm64*)
        lipo "$AGENTDECK_BINARY" -thin arm64 -output "$tmp/$arm"
        lipo "$AGENTDECK_BINARY" -thin x86_64 -output "$tmp/$intel"
        ;;
      *) die "AGENTDECK_UNIVERSAL needs a universal binary, got: ${archs:-unknown}" ;;
    esac
  else
    build_into "$tmp/$arm" arm64
    build_into "$tmp/$intel" amd64
  fi

  lipo -create "$tmp/$arm" "$tmp/$intel" -output "$out_dir/agentdeck-universal-apple-darwin"
  codesign --force --sign - "$out_dir/agentdeck-universal-apple-darwin" >/dev/null 2>&1 || \
    info "warning: could not ad-hoc sign the universal engine"
  cp "$tmp/$arm" "$out_dir/$arm"
  cp "$tmp/$intel" "$out_dir/$intel"
  chmod +x "$out_dir"/agentdeck-*
  staged="$out_dir/agentdeck-universal-apple-darwin"
else
  triple="$(host_triple)"
  [ -n "$triple" ] || die "could not determine the target triple (is rustc installed?)"
  staged="$out_dir/agentdeck-$triple"
  build_into "$staged" "$(goarch_for "$triple")"
fi

info "staged $staged ($(du -h "$staged" | cut -f1))"
"$staged" --version 2>/dev/null || true
