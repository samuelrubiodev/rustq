use gpui::{Context, IntoElement, SharedString, div, prelude::*, px, relative};
use rustq_compat::CompatResolution;
use rustq_core::{FirmwareMode, NetworkMode, VmSpec};

use crate::app::RustQApp;
use crate::compat_ui;
use crate::components::{on_app, tactile_slider, toggle_card, toggle_card_with_state};
use crate::theme::{ThemePalette, Tokens};

use super::popovers::render_cold_edit_bar;

/// Renders the Hardware controls tab (CPU, RAM, disk usage, firmware and security toggles).
pub(super) fn render_hardware_tab(
    app: &RustQApp,
    vm: &VmSpec,
    resolution: &CompatResolution,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let is_running = app.running_vm_ids.contains(&vm.id);
    let dirty = app.hardware_has_pending_changes(vm);
    let effective = app
        .editing_vm
        .as_ref()
        .filter(|e| e.id == vm.id)
        .unwrap_or(vm);

    let cpu_val = u32::from(effective.cpu_cores);
    let ram_gib = (effective.memory_mib / 1024).max(1);
    let cpu_stops = app.capabilities.cpu_presets();
    let ram_stops = app.capabilities.ram_presets_gib();

    // Honest disk usage ratio when `selected_disk_info` is loaded
    let (disk_readout, disk_fraction) = if let Some(info) = &app.selected_disk_info {
        let used_gib = (info.actual_size_bytes as f64) / (1024.0 * 1024.0 * 1024.0);
        let total_gib = (info.virtual_size_bytes as f64 / (1024.0 * 1024.0 * 1024.0))
            .max(vm.disk_size_gib as f64)
            .max(1.0);
        let pct = (used_gib / total_gib).clamp(0.03, 1.0) as f32;
        let used_label = if info.actual_size_bytes < 1024 * 1024 * 1024 {
            format!(
                "{:.1} MB",
                (info.actual_size_bytes as f64) / (1024.0 * 1024.0)
            )
        } else {
            format!("{used_gib:.2} GB")
        };
        (format!("{used_label} / {total_gib:.0} GB"), pct)
    } else {
        (format!("— / {} GB", vm.disk_size_gib), 0.0)
    };

    let uefi_on = effective.firmware == FirmwareMode::Uefi;
    let tpm_on = effective.security.tpm_enabled;
    let secboot_on = effective.security.secure_boot;
    let nat_on = effective.network.mode == NetworkMode::UserNat;
    let qemu_facts = app.qemu_facts_for(effective.architecture);
    let sec_caps = compat_ui::hardware_security_capabilities(
        &qemu_facts,
        effective.architecture,
        resolution.plan.accelerator,
        effective.guest_os,
        effective.security.win11_assist,
        t,
    );

    div()
        .id("adv-hardware-right-scroll")
        .flex_1()
        .w_full()
        .min_w_0()
        .min_h_0()
        .pb(Tokens::PAGE_PAD_Y)
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(Tokens::GAP_LG)
        .when(is_running, |el| {
            el.child(render_cold_edit_bar(dirty, theme, t, cx))
        })
        .child(tactile_slider(
            "hw-cpu",
            t.t("dashboard.cpu_cores_label").to_string(),
            app.edit_cpu_input.clone(),
            &cpu_stops,
            cpu_val,
            "",
            theme,
            {
                let entity = cx.entity().clone();
                move |stop, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.apply_tactile_hardware_edit(|d| d.cpu_cores = stop as u16, cx);
                    });
                }
            },
        ))
        .child(tactile_slider(
            "hw-ram",
            t.t("dashboard.ram_memory_label").to_string(),
            app.edit_ram_input.clone(),
            &ram_stops,
            ram_gib,
            " GB",
            theme,
            {
                let entity = cx.entity().clone();
                move |stop, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.apply_tactile_hardware_edit(|d| d.memory_mib = stop * 1024, cx);
                    });
                }
            },
        ))
        // Storage honest bar block
        .child(
            div()
                .flex()
                .flex_col()
                .gap(Tokens::GAP_SM)
                .pb(px(14.0))
                .border_b_1()
                .border_color(theme.border_subtle)
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .justify_between()
                        .child(
                            div()
                                .text_size(Tokens::TEXT_SM)
                                .text_color(theme.text_secondary)
                                .child(t.t("dashboard.tab_storage").to_string()),
                        )
                        .child(
                            div()
                                .text_size(Tokens::TEXT_MD)
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child(disk_readout),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(7.0))
                        .rounded(Tokens::RADIUS_PILL)
                        .bg(theme.slider_track)
                        .overflow_hidden()
                        .when(disk_fraction > 0.0, |bar| {
                            bar.child(
                                div()
                                    .h_full()
                                    .w(relative(disk_fraction))
                                    .rounded(Tokens::RADIUS_PILL)
                                    .bg(theme.text_secondary),
                            )
                        }),
                )
                .child(
                    div()
                        .text_size(Tokens::TEXT_XS)
                        .text_color(theme.text_muted)
                        .child({
                            let disk_fmt = app
                                .selected_disk_info
                                .as_ref()
                                .map(|d| d.format.as_str())
                                .unwrap_or_else(|| vm.disk_format.as_str());
                            format!("VirtIO ({disk_fmt})")
                        }),
                ),
        )
        // 2x2 Tactile Toggle Cards (100% Flexbox)
        .child(
            div()
                .mt_auto()
                .flex()
                .flex_col()
                .gap(Tokens::GAP_SM)
                .child(
                    div()
                        .flex()
                        .gap(Tokens::GAP_SM)
                        .child(toggle_card_with_state(
                            "toggle-hw-uefi",
                            "UEFI (OVMF)",
                            sec_caps.uefi_reason.map(SharedString::from),
                            uefi_on,
                            !sec_caps.uefi_available,
                            theme,
                            on_app(cx, move |this, cx| {
                                this.apply_tactile_hardware_edit(
                                    |d| {
                                        if d.firmware == FirmwareMode::Uefi {
                                            d.firmware = FirmwareMode::Bios;
                                            d.security.secure_boot = false;
                                        } else {
                                            d.firmware = FirmwareMode::Uefi;
                                        }
                                    },
                                    cx,
                                );
                            }),
                        ))
                        .child(toggle_card_with_state(
                            "toggle-hw-tpm",
                            "TPM 2.0",
                            sec_caps.tpm_reason.map(SharedString::from),
                            tpm_on,
                            !sec_caps.tpm_available,
                            theme,
                            on_app(cx, move |this, cx| {
                                this.apply_tactile_hardware_edit(
                                    |d| d.security.tpm_enabled = !d.security.tpm_enabled,
                                    cx,
                                );
                            }),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap(Tokens::GAP_SM)
                        .child(toggle_card_with_state(
                            "toggle-hw-secboot",
                            "SecureBoot",
                            sec_caps.secure_boot_reason.map(SharedString::from),
                            secboot_on,
                            !sec_caps.secure_boot_available,
                            theme,
                            on_app(cx, move |this, cx| {
                                this.apply_tactile_hardware_edit(
                                    |d| {
                                        d.security.secure_boot = !d.security.secure_boot;
                                        if d.security.secure_boot {
                                            d.firmware = FirmwareMode::Uefi;
                                        }
                                    },
                                    cx,
                                );
                            }),
                        ))
                        .child(toggle_card(
                            "toggle-hw-nat",
                            t.t("dashboard.toggle_network_nat").to_string(),
                            nat_on,
                            theme,
                            on_app(cx, move |this, cx| {
                                this.apply_tactile_hardware_edit(
                                    |d| {
                                        d.network.mode = if d.network.mode == NetworkMode::UserNat {
                                            NetworkMode::Isolated
                                        } else {
                                            NetworkMode::UserNat
                                        };
                                    },
                                    cx,
                                );
                            }),
                        )),
                ),
        )
}
