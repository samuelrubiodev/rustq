#!/usr/bin/env bash
# Packages a release build of RustQ into a portable .tar.gz archive with SHA-256 checksum
# for Linux or macOS.
set -euo pipefail

VERSION_TAG="${1:-dev}"
BINARY_PATH="${2:-target/release/RustQ}"
OUTPUT_DIR="${3:-dist}"

if [[ ! -x "$BINARY_PATH" ]]; then
  echo "Error: executable '${BINARY_PATH}' not found. Run 'cargo build --release --locked --bin RustQ' first." >&2
  exit 1
fi

OS_RAW="$(uname -s)"
ARCH_RAW="$(uname -m)"

case "$OS_RAW" in
  Linux) OS_ID="linux" ;;
  Darwin) OS_ID="macos" ;;
  *) echo "Unsupported OS: $OS_RAW" >&2; exit 1 ;;
esac

case "$ARCH_RAW" in
  x86_64|amd64) ARCH_ID="x64" ;;
  aarch64|arm64) ARCH_ID="arm64" ;;
  *) echo "Unsupported architecture: $ARCH_RAW" >&2; exit 1 ;;
esac

BUNDLE_NAME="RustQ-${VERSION_TAG}-${OS_ID}-${ARCH_ID}-portable"
mkdir -p "$OUTPUT_DIR"
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

STAGE_DIR="${WORK_DIR}/RustQ"
mkdir -p "${STAGE_DIR}/LICENSES" "${STAGE_DIR}/data/machines" "${STAGE_DIR}/data/runtime/qemu"

cp "$BINARY_PATH" "${STAGE_DIR}/RustQ"
chmod +x "${STAGE_DIR}/RustQ"
: > "${STAGE_DIR}/portable.flag"
if [[ -d "resources" ]]; then
  cp -R resources "${STAGE_DIR}/resources"
fi
if [[ -f "LICENSE" ]]; then
  cp LICENSE "${STAGE_DIR}/LICENSES/LICENSE"
fi
if [[ -f "README.md" ]]; then
  cp README.md "${STAGE_DIR}/README.md"
fi

ARCHIVE_NAME="${BUNDLE_NAME}.tar.gz"
ARCHIVE_PATH="$(cd "$OUTPUT_DIR" && pwd)/${ARCHIVE_NAME}"
tar -czf "$ARCHIVE_PATH" -C "$WORK_DIR" "RustQ"

if command -v sha256sum >/dev/null 2>&1; then
  (cd "$OUTPUT_DIR" && sha256sum "$ARCHIVE_NAME" > "${ARCHIVE_NAME}.sha256")
else
  (cd "$OUTPUT_DIR" && shasum -a 256 "$ARCHIVE_NAME" > "${ARCHIVE_NAME}.sha256")
fi

echo "Created portable archive: ${ARCHIVE_PATH}"
echo "Checksum written to:      ${ARCHIVE_PATH}.sha256"
