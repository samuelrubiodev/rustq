# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Astro (static site in `/website` built for GitHub Pages with `base: "/rustq"`; currently authored on branch `gh-pages` to keep `main` untouched, prepared with `.github/workflows/pages.yml`).

## Users

1. **End users (Windows, Linux, macOS)** who want to create, configure, and run virtual machines (Linux Desktop, Linux Server, Windows 11, Light Lab) without wrestling with raw QEMU CLI flags, broken firmware paths, or cryptic boot failures.
2. **Developers and contributors** evaluating RustQ's architecture (7-crate Rust workspace, `#![forbid(unsafe_code)]`, GPUI 0.3.0), its pure `rustq-compat` solver, or contributing fixes, translations, and declarative `compat-kb` compatibility rules.

## Product Purpose

The RustQ website gives visitors an immediate path to download portable builds from GitHub Releases and understand how RustQ works—covering its compatibility engine, architecture, bilingual docs, and contribution workflow—so end users can launch VMs reliably and developers can inspect, trust, or contribute to the project.

## Positioning

Unlike raw QEMU wrappers that pass static flags or blindly apply KVM workarounds to Windows WHPX, RustQ ships `rustq-compat`: a pure, `#![forbid(unsafe_code)]` 6-axis compatibility engine that probes live host hardware (`HostFacts`), QEMU binary capabilities (`QemuFacts`), and guest ISOs (`IsoFacts`) to emit a single unified `LaunchPlan`—paired with evidence-based diagnostics, single-variable reversible recovery, a 3-layer Knowledge Base (`embedded < remote < local`), and a pure-Rust Windows 11 `autounattend.xml` assist ISO generator.

## Operating Context

- Desktop virtualization across Windows (WHPX), Linux (KVM), and macOS (HVF), plus portable self-contained mode (`portable.flag` next to `RustQ.exe`).
- Evaluated on GitHub (`https://github.com/samuelrubiodev/rustq`), GitHub Releases (portable `.zip` / `.tar.gz` + `.sha256`), and documentation pages (`docs/`).
- Early-development software: visitors expect transparent caveats, SHA-256 verification, clear troubleshooting (copy/export `.log` from built-in Logs tab), and direct issue/PR links.
- Bilingual ecosystem: the desktop application and its localization files ship in Spanish (`es`) and English (`en`), and the website must serve both languages.

## Capabilities and Constraints

- **Core desktop capabilities (confirmed in repo)**:
  - GPU-accelerated desktop UI built with Rust + GPUI (`gpui 0.3.0` + `gpui_platform 0.3.0`), custom frameless titlebar, light/dark/auto themes, SVG icon family, keyboard shortcuts (`Ctrl+N`, `Ctrl+,`, `Ctrl+1`–`3`).
  - Simple Mode vs. Advanced Mode (global toggle in Settings, clean preflight banners and OS summary in Simple Mode, full QEMU parameter studio and `LaunchPlan` command preview in Advanced Mode).
  - Pure `rustq-compat` engine across 6 axes, 3-level error handling (Level 1 preflight prevention, Level 2 evidence-based diagnostics with confidence tiers, Level 3 single-variable reversible recovery), and hot-reloadable 3-layer `compat-kb` (`embedded < remote < local`).
  - Pure-Rust ISO-9660/Joliet + UDF + GPT/MBR El Torito inspector and deterministic pure-Rust Windows 11 `autounattend.xml` assist ISO generator (addressing upstream Windows QEMU `CONFIG_TPM=n` / `KB-002` and WHPX SMM limits / `KB-001`).
  - Full lifecycle & pure-Rust QMP control (Start, ACPI Shutdown, Reset, Pause/Resume, Force Stop).
  - UEFI (OVMF/EDK2) & BIOS discovery, per-VM NVRAM handling (including combined `-bios ovmf-whpx.fd` on Windows WHPX), boot order control.
  - Storage & snapshots (`qemu-img info`, virtual disk creation `qcow2`/`raw`, expansion, secondary data disks, internal `qcow2` snapshots, VM cloning).
  - User-mode NAT networking with interactive `hostfwd` port-forwarding table, NIC models (`virtio-net-pci`, `e1000`, `rtl8139`), and Isolated no-network mode.
  - Live diagnostic console (500-line circular buffer, copy, `.log` export, clear).
  - 4-tier QEMU detection, portable mode (`portable.flag`), and rolling `runtime-qemu` packages with SHA-256 verification.
