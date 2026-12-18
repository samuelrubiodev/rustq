---
name: "RustQ Web — Anodized Chassis"
description: "Carbon-black precision chassis with 1px hairline structure, self-hosted TASA & JetBrains Mono typography, bilingual ES/EN parity, and Simple-by-default / Advanced-on-demand disclosure."
colors:
  rust-signal: "#c94b04"
  rust-signal-hover: "#b24103"
  rust-ember: "#f97316"
  rust-amber-ink: "#fb923c"
  rust-wash: "rgba(232, 93, 4, 0.14)"
  rust-seam: "rgba(232, 93, 4, 0.48)"
  chassis-void: "#0e0e0e"
  header-carbon: "#0b0b0b"
  bay-carbon: "#131313"
  bay-raised: "#181818"
  bay-hover: "#1f1f1f"
  control-recess: "#101010"
  terminal-pit: "#080808"
  seam-hairline: "#242424"
  seam-subtle: "#1c1c1c"
  seam-strong: "#363636"
  ink-primary: "#f4f4f5"
  ink-secondary: "#b0b0b8"
  ink-muted: "#92929c"
  ink-on-accent: "#ffffff"
  status-success: "#4ade80"
  status-success-wash: "rgba(34, 197, 94, 0.12)"
  status-warning: "#fbbf24"
  status-warning-wash: "rgba(245, 158, 11, 0.12)"
  status-info: "#7dd3fc"
typography:
  display:
    fontFamily: "'TASA Explorer', 'TASA Orbiter', system-ui, -apple-system, sans-serif"
    fontSize: "clamp(2rem, 3.65vw, 3.1rem)"
    fontWeight: 700
    lineHeight: 1.06
    letterSpacing: "-0.03em"
  headline:
    fontFamily: "'TASA Explorer', 'TASA Orbiter', system-ui, -apple-system, sans-serif"
    fontSize: "clamp(1.5rem, 2.6vw, 2.1rem)"
    fontWeight: 700
    lineHeight: 1.15
    letterSpacing: "-0.025em"
  title:
    fontFamily: "'TASA Orbiter', system-ui, -apple-system, sans-serif"
    fontSize: "1rem"
    fontWeight: 600
    lineHeight: 1.5
  body:
    fontFamily: "'TASA Orbiter', system-ui, -apple-system, sans-serif"
    fontSize: "0.96rem"
    fontWeight: 400
    lineHeight: 1.55
  body-sm:
    fontFamily: "'TASA Orbiter', system-ui, -apple-system, sans-serif"
    fontSize: "0.875rem"
    fontWeight: 400
    lineHeight: 1.55
  label:
    fontFamily: "'TASA Orbiter', system-ui, -apple-system, sans-serif"
    fontSize: "0.75rem"
    fontWeight: 600
    lineHeight: 1.5
    letterSpacing: "0.04em"
  mono:
    fontFamily: "'JetBrains Mono', ui-monospace, SFMono-Regular, Menlo, monospace"
    fontSize: "0.78rem"
    fontWeight: 400
    lineHeight: 1.5
  mono-code:
    fontFamily: "'JetBrains Mono', ui-monospace, SFMono-Regular, Menlo, monospace"
    fontSize: "0.74rem"
    fontWeight: 400
    lineHeight: 1.5
rounded:
  xs: "3px"
  chip: "4px"
  sm: "5px"
  md: "7px"
  lg: "9px"
  pill: "999px"
spacing:
  container-max: "1180px"
  topbar-height: "58px"
  gutter-desktop: "24px"
  gutter-mobile: "14px"
  bay-pad: "18px"
  bay-gap: "18px"
  band-y-desktop: "72px"
  band-y-mobile: "52px"
  section-head-gap: "36px"
