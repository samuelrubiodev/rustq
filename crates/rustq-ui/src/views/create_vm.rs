use gpui::{Context, IntoElement, SharedString, div, prelude::*, px};
use rustq_compat::{AuxMediaPlan, DetectedIsoOs};
use rustq_core::{
    AcceleratorKind, Architecture, AssistMediaPolicy, DiskFormat, FirmwareMode, GuestOsProfile,
    QemuTuningConfig, Resolution, TpmModel, VmPreset, VmSpec,
};

use crate::app::{RustQApp, slugify_preview};
use crate::compat_ui::{render_os_summary_row, render_preflight_banner, tpm_probe_badge};
use crate::components::{
    Tone, banner, command_preview_row, icon, inspector_row, numeric_stepper, on_app,
    segmented_option, step_slider,
};
use crate::theme::{ThemePalette, Tokens};

const DISK_SIZES_GIB: &[u32] = &[20, 40, 64, 128, 256];

fn arch_label(arch: Architecture) -> &'static str {
    match arch {
        Architecture::X86_64 => "x86_64",
        Architecture::Aarch64 => "aarch64",
    }
}

fn section_step_header(
    number: &'static str,
    title: SharedString,
    theme: &ThemePalette,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .text_xs()
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(theme.accent)
                .child(number),
        )
        .child(
            div()
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(title),
        )
}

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
        extra_disks: Vec::new(),
        firmware: draft.firmware,
        boot_order: draft.boot_order,
        network: draft.network.clone(),
        qemu_tuning: QemuTuningConfig::default(),
        security: draft.security,
        guest_os: draft.guest_os,
    }
}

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
        vm_name_raw.clone()
    };
    let slug = slugify_preview(&display_name);
    let ram_gib = (draft.memory_mib / 1024).max(1);
    let host_cpus = app.capabilities.logical_cpus;
    let host_ram_gib = app.capabilities.total_memory_gib();
    let cpu_stops = app.capabilities.cpu_presets();
    let ram_stops = app.capabilities.ram_presets_gib();

    let accel_text = match draft.accelerator {
        AcceleratorKind::Auto => {
            let resolved = draft
                .accelerator
                .resolve(&app.capabilities.available_accelerators);
            format!(
                "{} ({})",
                resolved.qemu_flag().unwrap_or("tcg").to_uppercase(),
                t.t("create_vm.auto_suffix")
            )
        }
        other => other.qemu_flag().unwrap_or("tcg").to_uppercase(),
    };

    let iso_filename = draft
        .iso_path
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(str::to_string);

    let draft_spec = build_draft_spec(app, &display_name, &slug);
    let advanced_mode = app.saved_settings.advanced_mode;
    let qemu_facts = app.qemu_facts_for(draft.architecture);
    let iso_facts = draft
        .iso_path
        .as_deref()
        .and_then(|p| app.cached_iso_facts(p));
    let resolution = app.resolve_compat(&draft_spec);
    let is_probing = app.is_probing_qemu(draft.architecture);
    let preview_provisional = app.is_preview_provisional(draft.architecture);
    let show_assist_selector = advanced_mode
        || draft.guest_os == GuestOsProfile::Windows11
        || iso_facts.is_some_and(|f| matches!(f.detected_os, DetectedIsoOs::Windows11 { .. }))
        || resolution
            .plan
            .auxiliary_media
            .iter()
            .any(|m| matches!(m, AuxMediaPlan::Win11UnattendIso { .. }));
    let (tpm_badge_text, tpm_badge_tone) = tpm_probe_badge(&qemu_facts, t);
    let tpm_badge_fg = match tpm_badge_tone {
        Tone::Success => theme.success,
        Tone::Warning => theme.warning,
        _ => theme.text_secondary,
    };
    let cmd_preview = app.preview_command(&draft_spec);
    let cmd_for_copy = cmd_preview.clone();
    let copied_notice = t.t("dashboard.cmd_copied_notice").to_string();

    let accent = theme.accent;
    let accent_hover = theme.accent_hover;
    let text_on_accent = theme.text_on_accent;
    let hover_bg = theme.surface_hover;
    let hover_fg = theme.text_primary;

    div()
        .w_full()
        .px(px(40.0))
        .py(px(30.0))
        .child(
            div()
                .max_w(px(1080.0))
                .w_full()
                .mx_auto()
                .flex()
                .flex_col()
                .gap(px(24.0))
                .child(
                    // Header: "Nueva máquina" + concise subtitle matching 2.jpg
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .child(
                            div()
                                .text_2xl()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme.text_primary)
                                .child(t.t("create_vm.title").to_string()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(t.t("create_vm.subtitle").to_string()),
                        ),
                )
                .when_some(app.create_vm_notice.clone(), |el, notice| {
                    el.child(banner(
                        notice.message,
                        notice.tone,
                        "icons/alert-triangle.svg",
                        theme,
                    ))
                })
                .when(app.detected_qemu().is_none(), |el| {
                    el.child(banner(
                        t.t("create_vm.no_qemu_warning").to_string(),
                        Tone::Warning,
                        "icons/alert-triangle.svg",
                        theme,
                    ))
                })
                .child(
                    // Two-column main body matching 2.jpg
                    div()
                        .flex()
                        .items_start()
                        .gap(px(36.0))
                        .child(
                            // Left Column: Quick presets + 3 numbered steps
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(26.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_muted)
                                                .child(t.t("create_vm.presets_label").to_string()),
                                        )
                                        .child(
                                            div().flex().flex_wrap().gap(px(6.0)).children(
                                                [
                                                    (VmPreset::LinuxDesktop, "create_vm.preset_linux_desktop"),
                                                    (VmPreset::LinuxServer, "create_vm.preset_linux_server"),
                                                    (VmPreset::Windows, "create_vm.preset_windows"),
                                                    (VmPreset::LightLab, "create_vm.preset_light_lab"),
                                                ]
                                                .into_iter()
                                                .map(|(preset, key)| {
                                                    segmented_option(
                                                        SharedString::from(format!("create-preset-{key}")),
                                                        t.t(key).to_string(),
                                                        draft.active_preset == Some(preset),
                                                        theme,
                                                        on_app(cx, move |this, cx| {
                                                            this.apply_vm_preset(preset, cx);
                                                        }),
                                                    )
                                                }),
                                            ),
                                        ),
                                )
                                .child(
                                    // Step 1: Sistema
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(12.0))
                                        .child(section_step_header(
                                            "1",
                                            t.t("create_vm.step_system").to_string().into(),
                                            theme,
                                        ))
                                        .child(app.vm_name_input.clone())
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(12.0))
                                                .when(advanced_mode, |el| {
                                                    el.child(
                                                    // Architecture segmented toggle
                                                    div()
                                                        .p(px(3.0))
                                                        .rounded(Tokens::RADIUS_MD)
                                                        .bg(theme.control_bg)
                                                        .border_1()
                                                        .border_color(theme.border)
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(3.0))
                                                        .flex_shrink_0()
                                                        .child(segmented_option(
                                                            "create-arch-x86_64",
                                                            "x86_64",
                                                            draft.architecture
                                                                == Architecture::X86_64,
                                                            theme,
                                                            on_app(cx, |this, cx| {
                                                                this.update_vm_draft(
                                                                    |d| {
                                                                        d.architecture =
                                                                            Architecture::X86_64
                                                                    },
                                                                    cx,
                                                                );
                                                            }),
                                                        ))
                                                        .child(segmented_option(
                                                            "create-arch-aarch64",
                                                            "aarch64",
                                                            draft.architecture
                                                                == Architecture::Aarch64,
                                                            theme,
                                                            on_app(cx, |this, cx| {
                                                                this.update_vm_draft(
                                                                    |d| {
                                                                        d.architecture =
                                                                            Architecture::Aarch64
                                                                    },
                                                                    cx,
                                                                );
                                                            }),
                                                        )),
                                                    )
                                                })
                                                .child(
                                                    // ISO bar matching 2.jpg
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .h(px(38.0))
                                                        .px(px(12.0))
                                                        .rounded(Tokens::RADIUS_MD)
                                                        .bg(theme.control_bg)
                                                        .border_1()
                                                        .border_color(theme.border)
                                                        .flex()
                                                        .items_center()
                                                        .justify_between()
                                                        .gap(px(10.0))
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(8.0))
                                                                .min_w_0()
                                                                .overflow_hidden()
                                                                .child(icon(
                                                                    "icons/disc.svg",
                                                                    px(14.0),
                                                                    theme.text_muted,
                                                                ))
                                                                .child(
                                                                    div()
                                                                        .text_xs()
                                                                        .text_color(
                                                                            if iso_filename
                                                                                .is_some()
                                                                            {
                                                                                theme.text_primary
                                                                            } else {
                                                                                theme.text_muted
                                                                            },
                                                                        )
                                                                        .min_w_0()
                                                                        .overflow_hidden()
                                                                        .child(
                                                                            iso_filename
                                                                                .clone()
                                                                                .unwrap_or_else(
                                                                                    || {
                                                                                        t.t("create_vm.iso_none")
                                                                                            .to_string()
                                                                                    },
                                                                                ),
                                                                        ),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(8.0))
                                                                .flex_shrink_0()
                                                                .when(
                                                                    iso_filename.is_some(),
                                                                    |el| {
                                                                        el.child(
                                                                            div()
                                                                                .id("create-iso-clear")
                                                                                .text_xs()
                                                                                .text_color(
                                                                                    theme
                                                                                        .text_muted,
                                                                                )
                                                                                .cursor_pointer()
                                                                                .hover(move |s| {
                                                                                    s.text_color(
                                                                                        hover_fg,
                                                                                    )
                                                                                })
                                                                                .child("×")
                                                                                .on_click(
                                                                                    cx.listener(|this, _, _, cx| {
                                                                                            this.update_vm_draft(
                                                                                                |d| d.iso_path = None,
                                                                                                cx,
                                                                                            );
                                                                                        },
                                                                                    ),
                                                                                ),
                                                                        )
                                                                    },
                                                                )
                                                                .child(
                                                                    div()
                                                                        .id("create-iso-pick")
                                                                        .text_xs()
                                                                        .text_color(
                                                                            theme.text_secondary,
                                                                        )
                                                                        .underline()
                                                                        .cursor_pointer()
                                                                        .hover(move |s| {
                                                                            s.text_color(hover_fg)
                                                                        })
                                                                        .child(
                                                                            if iso_filename
                                                                                .is_some()
                                                                            {
                                                                                t.t("create_vm.iso_change")
                                                                                    .to_string()
                                                                            } else {
                                                                                t.t("create_vm.iso_select")
                                                                                    .to_string()
                                                                            },
                                                                        )
                                                                        .on_click(cx.listener(
                                                                            |this, _, _, cx| {
                                                                                this.pick_iso_file(
                                                                                    cx,
                                                                                );
                                                                            },
                                                                        )),
                                                                ),
                                                        ),
                                                ),
                                        ),
                                )
                                .child(
                                    // Step 2: Recursos (interactive orange sliders)
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(18.0))
                                        .child(section_step_header(
                                            "2",
                                            t.t("create_vm.step_resources").to_string().into(),
                                            theme,
                                        ))
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap(px(10.0))
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .justify_between()
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(theme.text_secondary)
                                                                .child(
                                                                    t.t("create_vm.cpu_label")
                                                                        .to_string(),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(8.0))
                                                                .text_xs()
                                                                .child(numeric_stepper(
                                                                    "create-cpu-step",
                                                                    app.create_cpu_input.clone(),
                                                                    px(92.0),
                                                                    theme,
                                                                    on_app(cx, |this, cx| {
                                                                        let next = this
                                                                            .vm_draft
                                                                            .cpu_cores
                                                                            .saturating_sub(1);
                                                                        this.set_vm_draft_cpu(
                                                                            next, cx,
                                                                        );
                                                                    }),
                                                                    on_app(cx, |this, cx| {
                                                                        let next = this
                                                                            .vm_draft
                                                                            .cpu_cores
                                                                            .saturating_add(1);
                                                                        this.set_vm_draft_cpu(
                                                                            next, cx,
                                                                        );
                                                                    }),
                                                                ))
                                                                .child(
                                                                    div()
                                                                        .text_color(
                                                                            theme.text_muted,
                                                                        )
                                                                        .child(format!(
                                                                            "{} {host_cpus} {}",
                                                                            t.t("create_vm.of_host"),
                                                                            t.t("create_vm.on_host")
                                                                        )),
                                                                ),
                                                        ),
                                                )
                                                .child(step_slider(
                                                    "create-cpu",
                                                    &cpu_stops,
                                                    u32::from(draft.cpu_cores),
                                                    theme,
                                                    {
                                                        let entity = cx.entity().clone();
                                                        move |val, _, cx| {
                                                            entity.update(cx, |this, cx| {
                                                                this.set_vm_draft_cpu(
                                                                    val as u16, cx,
                                                                );
                                                            });
                                                        }
                                                    },
                                                )),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap(px(10.0))
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .justify_between()
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(theme.text_secondary)
                                                                .child(
                                                                    t.t("create_vm.ram_label")
                                                                        .to_string(),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(8.0))
                                                                .text_xs()
                                                                .child(numeric_stepper(
                                                                    "create-ram-step",
                                                                    app.create_ram_input.clone(),
                                                                    px(92.0),
                                                                    theme,
                                                                    on_app(cx, |this, cx| {
                                                                        let cur = (this
                                                                            .vm_draft
                                                                            .memory_mib
                                                                            / 1024)
                                                                            .max(1);
                                                                        this.set_vm_draft_ram_gib(
                                                                            cur.saturating_sub(1),
                                                                            cx,
                                                                        );
                                                                    }),
                                                                    on_app(cx, |this, cx| {
                                                                        let cur = (this
                                                                            .vm_draft
                                                                            .memory_mib
                                                                            / 1024)
                                                                            .max(1);
                                                                        this.set_vm_draft_ram_gib(
                                                                            cur.saturating_add(1),
                                                                            cx,
                                                                        );
                                                                    }),
                                                                ))
                                                                .when_some(
                                                                    host_ram_gib,
                                                                    |row, total_gib| {
                                                                        row.child(
                                                                            div()
                                                                                .text_color(
                                                                                    theme
                                                                                        .text_muted,
                                                                                )
                                                                                .child(format!(
                                                                                    "{} {total_gib} GiB {}",
                                                                                    t.t("create_vm.of_host"),
                                                                                    t.t("create_vm.on_host")
                                                                                )),
                                                                        )
                                                                    },
                                                                ),
                                                        ),
                                                )
                                                .child(step_slider(
                                                    "create-ram",
                                                    &ram_stops,
                                                    ram_gib,
                                                    theme,
                                                    {
                                                        let entity = cx.entity().clone();
                                                        move |val, _, cx| {
                                                            entity.update(cx, |this, cx| {
                                                                this.set_vm_draft_ram_gib(val, cx);
                                                            });
                                                        }
                                                    },
                                                )),
                                        ),
                                )
                                .child(
                                    // Step 3: Disco
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(12.0))
                                        .child(section_step_header(
                                            "3",
                                            t.t("create_vm.step_disk").to_string().into(),
                                            theme,
                                        ))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(12.0))
                                                .child(numeric_stepper(
                                                    "create-disk-step",
                                                    app.create_disk_input.clone(),
                                                    px(102.0),
                                                    theme,
                                                    on_app(cx, |this, cx| {
                                                        let next = this
                                                            .vm_draft
                                                            .disk_size_gib
                                                            .saturating_sub(1);
                                                        this.set_vm_draft_disk_gib(next, cx);
                                                    }),
                                                    on_app(cx, |this, cx| {
                                                        let next = this
                                                            .vm_draft
                                                            .disk_size_gib
                                                            .saturating_add(1);
                                                        this.set_vm_draft_disk_gib(next, cx);
                                                    }),
                                                ))
                                                .when(advanced_mode, |el| {
                                                    el.child(
                                                    // Format segmented toggle (qcow2 | raw)
                                                    div()
                                                        .p(px(3.0))
                                                        .rounded(Tokens::RADIUS_MD)
                                                        .bg(theme.control_bg)
                                                        .border_1()
                                                        .border_color(theme.border)
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(3.0))
                                                        .child(segmented_option(
                                                            "create-fmt-qcow2",
                                                            "qcow2",
                                                            draft.disk_format == DiskFormat::Qcow2,
                                                            theme,
                                                            on_app(cx, |this, cx| {
                                                                this.update_vm_draft(
                                                                    |d| {
                                                                        d.disk_format =
                                                                            DiskFormat::Qcow2
                                                                    },
                                                                    cx,
                                                                );
                                                            }),
                                                        ))
                                                        .child(segmented_option(
                                                            "create-fmt-raw",
                                                            "raw",
                                                            draft.disk_format == DiskFormat::Raw,
                                                            theme,
                                                            on_app(cx, |this, cx| {
                                                                this.update_vm_draft(
                                                                    |d| {
                                                                        d.disk_format =
                                                                            DiskFormat::Raw
                                                                    },
                                                                    cx,
                                                                );
                                                            }),
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_col()
                                                        .text_size(px(11.0))
                                                        .text_color(theme.text_muted)
                                                        .child(
                                                            t.t("create_vm.disk_hint_line1")
                                                                .to_string(),
                                                        )
                                                        .child(
                                                            t.t("create_vm.disk_hint_line2")
                                                                .to_string(),
                                                        ),
                                                    )
                                                })
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_wrap()
                                                .items_center()
                                                .gap(px(6.0))
                                                .children(DISK_SIZES_GIB.iter().copied().map(
                                                    |gib| {
                                                        segmented_option(
                                                            SharedString::from(format!(
                                                                "create-disk-preset-{gib}"
                                                            )),
                                                            format!("{gib} GiB"),
                                                            draft.disk_size_gib == gib,
                                                            theme,
                                                            on_app(cx, move |this, cx| {
                                                                this.set_vm_draft_disk_gib(gib, cx);
                                                            }),
                                                        )
                                                    },
                                                )),
                                        ),
                                )
                                .when(advanced_mode, |outer_adv| {
                                    outer_adv.child(
                                    // Collapsible advanced options matching 2.jpg
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(12.0))
                                        .child(
                                            div()
                                                .id("toggle-create-advanced")
                                                .flex()
                                                .items_center()
                                                .gap(px(6.0))
                                                .cursor_pointer()
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .hover(move |s| s.text_color(hover_fg))
                                                .child(if app.show_create_advanced {
                                                    "▾"
                                                } else {
                                                    "▸"
                                                })
                                                .child(
                                                    div()
                                                        .underline()
                                                        .child(
                                                            t.t("create_vm.advanced_toggle")
                                                                .to_string(),
                                                        ),
                                                )
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.toggle_create_advanced(cx);
                                                })),
                                        )
                                        .when(app.show_create_advanced, |el| {
                                            el.child(
                                                div()
                                                    .p(px(16.0))
                                                    .rounded(Tokens::RADIUS_MD)
                                                    .bg(theme.surface)
                                                    .border_1()
                                                    .border_color(theme.border)
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(14.0))
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_col()
                                                            .gap(px(6.0))
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .text_color(
                                                                        theme.text_secondary,
                                                                    )
                                                                    .child(
                                                                        t.t("create_vm.field_firmware")
                                                                            .to_string(),
                                                                    ),
                                                            )
                                                            .child(
                                                                div().flex().flex_wrap().gap(px(6.0)).children(
                                                                    FirmwareMode::ALL.into_iter().map(|fw| {
                                                                        segmented_option(
                                                                            SharedString::from(format!(
                                                                                "create-fw-{}",
                                                                                fw.label()
                                                                            )),
                                                                            fw.label().to_string(),
                                                                            draft.firmware == fw,
                                                                            theme,
                                                                            on_app(cx, move |this, cx| {
                                                                                this.update_vm_draft(
                                                                                    |d| {
                                                                                        d.firmware = fw;
                                                                                        if fw != FirmwareMode::Uefi {
                                                                                            d.security.secure_boot = false;
                                                                                        }
                                                                                    },
                                                                                    cx,
                                                                                );
                                                                            }),
                                                                        )
                                                                    }),
                                                                ),
                                                            ),
                                                    )
                                                    .child(
                                                        // Security toggles: Secure Boot & TPM 2.0
                                                        div()
                                                            .flex()
                                                            .flex_col()
                                                            .gap(px(8.0))
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .text_color(
                                                                        theme.text_secondary,
                                                                    )
                                                                    .child(
                                                                        t.t("dashboard.field_security")
                                                                            .to_string(),
                                                                    ),
                                                            )
                                                            .when(!advanced_mode, |el| {
                                                                el.child(
                                                                    div()
                                                                        .text_size(px(11.0))
                                                                        .text_color(theme.text_muted)
                                                                        .child(
                                                                            t.t("compat.simple_security_auto")
                                                                                .to_string(),
                                                                        ),
                                                                )
                                                            })
                                                            .when(advanced_mode, |el| {
                                                                el.child(
                                                                    div()
                                                                        .flex()
                                                                        .flex_wrap()
                                                                        .items_center()
                                                                        .gap(px(6.0))
                                                                        .child(segmented_option(
                                                                            "create-secboot-toggle",
                                                                            t.t("dashboard.secure_boot_label")
                                                                                .to_string(),
                                                                            draft.security.secure_boot,
                                                                            theme,
                                                                            on_app(cx, |this, cx| {
                                                                                this.update_vm_draft(
                                                                                    |d| {
                                                                                        d.security.secure_boot =
                                                                                            !d.security.secure_boot;
                                                                                        if d.security.secure_boot {
                                                                                            d.firmware = FirmwareMode::Uefi;
                                                                                        }
                                                                                    },
                                                                                    cx,
                                                                                );
                                                                            }),
                                                                        ))
                                                                        .child(segmented_option(
                                                                            "create-tpm-toggle",
                                                                            t.t("dashboard.tpm_label")
                                                                                .to_string(),
                                                                            draft.security.tpm_enabled,
                                                                            theme,
                                                                            on_app(cx, |this, cx| {
                                                                                this.update_vm_draft(
                                                                                    |d| {
                                                                                        d.security.tpm_enabled =
                                                                                            !d.security.tpm_enabled;
                                                                                    },
                                                                                    cx,
                                                                                );
                                                                            }),
                                                                        ))
                                                                        .child(
                                                                            div()
                                                                                .px(px(7.0))
                                                                                .py(px(2.0))
                                                                                .rounded(px(999.0))
                                                                                .bg(theme.control_bg)
                                                                                .border_1()
                                                                                .border_color(theme.border_subtle)
                                                                                .text_size(px(10.0))
                                                                                .text_color(tpm_badge_fg)
                                                                                .child(tpm_badge_text.clone()),
                                                                        ),
                                                                )
                                                                .when(draft.security.tpm_enabled, |el2| {
                                                                    el2.child(
                                                                        div()
                                                                            .flex()
                                                                            .flex_wrap()
                                                                            .items_center()
                                                                            .gap(px(6.0))
                                                                            .child(
                                                                                div()
                                                                                    .text_size(px(11.0))
                                                                                    .text_color(theme.text_muted)
                                                                                    .child(
                                                                                        t.t("dashboard.tpm_model_label")
                                                                                            .to_string(),
                                                                                    ),
                                                                            )
                                                                            .children(
                                                                                TpmModel::ALL.into_iter().map(|model| {
                                                                                    segmented_option(
                                                                                        SharedString::from(format!(
                                                                                            "create-tpm-model-{}",
                                                                                            model.label()
                                                                                        )),
                                                                                        model.label().to_string(),
                                                                                        draft.security.tpm_model == model,
                                                                                        theme,
                                                                                        on_app(cx, move |this, cx| {
                                                                                            this.update_vm_draft(
                                                                                                |d| d.security.tpm_model = model,
                                                                                                cx,
                                                                                            );
                                                                                        }),
                                                                                    )
                                                                                }),
                                                                            ),
                                                                    )
                                                                })
                                                            })
                                                            .when(show_assist_selector, |el| {
                                                                el.child(
                                                                    div()
                                                                        .pt(px(4.0))
                                                                        .flex()
                                                                        .flex_col()
                                                                        .gap(px(5.0))
                                                                        .child(
                                                                            div()
                                                                                .text_size(px(11.0))
                                                                                .text_color(theme.text_secondary)
                                                                                .child(
                                                                                    t.t("compat.assist_media_label")
                                                                                        .to_string(),
                                                                                ),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .flex()
                                                                                .flex_wrap()
                                                                                .gap(px(6.0))
                                                                                .children(
                                                                                    [
                                                                                        (AssistMediaPolicy::Auto, "compat.assist_auto"),
                                                                                        (AssistMediaPolicy::ForceEnable, "compat.assist_force_enable"),
                                                                                        (AssistMediaPolicy::Disable, "compat.assist_force_disable"),
                                                                                    ]
                                                                                    .into_iter()
                                                                                    .map(|(pol, key)| {
                                                                                        segmented_option(
                                                                                            SharedString::from(format!("create-assist-{key}")),
                                                                                            t.t(key).to_string(),
                                                                                            draft.security.win11_assist == pol,
                                                                                            theme,
                                                                                            on_app(cx, move |this, cx| {
                                                                                                this.update_vm_draft(
                                                                                                    |d| d.security.win11_assist = pol,
                                                                                                    cx,
                                                                                                );
                                                                                            }),
                                                                                        )
                                                                                    }),
                                                                                ),
                                                                        ),
                                                                )
                                                            }),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_col()
                                                            .gap(px(6.0))
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .text_color(
                                                                        theme.text_secondary,
                                                                    )
                                                                    .child(
                                                                        t.t("dashboard.field_accel")
                                                                            .to_string(),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex()
                                                                    .flex_wrap()
                                                                    .gap(px(6.0))
                                                                    .children(
                                                                        [
                                                                            (
                                                                                AcceleratorKind::Auto,
                                                                                "Auto",
                                                                            ),
                                                                            (
                                                                                AcceleratorKind::Whpx,
                                                                                "WHPX",
                                                                            ),
                                                                            (
                                                                                AcceleratorKind::Kvm,
                                                                                "KVM",
                                                                            ),
                                                                            (
                                                                                AcceleratorKind::Hvf,
                                                                                "HVF",
                                                                            ),
                                                                            (
                                                                                AcceleratorKind::Tcg,
                                                                                "TCG",
                                                                            ),
                                                                        ]
                                                                        .into_iter()
                                                                        .map(|(accel, label)| {
                                                                            segmented_option(
                                                                                SharedString::from(
                                                                                    format!(
                                                                                        "create-accel-{label}"
                                                                                    ),
                                                                                ),
                                                                                label,
                                                                                draft.accelerator
                                                                                    == accel,
                                                                                theme,
                                                                                on_app(cx, move |this, cx| {
                                                                                        this.update_vm_draft(
                                                                                            |d| d.accelerator = accel,
                                                                                            cx,
                                                                                        );
                                                                                    },
                                                                                ),
                                                                            )
                                                                        }),
                                                                    ),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_col()
                                                            .gap(px(6.0))
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .text_color(
                                                                        theme.text_secondary,
                                                                    )
                                                                    .child(
                                                                        t.t("dashboard.field_resolution")
                                                                            .to_string(),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex()
                                                                    .flex_wrap()
                                                                    .gap(px(6.0))
                                                                    .children(
                                                                        [
                                                                            Resolution::new(
                                                                                1280, 720,
                                                                            ),
                                                                            Resolution::new(
                                                                                1600, 900,
                                                                            ),
                                                                            Resolution::new(
                                                                                1920, 1080,
                                                                            ),
                                                                            Resolution::new(
                                                                                2560, 1440,
                                                                            ),
                                                                        ]
                                                                        .into_iter()
                                                                        .map(|res| {
                                                                            let label = format!(
                                                                                "{}×{}",
                                                                                res.width,
                                                                                res.height
                                                                            );
                                                                            segmented_option(
                                                                                SharedString::from(
                                                                                    format!(
                                                                                        "create-res-{label}"
                                                                                    ),
                                                                                ),
                                                                                label,
                                                                                draft
                                                                                    .guest_resolution
                                                                                    == res,
                                                                                theme,
                                                                                on_app(cx, move |this, cx| {
                                                                                        this.update_vm_draft(
                                                                                            |d| d.guest_resolution = res,
                                                                                            cx,
                                                                                        );
                                                                                    },
                                                                                ),
                                                                            )
                                                                        }),
                                                                    ),
                                                            ),
                                                    ),
                                            )
                                        }),
                                    )
                                }),
                        )
                        .child(
                            // Right Column: Summary Panel matching 2.jpg
                            div()
                                .w(px(330.0))
                                .flex_shrink_0()
                                .p(px(20.0))
                                .rounded(Tokens::RADIUS_LG)
                                .bg(theme.surface)
                                .border_1()
                                .border_color(theme.border)
                                .flex()
                                .flex_col()
                                .gap(px(14.0))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child(t.t("create_vm.summary_title").to_string()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .child(render_os_summary_row(
                                            "create-iso",
                                            draft.guest_os,
                                            iso_facts,
                                            app.expanded_iso_details.contains("create-iso"),
                                            None,
                                            theme,
                                            t,
                                            cx,
                                        ))
                                        .when(advanced_mode, |el| {
                                            el.child(inspector_row(
                                                t.t("create_vm.step_system").to_string(),
                                                format!(
                                                    "{display_name} · {}",
                                                    arch_label(draft.architecture)
                                                ),
                                                None,
                                                theme,
                                            ))
                                        })
                                        .child(inspector_row(
                                            t.t("create_vm.step_resources").to_string(),
                                            format!("{} vCPU · {} GiB", draft.cpu_cores, ram_gib),
                                            None,
                                            theme,
                                        ))
                                        .child(inspector_row(
                                            t.t("create_vm.step_disk").to_string(),
                                            if advanced_mode {
                                                format!(
                                                    "{} GiB {}",
                                                    draft.disk_size_gib,
                                                    draft.disk_format.as_str()
                                                )
                                            } else {
                                                format!("{} GiB", draft.disk_size_gib)
                                            },
                                            None,
                                            theme,
                                        ))
                                        .when(advanced_mode, |el| {
                                            el.child(inspector_row(
                                                t.t("dashboard.field_accel").to_string(),
                                                accel_text,
                                                Some(theme.success),
                                                theme,
                                            ))
                                            .child(inspector_row(
                                                t.t("dashboard.field_security").to_string(),
                                                {
                                                    let mut tags =
                                                        vec![draft.firmware.label().to_string()];
                                                    if draft.security.secure_boot {
                                                        tags.push("Secure Boot".into());
                                                    }
                                                    if draft.security.tpm_enabled {
                                                        tags.push(format!(
                                                            "TPM 2.0 ({})",
                                                            draft.security.tpm_model.label()
                                                        ));
                                                    }
                                                    tags.join(" · ")
                                                },
                                                None,
                                                theme,
                                            ))
                                            .child(inspector_row(
                                                t.t("create_vm.summary_display_net").to_string(),
                                                format!(
                                                    "{}×{} · user/e1000",
                                                    draft.guest_resolution.width,
                                                    draft.guest_resolution.height
                                                ),
                                                None,
                                                theme,
                                            ))
                                        }),
                                )
                                .child(render_preflight_banner(
                                    "create-preflight",
                                    &resolution,
                                    iso_facts,
                                    None,
                                    is_probing,
                                    app.expanded_preflight_details.contains("create-preflight"),
                                    theme,
                                    t,
                                    cx,
                                ))
                                .when(advanced_mode, |el| {
                                    el.child(command_preview_row(
                                        "create-copy-qemu-cmd",
                                        t.t("dashboard.view_command").to_string(),
                                        t.t("dashboard.action_copy").to_string(),
                                        theme,
                                        on_app(cx, move |this, cx| {
                                            this.toggle_create_vm_command(cx);
                                            this.copy_to_clipboard(
                                                cmd_for_copy.clone(),
                                                copied_notice.clone(),
                                                true,
                                                cx,
                                            );
                                        }),
                                    ))
                                })
                                .when(advanced_mode && app.create_vm_show_command, |el| {
                                    el.child(
                                        div()
                                            .p(px(10.0))
                                            .rounded(Tokens::RADIUS_SM)
                                            .bg(theme.terminal_bg)
                                            .border_1()
                                            .border_color(theme.border_subtle)
                                            .text_size(px(10.5))
                                            .text_color(theme.text_secondary)
                                            .flex()
                                            .flex_col()
                                            .gap(px(6.0))
                                            .child(cmd_preview)
                                            .when(preview_provisional, |el| {
                                                el.child(
                                                    div()
                                                        .text_size(px(10.0))
                                                        .text_color(theme.warning)
                                                        .child(
                                                            t.t("compat.provisional_preview_note")
                                                                .to_string(),
                                                        ),
                                                )
                                            })
                                            .child(
                                                div()
                                                    .text_size(px(10.0))
                                                    .text_color(theme.text_muted)
                                                    .child(t.t("compat.qmp_dynamic_note").to_string()),
                                            ),
                                    )
                                })
                                .child(
                                    div()
                                        .id("create-vm-submit")
                                        .w_full()
                                        .h(px(40.0))
                                        .rounded(Tokens::RADIUS_MD)
                                        .bg(if app.create_vm_busy {
                                            theme.surface_active
                                        } else {
                                            accent
                                        })
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(text_on_accent)
                                        .cursor_pointer()
                                        .hover(move |s| {
                                            if app.create_vm_busy {
                                                s.bg(hover_bg)
                                            } else {
                                                s.bg(accent_hover)
                                            }
                                        })
                                        .child(if app.create_vm_busy {
                                            t.t("create_vm.creating_button").to_string()
                                        } else {
                                            t.t("create_vm.submit_button").to_string()
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.create_virtual_machine(cx);
                                        })),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .justify_center()
                                        .text_size(px(11.0))
                                        .text_color(theme.text_muted)
                                        .child(format!(
                                            "{} data/machines/{slug}",
                                            t.t("create_vm.saved_in_prefix")
                                        )),
                                ),
                        ),
                ),
        )
}
