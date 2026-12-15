use std::path::PathBuf;

use gpui::{Context, Render, Window, div, prelude::*};
use rustq_core::{
    AppServices, AppSettings, HostCapabilities, QemuDetectionReport, RuntimeInstallPlan,
    RuntimeInstallStage,
};
use tracing::{error, info};

use crate::components::Tone;
use crate::i18n::Translator;
use crate::theme::ThemePalette;
use crate::views::{self, NavRoute};

#[derive(Debug, Clone)]
pub enum EngineScanState {
    Scanning,
    Completed(QemuDetectionReport),
}

#[derive(Debug, Clone)]
pub enum RuntimeActionState {
    Idle,
    Running(String),
    Succeeded(PathBuf),
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct FeedbackNotice {
    pub message: String,
    pub tone: Tone,
}

/// Root GPUI entity managing navigation, persisted settings, and asynchronous engine/runtime tasks.
pub struct RustQApp {
    pub services: AppServices,
    pub capabilities: HostCapabilities,
    pub route: NavRoute,
    pub saved_settings: AppSettings,
    pub draft_settings: AppSettings,
    pub translator: Translator,
    pub engine_state: EngineScanState,
    pub install_plan: Option<RuntimeInstallPlan>,
    pub runtime_state: RuntimeActionState,
    pub settings_notice: Option<FeedbackNotice>,
}

impl RustQApp {
    pub fn new(services: AppServices, cx: &mut Context<Self>) -> Self {
        let capabilities = services.platform.capabilities();
        let saved_settings = services.settings_repo.load().unwrap_or_else(|err| {
            error!("failed to load settings.toml, falling back to defaults: {err}");
            AppSettings::with_default_machines_dir(
                services.platform.directories().machines_dir.clone(),
            )
        });
        let translator = Translator::new(saved_settings.language);
        let install_plan = services.runtime_manager.current_install_plan().ok();

        let mut app = Self {
            services,
            capabilities,
            route: NavRoute::Dashboard,
            draft_settings: saved_settings.clone(),
            saved_settings,
            translator,
            engine_state: EngineScanState::Scanning,
            install_plan,
            runtime_state: RuntimeActionState::Idle,
            settings_notice: None,
        };

        app.trigger_qemu_scan(cx);
        app
    }

    pub fn navigate(&mut self, route: NavRoute, cx: &mut Context<Self>) {
        self.route = route;
        cx.notify();
    }

    pub fn has_unsaved_settings(&self) -> bool {
        self.draft_settings != self.saved_settings
    }

    pub fn update_draft<F>(&mut self, mutate: F, cx: &mut Context<Self>)
    where
        F: FnOnce(&mut AppSettings),
    {
        mutate(&mut self.draft_settings);
        if self.draft_settings.language != self.translator.language() {
            self.translator = Translator::new(self.draft_settings.language);
        }
        self.settings_notice = None;
        cx.notify();
    }

    pub fn save_settings(&mut self, cx: &mut Context<Self>) {
        match self.services.settings_repo.save(&self.draft_settings) {
            Ok(()) => {
                let qemu_changed = self.saved_settings.manual_qemu_path
                    != self.draft_settings.manual_qemu_path
                    || self.saved_settings.auto_detect_qemu != self.draft_settings.auto_detect_qemu;
                self.saved_settings = self.draft_settings.clone();
                self.settings_notice = Some(FeedbackNotice {
                    message: self.translator.t("settings.saved_notice").to_string(),
                    tone: Tone::Success,
                });
                info!("saved settings.toml");
                if qemu_changed {
                    self.trigger_qemu_scan(cx);
                }
            }
            Err(err) => {
                self.settings_notice = Some(FeedbackNotice {
                    message: err.to_string(),
                    tone: Tone::Danger,
                });
            }
        }
        cx.notify();
    }

    pub fn reset_draft_settings(&mut self, cx: &mut Context<Self>) {
        let default_machines = self.services.platform.directories().machines_dir.clone();
        self.draft_settings = AppSettings::with_default_machines_dir(default_machines);
        self.translator = Translator::new(self.draft_settings.language);
        self.settings_notice = Some(FeedbackNotice {
            message: self.translator.t("settings.reset_notice").to_string(),
            tone: Tone::Info,
        });
        cx.notify();
    }

    pub fn trigger_qemu_scan(&mut self, cx: &mut Context<Self>) {
        self.engine_state = EngineScanState::Scanning;
        let detector = self.services.qemu_detector.clone();
        let settings = self.saved_settings.clone();

        cx.spawn(async move |this, cx| {
            let report = cx
                .background_executor()
                .spawn(async move { detector.detect(&settings) })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.engine_state = EngineScanState::Completed(report);
                cx.notify();
            });
        })
        .detach();

        cx.notify();
    }

    pub fn trigger_runtime_install(&mut self, cx: &mut Context<Self>) {
        if matches!(self.runtime_state, RuntimeActionState::Running(_)) {
            return;
        }

        self.runtime_state =
            RuntimeActionState::Running(self.translator.t("downloads.status_scanning").to_string());
        let runtime_manager = self.services.runtime_manager.clone();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    runtime_manager.install_runtime(&|stage| match stage {
                        RuntimeInstallStage::Downloading { .. }
                        | RuntimeInstallStage::VerifyingIntegrity
                        | RuntimeInstallStage::Extracting
                        | RuntimeInstallStage::Completed(_) => {}
                    })
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                match result {
                    Ok(dir) => {
                        app.runtime_state = RuntimeActionState::Succeeded(dir);
                        app.trigger_qemu_scan(cx);
                    }
                    Err(err) => {
                        app.runtime_state = RuntimeActionState::Failed(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();

        cx.notify();
    }
}

impl Render for RustQApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = ThemePalette::resolve(self.draft_settings.theme, window.appearance());

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.app_bg)
            .text_color(theme.text_primary)
            .child(views::titlebar::render_titlebar(self, &theme, window, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(views::sidebar::render_sidebar(self, &theme, cx))
                    .child(
                        div()
                            .id("main-content-scroll")
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_y_scroll()
                            .bg(theme.app_bg)
                            .child(match self.route {
                                NavRoute::Dashboard => {
                                    views::dashboard::render_dashboard(self, &theme, cx)
                                        .into_any_element()
                                }
                                NavRoute::CreateVm => {
                                    views::create_vm::render_create_vm(self, &theme, cx)
                                        .into_any_element()
                                }
                                NavRoute::Downloads => {
                                    views::downloads::render_downloads(self, &theme, cx)
                                        .into_any_element()
                                }
                                NavRoute::Settings => {
                                    views::settings::render_settings(self, &theme, cx)
                                        .into_any_element()
                                }
                            }),
                    ),
            )
    }
}
