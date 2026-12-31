use gpui::{Context, FontWeight, IntoElement, SharedString, div, prelude::*, px, relative};
use rustq_compat::{AuxMediaPlan, CompatResolution, DetectedIsoOs, LaunchReadiness};
use rustq_core::{
    AcceleratorKind, Architecture, AssistMediaPolicy, DiskFormat, FirmwareMode,
    GUEST_RESOLUTION_PRESETS, GuestOsProfile, NetworkMode, QemuTuningConfig, TpmModel, VmPreset,
    VmSpec,
};

use crate::app::{RustQApp, slugify_preview};
use crate::compat_ui;
use crate::components::{
    ButtonVariant, TagTone, Tone, banner, compact_button, compat_pill_static, disclosure_row,
    dropdown_option, dropdown_trigger, icon, inspector_row, on_app, page_header, page_shell,
    seg_inline, seg_inline_option, settings_list, settings_row, settings_row_vertical,
    tactile_slider, tactile_switch, tag,
};
use crate::theme::{ThemePalette, Tokens};
use crate::views::iso_picker::{IsoPickerTarget, render_iso_picker_drawer};

fn build_draft_spec(app: &RustQApp, display_name: &str, slug: &str) -> VmSpec {
    let draft = &app.vm_draft;
    let disk_path = app
        .saved_settings
        .vm_storage_dir
        .join(slug)
        .join(format!("disk.{}", draft.disk_format.as_str()));
    VmSpec {
        id: slug.to_string(),
        name: display_name.to_string(),
        architecture: draft.architecture,
        cpu_cores: draft.cpu_cores,
        memory_mib: draft.memory_mib,
        disk_path,
        disk_format: draft.disk_format,
        disk_size_gib: draft.disk_size_gib,
        iso_path: draft.iso_path.clone(),
        accelerator: draft.accelerator,
        guest_resolution: draft.guest_resolution,
        auto_guest_resolution: draft.auto_guest_resolution,
        clipboard_sharing: true,
        extra_disks: Vec::new(),
        firmware: draft.firmware,
        boot_order: draft.boot_order,
        network: draft.network.clone(),
        qemu_tuning: QemuTuningConfig::default(),
        security: draft.security,
        guest_os: draft.guest_os,
    }
}

fn preset_meta(preset: VmPreset, t: &crate::i18n::Translator) -> (&'static str, String, String) {
    match preset {
        VmPreset::Windows => (
            "icons/os-windows.svg",
            t.t("ui.create_preset_win11").to_string(),
            t.t("ui.create_preset_win11_sub").to_string(),
        ),
        VmPreset::LinuxDesktop => (
            "icons/os-ubuntu.svg",
            t.t("ui.create_preset_ubuntu").to_string(),
            t.t("ui.create_preset_ubuntu_sub").to_string(),
        ),
        VmPreset::LinuxServer => (
            "icons/os-linux.svg",
            t.t("ui.create_preset_arch").to_string(),
            t.t("ui.create_preset_arch_sub").to_string(),
        ),
        VmPreset::LightLab => (
            "icons/monitor.svg",
            t.t("ui.create_preset_other").to_string(),
            t.t("ui.create_preset_other_sub").to_string(),
        ),
    }
}

fn compat_pill_summary(
    draft: &crate::app::VmDraft,
    readiness: LaunchReadiness,
    accel_flag: &str,
    t: &crate::i18n::Translator,
) -> String {
    let mut parts = Vec::new();
    match readiness {
        LaunchReadiness::Ready | LaunchReadiness::ReadyWithAdaptations => {
            parts.push(accel_flag.to_uppercase());
        }
        LaunchReadiness::ReadyWithWarnings => {
            parts.push(format!(
                "{} · {}",
                draft.architecture.label(),
                accel_flag.to_uppercase()
            ));
        }
        LaunchReadiness::Blocked => {
            parts.push(format!(
                "{} {}",
                accel_flag.to_uppercase(),
                t.t("ui.compat_pill_blocked")
            ));
        }
    }
    if draft.firmware == FirmwareMode::Uefi && draft.security.secure_boot {
        parts.push("SecureBoot".to_string());
    } else if draft.firmware == FirmwareMode::Uefi {
        parts.push("UEFI".to_string());
    } else {
        parts.push("BIOS".to_string());
    }
    if draft.security.tpm_enabled {
        parts.push("TPM 2.0".to_string());
    }
    parts.join(" · ")
}

