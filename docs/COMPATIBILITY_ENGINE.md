# `rustq-compat` — Compatibility Engine & KB Developer Guide

`rustq-compat` is RustQ's pure, deterministic compatibility solver, evidence-based diagnostics engine, and safe recovery coordinator. It eliminates ad-hoc QEMU command building and guarantees that what the UI previews is **byte-for-byte identical** to what `rustq-qemu` launches.

---

## 1. Core Architectural Invariants

1. **100% Pure Crate**: `crates/rustq-compat/src/` enforces `#![forbid(unsafe_code)]` and never calls `std::fs`, `std::process`, network APIs, or `#[cfg(target_os = "...")]`. Every decision is a pure function of typed inputs (`HostFacts`, `QemuFacts`, `IsoFacts`, `VmSpec`, `PolicyMode`, and `KbRegistry`).
2. **Acyclic Dependency Graph**:
   - `rustq-compat` depends only on `rustq-core`, `serde`, and `toml`.
   - `rustq-core` and `rustq-runtime` never depend on `rustq-compat`.
   - `rustq-platform`, `rustq-qemu`, and `rustq-ui` implement or consume `rustq-compat` ports, wired together exclusively in `apps/rustq-desktop/src/main.rs` via `CompatServices`.
3. **Single Intermediate Representation (`LaunchPlan`)**: Both UI command previews and actual VM launches go through `CompatEngine::resolve()` → `LaunchPlan` → `emit_launch_plan()` / `PlannedVmLauncher`. The UI preview is marked provisional until the initial `QemuFacts` probe finishes; once cached, it uses the exact same `LaunchPlan` as runtime launch (with dynamic `-qmp` attached on execution).

---

## 2. End-to-End Resolution Pipeline

```text
HostPlatform (rustq-platform)         ──▶ HostFacts
ProcessQemuFactsProber (rustq-qemu)   ──▶ QemuFacts (cached in qemu-probe-cache.toml)
DefaultIsoInspector (rustq-qemu)      ──▶ Option<IsoFacts> (ISO-9660/Joliet + UDF + GPT/MBR El Torito)
VmSpec + PolicyMode                   ──▶ CompatRequest
                                              │
                                              ▼
                               DefaultCompatEngine::resolve()
                               (3-layer KbRegistry + 6-axis solver)
                                              │
                                              ▼
                                      CompatResolution
                    ┌─────────────────────────┼─────────────────────────┐
                    ▼                         ▼                         ▼
             LaunchReadiness             LaunchPlan              DecisionTrace +
        (Ready / ReadyWithAdaptations  (Single IR for UI       CompatDiagnostic[]
                 / Blocked)           & PlannedVmLauncher)
```

### The Three Compatibility Levels

#### Level 1 — Pre-Flight Checks & 6-Axis Lexicographic Solver
`DefaultCompatEngine::resolve(&CompatRequest)` evaluates six axes in dependency order, ranking candidates lexicographically by `(fidelity_tier, stability_score, performance_score, tie_breaker)` and recording every winner, runner-up, and rejection reason in `DecisionTrace`:

1. **`accelerator`**: Selects among host- and QEMU-supported accelerators (`whpx`, `kvm`, `hvf`, `tcg`) and loads its `AcceleratorContract` (e.g., whether SMM + split `pflash` is supported).
2. **`machine`**: Selects machine type (`q35` / `pc` / `virt`), SMM flag, and S3 sleep policy.
3. **`firmware`**: Selects `LegacyBios`, `SplitPflash`, or `CombinedBios` (e.g., combined `-bios ovmf-whpx.fd` on Windows WHPX) using probed JSON firmware descriptors (`share/firmware/*.json`).
4. **`tpm`**: Selects `SwtpmEmulator` (`tpm-crb` / `tpm-tis`) when QEMU has `TpmBackendBits::EMULATOR` and `swtpm` is present, or degrades safely to `Disabled`.
5. **`cpu`**: Uses `cpu_catalog.rs` + `cpu_algebra.rs` and active KB rules (penalties, bonuses, flag stripping) to produce a deterministic `CpuPlan` (`-cpu ...`). For `x86-64-v2` host detection, `lahf_lm` is read directly from `/proc/cpuinfo` on Linux and inferred via platform guarantee on Windows/macOS.
6. **`devices` & Auxiliary Media**: Selects GPU, display backend (`gtk`, `sdl`, `cocoa`), networking, RTC base, and optional `AuxMediaPlan::Win11UnattendIso` (governed by `SecurityConfig.win11_assist: AssistMediaPolicy` and `PolicyMode::Automatic` vs. `PolicyMode::Strict`).

