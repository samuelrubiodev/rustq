#!/usr/bin/env bash
# Packages a release build of RustQ into a portable .tar.gz archive with SHA-256 checksum
# for Linux (with FreeDesktop .desktop + hicolor icons) or macOS (with RustQ.app + rustq.icns).
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION_TAG="${1:-dev}"
BINARY_PATH="${2:-${REPO_ROOT}/target/release/RustQ}"
OUTPUT_DIR="${3:-${REPO_ROOT}/dist}"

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

APP_ID="io.github.samuelrubiodev.rustq"
CLEAN_VERSION="${VERSION_TAG#v}"
BUNDLE_NAME="RustQ-${VERSION_TAG}-${OS_ID}-${ARCH_ID}-portable"
mkdir -p "$OUTPUT_DIR"
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

STAGE_DIR="${WORK_DIR}/RustQ"
mkdir -p "${STAGE_DIR}/LICENSES"

if [[ "$OS_ID" == "macos" ]]; then
  APP_DIR="${STAGE_DIR}/RustQ.app"
  MACOS_DIR="${APP_DIR}/Contents/MacOS"
  RES_DIR="${APP_DIR}/Contents/Resources"

  mkdir -p "${MACOS_DIR}/data/machines" "${MACOS_DIR}/data/runtime/qemu" "${RES_DIR}"
  cp "$BINARY_PATH" "${MACOS_DIR}/RustQ"
  chmod +x "${MACOS_DIR}/RustQ"
  : > "${MACOS_DIR}/portable.flag"

  if [[ -d "${REPO_ROOT}/resources" ]]; then
    cp -R "${REPO_ROOT}/resources" "${MACOS_DIR}/resources"
  fi
  if [[ -f "${REPO_ROOT}/resources/icons/rustq/os/macos/rustq.icns" ]]; then
    cp "${REPO_ROOT}/resources/icons/rustq/os/macos/rustq.icns" "${RES_DIR}/rustq.icns"
  fi
  if [[ -f "${REPO_ROOT}/resources/macos/Info.plist" ]]; then
    sed "s/__VERSION__/${CLEAN_VERSION}/g" "${REPO_ROOT}/resources/macos/Info.plist" > "${APP_DIR}/Contents/Info.plist"
  fi
else
  mkdir -p "${STAGE_DIR}/data/machines" "${STAGE_DIR}/data/runtime/qemu"
  cp "$BINARY_PATH" "${STAGE_DIR}/RustQ"
  chmod +x "${STAGE_DIR}/RustQ"
  : > "${STAGE_DIR}/portable.flag"

  if [[ -d "${REPO_ROOT}/resources" ]]; then
    cp -R "${REPO_ROOT}/resources" "${STAGE_DIR}/resources"
  fi

  # Stage FreeDesktop hicolor icons (Q-only) and .desktop launcher
  for size in 16 24 32 48 64 128 256 512; do
    src_png="${REPO_ROOT}/resources/icons/rustq/png/icons/rustq-icon-${size}.png"
    if [[ -f "$src_png" ]]; then
      dest_dir="${STAGE_DIR}/share/icons/hicolor/${size}x${size}/apps"
      mkdir -p "$dest_dir"
      cp "$src_png" "${dest_dir}/${APP_ID}.png"
    fi
  done
  if [[ -f "${REPO_ROOT}/resources/icons/rustq/svg/icon/rustq-icon-dark.svg" ]]; then
    mkdir -p "${STAGE_DIR}/share/icons/hicolor/scalable/apps"
    cp "${REPO_ROOT}/resources/icons/rustq/svg/icon/rustq-icon-dark.svg" \
      "${STAGE_DIR}/share/icons/hicolor/scalable/apps/${APP_ID}.svg"
  fi
  if [[ -f "${REPO_ROOT}/resources/linux/${APP_ID}.desktop" ]]; then
    mkdir -p "${STAGE_DIR}/share/applications"
    cp "${REPO_ROOT}/resources/linux/${APP_ID}.desktop" "${STAGE_DIR}/share/applications/${APP_ID}.desktop"
  fi

  cat > "${STAGE_DIR}/install-desktop-entry.sh" << 'EOF'
#!/usr/bin/env bash
# Installs RustQ's FreeDesktop launcher and Q application icons into ~/.local/share
# so Linux docks, application menus, and Alt+Tab display the official RustQ icon.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APP_ID="io.github.samuelrubiodev.rustq"
DATA_HOME="${XDG_DATA_HOME:-${HOME}/.local/share}"

mkdir -p "${DATA_HOME}/applications" "${DATA_HOME}/icons/hicolor"
if [[ -d "${SCRIPT_DIR}/share/icons/hicolor" ]]; then
  cp -R "${SCRIPT_DIR}/share/icons/hicolor/." "${DATA_HOME}/icons/hicolor/"
fi

cat > "${DATA_HOME}/applications/${APP_ID}.desktop" << DESKTOP
[Desktop Entry]
Type=Application
Name=RustQ
GenericName=QEMU Virtual Machine Manager
Comment=Manage and run QEMU virtual machines
Exec="${SCRIPT_DIR}/RustQ"
Path=${SCRIPT_DIR}
Icon=${APP_ID}
Terminal=false
Categories=System;Emulator;Utility;
StartupNotify=true
StartupWMClass=${APP_ID}
DESKTOP

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "${DATA_HOME}/icons/hicolor" >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "${DATA_HOME}/applications" >/dev/null 2>&1 || true
fi

echo "Installed RustQ desktop entry and icons in ${DATA_HOME}."
EOF
  chmod +x "${STAGE_DIR}/install-desktop-entry.sh"
fi

if [[ -f "${REPO_ROOT}/LICENSE" ]]; then
  cp "${REPO_ROOT}/LICENSE" "${STAGE_DIR}/LICENSES/LICENSE"
fi
if [[ -f "${REPO_ROOT}/README.md" ]]; then
  cp "${REPO_ROOT}/README.md" "${STAGE_DIR}/README.md"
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