fn accel_display(accel: AcceleratorKind, t: &crate::i18n::Translator) -> String {
    match accel {
        AcceleratorKind::Auto => t.t("settings.accel_auto").to_string(),
        AcceleratorKind::Whpx => t.t("settings.accel_whpx").to_string(),
        AcceleratorKind::Kvm => t.t("settings.accel_kvm").to_string(),
        AcceleratorKind::Hvf => t.t("settings.accel_hvf").to_string(),
        AcceleratorKind::Tcg => t.t("settings.accel_tcg").to_string(),
    }
}

/// Renders the Create VM workspace:
/// 62%/38% Flexbox split with 4 compact presets, unified SettingsList with host-detected
/// tactile sliders, collapsed advanced disclosure, and sticky right SummaryCard.
pub fn render_create_vm(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let draft = &app.vm_draft;
    let vm_name_raw = app.vm_name_input.read(cx).value().trim().to_string();
    let display_name = if vm_name_raw.is_empty() {
        t.t("create_vm.default_name_preview").to_string()
    } else {
        vm_name_raw
    };
    let slug = slugify_preview(&display_name);
    let ram_gib = (draft.memory_mib / 1024).max(1);
    let cpu_stops = app.capabilities.cpu_presets();
    let ram_stops = app.capabilities.ram_presets_gib();

    let iso_filename = draft
        .iso_path
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(str::to_string);

    let draft_spec = build_draft_spec(app, &display_name, &slug);
    let resolution = app.resolve_compat(&draft_spec);
    let accel_flag = resolution.plan.accelerator.qemu_flag().unwrap_or("tcg");
    let pill_label = compat_pill_summary(draft, resolution.readiness, accel_flag, t);

    let iso_facts = draft
        .iso_path
        .as_deref()
        .and_then(|p| app.cached_iso_facts(p));
    let show_assist_selector = app.saved_settings.advanced_mode
        || draft.guest_os == GuestOsProfile::Windows11
        || iso_facts.is_some_and(|f| matches!(f.detected_os, DetectedIsoOs::Windows11 { .. }))
        || resolution
            .plan
            .auxiliary_media
            .iter()
            .any(|m| matches!(m, AuxMediaPlan::Win11UnattendIso { .. }));

    let cmd_preview = app.preview_command(&draft_spec);
    let cmd_for_copy = cmd_preview.clone();
    let copied_notice = t.t("dashboard.cmd_copied_notice").to_string();
    let dest_path = draft_spec.disk_path.display().to_string();
    let qemu_missing = app.detected_qemu().is_none();

    let presets = [
        VmPreset::Windows,
        VmPreset::LinuxDesktop,
        VmPreset::LinuxServer,
        VmPreset::LightLab,
    ];

    let entity = cx.entity().clone();
    let e_cpu = entity.clone();
    let e_ram = entity.clone();

    let hover_bg = theme.surface_hover;
    let accent = theme.accent;
    let accent_hover = theme.accent_hover;
    let text_on_accent = theme.text_on_accent;

    page_shell()
        .flex_1()
        .min_h_0()
        .gap(Tokens::GAP_MD)
        // Header
        .child(div().flex_shrink_0().child(page_header(
            t.t("create_vm.title").to_string(),
            t.t("create_vm.subtitle").to_string(),
            theme,
        )))
        .when(qemu_missing, |el| {
            el.child(div().flex_shrink_0().child(banner(
                t.t("create_vm.no_qemu_warning").to_string(),
                Tone::Warning,
                "icons/alert-triangle.svg",
                theme,
            )))
        })
        .when_some(
            app.create_vm_notice
                .as_ref()
                .filter(|n| matches!(n.tone, Tone::Danger | Tone::Warning)),
            |el, notice| {
                el.child(div().flex_shrink_0().child(banner(
                    notice.message.clone(),
                    notice.tone,
                    "icons/alert-triangle.svg",
                    theme,
                )))
            },
        )
        // 62% / 38% Flexbox Split
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .gap(Tokens::GAP_LG)
                // Left column (62% width, scrollable)
                .child(
                    div()
                        .id("create-vm-left-scroll")
                        .w(relative(0.62))
                        .min_w_0()
                        .min_h_0()
                        .overflow_y_scroll()
                        .pr(px(4.0))
                        .pb(px(16.0))
                        .flex()
                        .flex_col()
                        .gap(Tokens::GAP_MD)
                        // 4 compact preset cards
                        .child(div().w_full().flex().gap(Tokens::GAP_SM).children(
                            presets.into_iter().map(|preset| {
                                let (ico, title, sub) = preset_meta(preset, t);
                                let selected = draft.active_preset == Some(preset);
                                div()
                                    .id(SharedString::from(format!("create-preset-{preset:?}")))
                                    .flex_1()
                                    .min_w_0()
                                    .p(px(11.0))
                                    .rounded(Tokens::RADIUS_MD)
                                    .bg(if selected {
                                        theme.accent_subtle
                                    } else {
                                        theme.sidebar_bg
                                    })
                                    .border_1()
                                    .border_color(if selected {
                                        theme.accent_border
                                    } else {
                                        theme.border
                                    })
                                    .cursor_pointer()
                                    .when(!selected, |d| d.hover(move |s| s.bg(hover_bg)))
                                    .flex()
                                    .flex_col()
                                    .gap(Tokens::GAP_XS)
                                    .child(icon(
                                        ico,
                                        px(15.0),
                                        if selected {
                                            theme.accent
                                        } else {
                                            theme.text_secondary
                                        },
                                    ))
                                    .child(
                                        div()
                                            .text_size(Tokens::TEXT_SM)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(if selected {
                                                theme.accent
                                            } else {
                                                theme.text_primary
                                            })
                                            .min_w_0()
                                            .truncate()
                                            .child(title),
                                    )
                                    .child(
                                        div()
                                            .text_size(Tokens::TEXT_XS)
                                            .text_color(theme.text_muted)
                                            .min_w_0()
                                            .truncate()
                                            .child(sub),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.apply_vm_preset(preset, cx);
                                    }))
                            }),
                        ))
                        // Unified 6-row SettingsList
                        .child(
                            settings_list(theme)
                                // Row 1: Name
                                .child(settings_row(
                                    t.t("ui.create_name_title").to_string(),
                                    String::new(),
                                    div().w(px(220.0)).child(app.vm_name_input.clone()),
                                    false,
                                    theme,
                                ))
                                // Row 2: ISO image
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .flex_col()
                                        .child(settings_row(
                                            t.t("ui.create_iso_title").to_string(),
                                            iso_filename.clone().unwrap_or_else(|| {
                                                t.t("ui.create_iso_none").to_string()
                                            }),
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(Tokens::GAP_SM)
                                                .when(iso_filename.is_some(), |row| {
                                                    row.child(compact_button(
                                                        "create-clear-iso",
                                                        t.t("ui.storage_iso_eject").to_string(),
                                                        None,
                                                        ButtonVariant::Ghost,
                                                        theme,
                                                        on_app(cx, |this, cx| {
                                                            this.update_vm_draft(
                                                                |d| d.iso_path = None,
                                                                cx,
                                                            );
                                                        }),
                                                    ))
                                                })
                                                .child(compact_button(
                                                    "create-pick-iso",
                                                    if iso_filename.is_some() {
                                                        t.t("ui.storage_iso_change").to_string()
                                                    } else {
                                                        t.t("ui.storage_iso_select").to_string()
                                                    },
                                                    Some("icons/disc.svg"),
                                                    ButtonVariant::Secondary,
                                                    theme,
                                                    on_app(cx, |this, cx| {
                                                        this.toggle_create_iso_picker(cx);
                                                    }),
                                                )),
                                            false,
                                            theme,
                                        ))
                                        .when(app.create_iso_picker_open, |el| {
                                            el.child(render_iso_picker_drawer(
                                                "create-iso-picker",
                                                app,
                                                draft.iso_path.as_deref(),
                                                IsoPickerTarget::CreateVm,
                                                theme,
                                                cx,
                                            ))
                                        }),
                                )
                                // Row 3: CPU cores tactile slider
                                .child(settings_row_vertical(
                                    t.t("ui.create_cpu_title").to_string(),
                                    String::new(),
                                    None,
                                    tactile_slider(
                                        "create-cpu-slider",
                                        String::new(),
                                        app.create_cpu_input.clone(),
                                        &cpu_stops,
                                        u32::from(draft.cpu_cores),
                                        "",
                                        theme,
                                        move |val, _, cx| {
                                            e_cpu.update(cx, |this, cx| {
                                                this.set_vm_draft_cpu(val as u16, cx);
                                            });
                                        },
                                    ),
                                    false,
                                    theme,
                                ))
                                // Row 4: RAM tactile slider
                                .child(settings_row_vertical(
                                    t.t("ui.create_ram_title").to_string(),
                                    String::new(),
                                    None,
                                    tactile_slider(
                                        "create-ram-slider",
                                        String::new(),
                                        app.create_ram_input.clone(),
                                        &ram_stops,
                                        ram_gib,
                                        " GB",
                                        theme,
                                        move |val, _, cx| {
                                            e_ram.update(cx, |this, cx| {
                                                this.set_vm_draft_ram_gib(val, cx);
                                            });
                                        },
                                    ),
                                    false,
                                    theme,
                                ))
                                // Row 5: Virtual Disk
                                .child(settings_row(
                                    t.t("ui.create_disk_title").to_string(),
                                    t.t("ui.create_disk_desc").to_string(),
                                    div().w(px(108.0)).child(app.create_disk_input.clone()),
                                    false,
                                    theme,
                                ))
                                // Row 6: Collapsed Advanced Options disclosure
                                .child(disclosure_row(
                                    "create-adv-disclosure",
                                    t.t("ui.create_adv_title").to_string(),
                                    t.t("ui.create_adv_sub").to_string(),
                                    app.show_create_advanced,
                                    true,
                                    theme,
                                    on_app(cx, |this, cx| this.toggle_create_advanced(cx)),
                                    render_create_advanced_body(
                                        app,
                                        &resolution,
                                        show_assist_selector,
                                        theme,
                                        cx,
                                    ),
                                )),
                        ),
                )
                // Right column (38% width, fixed SummaryCard)
                .child(
                    div().flex_1().min_w_0().flex().flex_col().child(
                        div()
                            .w_full()
                            .p(px(16.0))
                            .rounded(Tokens::RADIUS_LG)
                            .bg(theme.sidebar_bg)
                            .border_1()
                            .border_color(theme.border)
                            .flex()
                            .flex_col()
                            .gap(Tokens::GAP_MD)
                            // Summary Header + Compat Pill
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(Tokens::GAP_SM)
                                    .child(
                                        div()
                                            .text_size(Tokens::TEXT_MD)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child(t.t("ui.create_summary_title").to_string()),
                                    )
                                    .child(compat_pill_static(
                                        pill_label,
                                        resolution.readiness,
                                        theme,
                                    )),
                            )
                            // 4 kv rows
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(inspector_row(
                                        t.t("ui.create_kv_system").to_string(),
                                        format!(
                                            "{} · {}",
                                            match draft.guest_os {
                                                GuestOsProfile::Windows11 => "Windows 11",
                                                GuestOsProfile::Windows10 => "Windows 10",
                                                GuestOsProfile::LinuxModern => "Linux",
                                                GuestOsProfile::LinuxLegacy => "Linux Legacy",
                                                GuestOsProfile::Bsd => "BSD",
                                                GuestOsProfile::Generic =>
                                                    t.t("create_vm.custom_profile"),
                                            },
                                            draft.architecture.label()
                                        ),
                                        None,
                                        theme,
                                    ))
                                    .child(inspector_row(
                                        t.t("ui.create_kv_resources").to_string(),
                                        format!(
                                            "{} vCPU · {} GB RAM · {}",
                                            draft.cpu_cores,
                                            ram_gib,
                                            accel_flag.to_uppercase()
                                        ),
                                        None,
                                        theme,
                                    ))
                                    .child(inspector_row(
                                        t.t("ui.create_kv_disk").to_string(),
                                        format!(
                                            "{} GB {}",
                                            draft.disk_size_gib,
                                            draft.disk_format.as_str()
                                        ),
                                        None,
                                        theme,
                                    ))
                                    .child(inspector_row(
                                        t.t("ui.create_kv_net_display").to_string(),
                                        format!(
                                            "{} · {}",
                                            match draft.network.mode {
                                                NetworkMode::UserNat => t.t("ui.net_mode_nat"),
                                                NetworkMode::Isolated =>
                                                    t.t("ui.net_mode_isolated"),
                                            },
                                            if draft.auto_guest_resolution {
                                                t.t("settings.guest_res_auto_short").to_string()
                                            } else {
                                                draft.guest_resolution.label()
                                            }
                                        ),
                                        None,
                                        theme,
                                    )),
                            )
                            // Advanced mode only: collapsed-by-default Planned command disclosure
                            .when(app.saved_settings.advanced_mode, |card| {
                                let cmd_open = app.show_create_cmd_preview;
                                let chevron = if cmd_open {
                                    "icons/chevron-down.svg"
                                } else {
                                    "icons/chevron-right.svg"
                                };
                                card.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(Tokens::GAP_SM)
                                        .pt(px(4.0))
                                        .border_t_1()
                                        .border_color(theme.border_subtle)
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap(Tokens::GAP_SM)
                                                .child(
                                                    div()
                                                        .id("create-toggle-cmd-preview")
                                                        .flex_1()
                                                        .min_w_0()
                                                        .px(px(4.0))
                                                        .py(px(4.0))
                                                        .rounded(Tokens::RADIUS_SM)
                                                        .flex()
                                                        .items_center()
                                                        .gap(Tokens::GAP_SM)
                                                        .cursor_pointer()
                                                        .hover(move |s| s.bg(hover_bg))
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.toggle_create_cmd_preview(cx);
                                                        }))
                                                        .child(icon(
                                                            chevron,
                                                            px(12.0),
                                                            theme.text_muted,
                                                        ))
                                                        .child(
                                                            div()
                                                                .text_size(Tokens::TEXT_XS)
                                                                .font_weight(FontWeight::MEDIUM)
                                                                .text_color(theme.text_secondary)
                                                                .truncate()
                                                                .child(
                                                                    t.t("ui.create_cmd_preview")
                                                                        .to_string(),
                                                                ),
                                                        ),
                                                )
                                                .child(compact_button(
                                                    "create-copy-cmd",
                                                    t.t("ui.adv_copy").to_string(),
                                                    Some("icons/copy.svg"),
                                                    ButtonVariant::Ghost,
                                                    theme,
                                                    on_app(cx, move |this, cx| {
                                                        this.copy_to_clipboard(
                                                            cmd_for_copy.clone(),
                                                            copied_notice.clone(),
                                                            false,
                                                            cx,
                                                        );
                                                    }),
                                                )),
                                        )
                                        .when(cmd_open, |box_el| {
                                            box_el
                                                .child(
                                                    div()
                                                        .id("create-cmd-preview-scroll")
                                                        .p(px(10.0))
                                                        .rounded(Tokens::RADIUS_SM)
                                                        .bg(theme.terminal_bg)
                                                        .border_1()
                                                        .border_color(theme.border_subtle)
                                                        .text_size(Tokens::TEXT_XS)
                                                        .text_color(theme.terminal_fg)
                                                        .max_h(px(120.0))
                                                        .overflow_y_scroll()
                                                        .child(cmd_preview),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(Tokens::TEXT_XS)
                                                        .text_color(theme.text_muted)
                                                        .min_w_0()
                                                        .truncate()
                                                        .child(dest_path),
                                                )
                                        }),
                                )
                            })
                            // Full-width Primary CTA (36px)
                            .child(
                                div()
                                    .id("create-vm-submit")
                                    .w_full()
                                    .h(px(36.0))
                                    .rounded(Tokens::RADIUS_MD)
                                    .bg(accent)
                                    .text_color(text_on_accent)
                                    .text_size(Tokens::TEXT_SM)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .gap(Tokens::GAP_SM)
                                    .when(app.create_vm_busy, |el| el.opacity(0.6))
                                    .when(!app.create_vm_busy, |el| {
                                        el.cursor_pointer().hover(move |s| s.bg(accent_hover))
                                    })
                                    .child(icon("icons/plus.svg", px(14.0), text_on_accent))
                                    .child(if app.create_vm_busy {
                                        t.t("create_vm.creating_button").to_string()
                                    } else {
                                        t.t("ui.create_cta").to_string()
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if !this.create_vm_busy {
                                            this.create_virtual_machine(cx);
                                        }
                                    })),
                            ),
                    ),
                ),
        )
}

