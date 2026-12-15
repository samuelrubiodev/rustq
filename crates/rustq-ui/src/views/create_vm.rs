use gpui::{Context, IntoElement, div, prelude::*, px};
use rustq_core::AcceleratorKind;

use crate::app::RustQApp;
use crate::components::{
    ButtonVariant, Tone, badge, banner, button, card, key_value_row, page_header,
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
    let s = &app.saved_settings;

    let accel_label = match s.preferred_accelerator {
        AcceleratorKind::Auto => t.t("settings.accel_auto"),
        AcceleratorKind::Whpx => t.t("settings.accel_whpx"),
        AcceleratorKind::Kvm => t.t("settings.accel_kvm"),
        AcceleratorKind::Hvf => t.t("settings.accel_hvf"),
        AcceleratorKind::Tcg => t.t("settings.accel_tcg"),
    };

    div()
        .flex()
        .flex_col()
        .gap(px(22.0))
        .p(px(28.0))
        .max_w(px(1100.0))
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
                    Tone::Info,
                    theme,
                )),
        )
        .child(banner(
            t.t("create_vm.banner_info").to_string(),
            Tone::Info,
            "icons/shield-check.svg",
            theme,
        ))
        .child(
            div()
                .flex()
                .gap(px(20.0))
                .child(
                    // Planned wizard steps card
                    card(theme)
                        .flex_1()
                        .p(px(22.0))
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child(t.t("create_vm.section_steps").to_string()),
                        )
                        .child(wizard_step(
                            "01",
                            t.t("create_vm.step_1_title"),
                            t.t("create_vm.step_1_desc"),
                            theme,
                        ))
                        .child(wizard_step(
                            "02",
                            t.t("create_vm.step_2_title"),
                            t.t("create_vm.step_2_desc"),
                            theme,
                        ))
                        .child(wizard_step(
                            "03",
                            t.t("create_vm.step_3_title"),
                            t.t("create_vm.step_3_desc"),
                            theme,
                        ))
                        .child(wizard_step(
                            "04",
                            t.t("create_vm.step_4_title"),
                            t.t("create_vm.step_4_desc"),
                            theme,
                        )),
                )
                .child(
                    // Live default profile summary bound to persisted settings
                    card(theme)
                        .w(px(360.0))
                        .flex_shrink_0()
                        .p(px(22.0))
                        .flex()
                        .flex_col()
                        .justify_between()
                        .gap(px(18.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .pb(px(6.0))
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child(t.t("create_vm.section_defaults").to_string()),
                                )
                                .child(key_value_row(
                                    t.t("create_vm.field_cpu").to_string(),
                                    format!("{} vCPUs", s.default_cpu_cores),
                                    theme,
                                ))
                                .child(key_value_row(
                                    t.t("create_vm.field_memory").to_string(),
                                    format!("{} MiB", s.default_memory_mib),
                                    theme,
                                ))
                                .child(key_value_row(
                                    t.t("create_vm.field_disk").to_string(),
                                    format!(
                                        "{} GiB ({})",
                                        s.default_disk_size_gib,
                                        s.default_disk_format.as_str()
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
                                    s.guest_resolution.label(),
                                    theme,
                                ))
                                .child(key_value_row(
                                    t.t("create_vm.field_storage_dir").to_string(),
                                    s.vm_storage_dir.display().to_string(),
                                    theme,
                                )),
                        )
                        .child(button(
                            "create-vm-open-settings",
                            t.t("create_vm.edit_defaults").to_string(),
                            Some("icons/settings.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            move |_, cx| {
                                entity.update(cx, |this, cx| this.navigate(NavRoute::Settings, cx));
                            },
                        )),
                ),
        )
}

fn wizard_step(
    number: &'static str,
    title: &str,
    description: &str,
    theme: &ThemePalette,
) -> impl IntoElement {
    div()
        .flex()
        .items_start()
        .gap(px(12.0))
        .p(px(14.0))
        .rounded(Tokens::RADIUS_MD)
        .bg(theme.control_bg)
        .border_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .w(px(28.0))
                .h(px(28.0))
                .rounded(Tokens::RADIUS_SM)
                .bg(theme.accent_subtle)
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.accent)
                .flex_shrink_0()
                .child(number),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child(description.to_string()),
                ),
        )
}
