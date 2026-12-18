# Development, Build & Test Guide

## Prerequisites

### Windows 11 (Primary Target — x64)
1. Install **Rust** via [rustup](https://rustup.rs/) (`stable-x86_64-pc-windows-msvc`).
2. Install **Visual Studio Build Tools 2022** with the *Desktop development with C++* workload and Windows 10/11 SDK (required by GPUI's DirectX/DirectWrite backend).

### Linux (x64)
Install the Rust stable toolchain and GPUI's system development libraries (Debian/Ubuntu):

```bash
sudo apt-get update
sudo apt-get install -y \
  pkg-config libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libfontconfig1-dev libfreetype6-dev libvulkan-dev libssl-dev libasound2-dev
```

## Building & Running

```bash
# Debug run
cargo run -p rustq-desktop

# Release build
cargo build --release --locked --bin RustQ
```

## Testing Portable Mode Locally

Create an empty `portable.flag` file beside the compiled `RustQ.exe` (or `RustQ` binary on Linux). On launch, RustQ will automatically create and use `./data/settings.toml`, `./data/machines/`, `./data/cache/`, and `./data/runtime/qemu/`.

To test local compatibility KB overrides without recompiling, place a valid KB file at `./data/compat-kb-local.toml` (or in your OS config directory when not in portable mode).

## Debugging Host, QEMU & ISO Compatibility (`compat_probe`)

`rustq-qemu` ships a CLI probe utility that prints `HostFacts`, `QemuFacts`, `IsoFacts`, the resolved `LaunchPlan`, every axis decision (`DecisionTrace`), and the emitted QEMU command line:

```bash
# Inspect host + portable QEMU + Windows 11 Secure Boot/TPM resolution
cargo run -p rustq-qemu --example compat_probe -- \
  --guest win11 --secure-boot --tpm \
  --qemu "C:\path\to\qemu"

# Also inspect an installer ISO
cargo run -p rustq-qemu --example compat_probe -- \
  --guest win11 --secure-boot --tpm \
  --qemu "C:\path\to\qemu" \
  --iso "C:\path\to\Win11.iso"
```

See [docs/COMPATIBILITY_ENGINE.md](COMPATIBILITY_ENGINE.md) for the KB schema and rule authoring workflow.

## Running Tests & Quality Checks

```bash
# Formatting
cargo fmt --all -- --check

# Clippy lints across all 7 crates
cargo clippy --workspace --all-targets --locked -- -D warnings

# Fast pure compatibility engine & KB validation suite
cargo test -p rustq-compat --locked

# Full non-UI crate test suite (no real QEMU required)
cargo test -p rustq-core -p rustq-compat -p rustq-platform -p rustq-qemu -p rustq-runtime --locked

# Full workspace test suite
cargo test --workspace --locked

# Optional integration smoke test requiring a real QEMU installation on PATH
cargo test -p rustq-qemu -- --ignored
```