components:
  topbar:
    backgroundColor: "rgba(11, 11, 11, 0.94)"
    textColor: "{colors.ink-primary}"
    height: "{spacing.topbar-height}"
  download-cta:
    backgroundColor: "{colors.rust-signal}"
    textColor: "{colors.ink-on-accent}"
    typography: "{typography.body-sm}"
    rounded: "{rounded.sm}"
    padding: "0 18px"
    height: "40px"
  download-cta-hover:
    backgroundColor: "{colors.rust-signal-hover}"
  secondary-button:
    backgroundColor: "{colors.chassis-void}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body-sm}"
    rounded: "{rounded.sm}"
    padding: "0 14px"
    height: "36px"
  os-tab:
    backgroundColor: "transparent"
    textColor: "{colors.ink-secondary}"
    typography: "{typography.body-sm}"
    rounded: "{rounded.sm}"
    padding: "9px 14px"
  os-tab-selected:
    backgroundColor: "{colors.rust-wash}"
    textColor: "{colors.rust-amber-ink}"
  mode-btn:
    backgroundColor: "transparent"
    textColor: "{colors.ink-muted}"
    rounded: "{rounded.chip}"
    padding: "5px 12px"
  mode-btn-active:
    backgroundColor: "{colors.bay-raised}"
    textColor: "{colors.ink-primary}"
  mode-btn-advanced-active:
    backgroundColor: "{colors.rust-wash}"
    textColor: "{colors.rust-amber-ink}"
  version-chip:
    backgroundColor: "{colors.control-recess}"
    textColor: "{colors.ink-secondary}"
    typography: "{typography.mono}"
    rounded: "{rounded.sm}"
    padding: "0 11px"
    height: "36px"
  inline-copy-btn:
    backgroundColor: "{colors.bay-carbon}"
    textColor: "{colors.ink-secondary}"
    rounded: "{rounded.chip}"
    padding: "3px 8px"
  chassis-bay:
    backgroundColor: "{colors.bay-carbon}"
    rounded: "{rounded.lg}"
    padding: "{spacing.bay-pad}"
  kb-card:
    backgroundColor: "{colors.bay-carbon}"
    rounded: "{rounded.md}"
    padding: "20px"
  kb-id-chip:
    backgroundColor: "{colors.rust-wash}"
    textColor: "{colors.rust-amber-ink}"
    typography: "{typography.mono}"
    rounded: "{rounded.chip}"
    padding: "2px 8px"
  kb-conf-chip:
    backgroundColor: "{colors.status-success-wash}"
    textColor: "{colors.status-success}"
    rounded: "{rounded.chip}"
    padding: "3px 8px"
  notice-bar:
    backgroundColor: "{colors.status-warning-wash}"
    textColor: "{colors.ink-primary}"
    rounded: "{rounded.md}"
    padding: "18px 22px"
  compare-shell:
    backgroundColor: "{colors.bay-carbon}"
    rounded: "{rounded.lg}"
    padding: "16px"
---

# Design System: RustQ Web (Anodized Chassis)

## Overview
**Creative North Star: "The Anodized Chassis"**

This document records a **new web surface** (`/website`, Astro static site for GitHub Pages) that extends RustQ's existing desktop carbon-black and Rust-orange visual identity defined in `crates/rustq-ui/src/theme.rs`. No prior `DESIGN.md` existed at the repository root. The desktop application remains an independently compiled GPUI 0.3.0 interface with both Carbon Dark (`#0E0E0E`) and Porcelain Light (`#FAFAFA`) themes; the web surface renders in Dark only while honoring both desktop themes visually through real Dark/Light screenshots and an interactive comparison slider.

Every bay, hairline seam, and control borrows the restraint of a precision hardware enclosure. Surfaces step strictly through matte carbon grays (`#080808`, `#0B0B0B`, `#0E0E0E`, `#101010`, `#131313`, `#181818`) separated by crisp 1px hairlines (`#1C1C1C`, `#242424`, `#363636`). Decorative glow halos, ambient drop shadows, and purple gradients are explicitly absent. Rust orange is rationed as a functional signal—reserved for the primary download call-to-action, active OS/mode selections, keyboard focus rings, status dots in Advanced Mode, and the interactive theme-comparison divider.

Just as the desktop app stays calm and approachable by default, the web surface opens in a plain-language **Simple Mode** for everyday users and Spanish (`es`) as the static HTML default (respecting `?lang=`, `localStorage`, and `navigator.language`). Toggling **Advanced Mode** or **EN/ES** transforms the page instantaneously in place via root `data-mode` and `data-lang` attributes—shifting copy, badges, technical ledgers, SHA-256 verification commands, `KB-001` / `KB-002` diagnostic cards, and the 7-crate workspace map without reloading or leaving the viewport.

