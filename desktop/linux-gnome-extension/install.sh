#!/usr/bin/env bash
set -euo pipefail

UUID="lyrics-anywhere-overlay@cxlyq.g.gmail.com"
LEGACY_UUID="lyrics-anywhere-overlay@lyricsanywhere.org"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
EXT_SRC="${SCRIPT_DIR}/${UUID}"
EXT_DEST="${HOME}/.local/share/gnome-shell/extensions/${UUID}"
LEGACY_DEST="${HOME}/.local/share/gnome-shell/extensions/${LEGACY_UUID}"

usage() {
  cat <<EOF
Usage: $(basename "$0") [--uninstall]

Installs (or removes) the LyricsAnywhere Overlay Helper GNOME Shell extension
for automatic always-on-top overlay support under GNOME Wayland (GNOME 46-50).
EOF
}

if [[ "${1:-}" == "--help" || "${1:-}" == "-h" ]]; then
  usage
  exit 0
fi

if [[ "${1:-}" == "--uninstall" ]]; then
  if command -v gnome-extensions >/dev/null 2>&1; then
    gnome-extensions disable "${UUID}" >/dev/null 2>&1 || true
    gnome-extensions uninstall "${UUID}" >/dev/null 2>&1 || true
    gnome-extensions disable "${LEGACY_UUID}" >/dev/null 2>&1 || true
    gnome-extensions uninstall "${LEGACY_UUID}" >/dev/null 2>&1 || true
  fi
  rm -rf "${EXT_DEST}" "${LEGACY_DEST}"
  echo "Uninstalled ${UUID}."
  exit 0
fi

# Clean up any previous placeholder-domain installation so duplicate extensions never conflict.
if [[ -d "${LEGACY_DEST}" ]]; then
  if command -v gnome-extensions >/dev/null 2>&1; then
    gnome-extensions disable "${LEGACY_UUID}" >/dev/null 2>&1 || true
    gnome-extensions uninstall "${LEGACY_UUID}" >/dev/null 2>&1 || true
  fi
  rm -rf "${LEGACY_DEST}"
  echo "Removed legacy extension ${LEGACY_UUID}."
fi

if [[ ! -d "${EXT_SRC}" ]]; then
  echo "Error: extension directory not found at ${EXT_SRC}" >&2
  exit 1
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT

if command -v gnome-extensions >/dev/null 2>&1; then
  gnome-extensions pack "${EXT_SRC}" \
    --extra-source=prefs.js \
    --schema="schemas/org.gnome.shell.extensions.lyrics-anywhere-overlay.gschema.xml" \
    --out-dir="${TMP_DIR}" \
    --force

  BUNDLE_ZIP="${TMP_DIR}/${UUID}.shell-extension.zip"
  gnome-extensions install --force "${BUNDLE_ZIP}"
  if [[ -d "${EXT_DEST}/schemas" ]] && command -v glib-compile-schemas >/dev/null 2>&1; then
    glib-compile-schemas "${EXT_DEST}/schemas"
  fi
  echo "Installed ${UUID} via gnome-extensions."

  if gnome-extensions enable "${UUID}" 2>/dev/null; then
    echo "Enabled ${UUID}."
  else
    echo "Extension installed, but GNOME Shell has not loaded it yet."
    echo "Log out and log back in once on Wayland, then run:"
    echo "  gnome-extensions enable ${UUID}"
  fi
else
  mkdir -p "${EXT_DEST}"
  cp -a "${EXT_SRC}/." "${EXT_DEST}/"
  if command -v glib-compile-schemas >/dev/null 2>&1; then
    glib-compile-schemas "${EXT_DEST}/schemas"
  fi
  echo "Copied ${UUID} to ${EXT_DEST}. Enable it in GNOME Extensions after logging back in."
fi

echo ""
echo "Tip: Open extension preferences (Always-on-Top / All Workspaces toggle) with:"
echo "  gnome-extensions prefs ${UUID}"
