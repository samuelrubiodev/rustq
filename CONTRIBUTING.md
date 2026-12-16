# Contributing to RustQ

Thank you for your interest in contributing to RustQ. This project is designed to be clean, modular, and easy to understand for both human developers and AI coding assistants.

## Branching Workflow

- `main`: Stable releases and verified milestones.
- `dev`: Active development branch. Open pull requests targeting `dev`.

## Architectural Rules

1. `rustq-core` must never depend on GPUI or OS-specific crates.
2. OS-specific code (`#[cfg(target_os = "...")]`) belongs exclusively inside `rustq-platform`.
3. `rustq-ui` must never invoke QEMU processes or touch the filesystem directly; all side effects go through traits defined in `rustq-core`.
4. Long-running work (process probing, network downloads, disk operations) must execute off the GPUI UI thread.
5. Never hardcode user-facing strings inside UI views; add keys to both `resources/locales/es.toml` and `resources/locales/en.toml` (enforced by unit tests).
6. Never use emojis as UI icons; add coherent SVG icons to `resources/icons/`.

## Before Opening a Pull Request

Run the full verification suite locally:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Keep commits focused, avoid suppressing warnings without explicit justification, and update `docs/` whenever architectural decisions change.