**Key Characteristics:**
- Dark matte carbon surface hierarchy stepped across six tonal levels with zero ambient card shadows
- 1px hairline architecture (`#242424` structural seams, `#1C1C1C` row rules, `#363636` emphasis borders)
- Disciplined Rust orange tuned per role for WCAG contrast (`#C94B04` button fill, `#FB923C` dark-surface ink, `#F97316` focus/divider signal)
- Self-hosted Latin and Latin-Extended WOFF2 typography (`TASA Explorer`, `TASA Orbiter`, `JetBrains Mono`) with zero external font CDNs
- Instantaneous progressive disclosure (`data-mode="simple" | "advanced"`) and bilingual switching (`data-lang="es" | "en"`) with screen-reader announcements
- Evidence-first imagery using real RustQ desktop captures in Dark and Light themes inside a zoomable lightbox and draggable hairline comparator

## Colors
A disciplined monochrome carbon palette anchored by a single rationed Rust-orange accent and high-contrast semantic indicators.

### Primary
- **Rust Signal** (`#c94b04`): Primary download CTA fill and skip-link background. Tuned darker than the desktop app's `#E85D04` (`3.50:1` with white) so white CTA labels clear WCAG AA at `4.68:1`.
- **Rust Signal Hover** (`#b24103`): Hover fill for the primary download button (`5.75:1` with white text).
- **Rust Ember** (`#f97316`): Bright signal orange for `:focus-visible` outlines, Advanced Mode status dots, secondary-button hover borders, checksum link hover underlines, and the vertical divider handle of the Dark/Light screenshot comparator.
- **Rust Amber Ink** (`#fb923c`): Foreground orange text for active OS tabs, active Advanced toggle label, `KB-*` ID chips, feature tags, inline links, and step numerals. Measures `8.53:1` on Chassis Void (`#0e0e0e`), `8.21:1` on Bay Carbon (`#131313`), and `7.46:1` over Rust Wash composited on Bay Carbon.
- **Rust Wash** (`rgba(232, 93, 4, 0.14)`): Tinted fill behind active OS tabs, active Advanced Mode button, and `KB-001` / `KB-002` identifier chips.
- **Rust Seam** (`rgba(232, 93, 4, 0.48)`): 1px hairline accent border pairing with Rust Wash on active selections.

### Neutral
- **Chassis Void** (`#0e0e0e`): Root canvas, secondary-button resting background, comparison knob fill, lightbox dialog background, and HTML `theme-color` meta value. Matches desktop `app_bg`.
- **Header Carbon** (`#0b0b0b`): Sticky topbar surface base (rendered at `rgba(11, 11, 11, 0.94)` in shipped CSS).
- **Bay Carbon** (`#131313`): Primary container bay surface for the Download Manifold, 50/50 hero bays, 3-step ledgers, KB cards, KB layer table, screenshot comparator shell, and inline copy buttons. Matches desktop `surface`.
- **Bay Raised** (`#181818`): Active control surface inside neutral segmented pills (`ES/EN`, `Dark/Light`, `Simple` mode) and hover surface for OS tabs. Matches desktop `surface_elevated`.
- **Bay Hover** (`#1f1f1f`): Declared on `:root` (`--bg-bay-hover`) for desktop parity (`surface_hover`); currently unapplied in CSS rules.
- **Control Recess** (`#101010`): Recessed track for segmented switches, version/size chip, table header row, and root crate header row.
- **Terminal Pit** (`#080808`): Deepest recess for command strips, `cargo` verification block, bay footer, and screenshot frame backdrop.
- **Seam Hairline** (`#242424`): Primary 1px container borders, manifold outer border, section ledger top rules, and sticky topbar bottom seam. Matches desktop `border`.
- **Seam Subtle** (`#1c1c1c`): Low-contrast 1px dividers between major bands, bay rows, feature rows, doc rows, and crate rows. Matches desktop `border_subtle`.
- **Seam Strong** (`#363636`): Hover border state, active switch inner ring, secondary button border, lightbox frame, and inline separators.
- **Ink Primary** (`#f4f4f5`): Primary headings, active states, code text, and core data values (`17.56:1` on `#0e0e0e`). Matches desktop `text_primary`.
- **Ink Secondary** (`#b0b0b8`): Body prose, navigation links, resting tabs, version chip text, and feature descriptions (`8.96:1` on `#0e0e0e`, `8.62:1` on `#131313`). Lifted from desktop `#A1A1AA` for web readability.
- **Ink Muted** (`#92929c`): Captions, table headers, footnotes, file labels, and inactive segmented switch labels (`6.26:1` on `#0e0e0e`, `6.03:1` on `#131313`). Lifted from desktop `#71717A` (`3.99:1`) to clear WCAG AA.
- **Ink On Accent** (`#ffffff`): Text and icon stroke inside Rust Signal buttons and the skip link.