When `AuxMediaPlan::Win11UnattendIso` is planned, `rustq-qemu/src/win11_assist.rs` generates a deterministic, pure-Rust ISO-9660 + Joliet image containing `autounattend.xml` (cached by SHA-256, zero external tools) and attaches it automatically at launch.

#### Level 2 — Evidence-Based Diagnostics (`diagnostics.rs`)
When a VM fails to boot or crashes, `CompatEngine::diagnose(&ExecutionSnapshot)` inspects:
- Tagged runtime logs (`[qemu:stderr]`, `[qemu:stdout]`, `[rustq]`) split via `split_tagged_logs()`
- Exit code and runtime duration (`boot_stall_after_secs`)
- The exact `LaunchPlan` that was executed (`plan_requires` filters)

It matches declarative `[rules.symptom]` entries from the active `KbRegistry` and enforces a **strict `ConfidenceTier` guardrail**: a finding is never presented as a confirmed root cause unless its rule has `confidence = "confirmed"`. Before exporting logs for bug reports, `sanitize_logs_for_issue()` strips usernames, absolute home paths, and sensitive tokens using pure `std`.

#### Level 3 — Safe Single-Variable Recovery (`recovery.rs`)
`CompatEngine::start_recovery()` creates a `RecoverySession` capped at `MAX_AUTO_ATTEMPTS = 3`:
- Every candidate mutation is applied to a **fresh clone of the original `VmSpec`** (single-variable, non-cumulative) so failed hypotheses never stack up.
- Disk paths, disk formats, extra disks, and VM identity are strictly immutable during recovery.
- Only whitelisted `RecoveryMutation` operations are allowed (`SetCpuModel`, `SetWhpxIrqchip`, `DisableHyperVEnlightenments`, `FallbackStandardUefi`, `SwitchAccelerator`, `AttachWin11AssistMedia`, `ToggleSafeFlag`).

---

## 3. Three-Layer Knowledge Base & Remote Channel

At startup (`apps/rustq-desktop/src/main.rs`), RustQ merges up to **three validated KB layers** using `KbRegistry::merge_layers()`. Later layers override earlier rules with the same `id`:

| Priority | Layer | Source Location | Purpose |
| :--- | :--- | :--- | :--- |
| 1 (Base) | **Embedded** | `crates/rustq-compat/data/default-kb.toml` (compiled into binary) | Baseline offline rules shipped with RustQ |
| 2 (Mid) | **Remote** | `<config_dir>/compat-kb-remote.toml` | Rolling updates downloaded from GitHub Releases (`compat-kb` tag) |
| 3 (Top) | **Local** | `<config_dir>/compat-kb-local.toml` | Local developer/user overrides without recompiling |

### Remote Channel Security & Forward Compatibility
- `rustq-runtime/src/compat_kb.rs` downloads `compat-kb.toml` and `compat-kb.toml.sha256` from:
  - `https://github.com/samuelrubiodev/rustq/releases/download/compat-kb/compat-kb.toml`
  - `https://github.com/samuelrubiodev/rustq/releases/download/compat-kb/compat-kb.toml.sha256`
- Every payload is verified for size (`<= 512 KiB`), SHA-256 integrity, UTF-8 validity, TOML schema (`schema_version = 1`), and `min_rustq_version` compatibility **before** atomically replacing `compat-kb-remote.toml`. If any check fails, the previous valid file remains intact.

---

## 4. How to Add a New Compatibility Rule

### Step 1: Choose Where to Add the Rule
- **Upstream rule (for all users)**: edit `crates/rustq-compat/data/default-kb.toml`.
- **Local experiment (no rebuild required)**: create or edit `<config_dir>/compat-kb-local.toml` (in portable mode: `./data/compat-kb-local.toml`).

### Step 2: Author the Rule Using the KB Schema

Every KB file starts with:

```toml
schema_version = 1
min_rustq_version = "0.1.0"
```

Each `[[rules]]` entry has:

| Field | Required | Values / Type |
| :--- | :--- | :--- |
| `id` | Yes | Unique non-empty string (e.g., `"KB-010"`). |
| `confidence` | Yes | `"confirmed"` \| `"reproduced"` \| `"hypothesis"` |
| `description` | Recommended | Human-readable technical explanation of the issue/workaround. |
| `when` | Optional | Boolean predicate tree (`all`, `any`, `not`, or a single atom) evaluated during Level 1 resolution. |
| `effects` | Optional* | Array of `[[rules.effects]]` applied when `when` matches. |
| `symptom` | Optional* | `[rules.symptom]` block evaluated during Level 2 diagnostics. |

*\*Static validation requires every rule to declare at least one entry in `effects` or a `[rules.symptom]` block.*

#### Supported `[rules.when]` Predicate Atoms (`kb/schema.rs`)

Combine atoms with `{ all = [...] }`, `{ any = [...] }`, or `{ not = { ... } }`:

