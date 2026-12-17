#!/usr/bin/env bash
# Packages a local QEMU installation (and optional swtpm TPM 2.0 emulator) on Linux
# or macOS into a self-contained, relocatable, SHA-256 verified portable ZIP archive
# and generates a matching `runtime-manifest` fragment for RustQ.
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: ./scripts/package-qemu-runtime.sh --source <dir> [--version <ver|auto>] [--output <dir>] [--platform <id>]

Options:
  --source    Path to QEMU prefix (e.g. /opt/homebrew or /usr) or bin directory containing qemu-system-* and qemu-img
  --version   QEMU version string (e.g. 9.2.0) or 'auto' to detect from qemu-img --version (default: auto)
  --output    Output directory (default: ./dist/runtime)
  --platform  Override manifest platform_id (default: auto-detected, e.g. linux-x86_64 or macos-aarch64)
EOF
}

SOURCE_DIR=""
VERSION="auto"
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

if [[ -z "$SOURCE_DIR" ]]; then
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
  PREFIX_DIR="${SOURCE_DIR}"
  BIN_DIR="${SOURCE_DIR}/bin"
  SHARE_QEMU_DIR="${SOURCE_DIR}/share/qemu"
elif [[ -x "${SOURCE_DIR}/qemu-img" ]]; then
  PREFIX_DIR="$(cd "${SOURCE_DIR}/.." && pwd)"
  BIN_DIR="${SOURCE_DIR}"
  SHARE_QEMU_DIR="${PREFIX_DIR}/share/qemu"
else
  echo "Error: qemu-img not found in '${SOURCE_DIR}' or '${SOURCE_DIR}/bin'." >&2
  exit 1
fi

if [[ ! -x "${BIN_DIR}/${PRIMARY_SYS}" ]]; then
  echo "Error: ${PRIMARY_SYS} not found in '${BIN_DIR}'." >&2
  exit 1
fi

if [[ "$VERSION" == "auto" ]]; then
  VERSION="$("${BIN_DIR}/qemu-img" --version | head -n 1 | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -n 1 || true)"
  if [[ -z "$VERSION" ]]; then
    echo "Error: could not auto-detect QEMU version from '${BIN_DIR}/qemu-img --version'." >&2
    exit 1
  fi
fi

mkdir -p "$OUTPUT_DIR"
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

STAGE_ROOT="${WORK_DIR}/qemu-${VERSION}"
mkdir -p "${STAGE_ROOT}/bin" "${STAGE_ROOT}/lib" "${STAGE_ROOT}/share/qemu"

cp -L "${BIN_DIR}/qemu-img" "${STAGE_ROOT}/bin/qemu-img"
cp -L "${BIN_DIR}/${PRIMARY_SYS}" "${STAGE_ROOT}/bin/${PRIMARY_SYS}"
for extra_bin in qemu-system-x86_64 qemu-system-aarch64; do
  if [[ -x "${BIN_DIR}/${extra_bin}" && ! -f "${STAGE_ROOT}/bin/${extra_bin}" ]]; then
    cp -L "${BIN_DIR}/${extra_bin}" "${STAGE_ROOT}/bin/${extra_bin}"
  fi
done

# Bundle swtpm (TPM 2.0 emulator) when installed so POSIX platforms get 1-click TPM 2.0
SWTPM_SRC=""
if [[ -x "${BIN_DIR}/swtpm" ]]; then
  SWTPM_SRC="${BIN_DIR}/swtpm"
elif command -v swtpm >/dev/null 2>&1; then
  SWTPM_SRC="$(command -v swtpm)"
fi
if [[ -n "$SWTPM_SRC" ]]; then
  echo "Bundling swtpm from: ${SWTPM_SRC}"
  cp -L "${SWTPM_SRC}" "${STAGE_ROOT}/bin/swtpm"
fi

chmod 0755 "${STAGE_ROOT}/bin/"*