### Semantic
- **Status Success** (`#4ade80`) & **Success Wash** (`rgba(34, 197, 94, 0.12)`): Diagnostic confidence badges inside `KB-001` / `KB-002` cards (`10.66:1` on `#131313`). Matches desktop `success`.
- **Status Warning** (`#fbbf24`) & **Warning Wash** (`rgba(245, 158, 11, 0.12)`): Early-development notice bar icon and translucent banner wash with a `rgba(245, 158, 11, 0.34)` border (`11.13:1` icon contrast on `#131313`).
- **Status Info** (`#7dd3fc`): Declared on `:root` (`--info`, `11.14:1` on `#131313`) as a semantic reserve token; currently unapplied in CSS rules.

### Cross-Surface Desktop Continuity
| Token Role | Desktop (`theme.rs` Dark) | Web (`global.css`) | Reason for Web Adjustment |
| :--- | :--- | :--- | :--- |
| Root Canvas | `#0E0E0E` | `#0e0e0e` | Identical |
| Primary Bay | `#131313` | `#131313` | Identical |
| Hairline Seam | `#242424` | `#242424` | Identical |
| Accent Fill | `#E85D04` (`3.50:1` w/ white) | `#c94b04` (`4.68:1` w/ white) | WCAG AA button contrast |
| Accent Ink | `#E85D04` | `#fb923c` (`8.53:1` on `#0e0e0e`) | Dark-bg text contrast |
| Secondary Ink | `#A1A1AA` | `#b0b0b8` (`8.96:1` on `#0e0e0e`) | Higher body legibility |
| Muted Ink | `#71717A` (`3.99:1` on `#0e0e0e`) | `#92929c` (`6.26:1` on `#0e0e0e`) | WCAG AA caption legibility |
| Desktop Light Theme | `#FAFAFA` / `#FFFFFF` / `#EA580C` | Shown via real screenshot comparator only | Web shell stays dark-only |

Note: The inline RustQ monogram SVG (`Icon.astro`, `name="logo"`) preserves the desktop `#E85D04` diagonal stroke on a `#F4F4F5` tile with `#0E0E0E` letterform stem for brand continuity.

### Named Rules
**The Two-Register Orange Rule.** Never put `#c94b04` as text on dark carbon, and never put `#fb923c` behind white text; use `#c94b04` / `#b24103` solely for filled controls with `#ffffff` ink, and `#fb923c` solely for text, tags, and active icons on dark bays.

**The Single-Accent Ration Rule.** Keep Rust orange strictly on interactive signals, active selections, focus outlines, KB IDs, and Advanced Mode indicators—never paint full section backgrounds or decorative gradients in orange.

## Typography
**Display Font:** `TASA Explorer` (with fallback `TASA Orbiter`, `system-ui`, `-apple-system`, `sans-serif`), variable weight `400 700`.
**Body Font:** `TASA Orbiter` (with fallback `system-ui`, `-apple-system`, `sans-serif`), variable weight `400 700`.
**Label / Mono Font:** `JetBrains Mono` (with fallback `ui-monospace`, `SFMono-Regular`, `Menlo`, `monospace`), variable weight `400 500`.

All three families are self-hosted in `website/public/fonts/` as split `latin` and `latin-ext` `.woff2` subsets, declared via inline `@font-face` rules with `font-display: swap` in `Layout.astro` (Latin Extended ensures crisp Spanish diacritics `á`, `é`, `í`, `ó`, `ú`, `ñ`, `¿`, `¡`). `tasa-explorer-latin.woff2` and `tasa-orbiter-latin.woff2` are preloaded in `<head>`.

