use gpui::{Context, IntoElement, SharedString, div, prelude::*, px};

use crate::app::RustQApp;
use crate::components::icon;
use crate::theme::{ThemePalette, Tokens};
use crate::views::NavRoute;

fn nav_item(
    id: &'static str,
    label: SharedString,
    icon_path: &'static str,
    active: bool,
    theme: &ThemePalette,
    route: NavRoute,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let bg = if active {
        theme.accent_subtle
    } else {
        gpui::transparent_black()
    };
    let fg = if active {
        theme.accent
    } else {
        theme.text_secondary
    };
    let hover_bg = if active {
        theme.accent_subtle
    } else {
        theme.surface_hover
    };

    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(10.0))
        .px(px(11.0))
        .py(px(8.0))
        .rounded(Tokens::RADIUS_SM)
        .bg(bg)
        .text_sm()
        .font_weight(if active {
            gpui::FontWeight::SEMIBOLD
        } else {
            gpui::FontWeight::MEDIUM
        })
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(icon(icon_path, px(16.0), fg))
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.navigate(route, cx);
        }))
}

pub fn render_sidebar(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let host_summary = format!(
        "{} · {} · {} vCPUs",
        app.capabilities.os_name, app.capabilities.arch, app.capabilities.logical_cpus
    );

    div()
        .w(Tokens::SIDEBAR_WIDTH)
        .h_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .justify_between()
        .bg(theme.sidebar_bg)
        .border_r_1()
        .border_color(theme.border_subtle)
        .p(px(12.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(18.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .px(px(11.0))
                                .pb(px(4.0))
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_muted)
                                .child(t.t("nav.section_workspace").to_string()),
                        )
                        .child(nav_item(
                            "nav-dashboard",
                            t.t("nav.dashboard").to_string().into(),
                            "icons/dashboard.svg",
                            app.route == NavRoute::Dashboard,
                            theme,
                            NavRoute::Dashboard,
                            cx,
                        ))
                        .child(nav_item(
                            "nav-create-vm",
                            t.t("nav.create_vm").to_string().into(),
                            "icons/plus-circle.svg",
                            app.route == NavRoute::CreateVm,
                            theme,
                            NavRoute::CreateVm,
                            cx,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .px(px(11.0))
                                .pb(px(4.0))
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_muted)
                                .child(t.t("nav.section_system").to_string()),
                        )
                        .child(nav_item(
                            "nav-downloads",
                            t.t("nav.downloads").to_string().into(),
                            "icons/download.svg",
                            app.route == NavRoute::Downloads,
                            theme,
                            NavRoute::Downloads,
                            cx,
                        ))
                        .child(nav_item(
                            "nav-settings",
                            t.t("nav.settings").to_string().into(),
                            "icons/settings.svg",
                            app.route == NavRoute::Settings,
                            theme,
                            NavRoute::Settings,
                            cx,
                        )),
                ),
        )
        .child(
            div()
                .p(px(10.0))
                .rounded(Tokens::RADIUS_MD)
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border_subtle)
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child("RustQ v0.1.0"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(host_summary),
                ),
        )
}