| Atom Key | Type / Allowed Values |
| :--- | :--- |
| `accelerator` | `"whpx"` \| `"kvm"` \| `"hvf"` \| `"tcg"` |
| `host_os` | `"windows"` \| `"linux"` \| `"macos"` \| `"other"` |
| `host_arch` / `guest_arch` | `"x86_64"` \| `"aarch64"` |
| `guest_os` | `GuestOsProfile` snake_case variant (e.g. `"windows11"`, `"windows10"`, `"linux_desktop"`, `"linux_server"`, `"generic"`) |
| `host_cpu_vendor` | `"intel"` \| `"amd"` \| `"apple"` \| `"arm"` \| `"unknown"` |
| `host_cpu_topology` | `"uniform"` \| `"hybrid"` \| `"unknown"` |
| `accelerator_supports_smm` | `true` \| `false` |
| `qemu_supports_tpm_emulator` | `true` \| `false` |
| `qemu_version_gte` / `qemu_version_lt` | SemVer string (e.g. `"9.0.0"`, `"11.1.0"`) |
| `secure_boot_requested` / `tpm_requested` | `true` \| `false` |

#### Supported `[[rules.effects]]` Variants

| `type` | Required Fields | Purpose |
| :--- | :--- | :--- |
| `"forbid_firmware_trait"` | `trait_name` (`"requires_smm"` \| `"secure_boot"` \| `"enrolled_ms_keys"`), `reason_key` | Rejects firmware candidates having the given trait. |
| `"penalize_cpu_models"` | `models` (`Vec<String>`), `penalty` (`> 0`), `reason_key` | Subtracts stability score from listed CPU models. |
| `"bonus_cpu_model"` | `model` (`String`), `bonus` (`> 0`), `reason_key` | Adds stability score to a validated CPU model. |
| `"strip_cpu_flags"` | `flags` (`Vec<String>`), `reason_key` | Disables problematic CPU flags (`-flag`) in `CpuPlan`. |
| `"emit_diagnostic"` | `severity` (`"info"` \| `"adaptation"` \| `"warning"` \| `"blocker"`), `summary_key`, optional `action` | Surfaces a diagnostic (and optional `CompatActionKind`). |

Supported `action` / `suggested_action` values:
`"attach_win11_assist"`, `"enable_whpx_guide"`, `"fix_kvm_permissions_guide"`, `"fallback_standard_uefi"`, `"switch_to_tcg"`.

#### Supported `[rules.symptom]` Fields (Level 2 + Level 3)

| Field | Type / Purpose |
| :--- | :--- |
| `fatal_stderr_any` | `Vec<String>` — case-insensitive substrings in QEMU `stderr` indicating a fatal launch error. |
| `stderr_contains_any` | `Vec<String>` — case-insensitive substrings in QEMU `stderr`. |
| `stdout_contains_any` | `Vec<String>` — case-insensitive substrings in QEMU `stdout`. |
| `exit_codes` | `Vec<i32>` — optional exit code filter. |
| `boot_stall_after_secs` | `u64` (`> 0`) — matches when the VM stalls past this threshold without progress. |
| `plan_requires` | Optional filter on the executed `LaunchPlan`: `accelerator`, `cpu_models_any`, `firmware_delivery` (`"legacy_bios"` \| `"split_pflash"` \| `"combined_bios"`), `tpm_enabled`, `hyperv_enabled`, `whpx_irqchip_off`, `guest_arch`. |
| `summary_key` | Non-empty i18n diagnostic key (add matching translations in `resources/locales/en.toml` and `es.toml`). |
| `suggested_action` | Optional `CompatActionKind`. |
| `suggested_mutations` | Array of `KbRecoveryHint` objects mapped 1:1 to `RecoveryMutation`. |

Supported `suggested_mutations` (`KbRecoveryHint`) objects:
- `{ type = "set_cpu_model", model = "westmere" }` (any `CpuModelPreset` snake_case variant)
- `{ type = "set_whpx_irqchip", mode = "off" }` (`"auto"` \| `"on"` \| `"off"`)
- `{ type = "disable_hyperv_enlightenments" }`
- `{ type = "fallback_standard_uefi" }`
- `{ type = "switch_accelerator", accelerator = "tcg" }`
- `{ type = "attach_win11_assist_media" }`
- `{ type = "toggle_safe_flag", flag = "..." }`

---

### Step 3: Examples

#### Example A — Pre-Flight Solver Rule
```toml
[[rules]]
id = "KB-010"
confidence = "reproduced"
description = "Strip problematic CPU flag on older QEMU builds under WHPX."

[rules.when]
all = [
    { accelerator = "whpx" },
    { qemu_version_lt = "10.0.0" },
]

[[rules.effects]]
type = "strip_cpu_flags"
flags = ["tsc-deadline"]
reason_key = "compat.kb010.strip_tsc_deadline"
```

