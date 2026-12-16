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

Create an empty `portable.flag` file beside the compiled `RustQ.exe` (or `RustQ` binary on Linux). On launch, RustQ will automatically create and use `./data/settings.toml`, `./data/machines/`, and `./data/runtime/qemu/`.

## Running Tests & Quality Checks

```bash
# Formatting
cargo fmt --all -- --check

# Clippy lints
cargo clippy --workspace --all-targets --locked -- -D warnings

# Unit tests (no real QEMU required)
cargo test --workspace --locked

# Optional integration smoke test requiring a real QEMU installation on PATH
cargo test -p rustq-qemu -- --ignored
```
