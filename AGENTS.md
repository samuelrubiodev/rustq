# AGENTS.md

Instructions for AI coding agents working in `samuelrubiodev/rustq`.
For deeper context, see [docs/architecture.md](docs/architecture.md), [docs/COMPATIBILITY_ENGINE.md](docs/COMPATIBILITY_ENGINE.md), and [CONTRIBUTING.md](CONTRIBUTING.md).

## Build, Lint & Test Commands

Run the exact verification suite enforced by `.github/workflows/ci.yml` before finishing any change:

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Targeted fast checks while iterating:
- Compatibility engine / KB rules: `cargo test -p rustq-compat --locked`
- Display / RFB protocol: `cargo test -p rustq-display --locked`
- Host compatibility probe CLI: `cargo run -p rustq-qemu --example compat_probe -- --help`

## Workspace Map & Strict Boundaries

| Member | Responsibility |
| --- | --- |
| `apps/rustq-desktop` | Binary entrypoint; wires `AppServices` and `CompatServices` |
| `crates/rustq-core` | Pure domain models, settings, errors, and service traits |
| `crates/rustq-compat` | 100% pure compatibility solver, diagnostics, recovery, and KB engine |
| `crates/rustq-display` | Pure-Rust RFB/VNC display client and framebuffer session |
| `crates/rustq-platform` | OS-specific paths, portable mode, host probing, and native keyboard helpers |
| `crates/rustq-qemu` | QEMU detection, probing, `LaunchPlan` emission, QMP, ISO inspection, disks |
| `crates/rustq-runtime` | SHA-256 verified portable QEMU runtime and remote KB installer |
| `crates/rustq-ui` | GPUI 0.3 desktop UI, design system, themes, and localization |

Hard architectural rules:
- `rustq-core` must **never** depend on GPUI, `rustq-compat`, or OS-specific crates.
- `rustq-compat` must remain **100% pure**: no `std::fs`, `std::process`, network I/O, or `#[cfg(target_os = "...")]`.
- `rustq-platform` is the **only** crate allowed to contain `#[cfg(target_os = "...")]` OS-specific implementations.
- `unsafe_code`: every crate except `rustq-platform` enforces `#![forbid(unsafe_code)]`. `rustq-platform` inherits `unsafe_code = "deny"` and permits narrowly scoped, `// SAFETY:`-documented `#[allow(unsafe_code)]` only where OS FFI genuinely requires it (e.g., `raw_keyboard.rs`).
- `rustq-ui` must **never** depend on `rustq-qemu`, spawn processes, or perform direct filesystem/QEMU side effects. Route side effects through `rustq-core` / `rustq-compat` traits, and keep all blocking work (probing, ISO inspection, downloads, disk ops) off the GPUI UI thread.

## Naming & File Organization

- Name every file, module, struct, function, and integration test strictly by its **domain responsibility** (e.g., `diagnostics_recovery.rs`, `solver_hardening.rs`, `iso_and_assist.rs`, `app_presets_ops.rs`).
- **Never** embed roadmap phases, milestones, sprint numbers, ticket IDs, or temporary suffixes in filenames, modules, or identifiers (`phase*`, `fase*`, `step*`, `v2`, `new_*`, `tmp_*`, catch-all `misc.rs` or `helpers.rs`).
- Keep modules cohesive and focused; split large files by domain concern rather than chronological order of implementation.

## Code Quality & Compatibility Discipline

- **Surgical changes:** modify only what the task requires; do not rewrite unrelated modules or reformat untouched code.
- **Minimal dependencies:** do not add crates to `Cargo.toml` unless clearly justified; prefer existing workspace dependencies and `std`. Do not modify `Cargo.lock` unintentionally.
- **No warning suppression or panics:** never silence Clippy/rustc warnings with `#[allow(...)]` without explicit justification, and avoid `.unwrap()` / `.expect()` in production code (propagate typed errors via `thiserror` / `anyhow`).
- **Schema backwards compatibility:** persisted `vm.toml` and `settings.toml` fields must remain backwards-compatible using `#[serde(default)]` (with a deserialization test covering legacy files missing the new field).
- **Cross-platform compilation:** CI builds and tests on **Windows x64**, **Linux x64 (Ubuntu 24.04)**, and **macOS ARM64 (macOS 15)**. Keep all `#[cfg(target_os = "...")]` stubs warning-free across all three targets.

## UI (GPUI 0.3), Localization & Product Restraint

- **No hardcoded UI strings:** add every user-facing label to both `resources/locales/es.toml` and `resources/locales/en.toml` (verified by unit tests).
- **No emojis as UI icons:** add cohesive SVG icons under `resources/icons/`.
- **Theme tokens:** use `ThemePalette` / tokens from `crates/rustq-ui/src/theme.rs` for both Light and Dark modes instead of ad-hoc hex colors in views.
- **Avoid UI bloat:** do not add new settings toggles or dropdowns when automatic detection or a sensible default solves the problem cleanly.

## Compatibility KB & Git Workflow

- When fixing a host/hypervisor/QEMU/guest quirk, prefer a declarative rule in `crates/rustq-compat/data/default-kb.toml` with an explicit `confidence` tier (`confirmed`, `reproduced`, or `hypothesis`) and a matching regression test in `crates/rustq-compat/tests/`.
- Target `dev` for active development (`main` is reserved for stable releases).
- Use Conventional Commits scoped by crate: `feat(display): ...`, `fix(platform): ...`, `refactor(ui): ...`, `test(compat): ...`, `docs: ...`.