#### Example B — Runtime Symptom + Safe Recovery Rule
```toml
[[rules]]
id = "KB-011"
confidence = "confirmed"
description = "Detect WHPX irqchip initialization failure and retry with kernel-irqchip=off."

[rules.symptom]
stderr_contains_any = ["whpx: injection failed", "apic"]
plan_requires = { accelerator = "whpx", whpx_irqchip_off = false }
summary_key = "compat.diag.kb011.whpx_irqchip"
suggested_mutations = [
    { type = "set_whpx_irqchip", mode = "off" },
]
```

---

### Step 4: Validate, Test & Publish

1. **Static validation & unit tests** (verifies schema, duplicate IDs, SemVer strings, non-positive weights, and empty symptom patterns):
   ```bash
   cargo test -p rustq-compat --locked
   ```
2. **Add a regression test** in `crates/rustq-compat/tests/` (`oracle_v1_v10.rs`, `phase2_diagnostics_recovery.rs`, or `phase3_assist_and_kb.rs`) covering both positive matching and non-matching platforms (e.g., ensure a WHPX rule never fires on KVM).
3. **Inspect live resolution on your host** using `compat_probe`:
   ```bash
   cargo run -p rustq-qemu --example compat_probe -- \
     --guest win11 --secure-boot --tpm \
     --qemu "C:\path\to\qemu"
   ```
   You can also pass `--iso "C:\path\to\installer.iso"` to test the 3-level ISO inspector alongside the solver.
4. **Automatic Publishing**: Once your PR targeting `dev` is merged into `main`, `.github/workflows/compat-kb.yml` runs `cargo test -p rustq-compat --locked` and automatically publishes the updated `compat-kb.toml` and `compat-kb.toml.sha256` to the rolling `compat-kb` GitHub Release.


---

## 7. Phase 4 — Desktop UX, Live Diagnosis, Reversible Recovery & `compat-kb` Hot-Reload

The GPUI desktop client exposes the entire `rustq-compat` lifecycle through a two-tier experience controlled by `AppSettings`:

- **Simple Mode (`advanced_mode = false`, default)**:
  - Always runs the solver with `PolicyMode::Automatic`.
  - Hides low-level security controls (manual Secure Boot, TPM 2.0, `tpm-crb` / `tpm-tis`, and legacy `.fd`/`swtpm` text hints) in VM creation and hardware editing, delegating firmware and security selection to `rustq-compat`.
  - Automatically inspects any selected ISO via `IsoInspector`, displaying a discreet OS badge (`Verified` / `Inferred`) with 1-click profile suggestion or mismatch alignment (`COMPAT-ISO-PROFILE-MISMATCH`).
  - Only surfaces the `AssistMediaPolicy` selector (`Auto` / `ForceEnable` / `Disable`) when relevant (Windows 11 profile/ISO or active `Win11UnattendIso`).
- **Advanced Mode (`advanced_mode = true`)**:
  - Toggleable from the titlebar pill or Settings; unlocks optional **Strict Policy** (`strict_compat_policy = true` → `PolicyMode::Strict`).
  - Displays clean Secure Boot / TPM controls alongside live probed `QemuFacts` availability badges and a collapsible **`DecisionTrace`** viewer in the **Advanced** tab (matched KB rules, selected candidates, `CandidateRank` runner-ups, and rejected candidates with reasons).
- **Pre-Flight Banners, Live Evidence Diagnosis & Reversible Guided Recovery**:
  - Differentiated pre-flight banners for all four `LaunchReadiness` states (`Ready`, `ReadyWithAdaptations`, `ReadyWithWarnings`, `Blocked`) with 1-click remediation actions (`CompatActionKind`).
  - Automatic Level 2 diagnosis (`CompatEngine::diagnose`) on launch failure or unexpected VM exit, plus manual **"Analyze logs / Diagnose"** in the Logs tab, with strict certainty badges (`Confirmed` / `Possible` / `Unknown`) and 1-click anonymized log export (`sanitize_logs_for_issue`).
  - Non-destructive Level 3 guided recovery (`RecoverySession`) that launches single-variable candidate trials in memory without touching `vm.toml`, offering **"It worked — Save change"**, **"Try next alternative"**, and **"Revert to original"**.
- **Hot-Reloadable `compat-kb` Sync**:
  - `DefaultCompatEngine` stores its merged `KbRegistry` behind a `RwLock`, allowing `RuntimeCompatKbSyncer` to fetch, SHA-256 verify, and hot-reload remote `compat-kb` updates silently at startup or on demand from **Settings** without restarting RustQ.