fn render_create_advanced_body(
    app: &RustQApp,
    resolution: &CompatResolution,
    show_assist_selector: bool,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let draft = &app.vm_draft;
    let entity = cx.entity().clone();
    let accel_open = app.create_accel_dropdown_open;
    let res_open = app.create_res_dropdown_open;
    let qemu_facts = app.qemu_facts_for(draft.architecture);
    let sec_caps = compat_ui::hardware_security_capabilities(
        &qemu_facts,
        draft.architecture,
        resolution.plan.accelerator,
        draft.guest_os,
        draft.security.win11_assist,
        t,
    );
    let secboot_disabled = draft.firmware != FirmwareMode::Uefi || !sec_caps.secure_boot_available;
    let tpm_disabled = !sec_caps.tpm_available;

    div()
        .flex()
        .flex_col()
        .gap(Tokens::GAP_MD)
        // Architecture & Disk Format
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(Tokens::GAP_MD)
                .child(
                    div()
                        .text_size(Tokens::TEXT_SM)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(t.t("create_vm.arch_label").to_string()),
                )
                .child(
                    seg_inline(theme).children(
                        [Architecture::X86_64, Architecture::Aarch64]
                            .into_iter()
                            .map(|arch| {
                                let ent = entity.clone();
                                seg_inline_option(
                                    SharedString::from(format!("create-arch-{arch:?}")),
                                    arch.label().to_string(),
                                    draft.architecture == arch,
                                    theme,
                                    move |_, cx| {
                                        ent.update(cx, |this, cx| {
                                            this.update_vm_draft(|d| d.architecture = arch, cx);
                                        });
                                    },
                                )
                            }),
                    ),
                ),
        )
        // Firmware
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(Tokens::GAP_MD)
                .child(
                    div()
                        .text_size(Tokens::TEXT_SM)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(t.t("create_vm.field_firmware").to_string()),
                )
                .child(
                    seg_inline(theme)
                        .child(seg_inline_option(
                            "create-fw-uefi",
                            "UEFI",
                            draft.firmware == FirmwareMode::Uefi,
                            theme,
                            on_app(cx, |this, cx| {
                                this.update_vm_draft(|d| d.firmware = FirmwareMode::Uefi, cx);
                            }),
                        ))
                        .child(seg_inline_option(
                            "create-fw-bios",
                            "BIOS",
                            draft.firmware == FirmwareMode::Bios,
                            theme,
                            on_app(cx, |this, cx| {
                                this.update_vm_draft(
                                    |d| {
                                        d.firmware = FirmwareMode::Bios;
                                        d.security.secure_boot = false;
                                    },
                                    cx,
                                );
                            }),
                        )),
                ),
        )
        // SecureBoot switch
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(Tokens::GAP_MD)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(Tokens::GAP_2XS)
                        .min_w_0()
                        .child(
                            div()
                                .text_size(Tokens::TEXT_SM)
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if secboot_disabled {
                                    theme.text_secondary
                                } else {
                                    theme.text_primary
                                })
                                .child("Secure Boot"),
                        )
                        .when_some(sec_caps.secure_boot_reason, |col, reason| {
                            col.child(
                                div()
                                    .text_size(Tokens::TEXT_XS)
                                    .text_color(theme.text_muted)
                                    .child(reason),
                            )
                        }),
                )
                .child(tactile_switch(
                    "create-sw-secureboot",
                    draft.security.secure_boot && !secboot_disabled,
                    secboot_disabled,
                    theme,
                    on_app(cx, |this, cx| {
                        this.update_vm_draft(
                            |d| d.security.secure_boot = !d.security.secure_boot,
                            cx,
                        );
                    }),
                )),
        )
        // TPM 2.0 switch
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(Tokens::GAP_MD)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(Tokens::GAP_2XS)
                        .min_w_0()
                        .child(
                            div()
                                .text_size(Tokens::TEXT_SM)
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if tpm_disabled {
                                    theme.text_secondary
                                } else {
                                    theme.text_primary
                                })
                                .child("TPM 2.0"),
                        )
                        .when_some(sec_caps.tpm_reason, |col, reason| {
                            col.child(
                                div()
                                    .text_size(Tokens::TEXT_XS)
                                    .text_color(theme.text_muted)
                                    .child(reason),
                            )
                        }),
                )
                .child(tactile_switch(
                    "create-sw-tpm",
                    draft.security.tpm_enabled && !tpm_disabled,
                    tpm_disabled,
                    theme,
                    on_app(cx, |this, cx| {
                        this.update_vm_draft(
                            |d| {
                                d.security.tpm_enabled = !d.security.tpm_enabled;
                                if d.security.tpm_enabled {
                                    d.security.tpm_model = TpmModel::Crb;
                                }
                            },
                            cx,
                        );
                    }),
                )),
        )
        // Disk Format
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(Tokens::GAP_MD)
                .child(
                    div()
                        .text_size(Tokens::TEXT_SM)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(t.t("settings.disk_format_label").to_string()),
                )
                .child(
                    seg_inline(theme).children(DiskFormat::ALL.into_iter().map(|fmt| {
                        let ent = entity.clone();
                        seg_inline_option(
                            SharedString::from(format!("create-fmt-{}", fmt.as_str())),
                            fmt.as_str().to_string(),
                            draft.disk_format == fmt,
                            theme,
                            move |_, cx| {
                                ent.update(cx, |this, cx| {
                                    this.update_vm_draft(|d| d.disk_format = fmt, cx);
                                });
                            },
                        )
                    })),
                ),
        )
        // Accelerator dropdown
        .child(
            div()
                .flex()
                .flex_col()
                .gap(Tokens::GAP_SM)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(Tokens::GAP_MD)
                        .child(
                            div()
                                .text_size(Tokens::TEXT_SM)
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .child(t.t("settings.accel_label").to_string()),
                        )
                        .child(dropdown_trigger(
                            "create-accel-dd",
                            accel_display(draft.accelerator, t),
                            accel_open,
                            false,
                            theme,
                            on_app(cx, |this, cx| this.toggle_create_accel_dropdown(cx)),
                        )),
                )
                .when(accel_open, |d| {
                    d.child(
                        div()
                            .p(px(6.0))
                            .rounded(Tokens::RADIUS_SM)
                            .bg(theme.sidebar_bg)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .flex_col()
                            .gap(Tokens::GAP_2XS)
                            .children(AcceleratorKind::ALL.into_iter().map(|accel| {
                                let ent = entity.clone();
                                dropdown_option(
                                    SharedString::from(format!("create-accel-{accel:?}")),
                                    accel_display(accel, t),
                                    "",
                                    draft.accelerator == accel,
                                    theme,
                                    move |_, cx| {
                                        ent.update(cx, |this, cx| {
                                            this.update_vm_draft(|d| d.accelerator = accel, cx);
                                            if this.create_accel_dropdown_open {
                                                this.toggle_create_accel_dropdown(cx);
                                            }
                                        });
                                    },
                                )
                            })),
                    )
                }),
        )
        // Resolution dropdown
        .child(
            div()
                .flex()
                .flex_col()
                .gap(Tokens::GAP_SM)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(Tokens::GAP_MD)
                        .child(
                            div()
                                .text_size(Tokens::TEXT_SM)
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .child(t.t("settings.guest_res_label").to_string()),
                        )
                        .child(dropdown_trigger(
                            "create-res-dd",
                            if draft.auto_guest_resolution {
                                t.t("settings.guest_res_auto_short").to_string()
                            } else {
                                draft.guest_resolution.label()
                            },
                            res_open,
                            false,
                            theme,
                            on_app(cx, |this, cx| this.toggle_create_res_dropdown(cx)),
                        )),
                )
                .when(res_open, |d| {
                    d.child(
                        div()
                            .p(px(6.0))
                            .rounded(Tokens::RADIUS_SM)
                            .bg(theme.sidebar_bg)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .flex_col()
                            .gap(Tokens::GAP_2XS)
                            .child({
                                let ent_auto = entity.clone();
                                dropdown_option(
                                    "create-res-auto",
                                    t.t("settings.guest_res_auto").to_string(),
                                    "",
                                    draft.auto_guest_resolution,
                                    theme,
                                    move |_, cx| {
                                        ent_auto.update(cx, |this, cx| {
                                            this.update_vm_draft(
                                                |d| d.auto_guest_resolution = true,
                                                cx,
                                            );
                                            if this.create_res_dropdown_open {
                                                this.toggle_create_res_dropdown(cx);
                                            }
                                        });
                                    },
                                )
                            })
                            .children(GUEST_RESOLUTION_PRESETS.into_iter().map(|res| {
                                let ent = entity.clone();
                                dropdown_option(
                                    SharedString::from(format!(
                                        "create-res-{}x{}",
                                        res.width, res.height
                                    )),
                                    res.label(),
                                    "",
                                    !draft.auto_guest_resolution && draft.guest_resolution == res,
                                    theme,
                                    move |_, cx| {
                                        ent.update(cx, |this, cx| {
                                            this.update_vm_draft(
                                                |d| {
                                                    d.auto_guest_resolution = false;
                                                    d.guest_resolution = res;
                                                },
                                                cx,
                                            );
                                            if this.create_res_dropdown_open {
                                                this.toggle_create_res_dropdown(cx);
                                            }
                                        });
                                    },
                                )
                            })),
                    )
                }),
        )
        // Windows 11 assist media policy (conditional)
        .when(show_assist_selector, |col| {
            col.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(Tokens::GAP_MD)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(Tokens::GAP_SM)
                            .child(
                                div()
                                    .text_size(Tokens::TEXT_SM)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.text_primary)
                                    .child(t.t("compat.assist_media_label").to_string()),
                            )
                            .child(tag("Win 11", TagTone::Neutral, theme)),
                    )
                    .child(
                        seg_inline(theme).children(
                            [
                                (AssistMediaPolicy::Auto, "Auto"),
                                (AssistMediaPolicy::ForceEnable, "On"),
                                (AssistMediaPolicy::Disable, "Off"),
                            ]
                            .into_iter()
                            .map(|(policy, lbl)| {
                                let ent = entity.clone();
                                seg_inline_option(
                                    SharedString::from(format!("create-assist-{policy:?}")),
                                    lbl,
                                    draft.security.win11_assist == policy,
                                    theme,
                                    move |_, cx| {
                                        ent.update(cx, |this, cx| {
                                            this.update_vm_draft(
                                                |d| d.security.win11_assist = policy,
                                                cx,
                                            );
                                        });
                                    },
                                )
                            }),
                        ),
                    ),
            )
        })
}
