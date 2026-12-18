# Contributing to RustQ

Thank you for your interest in contributing to RustQ. This project is designed to be clean, modular, and easy to understand for both human developers and AI coding assistants.

## Branching Workflow

- `main`: Stable releases and verified milestones.
- `dev`: Active development branch. Open pull requests targeting `dev`.

## Architectural Rules

1. `#![forbid(unsafe_code)]` applies across the entire workspace.
2. `rustq-core` must never depend on GPUI, `rustq-compat`, or OS-specific crates.
3. `rustq-compat` must remain **100% pure**: no `std::fs`, `std::process`, network I/O, or `#[cfg(target_os = "...")]`.
4. OS-specific code (`#[cfg(target_os = "...")]`) belongs exclusively inside `rustq-platform`.
5. `rustq-ui` must never depend on `rustq-platform` or `rustq-qemu`, and must never invoke QEMU processes or touch the filesystem directly; all side effects go through traits defined in `rustq-core` and `rustq-compat`.
6. Long-running work (process probing, ISO inspection, network downloads, disk operations) must execute off the GPUI UI thread.
7. Never hardcode user-facing strings inside UI views; add keys to both `resources/locales/es.toml` and `resources/locales/en.toml` (enforced by unit tests).
8. Never use emojis as UI icons; add coherent SVG icons to `resources/icons/`.

## Contributing Compatibility KB Rules

If you encounter a new host/hypervisor/QEMU/guest compatibility quirk or workaround, you can often fix it declaratively without writing solver code by adding a rule to `crates/rustq-compat/data/default-kb.toml`:

1. Read the schema, predicate atoms, effects, and `[rules.symptom]` reference in [docs/COMPATIBILITY_ENGINE.md](docs/COMPATIBILITY_ENGINE.md).
2. Add your rule with an explicit `confidence` tier (`confirmed`, `reproduced`, or `hypothesis`) and matching regression test in `crates/rustq-compat/tests/`.
3. Validate locally with `cargo test -p rustq-compat --locked` and `cargo run -p rustq-qemu --example compat_probe -- ...`.

## Before Opening a Pull Request

Run the full verification suite locally:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Keep commits focused, avoid suppressing warnings without explicit justification, and update `docs/` whenever architectural decisions change.
