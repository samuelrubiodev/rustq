use gpui::{Context, IntoElement, div, prelude::*, px};
use rustq_core::{
    AcceleratorKind, Architecture, DiskFormat, GUEST_RESOLUTION_PRESETS, slugify_vm_id,
};

use crate::app::RustQApp;
use crate::components::{
    ButtonVariant, Tone, badge, banner, button, card, key_value_row, page_header, segmented_option,
};
use crate::theme::{ThemePalette, Tokens};
use crate::views::NavRoute;

pub fn render_create_vm(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let entity = cx.entity().clone();
    let draft = &app.vm_draft;
    let qemu_detected = app.detected_qemu().is_some();

    let raw_name = app.vm_name_input.read(cx).value().trim().to_string();
    let preview_name = if raw_name.is_empty() {
        "debian-lab".to_string()
    } else {
        raw_name
    };
    let preview_id = slugify_vm_id(&preview_name);
    let resolved_accel = draft
        .accelerator
        .resolve(&app.capabilities.available_accelerators);

    let mut preview_req = app.build_create_vm_request(cx);
    if preview_req.name.trim().is_empty() {
        preview_req.name = preview_name;
    }
    let command_preview = preview_req
        .into_spec()
        .ok()
        .and_then(|spec| {
            app.services
                .vm_runner
                .command_preview(app.detected_qemu(), &spec, resolved_accel)
                .ok()
        })
        .unwrap_or_else(|| "—".to_string());

    let accel_label = match draft.accelerator {
        AcceleratorKind::Auto => t.t("settings.accel_auto"),
        AcceleratorKind::Whpx => t.t("settings.accel_whpx"),
        AcceleratorKind::Kvm => t.t("settings.accel_kvm"),
        AcceleratorKind::Hvf => t.t("settings.accel_hvf"),
        AcceleratorKind::Tcg => t.t("settings.accel_tcg"),
    };

    let e_create = entity.clone();
    let e_iso = entity.clone();
    let e_iso_clear = entity.clone();
    let e_settings = entity.clone();

    div()
        .flex()
        .flex_col()
        .gap(px(22.0))
        .p(px(28.0))
        .max_w(px(1120.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .child(page_header(
                    t.t("create_vm.title").to_string(),
                    t.t("create_vm.subtitle").to_string(),
                    theme,
                ))
                .child(badge(
                    t.t("create_vm.phase_badge").to_string(),
                    if qemu_detected {
                        Tone::Success
                    } else {
                        Tone::Warning
                    },
                    theme,
                )),
        )
        .when(!qemu_detected, |this| {
            this.child(banner(
                t.t("create_vm.no_qemu_warning").to_string(),
                Tone::Warning,
                "icons/alert-triangle.svg",
                theme,
            ))
        })
        .when_some(app.create_vm_notice.as_ref(), |this, notice| {
            let icon_path = match notice.tone {
                Tone::Success => "icons/check-circle.svg",
                Tone::Danger | Tone::Warning => "icons/alert-triangle.svg",
                _ => "icons/shield-check.svg",
            };
            this.child(banner(
                notice.message.clone(),
                notice.tone,
                icon_path,
                theme,
            ))
        })
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(20.0))
                .child(
                    // Left column: interactive creation form
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .child(
                            // Section 1: Identity & ISO
                            card(theme)
                                .p(px(22.0))
                                .flex()
                                .flex_col()
                                .gap(px(16.0))
                                .child(section_heading(t.t("create_vm.section_identity"), theme))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(field_label(t.t("create_vm.name_label"), theme))
                                        .child(app.vm_name_input.clone()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(field_label(t.t("create_vm.arch_label"), theme))
                                        .child(div().flex().gap(px(6.0)).children(
                                            Architecture::ALL.into_iter().map(|arch| {
                                                let ent = entity.clone();
                                                segmented_option(
                                                    format!("vm-arch-{}", arch.label()),
                                                    arch.label().to_string(),
                                                    draft.architecture == arch,
                                                    theme,
                                                    move |_, cx| {
                                                        ent.update(cx, |this, cx| {
                                                            this.update_vm_draft(
                                                                |d| d.architecture = arch,
                                                                cx,
                                                            );
                                                        });
                                                    },
                                                )
                                            }),
                                        )),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(field_label(t.t("create_vm.iso_label"), theme))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap(px(10.0))
                                                .p(px(10.0))
                                                .rounded(Tokens::RADIUS_SM)
                                                .bg(theme.control_bg)
                                                .border_1()
                                                .border_color(theme.border)
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_xs()
                                                        .text_color(if draft.iso_path.is_some() {
                                                            theme.text_primary
                                                        } else {
                                                            theme.text_muted
                                                        })
                                                        .child(
                                                            draft
                                                                .iso_path
                                                                .as_ref()
                                                                .map(|p| p.display().to_string())
                                                                .unwrap_or_else(|| {
                                                                    t.t("create_vm.iso_none")
                                                                        .to_string()
                                                                }),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(6.0))
                                                        .child(button(
                                                            "vm-pick-iso",
                                                            t.t("create_vm.iso_choose").to_string(),
                                                            Some("icons/disc.svg"),
                                                            ButtonVariant::Secondary,
                                                            theme,
                                                            move |_, cx| {
                                                                e_iso.update(cx, |this, cx| {
                                                                    this.pick_iso_file(cx)
                                                                });
                                                            },
                                                        ))
                                                        .when(draft.iso_path.is_some(), |el| {
                                                            el.child(button(
                                                                "vm-clear-iso",
                                                                t.t("create_vm.iso_clear")
                                                                    .to_string(),
                                                                None,
                                                                ButtonVariant::Ghost,
                                                                theme,
                                                                move |_, cx| {
                                                                    e_iso_clear.update(
                                                                        cx,
                                                                        |this, cx| {
                                                                            this.update_vm_draft(
                                                                                |d| {
                                                                                    d.iso_path =
                                                                                        None
                                                                                },
                                                                                cx,
                                                                            );
                                                                        },
                                                                    );
                                                                },
                                                            ))
                                                        }),
                                                ),
                                        ),
                                ),
                        )
                        .child(
                            // Section 2: Hardware & Acceleration
                            card(theme)
                                .p(px(22.0))
                                .flex()
                                .flex_col()
                                .gap(px(14.0))
                                .child(section_heading(t.t("create_vm.section_hardware"), theme))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(field_label(t.t("create_vm.field_cpu"), theme))
                                        .child(div().flex().gap(px(6.0)).children(
                                            [2u16, 4, 6, 8, 12, 16].into_iter().map(|cores| {
                                                let ent = entity.clone();
                                                segmented_option(
                                                    format!("vm-cpu-{cores}"),
                                                    format!("{cores} vCPU"),
                                                    draft.cpu_cores == cores,
                                                    theme,
                                                    move |_, cx| {
                                                        ent.update(cx, |this, cx| {
                                                            this.update_vm_draft(
                                                                |d| d.cpu_cores = cores,
                                                                cx,
                                                            );
                                                        });
                                                    },
                                                )
                                            }),
                                        )),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(field_label(t.t("create_vm.field_memory"), theme))
                                        .child(div().flex().gap(px(6.0)).children(
                                            [2048u32, 4096, 8192, 16384, 32768].into_iter().map(
                                                |mib| {
                                                    let ent = entity.clone();
                                                    segmented_option(
                                                        format!("vm-ram-{mib}"),
                                                        format!("{} GiB", mib / 1024),
                                                        draft.memory_mib == mib,
                                                        theme,
                                                        move |_, cx| {
                                                            ent.update(cx, |this, cx| {
                                                                this.update_vm_draft(
                                                                    |d| d.memory_mib = mib,
                                                                    cx,
                                                                );
                                                            });
                                                        },
                                                    )
                                                },
                                            ),
                                        )),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(field_label(
                                            t.t("create_vm.field_accelerator"),
                                            theme,
                                        ))
                                        .child(div().flex().gap(px(6.0)).children(
                                            AcceleratorKind::ALL.into_iter().map(|accel| {
                                                let ent = entity.clone();
                                                let label = match accel {
                                                    AcceleratorKind::Auto => {
                                                        t.t("settings.accel_auto")
                                                    }
                                                    AcceleratorKind::Whpx => {
                                                        t.t("settings.accel_whpx")
                                                    }
                                                    AcceleratorKind::Kvm => {
                                                        t.t("settings.accel_kvm")
                                                    }
                                                    AcceleratorKind::Hvf => {
                                                        t.t("settings.accel_hvf")
                                                    }
                                                    AcceleratorKind::Tcg => {
                                                        t.t("settings.accel_tcg")
                                                    }
                                                };
                                                segmented_option(
                                                    format!("vm-accel-{accel:?}"),
                                                    label.to_string(),
                                                    draft.accelerator == accel,
                                                    theme,
                                                    move |_, cx| {
                                                        ent.update(cx, |this, cx| {
                                                            this.update_vm_draft(
                                                                |d| d.accelerator = accel,
                                                                cx,
                                                            );
                                                        });
                                                    },
                                                )
                                            }),
                                        )),
                                ),
                        )
                        .child(
                            // Section 3: Storage & Guest Display
                            card(theme)
                                .p(px(22.0))
                                .flex()
                                .flex_col()
                                .gap(px(14.0))
                                .child(section_heading(t.t("create_vm.section_storage"), theme))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(field_label(t.t("create_vm.field_disk"), theme))
                                        .child(div().flex().gap(px(6.0)).children(
                                            [20u32, 40, 64, 128, 256].into_iter().map(|gib| {
                                                let ent = entity.clone();
                                                segmented_option(
                                                    format!("vm-disk-{gib}"),
                                                    format!("{gib} GiB"),
                                                    draft.disk_size_gib == gib,
                                                    theme,
                                                    move |_, cx| {
                                                        ent.update(cx, |this, cx| {
                                                            this.update_vm_draft(
                                                                |d| d.disk_size_gib = gib,
                                                                cx,
                                                            );
                                                        });
                                                    },
                                                )
                                            }),
                                        )),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(field_label(
                                            t.t("settings.disk_format_label"),
                                            theme,
                                        ))
                                        .child(div().flex().gap(px(6.0)).children(
                                            DiskFormat::ALL.into_iter().map(|fmt| {
                                                let ent = entity.clone();
                                                segmented_option(
                                                    format!("vm-fmt-{}", fmt.as_str()),
                                                    fmt.as_str().to_string(),
                                                    draft.disk_format == fmt,
                                                    theme,
                                                    move |_, cx| {
                                                        ent.update(cx, |this, cx| {
                                                            this.update_vm_draft(
                                                                |d| d.disk_format = fmt,
                                                                cx,
                                                            );
                                                        });
                                                    },
                                                )
                                            }),
                                        )),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(field_label(
                                            t.t("create_vm.field_guest_resolution"),
                                            theme,
                                        ))
                                        .child(div().flex().gap(px(6.0)).children(
                                            GUEST_RESOLUTION_PRESETS.into_iter().map(|res| {
                                                let ent = entity.clone();
                                                segmented_option(
                                                    format!("vm-res-{}x{}", res.width, res.height),
                                                    res.label(),
                                                    draft.guest_resolution == res,
                                                    theme,
                                                    move |_, cx| {
                                                        ent.update(cx, |this, cx| {
                                                            this.update_vm_draft(
                                                                |d| d.guest_resolution = res,
                                                                cx,
                                                            );
                                                        });
                                                    },
                                                )
                                            }),
                                        )),
                                ),
                        ),
                )
                .child(
                    // Right column: live summary & create button
                    card(theme)
                        .w(px(360.0))
                        .flex_shrink_0()
                        .p(px(22.0))
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .child(section_heading(t.t("create_vm.section_summary"), theme))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(key_value_row(
                                    t.t("create_vm.field_id").to_string(),
                                    preview_id,
                                    theme,
                                ))
                                .child(key_value_row(
                                    t.t("create_vm.field_cpu").to_string(),
                                    format!("{} vCPUs", draft.cpu_cores),
                                    theme,
                                ))
                                .child(key_value_row(
                                    t.t("create_vm.field_memory").to_string(),
                                    format!("{} GiB", draft.memory_mib / 1024),
                                    theme,
                                ))
                                .child(key_value_row(
                                    t.t("create_vm.field_disk").to_string(),
                                    format!(
                                        "{} GiB ({})",
                                        draft.disk_size_gib,
                                        draft.disk_format.as_str()
                                    ),
                                    theme,
                                ))
                                .child(key_value_row(
                                    t.t("create_vm.field_accelerator").to_string(),
                                    accel_label.to_string(),
                                    theme,
                                ))
                                .child(key_value_row(
                                    t.t("create_vm.field_guest_resolution").to_string(),
                                    draft.guest_resolution.label(),
                                    theme,
                                ))
                                .child(key_value_row(
                                    t.t("create_vm.field_storage_dir").to_string(),
                                    app.saved_settings.vm_storage_dir.display().to_string(),
                                    theme,
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .child(field_label(t.t("create_vm.field_command"), theme))
                                .child(
                                    div()
                                        .p(px(10.0))
                                        .rounded(Tokens::RADIUS_SM)
                                        .bg(theme.control_bg)
                                        .border_1()
                                        .border_color(theme.border_subtle)
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child(command_preview),
                                ),
                        )
                        .child(button(
                            "create-vm-submit",
                            if app.create_vm_busy {
                                t.t("create_vm.action_creating").to_string()
                            } else {
                                t.t("create_vm.action_create").to_string()
                            },
                            Some("icons/plus-circle.svg"),
                            ButtonVariant::Primary,
                            theme,
                            move |_, cx| {
                                e_create.update(cx, |this, cx| this.create_virtual_machine(cx));
                            },
                        ))
                        .child(button(
                            "create-vm-open-settings",
                            t.t("create_vm.edit_defaults").to_string(),
                            Some("icons/settings.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            move |_, cx| {
                                e_settings
                                    .update(cx, |this, cx| this.navigate(NavRoute::Settings, cx));
                            },
                        )),
                ),
        )
}

fn section_heading(title: &str, theme: &ThemePalette) -> impl IntoElement {
    div()
        .text_sm()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme.text_primary)
        .child(title.to_string())
}

fn field_label(label: &str, theme: &ThemePalette) -> impl IntoElement {
    div()
        .text_xs()
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme.text_muted)
        .child(label.to_string())
}