# Copy firmware and ROM files (BIOS, SeaBIOS, OVMF/AAVMF/EDK2)
if [[ -d "$SHARE_QEMU_DIR" ]]; then
  cp -RL "${SHARE_QEMU_DIR}/." "${STAGE_ROOT}/share/qemu/" 2>/dev/null || cp -R "${SHARE_QEMU_DIR}/." "${STAGE_ROOT}/share/qemu/"
fi

if [[ "$OS_ID" == "linux" ]]; then
  for fw_dir in /usr/share/seabios /usr/share/OVMF /usr/share/ovmf /usr/share/AAVMF /usr/share/qemu-efi-aarch64; do
    if [[ -d "$fw_dir" ]]; then
      cp -RL "${fw_dir}/." "${STAGE_ROOT}/share/qemu/" 2>/dev/null || true
    fi
  done

  # Copy modular QEMU plugins (e.g. Debian/Ubuntu ui-gtk.so, audio-*.so) if present
  for mod_dir in "${PREFIX_DIR}/lib/x86_64-linux-gnu/qemu" "${PREFIX_DIR}/lib/aarch64-linux-gnu/qemu" "${PREFIX_DIR}/lib/qemu"; do
    if [[ -d "$mod_dir" ]]; then
      mkdir -p "${STAGE_ROOT}/lib/qemu"
      cp -RL "${mod_dir}/." "${STAGE_ROOT}/lib/qemu/" 2>/dev/null || true
      break
    fi
  done

  # Bundle non-core shared libraries and rewrite ELF RPATHs to $ORIGIN/../lib
  python3 - "${STAGE_ROOT}" <<'PY'
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

stage = Path(sys.argv[1])
bin_dir = stage / "bin"
lib_dir = stage / "lib"
mod_dir = lib_dir / "qemu"

# Keep host libc, dynamic linker, and host GPU/windowing drivers from the target system
SKIP_PREFIXES = (
    "linux-vdso.so",
    "ld-linux",
    "libc.so",
    "libm.so",
    "libpthread.so",
    "libdl.so",
    "librt.so",
    "libresolv.so",
    "libutil.so",
    "libnss_",
    "libstdc++.so",
    "libgcc_s.so",
    "libGL.so",
    "libEGL.so",
    "libGLX.so",
    "libGLdispatch.so",
    "libOpenGL.so",
    "libvulkan.so",
    "libdrm.so",
    "libgbm.so",
    "libwayland-",
    "libX11.so",
    "libxcb.so",
)

def should_skip(name: str) -> bool:
    return any(name.startswith(p) for p in SKIP_PREFIXES)

def ldd_deps(path: Path) -> list[tuple[str, Path]]:
    out = subprocess.check_output(["ldd", str(path)], text=True, stderr=subprocess.DEVNULL)
    deps = []
    for line in out.splitlines():
        m = re.match(r"\s*(\S+)\s*=>\s*(\S+)\s*\(", line)
        if m:
            soname, resolved = m.group(1), m.group(2)
            if os.path.isfile(resolved):
                deps.append((soname, Path(resolved)))
    return deps

queue: list[Path] = list(bin_dir.iterdir())
if mod_dir.is_dir():
    queue.extend(p for p in mod_dir.iterdir() if p.is_file() and ".so" in p.name)

seen: set[str] = set()
copied_libs: list[Path] = []

while queue:
    target = queue.pop(0)
    try:
        deps = ldd_deps(target)
    except subprocess.CalledProcessError:
        continue
    for soname, resolved in deps:
        if should_skip(soname) or soname in seen:
            continue
        seen.add(soname)
        dest = lib_dir / soname
        shutil.copy2(resolved, dest, follow_symlinks=True)
        os.chmod(dest, 0o755)
        copied_libs.append(dest)
        queue.append(dest)

for binary in bin_dir.iterdir():
    if binary.is_file():
        subprocess.run(["patchelf", "--set-rpath", "$ORIGIN/../lib", str(binary)], check=True)

for lib in copied_libs:
    subprocess.run(["patchelf", "--set-rpath", "$ORIGIN", str(lib)], check=False)

if mod_dir.is_dir():
    for mod in mod_dir.iterdir():
        if mod.is_file() and ".so" in mod.name:
            subprocess.run(["patchelf", "--set-rpath", "$ORIGIN/..", str(mod)], check=False)

