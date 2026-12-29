#!/usr/bin/env bash
set -euo pipefail

# Builds a self-contained GNOME Shell extension release archive containing
# compiled GSettings schemas (`schemas/gschemas.compiled`) so users can install
# directly via `gnome-extensions install --force <zip>` with zero extra steps.

UUID="lyrics-anywhere-overlay@cxlyq.g.gmail.com"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
EXT_SRC="${SCRIPT_DIR}/${UUID}"
OUT_DIR="${1:-${SCRIPT_DIR}/dist}"

if [[ ! -d "${EXT_SRC}" ]]; then
  echo "Error: extension source not found at ${EXT_SRC}" >&2
  exit 1
fi

mkdir -p "${OUT_DIR}"
OUT_DIR="$(cd "${OUT_DIR}" && pwd)"
OUT_ZIP="${OUT_DIR}/${UUID}.shell-extension.zip"

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "${STAGE_DIR}"' EXIT

cp -a "${EXT_SRC}/." "${STAGE_DIR}/"
glib-compile-schemas --strict "${STAGE_DIR}/schemas"

rm -f "${OUT_ZIP}"
(
  cd "${STAGE_DIR}"
  zip -rq "${OUT_ZIP}" .
)

echo "Built GNOME Shell extension bundle: ${OUT_ZIP}"