### Hierarchy
- **Display** (`700`, `clamp(2rem, 3.65vw, 3.1rem)`, `line-height: 1.06`, `letter-spacing: -0.03em`, `text-wrap: balance`): Hero `<h1>` headlines only.
- **Headline** (`700`, `clamp(1.5rem, 2.6vw, 2.1rem)`, `line-height: 1.15`, `letter-spacing: -0.025em`, `text-wrap: balance`): Major section `<h2>` headings (`docs.astro` scales its `<h1>` to `clamp(2rem, 3.4vw, 2.75rem)`).
- **Title** (`600`, `0.96rem–1.02rem`, inherited `line-height: 1.5`): Step headings, feature titles, KB card titles, and documentation link titles.
- **Body** (`400`, `0.96rem–0.98rem`, `line-height: 1.55`, max `60ch–68ch` measure, `text-wrap: pretty`): Hero subtitles and section lead paragraphs.
- **Body Small** (`400–500`, `0.82rem–0.89rem`, `line-height: 1.5–1.55`): Ruled bay rows, step copy, feature descriptions (max `56ch`), notice bar, buttons, and footer copy.
- **Label** (`600`, `0.75rem–0.76rem`, `letter-spacing: 0.04em`, uppercase on table headers): Language switch buttons and specification table headers.
- **Mono & Code** (`400–500`, `0.71rem–0.86rem`, `line-height: 1.5–1.65`, `font-variant-numeric: tabular-nums` on version chip and step numerals): Checksums, CLI commands, Cargo blocks, crate names, filenames, KB identifiers, and `HostFacts → LaunchPlan` pipeline tags.

### Named Rules
**The Register-Aware Mono Rule.** Keep feature tags and bay values in `TASA Orbiter` during Simple Mode so everyday readers never hit terminal jargon styling; flip `.feature-tag`, bay pills, and row values to `JetBrains Mono` only when `html[data-mode='advanced']` is active.

## Layout
A single centered chassis container (`width: min(100% - 48px, 1180px)` on desktop, `min(100% - 28px, 1180px)` at `<= 780px`) governs every band from the sticky topbar to the footer. Vertical rhythm alternates between compact above-the-fold density (`34px` top padding, `24px` bottom padding inside `.hero-section`) and generous editorial band breathing room (`72px` vertical padding on desktop, `52px` at `<= 780px`), separated solely by `1px solid #1c1c1c` horizontal dividers.

### Observed Grids
- **Hero Workbench (`workbench-grid`)**: `grid-template-columns: minmax(0, 1.04fr) minmax(0, 0.96fr)` with `18px` gap — pairing the Simple/Advanced ruled bay on the left with the real RustQ screenshot bay on the right.
- **Subgrid Ruled Specification Rows (`bay-rows`)**: 3-column CSS subgrid (`max-content minmax(0, 1fr) max-content`, `14px` column gap) collapsing to 2 columns (`minmax(90px, max-content) minmax(0, 1fr)`) below `780px`, tucking `.bay-row-note` underneath column 2.
- **Fold-edge Summary Strip (`fold-summary`)**: Asymmetric 2-column grid (`minmax(0, 1.42fr) minmax(0, 0.58fr)`, `24px` gap).
- **Getting Started Ledger (`steps-ledger`)**: Equal 3-column connected grid framed inside one rounded `#242424` box with internal vertical `1px` cell seams.
- **Feature & Documentation Ledgers (`feature-ledger`, `docs-grid`)**: Open 2-column hairline tables (top rule + internal vertical divider + row bottom rules, never floating card soup).
- **KB Matrix (`kb-grid`)**: Equal 2-column card grid (`16px` gap) for `KB-001` and `KB-002`.
- **7-Crate Workspace Map (`crates-list`)**: 2-column boxed hairline grid where the first crate (`rustq-desktop`) spans `1 / -1` across the full width on `#101010`.

### Responsive Breakpoints
- **`<= 1040px` (Tablet / Narrow Desktop)**: Stacks `.workbench-grid`, `.fold-summary`, `.kb-grid`, `.crates-list`, and `.steps-ledger` to a single column; converts `.manifold` to vertical stretch with full-width growing Download CTA; swaps internal right borders on steps/crates to bottom borders.
- **`<= 780px` (Mobile)**: Tightens container side gutters from `24px` to `14px`; hides `.nav-links` in the topbar (keeping brand mark, `ES/EN` switch, and `GitHub` link); collapses `.feature-ledger` and `.docs-grid` to 1 column; stacks `.os-tabs` into a 1-column grid; switches `.bay-rows` subgrid to 2 columns; stacks `.footer-inner` and `.footer-links` left-aligned; tightens `.hero-section` top padding to `24px` and `.band-section` block padding to `52px`.

### Named Rules
**The Hairline Ledger Rule.** Present peer lists of features, steps, docs, and crates inside continuous hairline-ruled ledgers rather than separated shadow-card grids. Reserve boxed individual cards strictly for distinct diagnostic artifacts (`KB-001`, `KB-002`) and primary hero workbench bays.