- **Technical constraints**:
  - Hosted on **GitHub Pages** at `https://samuelrubiodev.github.io/rustq/` (currently enabled with `build_type: "legacy"` serving `gh-pages` `/`, `https_enforced: true`, no custom domain). Astro build must set `site: "https://samuelrubiodev.github.io"` and `base: "/rustq"`.
  - Workspace license: **MIT**; author: **Samuel Rubio**; `Cargo.toml` package version is `0.1.0`, while published GitHub Releases include `v0.4.0` (latest app release, 2026-12-17), `v0.3.0`, `v0.2.0`, plus rolling channels `compat-kb` (currently marked GitHub `Latest`) and `runtime-qemu`. Download links must target real `v*` app releases (never blind `/releases/latest`, which resolves to `compat-kb`).
  - Bilingual content: **Spanish (`es`) and English (`en`)** required.
  - Early-development notice must stay honest and visible; do not claim `v1.0.0` readiness or fabricate Linux/macOS binary stability beyond what CI/Releases ship.
- **Undecided facts**:
  - Custom domain vs. keeping `https://samuelrubiodev.github.io/rustq/` (currently no `cname`).
  - Exact GitHub Pages source workflow (moving Astro source to `website/` or `site/` on `main`/`dev` with a GitHub Actions workflow deploying built `dist/` to Pages vs. continuing to build on `gh-pages`).
  - Exact paths and contents of the user's real RustQ screenshots (confirmed available, not yet supplied in the workspace).

## Brand Commitments

- **Name**: `RustQ`
- **Existing assets**: `resources/icons/logo.svg` (monogram mark) and unified SVG icon set under `resources/icons/`.
- **Existing app voice**: Direct, technical yet approachable, transparent about early-development quirks, bilingual ES/EN (`resources/locales/es.toml`, `resources/locales/en.toml`).
- **Existing app identity note**: The desktop app defines a carbon-black/porcelain surface system with Rust-orange accents in `crates/rustq-ui/src/theme.rs` and `docs/ROADMAP.md` (recorded here as an existing product asset; visual direction for the web is decided separately in `new-work`).
- **License & attribution**: MIT License, `samuelrubiodev/rustq`.

## Evidence on Hand

- **Source & documentation**: `README.md`, `Cargo.toml`, `docs/architecture.md`, `docs/COMPATIBILITY_ENGINE.md`, `docs/development.md`, `docs/ROADMAP.md`, `docs/FUTURE_VISION.md`, `docs/RUNTIME_PACKAGING.md`, `CONTRIBUTING.md`.
- **Workflows & packaging**: `.github/workflows/ci.yml`, `release.yml`, `compat-kb.yml`, `runtime-qemu.yml` (producing portable Windows x64 `.zip`, Linux x64 `.tar.gz`, macOS ARM64 `.tar.gz`, and `.sha256` files).
- **Icons & locales**: 28 SVG icons in `resources/icons/` (including `logo.svg`) and full ES/EN localization strings in `resources/locales/es.toml` and `resources/locales/en.toml`.
- **Confirmed pending assets**: User confirmed real screenshots of RustQ exist and will be provided — **do not fabricate screenshots or mock claims as real captures**.
- **Explicit absences (do not fabricate)**: No user testimonials, press quotes, customer logos, star/download counts, benchmark numbers, pricing, or custom domain yet.

## Product Principles

1. **Equal clarity for end users and contributors via Simple / Advanced mode**: Mirroring RustQ's desktop philosophy, the website defaults to a welcoming, plain-language **Simple Mode** for everyday users and provides a prominent **Advanced Mode** toggle that transforms the page to reveal technical depth (`LaunchPlan`, `KB-001`/`KB-002`, SHA-256 verification commands, 7-crate architecture, and contributor workflows).
2. **Evidence before claims**: Show real architecture, real KB entries (`KB-001`, `KB-002`), real CI/release artifacts, and real user screenshots—never invented metrics or fabricated UI captures.
3. **Bilingual parity**: Spanish and English are first-class equals, mirroring the desktop app's localization.
4. **Honest early-development posture**: Clearly state what works today, how WHPX/KVM/HVF/QEMU limitations are handled, and where to report issues with `.log` exports.
5. **Reproducible static hosting**: Builds cleanly via Astro for GitHub Pages with working subpath links, SHA-256 verification guidance, and maintainable docs/content structure.

## Accessibility & Inclusion

- Not yet formally specified beyond bilingual ES/EN support and standard web accessibility (semantic HTML, keyboard navigation, high contrast, screen-reader labels, responsive desktop/mobile layout, reduced-motion respect).
