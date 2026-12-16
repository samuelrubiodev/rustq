# Portable QEMU Runtime Packaging & Manifest Guide

RustQ never executes external installers or modifies Windows registry/PATH entries silently. Managed runtime installations download or import a **portable ZIP archive**, verify its **SHA-256 digest**, extract it safely (blocking zip-slip path traversal and automatically stripping any single top-level wrapper folder), and verify that both `qemu-system-x86_64(.exe)` and `qemu-img(.exe)` are present.

## 1. Option A — Import a Local Portable ZIP (Works Offline Immediately)

1. Open **Downloads & Engine** inside RustQ.
2. Click **Import Local Portable ZIP**.
3. Select any portable QEMU `.zip` archive containing `qemu-system-x86_64.exe` and `qemu-img.exe` (either at the ZIP root or inside a single top-level folder such as `qemu-9.2.0/`).
4. RustQ verifies the archive, extracts it directly into its portable `runtime/` directory, and automatically re-scans QEMU.

## 2. Option B — Package & Publish the Official GitHub Release Runtime

Run the packaging script on a Windows x64 machine with a clean QEMU installation:

```powershell
.\scripts\package-qemu-runtime.ps1 `
    -SourceDir "C:\Program Files\qemu" `
    -Version "9.2.0" `
    -OutputDir ".\dist\runtime"
```

This verifies the binaries, builds `qemu-9.2.0-windows-x86_64-portable.zip`, calculates its SHA-256 hash and exact byte size, and writes `.\dist\runtime\runtime-manifest.toml`.

Publish the archive to GitHub Releases:

```powershell
gh release create runtime-qemu-9.2.0 `
    ".\dist\runtime\qemu-9.2.0-windows-x86_64-portable.zip" `
    --title "QEMU 9.2.0 Portable Runtime" `
    --notes "Verified portable Windows x64 QEMU runtime bundle for RustQ."
```

Then either:
- **Update the built-in manifest**: paste the generated `[[artifacts]]` entry (with `published = true` and the exact `sha256`) into `crates/rustq-runtime/src/manifest.rs`, **or**
- **Test without recompiling**: copy `runtime-manifest.toml` into RustQ's active config folder (`<portable_root>/config/runtime-manifest.toml` in portable mode). RustQ loads `runtime-manifest.toml` automatically when present and falls back to the embedded manifest otherwise.
