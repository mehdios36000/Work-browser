#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SIGNING_IDENTITY="${APPLE_SIGNING_IDENTITY:-Work Browser Local Dev}"
INSTALL_APP=false
APP_BUNDLE="$REPO_ROOT/src-tauri/target/release/bundle/macos/Work Browser.app"
DEST_APP="/Applications/Work Browser.app"

for arg in "$@"; do
  case "$arg" in
    --install)
      INSTALL_APP=true
      ;;
    *)
      echo "Unknown option: $arg" >&2
      echo "Usage: $0 [--install]" >&2
      exit 1
      ;;
  esac
done

if ! security find-identity -v -p codesigning 2>/dev/null | grep -q "\"${SIGNING_IDENTITY}\""; then
  echo "Error: Code signing identity '${SIGNING_IDENTITY}' not found." >&2
  echo "Run 'pnpm sign:setup' first to create and trust a local code signing certificate." >&2
  exit 1
fi

cd "$REPO_ROOT"
echo "Building Work Browser signed with '${SIGNING_IDENTITY}'..."
APPLE_SIGNING_IDENTITY="$SIGNING_IDENTITY" pnpm tauri build

echo "Verifying signature on '$APP_BUNDLE'..."
codesign --verify --deep --strict "$APP_BUNDLE"
codesign -dv "$APP_BUNDLE" 2>&1

if [ "$INSTALL_APP" = true ]; then
  echo "Installing to '$DEST_APP'..."
  rm -rf "$DEST_APP"
  ditto "$APP_BUNDLE" "$DEST_APP"
  codesign --verify --deep --strict "$DEST_APP"
  if pgrep -x "work-browser" >/dev/null 2>&1; then
    echo "Installed. Work Browser is currently running — please restart it to load the signed build."
  else
    echo "Installed to '$DEST_APP'."
  fi
fi
