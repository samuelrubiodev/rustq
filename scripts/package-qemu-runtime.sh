#!/usr/bin/env bash
# Packages a local QEMU installation on Linux or macOS into a SHA-256 verified portable ZIP
# archive and generates a matching `runtime-manifest.toml` entry for RustQ.
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: ./scripts/package-qemu-runtime.sh --source <dir> --version <ver> [--output <dir>] [--platform <id>]

Options:
  --source    Path to QEMU prefix (e.g. /opt/homebrew or /usr) or bin directory containing qemu-system-* and qemu-img
  --version   QEMU version string (e.g. 9.2.0)
  --output    Output directory (default: ./dist/runtime)
  --platform  Override manifest platform_id (default: auto-detected, e.g. linux-x86_64 or macos-aarch64)
EOF
}

SOURCE_DIR=""
VERSION=""
OUTPUT_DIR="./dist/runtime"
PLATFORM_ID=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --source) SOURCE_DIR="$2"; shift 2 ;;
    --version) VERSION="$2"; shift 2 ;;
    --output) OUTPUT_DIR="$2"; shift 2 ;;
    --platform) PLATFORM_ID="$2"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown argument: $1" >&2; usage; exit 1 ;;
  esac
done

if [[ -z "$SOURCE_DIR" || -z "$VERSION" ]]; then
  usage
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
  x86_64|amd64) ARCH_ID="x86_64"; PRIMARY_SYS="qemu-system-x86_64" ;;
  aarch64|arm64) ARCH_ID="aarch64"; PRIMARY_SYS="qemu-system-aarch64" ;;
  *) echo "Unsupported architecture: $ARCH_RAW" >&2; exit 1 ;;
esac

if [[ -z "$PLATFORM_ID" ]]; then
  PLATFORM_ID="${OS_ID}-${ARCH_ID}"
fi

# Resolve bin and share/qemu directories whether SOURCE_DIR is a prefix or a bin dir
if [[ -x "${SOURCE_DIR}/bin/qemu-img" ]]; then
  BIN_DIR="${SOURCE_DIR}/bin"
  SHARE_QEMU_DIR="${SOURCE_DIR}/share/qemu"
elif [[ -x "${SOURCE_DIR}/qemu-img" ]]; then
  BIN_DIR="${SOURCE_DIR}"
  SHARE_QEMU_DIR="$(cd "${SOURCE_DIR}/.." && pwd)/share/qemu"
else
  echo "Error: qemu-img not found in '${SOURCE_DIR}' or '${SOURCE_DIR}/bin'." >&2
  exit 1
fi

if [[ ! -x "${BIN_DIR}/${PRIMARY_SYS}" ]]; then
  echo "Error: ${PRIMARY_SYS} not found in '${BIN_DIR}'." >&2
  exit 1
fi

mkdir -p "$OUTPUT_DIR"
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

STAGE_ROOT="${WORK_DIR}/qemu-${VERSION}"
mkdir -p "${STAGE_ROOT}/bin" "${STAGE_ROOT}/share/qemu"

cp -L "${BIN_DIR}/qemu-img" "${STAGE_ROOT}/bin/qemu-img"
cp -L "${BIN_DIR}/${PRIMARY_SYS}" "${STAGE_ROOT}/bin/${PRIMARY_SYS}"
for extra_bin in qemu-system-x86_64 qemu-system-aarch64; do
  if [[ -x "${BIN_DIR}/${extra_bin}" && ! -f "${STAGE_ROOT}/bin/${extra_bin}" ]]; then
    cp -L "${BIN_DIR}/${extra_bin}" "${STAGE_ROOT}/bin/${extra_bin}"
  fi
done

if [[ -d "$SHARE_QEMU_DIR" ]]; then
  cp -R "${SHARE_QEMU_DIR}/." "${STAGE_ROOT}/share/qemu/"
fi

ZIP_NAME="qemu-${VERSION}-${PLATFORM_ID}-portable.zip"
ZIP_PATH="$(cd "$OUTPUT_DIR" && pwd)/${ZIP_NAME}"
rm -f "$ZIP_PATH"

(cd "$WORK_DIR" && zip -qr "$ZIP_PATH" "qemu-${VERSION}")

if command -v sha256sum >/dev/null 2>&1; then
  SHA256="$(sha256sum "$ZIP_PATH" | awk '{print $1}')"
else
  SHA256="$(shasum -a 256 "$ZIP_PATH" | awk '{print $1}')"
fi

SIZE_BYTES="$(wc -c < "$ZIP_PATH" | tr -d '[:space:]')"
echo "${SHA256}  ${ZIP_NAME}" > "${ZIP_PATH}.sha256"

MANIFEST_PATH="${OUTPUT_DIR}/runtime-manifest-${PLATFORM_ID}.toml"
cat > "$MANIFEST_PATH" <<EOF
schema_version = 1

[[artifacts]]
platform_id = "${PLATFORM_ID}"
version = "${VERSION}"
source_name = "RustQ Portable Runtime Channel (${PLATFORM_ID})"
download_url = "https://github.com/samuelrubiodev/rustq/releases/download/runtime-qemu/${ZIP_NAME}"
sha256 = "${SHA256}"
archive_size_bytes = ${SIZE_BYTES}
expected_binaries = ["${PRIMARY_SYS}", "qemu-img"]
published = true
EOF

echo "Packaged: ${ZIP_PATH}"
echo "SHA-256:  ${SHA256}"
echo "Manifest: ${MANIFEST_PATH}"