## Elevation & Depth
Depth is achieved exclusively through **flat tonal layering and 1px hairline seams**, with no ambient card shadows or lifted elevations.

- **Layer 0 — Recessed Pit (`#080808`)**: Command strips, Cargo block, bay footers, and screenshot/comparator backdrops.
- **Layer 1 — Root Chassis (`#0e0e0e`)**: Main page canvas and secondary button resting state.
- **Layer 2 — Control Track (`#101010`)**: Segmented control wells, version chip, table headers, and root crate banner.
- **Layer 3 — Primary Bay (`#131313`)**: Download Manifold, workbench bays, step ledger, KB cards, and comparator shell.
- **Layer 4 — Raised Control (`#181818`)**: Selected neutral toggle buttons and OS tab hover state.
- **Modal Overlay (`dialog::backdrop`)**: Native `<dialog>` lightbox darkens the viewport with `rgba(0, 0, 0, 0.84)`.

### Shadow Vocabulary
- **Active Switch Inner Ring**: `inset 0 0 0 1px #363636` (neutral active `.mode-btn`) and `inset 0 0 0 1px rgba(232, 93, 4, 0.48)` (active Advanced `.mode-btn`). Used instead of outer borders to prevent 1px layout shift when toggling states.
- **Compare Slider Focus Halo**: `0 0 0 3px rgba(249, 115, 22, 0.55)` on `.compare-range:focus-visible + .compare-handle`. Focus indicator only, never decorative glow.

**Existing surface note (not canonized as a rule):** The sticky `.topbar` currently declares `backdrop-filter: blur(8px)` over `rgba(11, 11, 11, 0.94)` even though the header comment of `global.css` prohibits glassmorphism. New surfaces should stay opaque/flat rather than expanding frosted-blur layers.

### Named Rules
**The Zero-Shadow Chassis Rule.** Differentiate surfaces by stepping hex values (`#080808` → `#0e0e0e` → `#101010` → `#131313` → `#181818`) and applying `1px` borders (`#1c1c1c`, `#242424`, `#363636`), reserving `box-shadow` solely for crisp 1px inset rings and keyboard focus indicators.

## Shapes
All geometry uses restrained, tight corner radii mirroring `Tokens` in `crates/rustq-ui/src/theme.rs`:
- **3px (`xs`)**: Inner buttons inside `ES/EN` and `Dark/Light` segmented switches.
- **4px (`chip`)**: `.mode-btn`, `.inline-copy-btn`, `.kb-id`, and `.kb-conf` micro-controls and badges.
- **5px (`sm`)**: Primary buttons, secondary buttons, OS tabs, version chip, segmented control tracks, code strips, bay footer, and topbar Ghost/GitHub link. Matches desktop `RADIUS_SM`.
- **7px (`md`)**: Download Manifold shell, screenshot frame, KB cards, notice bar, and Cargo block. Matches desktop `RADIUS_MD`.
- **9px (`lg`)**: Hero workbench `.chassis-bay`, `.steps-ledger`, `.compare-shell`, `.crates-list`, and lightbox `<dialog>`. Matches desktop `RADIUS_LG`.
- **999px (`pill`)**: Tiny `5px` status dots (`.bay-dot`) and the `32px` draggable circular knob inside the Dark/Light screenshot comparator.

Borders are uniformly `1px solid`. No diagonal cuts, angled corners, or drop shadows appear on structural shapes. Icons stay crisp vector outlines (`viewBox="0 0 24 24"`, `stroke-width: 1.75–2`, rounded caps/joins) sourced exclusively as inline SVGs inside `website/src/components/Icon.astro` (`logo`, `github`, `windows`, and `apple` use solid fills).

## Components

### Topbar (`Topbar.astro`)
Slim sticky navigation rail (`58px` height) spanning the viewport with a `1px solid #242424` bottom seam. Left group holds the `24px` RustQ logo mark + `TASA Explorer` wordmark (`1.05rem`, `700`) and 4 links (`Downloads`, `How it works / Engine`, `Features / Architecture`, `Docs`). Right group holds the compact `ES / EN` segmented switch (`1px solid #242424`, `#101010` track, `2px` padding) and `GitHub` link.
- **Hover / Current:** Nav links brighten `#b0b0b8` → `#f4f4f5` (`140ms`); GitHub link reveals `#242424` border and `#131313` fill.
- **Mobile (`<= 780px`):** `.nav-links` hides; brand, `ES/EN`, and `GitHub` stay accessible on one row.

