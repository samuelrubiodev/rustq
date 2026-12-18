---
version: 1
slug: "website-src-pages-index-astro"
primary_target: "website/src/pages/index.astro"
related_targets: []
---

# Surface Brief: `website/src/pages/index.astro`

- **Scope:** Public bilingual (`es` / `en`) Astro landing page and documentation hub for RustQ, deployed to GitHub Pages (`https://samuelrubiodev.github.io/rustq/`).
- **Mode:** `persuade` (primary download conversion for end users + clear architecture/compatibility entry for contributors).
- **Audience:** Everyday desktop users wanting to run Windows/Linux VMs easily (default **Simple Mode**) AND developers/contributors exploring `rustq-compat`, architecture, and KB rules (**Advanced Mode** toggle).
- **Approved Comp:** `.impeccable/mocks/decision/model-pick.png` (`comp-1`, Download Manifold — approved with user steer).
- **User Steer:** Keep the `comp-1` layout, carbon-black/Rust-orange chassis aesthetic, and download manifold, but default the entire site to a **non-technical Simple Mode** mirroring the desktop app. Toggling **Advanced Mode** reveals the technical register (`HostFacts → QemuFacts → IsoFacts → LaunchPlan`, `KB-001` / `KB-002`, exact SHA-256 verification commands, 7-crate workspace `#![forbid(unsafe_code)]`, and Cargo build instructions).
- **Real Assets:** `resources/icons/logo.svg`, `resources/icons/*.svg`, `website/src/assets/screenshots/dark/dashboard-vm.png`, `website/src/assets/screenshots/light/dashboard-vm.png`, real GitHub Release `v0.4.0` assets & SHA-256 checksums.
- **Factual Corrections Over Comp:** Replace mock crate names with real 7 crates (`rustq-desktop`, `rustq-core`, `rustq-compat`, `rustq-platform`, `rustq-qemu`, `rustq-runtime`, `rustq-ui`); remove fake `PGP Signature` and `rustq launch` CLI; never attribute GPUI Direct3D/Vulkan to guest GPU passthrough; never claim Secure Boot works natively on WHPX (cite KB-001 fallback accurately); keep MIT license only.
- **Open Decisions:** Custom domain (currently default GitHub Pages subpath `/rustq/`). Additional screenshots may be added later to `website/src/assets/screenshots/`.

## Direction contract

- **THESIS:** The RustQ website behaves like RustQ itself: a precision anodized chassis that opens calm and plain-spoken for everyday users, and flips into a transparent diagnostic instrument the moment you toggle Advanced Mode.
- **OWN-WORLD:** Matte carbon-black bays (`#0E0E0E` / `#131313` / `#181818`) separated solely by 1px hairline seams (`#242424`), crisp off-white ink (`#F4F4F5` / `#A1A1AA`), and disciplined Rust signal orange (`#E85D04`) reserved strictly for active states and primary download actions—matching `crates/rustq-ui/src/theme.rs` with zero glow halos or purple gradients.
- **STORY:** Visitors understand in seconds that RustQ runs Windows and Linux virtual machines without manual QEMU setup, grab the verified `v0.4.0` portable build for their OS, inspect the real dark/light app screenshot, and optionally toggle Advanced Mode (plus ES/EN) to verify SHA-256 checksums, read `rustq-compat` / `KB-001` / `KB-002`, and jump straight into docs or GitHub contributing.
- **FIRST VIEWPORT:** Slim top bar (`RustQ` mark, nav, `ES / EN`, `GitHub`); release pill, bold display headline, concise two-line subtitle, full-width horizontal OS download manifold (`Windows x64`, `Linux x64`, `macOS ARM64`, `v0.4.0` pill, primary orange Download CTA) with compact checksum/license strip directly beneath; 50/50 hairline-ruled bay pairing the live `Simple / Advanced` mode & summary panel on the left with the real RustQ desktop screenshot bay (Dark/Light toggle) on the right; bottom band introducing capabilities/architecture and docs.
- **FORM:** Anodized Chassis (`comp-1`, Download Manifold), ranked #1 of 7 grounded candidates (selected via user pick from direction decision board), `seed:c5d40e1b4155af03`.
- **FINISH:** "unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance"
