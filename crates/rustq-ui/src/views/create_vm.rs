use gpui::{Context, IntoElement, SharedString, div, prelude::*, px};
use rustq_core::{
    AcceleratorKind, Architecture, DiskFormat, FirmwareMode, Resolution, TpmModel, VmPreset,
};

use crate::app::{RustQApp, slugify_preview};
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

fn build_draft_command_preview(app: &RustQApp, slug: &str) -> String {
    let draft = &app.vm_draft;
    let resolved_accel = draft
        .accelerator
        .resolve(&app.capabilities.available_accelerators);
    let binary = app
        .detected_qemu()
        .map(|i| i.system_x86_64.display().to_string())
        .unwrap_or_else(|| "qemu-system-x86_64".to_string());
    let disk_path = format!("data/machines/{slug}/disk.{}", draft.disk_format.as_str());
    let enable_smm_secboot = draft.architecture == Architecture::X86_64
        && draft.firmware == FirmwareMode::Uefi
        && draft.security.secure_boot
        && resolved_accel != AcceleratorKind::Whpx;
    let mut parts = vec![
        binary,
        "-machine".into(),
        if draft.architecture == Architecture::Aarch64 {
            "virt".into()
        } else if enable_smm_secboot {
            "q35,smm=on".into()
        } else {
            "q35".into()
        },
        "-accel".into(),
        resolved_accel.qemu_flag().unwrap_or("tcg").into(),
        "-smp".into(),
        draft.cpu_cores.to_string(),
        "-m".into(),
        draft.memory_mib.to_string(),
        "-drive".into(),
        format!(
            "file={disk_path},format={},if=virtio",
            draft.disk_format.as_str()
        ),
        "-device".into(),
        format!(
            "virtio-vga,xres={},yres={}",
            draft.guest_resolution.width, draft.guest_resolution.height
        ),
        "-nic".into(),
        "user,model=e1000".into(),
    ];
    if let Some(iso) = &draft.iso_path {
        parts.push("-cdrom".into());
        parts.push(iso.display().to_string());
        parts.push("-boot".into());
        parts.push("d".into());
    }
    if draft.security.tpm_enabled {
        parts.push("-chardev".into());
        parts.push(format!(
            "socket,id=chrtpm,path=data/machines/{slug}/tpm2/swtpm.sock"
        ));
        parts.push("-tpmdev".into());
        parts.push("emulator,id=tpm0,chardev=chrtpm".into());
        parts.push("-device".into());
        parts.push(format!(
            "{},tpmdev=tpm0",
            draft.security.tpm_model.qemu_device(draft.architecture)
        ));
    }
    parts.join(" ")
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

    let cmd_preview = build_draft_command_preview(app, &slug);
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
                                                .child(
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
                                                .child(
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
                                                ),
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
                                .child(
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
                                                            .child(
                                                                div()
                                                                    .flex()
                                                                    .flex_wrap()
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
                                                                    )),
                                                            )
                                                            .when(draft.security.tpm_enabled, |el| {
                                                                el.child(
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
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.0))
                                                                    .text_color(theme.text_muted)
                                                                    .child(
                                                                        t.t("dashboard.tpm_hint")
                                                                            .to_string(),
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
                                ),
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
                                        .child(inspector_row(
                                            t.t("create_vm.step_system").to_string(),
                                            format!(
                                                "{display_name} · {}",
                                                arch_label(draft.architecture)
                                            ),
                                            None,
                                            theme,
                                        ))
                                        .child(inspector_row(
                                            t.t("create_vm.step_resources").to_string(),
                                            format!("{} vCPU · {} GiB", draft.cpu_cores, ram_gib),
                                            None,
                                            theme,
                                        ))
                                        .child(inspector_row(
                                            t.t("create_vm.step_disk").to_string(),
                                            format!(
                                                "{} GiB {}",
                                                draft.disk_size_gib,
                                                draft.disk_format.as_str()
                                            ),
                                            None,
                                            theme,
                                        ))
                                        .child(inspector_row(
                                            t.t("dashboard.field_accel").to_string(),
                                            accel_text,
                                            Some(theme.success),
                                            theme,
                                        ))
                                        .child(inspector_row(
                                            t.t("dashboard.field_security").to_string(),
                                            {
                                                let mut tags = vec![draft.firmware.label().to_string()];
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
                                        )),
                                )
                                .child(command_preview_row(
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
                                .when(app.create_vm_show_command, |el| {
                                    el.child(
                                        div()
                                            .p(px(10.0))
                                            .rounded(Tokens::RADIUS_SM)
                                            .bg(theme.terminal_bg)
                                            .border_1()
                                            .border_color(theme.border_subtle)
                                            .text_size(px(10.5))
                                            .text_color(theme.text_secondary)
                                            .child(cmd_preview),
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