### Download Manifold (`DownloadManifold.astro`)
Signature conversion chassis bar linking directly to versioned `^v\d+\.\d+\.\d+$` GitHub Releases (never `/releases/latest`, which points to rolling `compat-kb`). Framed in `#131313` with `1px solid #242424` and `7px` radius (`5px` inner padding, `min-height: 54px`). Houses three OS tabs (`Windows x64`, `Linux x64`, `macOS ARM64`), auto-detected from `navigator.userAgent`, opposite a tabular-nums `version-chip` (`v0.4.0 · 7.1 MB`) and the primary Rust Signal CTA (`40px` height). Directly underneath sits the single-line `.checksum-strip`, swapping between plain-language trust notes (Simple Mode) and truncated SHA-256 + copy button + `.sha256` link + hypervisor note (Advanced Mode).
- **OS Tab States:** Default transparent / `#b0b0b8`; hover `#181818` / `#f4f4f5`; selected (`aria-selected="true"`) `rgba(232, 93, 4, 0.14)` / `#fb923c` / `1px solid rgba(232, 93, 4, 0.48)`.
- **Primary CTA States:** Default `#c94b04` / `#ffffff` / `5px` radius / `0 18px` padding; hover `#b24103`; active `translateY(1px)`; focus-visible `2px solid #f97316` with `2px` offset.

### Simple / Advanced Mode Toggle (`.mode-toggle`, `.mode-btn`)
Global progressive-disclosure segmented control appearing in the Hero Left Bay, Footer, and `docs.astro`. Track is `#101010` with `1px solid #242424`, `3px` padding, `5px` radius. Clicking sets `data-mode` on `<html>`, persists to `localStorage` (`rustq-mode`), updates `aria-pressed` and `aria-hidden` across all `[data-m]` elements, pulses `.chassis-bay`/`.mode-react` (`bay-pulse`, `220ms`), and announces the switch in `#live-announcer` (`aria-live="polite"`).
- **States:** Inactive `#92929c`; hover `#f4f4f5`; Simple active `#181818` / `#f4f4f5` / `inset 0 0 0 1px #363636`; Advanced active `rgba(232, 93, 4, 0.14)` / `#fb923c` / `inset 0 0 0 1px rgba(232, 93, 4, 0.48)`.

### Secondary Button & Inline Copy Button
- **Secondary Button (`.secondary-btn`)**: Quiet outbound or section action (`36px` height, `0 14px` padding, `#0e0e0e` fill, `1px solid #363636`, `#f4f4f5` ink, `5px` radius). Hover shifts border to `#f97316` and fill to `#131313`.
- **Inline Copy Button (`.inline-copy-btn`)**: Compact command/hash utility (`3px 8px`, `#131313` fill, `1px solid #242424`, `#b0b0b8` ink, `0.72rem`, `4px` radius). Hover shifts border to `#363636` and ink to `#f4f4f5`. On click, swaps label to `Copiado` / `Copied` for `1600ms`.

### Real App Screenshot Bay & Lightbox
Right hero bay pairing a Dark/Light pill toggle (`.theme-pills`) with an aspect-locked (`1917 / 1020`) zoomable capture frame on `#080808` (`cursor: zoom-in`, `1px solid #242424`, hover `#363636`) showing the real RustQ desktop app (`dashboard-vm.png`). Clicking opens the native `<dialog class="lightbox">` (`max-width: min(94vw, 1480px)`) with live theme-synced title, close button, and click-outside dismissal.

### Signature Dark / Light Comparison Slider (`.compare-shell`)
Full-width interactive showcase comparing real RustQ Dark (`#0E0E0E`) and Light (`#FAFAFA`) desktop captures inside an aspect-locked `1917 / 1020` frame. A native `<input type="range" min="5" max="95" value="50">` overlay drives CSS `clip-path: inset(0 <100-val>% 0 0)` on the Dark layer, positioning a `2px` `#f97316` vertical rule and `32px` circular knob (`move-horizontal` icon) with live percentage readout. Fully keyboard-operable via native range semantics.

