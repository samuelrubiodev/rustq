# Portable QEMU Runtime Packaging & Release Channel Guide

RustQ never runs silent system installers or modifies your OS `PATH` or registry. Managed runtime installations download or import a **portable ZIP archive**, verify its **SHA-256 digest**, extract it safely (blocking zip-slip path traversal, stripping any single top-level wrapper folder, and restoring Unix `+x` executable permissions on Linux/macOS), and verify that both the emulator (`qemu-system-x86_64` / `qemu-system-aarch64`) and `qemu-img` are present.

## 1. Option A — Automatic Remote Manifest & 1-Click Download

RustQ supports live runtime manifest updates from the official `runtime-qemu` GitHub Release channel without requiring a new RustQ binary release:

- Remote manifest URL:
  `https://github.com/samuelrubiodev/rustq/releases/download/runtime-qemu/runtime-manifest.toml`
- In **Downloads & Engine**, click **Check for Updates** to fetch and cache the latest `runtime-manifest.toml` into RustQ's config directory (`<portable_root>/config/runtime-manifest.toml` in portable mode).
- Once an artifact for your platform is marked `published = true`, click **Download & Install Runtime** to download, verify SHA-256, and extract QEMU automatically.

## 2. Option B — Import a Local Portable ZIP (Works Offline Immediately)

1. Open **Downloads & Engine** inside RustQ.
2. Click **Import Local Portable ZIP**.
3. Select any portable QEMU `.zip` archive containing `qemu-system-x86_64(.exe)` (or `qemu-system-aarch64`) and `qemu-img(.exe)` (either at the ZIP root, under `bin/`, or inside a single top-level folder such as `qemu-9.2.0/`).
4. RustQ verifies the archive, extracts it directly into its portable `runtime/` directory, sets executable permissions on Unix, and automatically re-scans QEMU.

## 3. Option C — Install QEMU via Native OS Package Manager

RustQ automatically scans standard OS install paths and `PATH`:

- **Windows**: `winget install SoftwareFreedomConservancy.QEMU` or `scoop install qemu`
- **macOS**: `brew install qemu` (`/opt/homebrew/bin`, `/usr/local/bin`) or `sudo port install qemu` (`/opt/local/bin`)
- **Linux**:
  - Debian / Ubuntu: `sudo apt install qemu-system-x86 qemu-utils ovmf swtpm`
  - Fedora / RHEL: `sudo dnf install qemu-system-x86 qemu-img edk2-ovmf swtpm`
  - Arch Linux: `sudo pacman -S qemu-full edk2-ovmf swtpm`
  - Ensure your user has KVM access: `sudo usermod -aG kvm $USER` (then log out and back in).

## 4. Packaging & Publishing Official Portable Runtimes

### Windows x64

```powershell
.\scripts\package-qemu-runtime.ps1 `
    -SourceDir "C:\Program Files\qemu" `
    -Version "9.2.0" `
    -OutputDir ".\dist\runtime"
```

### Linux & macOS (x64 / ARM64)

```bash
chmod +x ./scripts/package-qemu-runtime.sh
./scripts/package-qemu-runtime.sh \
    --source /opt/homebrew \
    --version 9.2.0 \
    --output ./dist/runtime
```

### Publishing to the `runtime-qemu` Release Channel

Upload the generated portable ZIP(s) and merged `runtime-manifest.toml` to the rolling `runtime-qemu` GitHub Release (or trigger the `.github/workflows/runtime-qemu.yml` workflow directly from GitHub Actions):

```bash
gh release create runtime-qemu \
    ./dist/runtime/qemu-9.2.0-windows-x86_64-portable.zip \
    ./dist/runtime/runtime-manifest.toml \
    --title "RustQ Portable QEMU Runtime Channel" \
    --notes "SHA-256 verified portable QEMU runtime bundles for RustQ."
```