print(f"Bundled {len(copied_libs)} Linux shared libraries into {lib_dir}")
PY

elif [[ "$OS_ID" == "macos" ]]; then
  # Bundle non-system Mach-O dylibs, rewrite install names, and ad-hoc sign for Apple Silicon
  python3 - "${STAGE_ROOT}" "${PREFIX_DIR}" <<'PY'
import os
import shutil
import subprocess
import sys
from pathlib import Path

stage = Path(sys.argv[1])
prefix = Path(sys.argv[2])
bin_dir = stage / "bin"
lib_dir = stage / "lib"

SYSTEM_PREFIXES = ("/usr/lib/", "/System/Library/")

def otool_deps(path: Path) -> list[str]:
    out = subprocess.check_output(["otool", "-L", str(path)], text=True)
    deps = []
    for line in out.splitlines()[1:]:
        dep = line.strip().split(" (compatibility version")[0].strip()
        if dep:
            deps.append(dep)
    return deps

def resolve_dep(dep: str, current_file: Path) -> Path | None:
    if dep.startswith(SYSTEM_PREFIXES) or dep.startswith("@executable_path/") or dep.startswith("@loader_path/"):
        return None
    if dep.startswith("@rpath/"):
        rel = dep[len("@rpath/"):]
        for candidate in [
            prefix / "lib" / rel,
            Path("/opt/homebrew/lib") / rel,
            Path("/usr/local/lib") / rel,
            current_file.parent / rel,
        ]:
            if candidate.exists():
                return candidate.resolve()
        return None
    p = Path(dep)
    return p.resolve() if p.exists() else None

copied: dict[str, Path] = {}
queue: list[tuple[Path, bool]] = [(p, True) for p in bin_dir.iterdir() if p.is_file()]

while queue:
    target, is_bin = queue.pop(0)
    for dep in otool_deps(target):
        resolved = resolve_dep(dep, target)
        if resolved is None:
            continue
        name = os.path.basename(dep)
        if name == target.name and not is_bin:
            continue
        dest = lib_dir / name
        if name not in copied:
            shutil.copy2(resolved, dest, follow_symlinks=True)
            os.chmod(dest, 0o755)
            subprocess.run(["install_name_tool", "-id", f"@loader_path/{name}", str(dest)], check=True)
            copied[name] = dest
            queue.append((dest, False))
        new_ref = f"@executable_path/../lib/{name}" if is_bin else f"@loader_path/{name}"
        subprocess.run(["install_name_tool", "-change", dep, new_ref, str(target)], check=True)

# Ad-hoc codesign dylibs first, then binaries (required on Apple Silicon)
for dest in copied.values():
    subprocess.run(["codesign", "--force", "--sign", "-", str(dest)], check=True)
for binary in bin_dir.iterdir():
    if binary.is_file():
        subprocess.run(["codesign", "--force", "--sign", "-", str(binary)], check=True)

print(f"Bundled and signed {len(copied)} macOS dylibs into {lib_dir}")
PY
fi

# Smoke-test the relocatable bundle before zipping
"${STAGE_ROOT}/bin/qemu-img" --version
"${STAGE_ROOT}/bin/${PRIMARY_SYS}" --version
if [[ -x "${STAGE_ROOT}/bin/swtpm" ]]; then
  "${STAGE_ROOT}/bin/swtpm" --version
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

ARTIFACT_FRAGMENT="${OUTPUT_DIR}/artifact-${PLATFORM_ID}.toml"
cat > "$ARTIFACT_FRAGMENT" <<EOF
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

MANIFEST_PATH="${OUTPUT_DIR}/runtime-manifest-${PLATFORM_ID}.toml"
{
  echo "schema_version = 1"
  echo ""
  cat "$ARTIFACT_FRAGMENT"
} > "$MANIFEST_PATH"

echo "Packaged: ${ZIP_PATH}"
echo "SHA-256:  ${SHA256}"
echo "Manifest: ${MANIFEST_PATH}"