### KB Incident Card (`.kb-card`, Advanced Mode)
Structured diagnostic evidence card for real repository entries (`KB-001`, `KB-002`). `#131313` surface, `1px solid #242424`, `7px` radius, `20px` padding. Header row aligns the monospace `.kb-id` chip (`rust-wash` / `rust-amber-ink` / `rust-seam`), `.kb-conf` confidence badge (`status-success-wash` / `status-success`), and muted monospace target platform (`windows / whpx`, etc.).

### Early-Development Notice Bar (`.notice-bar`)
Transparent status banner (`18px 22px`, `7px` radius, `rgba(245, 158, 11, 0.12)` fill, `1px solid rgba(245, 158, 11, 0.34)` border) with a `#fbbf24` `alert-triangle` icon, plain/technical bilingual guidance explaining Log export, and a trailing `.secondary-btn` linking directly to GitHub Issues.

### Iconography (`Icon.astro`)
23 named inline SVG symbols rendered at crisp integer pixel sizes (`12px–24px`), zero icon-font packages or emoji glyphs. Every icon uses `aria-hidden="true"` inside labeled controls, `stroke="currentColor"` (`1.75–2`), except `logo` (fixed brand palette) and `github`/`windows`/`apple` (solid `currentColor` fill).

### Accessibility & Motion
- **Keyboard & Screen Reader**: Skip-to-content link, `:focus-visible` `2px solid #f97316` outline (`2px` offset), polite `#live-announcer` for language/mode changes, dynamic `aria-hidden` and `aria-label` syncing for `data-l`/`data-m` toggles, `role="tablist"` / `aria-selected` on OS tabs, `aria-pressed` on switches, native `<dialog>` focus trapping on the lightbox.
- **Reduced Motion**: Hero entrance animations (`chassis-enter`, `420ms–540ms`, `translateY(10px) → 0`) are wrapped exclusively inside `@media (prefers-reduced-motion: no-preference)`. Content is never hidden waiting on JS. Mode-toggle feedback uses a brief `220ms` opacity pulse (`0.72 → 1`). Standard easing curve: `cubic-bezier(0.22, 1, 0.36, 1)`.

## Do's and Don'ts

### Do:
- **Do** use `#c94b04` (hover `#b24103`) for filled orange CTA buttons with `#ffffff` text (`4.68:1` / `5.75:1`), and `#fb923c` for orange text or active icons on `#0e0e0e` / `#131313` dark bays (`8.53:1` / `8.21:1`).
- **Do** structure surfaces using matte carbon stepping (`#080808`, `#0e0e0e`, `#101010`, `#131313`, `#181818`) and `1px` hairlines (`#1c1c1c`, `#242424`, `#363636`).
- **Do** default new pages to `data-lang="es"` and `data-mode="simple"`, wrapping every user-facing string in `[data-l="es"]` / `[data-l="en"]` parity and surfacing deep technical copy exclusively inside `[data-m="advanced"]`.
- **Do** target explicit `^v\d+\.\d+\.\d+$` GitHub release tags in download links and surface `.sha256` verification commands dynamically per selected OS.
- **Do** wrap all entrance animations inside `@media (prefers-reduced-motion: no-preference)` and keep interactive focus rings visible (`2px solid #f97316`, `2px` offset).
- **Do** use real RustQ desktop captures (`website/src/assets/screenshots/`) and inline vector SVGs from `Icon.astro`.
- **Do** verify every Spanish/English label uses self-hosted `TASA Explorer` / `TASA Orbiter` / `JetBrains Mono` subsets including `latin-ext`.

### Don't:
- **Don't** place `#e85d04` (desktop accent) behind small white button text (`3.50:1` fails WCAG AA) or revert muted ink to desktop `#71717a` (`3.99:1` on `#0e0e0e`).
- **Don't** add ambient card drop shadows, glow halos, purple/indigo gradients, or new frosted-blur glass surfaces.
- **Don't** link downloads blindly to `/releases/latest` (it currently resolves to the rolling `compat-kb` channel rather than the desktop application).
- **Don't** mix unlabelled emoji, icon font CDNs, or third-party Google Fonts `<link>` tags into the static build.
- **Don't** fabricate mock screenshots, unverified benchmark claims, fake CLI commands, or third-party testimonials; label Dark/Light captures truthfully as real captures of the desktop app.
- **Don't** turn open hairline feature/documentation ledgers into nested floating card grids, or add unrequested pill eyebrows/kickers above headings.
- **Don't** hide content behind `opacity: 0` defaults when JavaScript or animations are disabled.
