mod display_ops;
mod inputs;
mod lifecycle_ops;
mod runtime_ops;
mod settings_ops;
mod state;

pub use state::*;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    ClipboardItem, Context, Entity, Focusable, KeyDownEvent, Render, Task, Window, WindowHandle,
    div, prelude::*,
};
use rustq_compat::{
    CompatKbStatus, CompatServices, DiagnosisReport, HostFacts, IsoFacts, QemuFacts,
    RecoverySession,
};
use rustq_core::{
    AppServices, AppSettings, Architecture, DiskInfo, HostCapabilities, IsoCatalogEntry,
    IsoImageEntry, PortProtocol, QemuDetectionReport, QemuInstallation, RuntimeInstallPlan,
    ThemeMode, VmRunState, VmSnapshot, VmSpec,
};
use tracing::error;

use crate::components::{Tone, toast_overlay};
use crate::display_view::{DisplayCaptureChanged, DisplayViewEvent, VmDisplayView};
use crate::i18n::Translator;
use crate::popout_display::PopoutDisplayWindow;
use crate::text_input::TextInput;
use crate::theme::{ThemePalette, Tokens};
use crate::views::display_menu::DisplayMenuCategory;
use crate::views::{self, NavRoute};

use self::inputs::build_app_inputs;

/// Root GPUI entity managing navigation, settings, VM catalog, and async QEMU/runtime tasks.
pub struct RustQApp {
    pub services: AppServices,
    pub compat: CompatServices,
    pub host_facts: HostFacts,
    pub qemu_facts: HashMap<(PathBuf, Architecture), QemuFacts>,
    pub probing_qemu_archs: HashSet<Architecture>,
    pub iso_facts_cache: HashMap<PathBuf, IsoFacts>,
    pub active_launches: HashMap<String, ActiveVmLaunch>,
    pub vm_diagnoses: HashMap<String, DiagnosisReport>,
    pub vm_recovery_sessions: HashMap<String, RecoverySession>,
    pub active_recovery_trial: Option<ActiveRecoveryTrial>,
    pub kb_status: CompatKbStatus,
    pub kb_sync_busy: bool,
    pub show_decision_trace: bool,
    pub expanded_preflight_details: HashSet<String>,
    pub expanded_iso_details: HashSet<String>,
    pub capabilities: HostCapabilities,
    pub route: NavRoute,
    pub saved_settings: AppSettings,
    pub draft_settings: AppSettings,
    pub translator: Translator,
    pub engine_state: EngineScanState,
    pub install_plan: Option<RuntimeInstallPlan>,
    pub runtime_state: RuntimeActionState,
    pub manifest_refresh_busy: bool,
    pub manifest_notice: Option<FeedbackNotice>,
    pub settings_notice: Option<FeedbackNotice>,
    pub machines: Vec<VmSpec>,
    pub running_vm_ids: HashSet<String>,
    pub paused_vm_ids: HashSet<String>,
    pub shutting_down_vm_ids: HashSet<String>,
    pub selected_vm_id: Option<String>,
    pub active_vm_tab: VmDetailTab,
    pub inventory_filter_input: Entity<TextInput>,
    pub vm_logs_cache: Vec<String>,
    pub fwd_protocol: PortProtocol,
    pub fwd_host_port_input: Entity<TextInput>,
    pub fwd_guest_port_input: Entity<TextInput>,
    pub fwd_label_input: Entity<TextInput>,
    pub qemu_arg_input: Entity<TextInput>,
    pub show_vm_command: bool,
    pub advanced_stage_collapsed: bool,
    pub advanced_stage_anim_epoch: u64,
    pub advanced_stage_animating: bool,
    advanced_stage_anim_task: Option<Task<()>>,
    pub compat_popover_open: bool,
    pub quick_specs_popover_open: bool,
    pub editing_vm: Option<VmSpec>,
    pub confirm_delete_vm_id: Option<String>,
    pub dashboard_notice: Option<FeedbackNotice>,
    pub selected_disk_info: Option<DiskInfo>,
    pub selected_snapshots: Vec<VmSnapshot>,
    pub storage_inspect_busy: bool,
    pub disk_op_busy: bool,
    pub snapshot_name_input: Entity<TextInput>,
    pub resize_disk_input: Entity<TextInput>,
    pub extra_disk_size_input: Entity<TextInput>,
    pub clone_vm_name_input: Entity<TextInput>,
    pub vm_draft: VmDraft,
    pub vm_name_input: Entity<TextInput>,
    pub show_create_advanced: bool,
    pub create_vm_show_command: bool,
    pub create_vm_busy: bool,
    pub create_vm_notice: Option<FeedbackNotice>,
    pub create_cpu_input: Entity<TextInput>,
    pub create_ram_input: Entity<TextInput>,
    pub create_disk_input: Entity<TextInput>,
    pub edit_cpu_input: Entity<TextInput>,
    pub edit_ram_input: Entity<TextInput>,
    pub settings_cpu_input: Entity<TextInput>,
    pub settings_ram_input: Entity<TextInput>,
    pub settings_disk_input: Entity<TextInput>,
    pub settings_tab: SettingsTab,
    pub log_filter: LogFilter,
    pub engine_alt_install_open: bool,
    pub engine_tech_details_open: bool,
    pub storage_expand_open: bool,
    pub storage_add_disk_open: bool,
    pub snapshots_new_open: bool,
    pub net_add_rule_open: bool,
    pub overview_accel_dropdown_open: bool,
    pub adv_cpu_dropdown_open: bool,
    pub net_nic_dropdown_open: bool,
    pub settings_res_dropdown_open: bool,
    pub settings_accel_dropdown_open: bool,
    pub create_res_dropdown_open: bool,
    pub create_accel_dropdown_open: bool,
    pub iso_images: Vec<IsoImageEntry>,
    pub iso_catalog: Vec<IsoCatalogEntry>,
    pub iso_catalog_loading: bool,
    pub iso_active_downloads: Vec<IsoActiveDownload>,
    pub next_iso_download_id: u64,
    pub resources_tab: ResourcesTab,
    pub iso_view_mode: IsoViewMode,
    pub create_iso_picker_open: bool,
    pub edit_iso_picker_open: bool,
    pub confirm_delete_iso_id: Option<String>,
    pub show_create_cmd_preview: bool,
    pub display_view: Entity<VmDisplayView>,
    pub popout_windows: HashMap<String, WindowHandle<PopoutDisplayWindow>>,
    popout_opening: HashSet<String>,
    pub(crate) float_dock_expanded: bool,
    float_dock_hide_task: Option<Task<()>>,
    pub(crate) float_dock_anim_epoch: u64,
    pub(crate) top_menu_expanded: bool,
    top_menu_hovered: bool,
    top_menu_hide_task: Option<Task<()>>,
    pub(crate) top_menu_anim_epoch: u64,
    pub(crate) active_display_menu: Option<DisplayMenuCategory>,
    pub active_toast: Option<FeedbackNotice>,
    toast_dismiss_task: Option<Task<()>>,
}

impl RustQApp {
    pub fn new(services: AppServices, compat: CompatServices, cx: &mut Context<Self>) -> Self {
        let host_facts = compat.host_facts.host_facts();
        let kb_status = compat
            .kb_syncer
            .as_ref()
            .map(|syncer| syncer.status())
            .unwrap_or_default();
        let iso_catalog = services.iso_manager.catalog_entries().unwrap_or_default();
        let capabilities = services.platform.capabilities();
        let saved_settings = services.settings_repo.load().unwrap_or_else(|err| {
            error!("failed to load settings.toml, falling back to defaults: {err}");
            AppSettings::with_default_machines_dir(
                services.platform.directories().machines_dir.clone(),
            )
        });
        let translator = Translator::new(saved_settings.language);
        let mut install_plan = services.runtime_manager.current_install_plan().ok();
        if let Some(ref mut plan) = install_plan {
            plan.destination_dir = services
                .platform
                .runtime_dir_for(saved_settings.runtime_install_location);
        }
        let vm_draft = VmDraft::from_settings(&saved_settings, capabilities.default_architecture());
        let inputs = build_app_inputs(&saved_settings, &vm_draft, &translator, cx);

        let display_view = cx.new(VmDisplayView::new);
        cx.subscribe(
            &display_view,
            |this, _view, event: &DisplayViewEvent, cx| match event {
                DisplayViewEvent::RequestExpand => {
                    if let Some(vm_id) = this.selected_vm_id.clone() {
                        this.open_vm_display(vm_id, cx);
                    }
                }
            },
        )
        .detach();
        cx.subscribe(&display_view, |_, _, _: &DisplayCaptureChanged, cx| {
            cx.notify();
        })
        .detach();

        let initial_vm_id = saved_settings.last_selected_vm_id.clone();
        let initial_vm_tab = saved_settings
            .last_vm_tab
            .as_deref()
            .and_then(VmDetailTab::parse)
            .unwrap_or(VmDetailTab::General);

        let mut app = Self {
            services,
            compat,
            host_facts,
            qemu_facts: HashMap::new(),
            probing_qemu_archs: HashSet::new(),
            iso_facts_cache: HashMap::new(),
            active_launches: HashMap::new(),
            vm_diagnoses: HashMap::new(),
            vm_recovery_sessions: HashMap::new(),
            active_recovery_trial: None,
            kb_status,
            kb_sync_busy: false,
            show_decision_trace: false,
            expanded_preflight_details: HashSet::new(),
            expanded_iso_details: HashSet::new(),
            capabilities,
            route: NavRoute::Dashboard,
            draft_settings: saved_settings.clone(),
            saved_settings,
            translator,
            engine_state: EngineScanState::Scanning,
            install_plan,
            runtime_state: RuntimeActionState::Idle,
            manifest_refresh_busy: false,
            manifest_notice: None,
            settings_notice: None,
            machines: Vec::new(),
            running_vm_ids: HashSet::new(),
            paused_vm_ids: HashSet::new(),
            shutting_down_vm_ids: HashSet::new(),
            selected_vm_id: initial_vm_id,
            active_vm_tab: initial_vm_tab,
            inventory_filter_input: inputs.inventory_filter_input,
            vm_logs_cache: Vec::new(),
            fwd_protocol: PortProtocol::Tcp,
            fwd_host_port_input: inputs.fwd_host_port_input,
            fwd_guest_port_input: inputs.fwd_guest_port_input,
            fwd_label_input: inputs.fwd_label_input,
            qemu_arg_input: inputs.qemu_arg_input,
            show_vm_command: false,
            advanced_stage_collapsed: false,
            advanced_stage_anim_epoch: 0,
            advanced_stage_animating: false,
            advanced_stage_anim_task: None,
            compat_popover_open: false,
            quick_specs_popover_open: false,
            editing_vm: None,
            confirm_delete_vm_id: None,
            dashboard_notice: None,
            selected_disk_info: None,
            selected_snapshots: Vec::new(),
            storage_inspect_busy: false,
            disk_op_busy: false,
            snapshot_name_input: inputs.snapshot_name_input,
            resize_disk_input: inputs.resize_disk_input,
            extra_disk_size_input: inputs.extra_disk_size_input,
            clone_vm_name_input: inputs.clone_vm_name_input,
            vm_draft,
            vm_name_input: inputs.vm_name_input,
            show_create_advanced: false,
            create_vm_show_command: false,
            create_vm_busy: false,
            create_vm_notice: None,
            create_cpu_input: inputs.create_cpu_input,
            create_ram_input: inputs.create_ram_input,
            create_disk_input: inputs.create_disk_input,
            edit_cpu_input: inputs.edit_cpu_input,
            edit_ram_input: inputs.edit_ram_input,
            settings_cpu_input: inputs.settings_cpu_input,
            settings_ram_input: inputs.settings_ram_input,
            settings_disk_input: inputs.settings_disk_input,
            settings_tab: SettingsTab::General,
            log_filter: LogFilter::All,
            engine_alt_install_open: false,
            engine_tech_details_open: false,
            storage_expand_open: false,
            storage_add_disk_open: false,
            snapshots_new_open: false,
            net_add_rule_open: false,
            overview_accel_dropdown_open: false,
            adv_cpu_dropdown_open: false,
            net_nic_dropdown_open: false,
            settings_res_dropdown_open: false,
            settings_accel_dropdown_open: false,
            create_res_dropdown_open: false,
            create_accel_dropdown_open: false,
            iso_images: Vec::new(),
            iso_catalog,
            iso_catalog_loading: false,
            iso_active_downloads: Vec::new(),
            next_iso_download_id: 1,
            resources_tab: ResourcesTab::IsoImages,
            iso_view_mode: IsoViewMode::Local,
            create_iso_picker_open: false,
            edit_iso_picker_open: false,
            confirm_delete_iso_id: None,
            show_create_cmd_preview: false,
            display_view,
            popout_windows: HashMap::new(),
            popout_opening: HashSet::new(),
            float_dock_expanded: false,
            float_dock_hide_task: None,
            float_dock_anim_epoch: 0,
            top_menu_expanded: false,
            top_menu_hovered: false,
            top_menu_hide_task: None,
            top_menu_anim_epoch: 0,
            active_display_menu: None,
            active_toast: None,
            toast_dismiss_task: None,
        };

        if !app.saved_settings.advanced_mode {
            app.ensure_simple_mode_tab();
        }
        app.trigger_qemu_scan(cx);
        app.refresh_machines(cx);
        app.refresh_iso_images(cx);
        app.start_process_monitor(cx);
        app.trigger_kb_sync(true, cx);
        app.refresh_runtime_manifest_silent(cx);
        app
    }

    /// Polls active QEMU child processes every 2 seconds off the UI thread and notifies
    /// the UI only when the running set changes (e.g. if a user closes a QEMU window).
    fn start_process_monitor(&self, cx: &mut Context<Self>) {
        let runner = self.services.vm_runner.clone();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let live_ids: HashSet<String> = runner.running_vm_ids().into_iter().collect();
                let mut paused_ids = HashSet::new();
                for id in &live_ids {
                    if runner.vm_run_state(id) == VmRunState::Paused {
                        paused_ids.insert(id.clone());
                    }
                }
                let updated = this.update(cx, |app, cx| {
                    let mut changed = false;
                    if app.running_vm_ids != live_ids || app.paused_vm_ids != paused_ids {
                        let exited_ids: Vec<String> =
                            app.running_vm_ids.difference(&live_ids).cloned().collect();
                        app.running_vm_ids = live_ids;
                        app.paused_vm_ids = paused_ids;
                        app.shutting_down_vm_ids
                            .retain(|id| app.running_vm_ids.contains(id));
                        for exited_id in exited_ids {
                            let unexpected = app
                                .active_launches
                                .get(&exited_id)
                                .is_some_and(|l| !l.user_stopped);
                            if unexpected {
                                app.invalidate_recovery_trial_on_unexpected_exit(&exited_id);
                                app.diagnose_vm(&exited_id, cx);
                            } else if app.selected_vm_id.as_deref() == Some(exited_id.as_str()) {
                                app.dashboard_notice = None;
                            }
                            if app.selected_vm_id.as_deref() == Some(exited_id.as_str()) {
                                app.reset_float_dock();
                                app.reset_top_display_menu();
                            }
                        }
                        app.close_stale_popout_windows(cx);
                        app.sync_display_preview(cx);
                        changed = true;
                    }
                    if let Some(vm) = app.selected_vm() {
                        let fresh_logs = app.services.vm_runner.vm_logs(&vm.id);
                        if app.vm_logs_cache != fresh_logs {
                            app.vm_logs_cache = fresh_logs;
                            changed = true;
                        }
                    }
                    if changed {
                        cx.notify();
                    }
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn detected_qemu(&self) -> Option<&QemuInstallation> {
        match &self.engine_state {
            EngineScanState::Completed(QemuDetectionReport::Found(inst)) => Some(inst),
            _ => None,
        }
    }

    pub fn selected_vm(&self) -> Option<&VmSpec> {
        if let Some(id) = &self.selected_vm_id
            && let Some(vm) = self.machines.iter().find(|m| &m.id == id)
        {
            return Some(vm);
        }
        self.machines.first()
    }

    /// Resolves the active UI color palette for the given window's system appearance.
    pub fn active_theme(&self, window: &Window) -> ThemePalette {
        ThemePalette::resolve(self.draft_settings.theme, window.appearance())
    }

    /// Shows a transient floating toast notification in the bottom-right corner for ~3.2 s.
    pub fn push_toast(&mut self, message: impl Into<String>, tone: Tone, cx: &mut Context<Self>) {
        self.active_toast = Some(FeedbackNotice {
            message: message.into(),
            tone,
        });
        self.toast_dismiss_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(3200))
                .await;
            let _ = this.update(cx, |app, cx| {
                app.toast_dismiss_task = None;
                if app.active_toast.is_some() {
                    app.active_toast = None;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    /// Manually dismisses the active floating toast notification, if any.
    pub fn dismiss_toast(&mut self, cx: &mut Context<Self>) {
        self.toast_dismiss_task = None;
        if self.active_toast.take().is_some() {
            cx.notify();
        }
    }

    /// Registers a window activation observer so losing focus closes the top display menu
    /// and collapses the floating pill after the grace period.
    pub fn observe_main_window_activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.top_menu_hovered = false;
                this.close_display_menu(cx);
            }
        })
        .detach();
    }

    /// Toggles immediately between Dark and Light themes from the sidebar icon button.
    pub fn toggle_theme_quick(&mut self, window: &Window, cx: &mut Context<Self>) {
        let currently_dark =
            ThemePalette::resolve(self.draft_settings.theme, window.appearance()).is_dark;
        let next = if currently_dark {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        self.draft_settings.theme = next;
        self.saved_settings.theme = next;
        let _ = self.services.settings_repo.save(&self.saved_settings);
        cx.notify();
    }

    pub fn copy_to_clipboard(
        &mut self,
        text: String,
        notice: String,
        for_create_vm: bool,
        cx: &mut Context<Self>,
    ) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        if for_create_vm {
            self.create_vm_notice = None;
        } else {
            self.dashboard_notice = None;
        }
        self.push_toast(notice, Tone::Info, cx);
    }

    pub fn navigate(&mut self, route: NavRoute, cx: &mut Context<Self>) {
        self.route = route;
        self.compat_popover_open = false;
        self.quick_specs_popover_open = false;
        self.create_iso_picker_open = false;
        self.edit_iso_picker_open = false;
        self.confirm_delete_vm_id = None;
        self.confirm_delete_iso_id = None;
        if route != NavRoute::Dashboard {
            self.editing_vm = None;
            self.reset_float_dock();
            self.reset_top_display_menu();
            self.sync_display_preview(cx);
        } else {
            self.sync_running_vms(cx);
        }
        if route == NavRoute::Resources {
            self.refresh_iso_images(cx);
            if self.iso_view_mode == IsoViewMode::Catalog {
                self.maybe_auto_refresh_iso_catalog(cx);
            }
        }
        cx.notify();
    }
}

impl Render for RustQApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.active_theme(window);
        let name_slug = slugify_preview(self.vm_name_input.read(cx).value());
        self.vm_name_input.update(cx, |input, _| {
            input.set_theme(theme);
            input.set_right_suffix(Some(name_slug));
        });
        self.inventory_filter_input
            .update(cx, |input, _| input.set_theme(theme));
        for input in [
            &self.create_cpu_input,
            &self.create_ram_input,
            &self.create_disk_input,
            &self.edit_cpu_input,
            &self.edit_ram_input,
            &self.settings_cpu_input,
            &self.settings_ram_input,
            &self.settings_disk_input,
            &self.snapshot_name_input,
            &self.resize_disk_input,
            &self.extra_disk_size_input,
            &self.clone_vm_name_input,
            &self.fwd_host_port_input,
            &self.fwd_guest_port_input,
            &self.fwd_label_input,
            &self.qemu_arg_input,
        ] {
            input.update(cx, |inp, _| inp.set_theme(theme));
        }

        let dismiss_entity = cx.entity().clone();
        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.app_bg)
            .text_color(theme.text_primary)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.display_view.read(cx).is_captured() {
                    return;
                }
                let mods = event.keystroke.modifiers;
                if event.keystroke.key.as_str() == "escape" {
                    this.close_popovers(cx);
                    return;
                }
                if mods.control || mods.platform {
                    match event.keystroke.key.as_str() {
                        "k" => {
                            let handle = this.inventory_filter_input.read(cx).focus_handle(cx);
                            window.focus(&handle, cx);
                        }
                        "n" => this.navigate(NavRoute::CreateVm, cx),
                        "," => this.navigate(NavRoute::Settings, cx),
                        "1" if this.route == NavRoute::Dashboard
                            && this.saved_settings.advanced_mode =>
                        {
                            this.set_vm_tab(VmDetailTab::General, cx)
                        }
                        "2" if this.route == NavRoute::Dashboard
                            && this.saved_settings.advanced_mode =>
                        {
                            this.set_vm_tab(VmDetailTab::Hardware, cx)
                        }
                        "3" if this.route == NavRoute::Dashboard
                            && this.saved_settings.advanced_mode =>
                        {
                            this.set_vm_tab(VmDetailTab::Storage, cx)
                        }
                        "4" if this.route == NavRoute::Dashboard
                            && this.saved_settings.advanced_mode =>
                        {
                            this.set_vm_tab(VmDetailTab::Snapshots, cx)
                        }
                        "5" if this.route == NavRoute::Dashboard
                            && this.saved_settings.advanced_mode =>
                        {
                            this.set_vm_tab(VmDetailTab::Network, cx)
                        }
                        "6" if this.route == NavRoute::Dashboard
                            && this.saved_settings.advanced_mode =>
                        {
                            this.set_vm_tab(VmDetailTab::Logs, cx)
                        }
                        "1" => this.navigate(NavRoute::Dashboard, cx),
                        "2" => this.navigate(NavRoute::CreateVm, cx),
                        "3" => this.navigate(NavRoute::Downloads, cx),
                        _ => {}
                    }
                }
            }))
            .child(views::titlebar::render_titlebar(self, &theme, window, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .px(Tokens::WINDOW_PADDING)
                    .pb(Tokens::WINDOW_PADDING)
                    .gap(Tokens::WORKSPACE_GAP)
                    .child(views::sidebar::render_sidebar(self, &theme, cx))
                    .child(
                        if matches!(self.route, NavRoute::Dashboard | NavRoute::CreateVm) {
                            div()
                                .flex_1()
                                .min_w_0()
                                .min_h_0()
                                .flex()
                                .flex_col()
                                .child(match self.route {
                                    NavRoute::Dashboard => {
                                        views::dashboard::render_dashboard(self, &theme, cx)
                                            .into_any_element()
                                    }
                                    NavRoute::CreateVm => {
                                        views::create_vm::render_create_vm(self, &theme, cx)
                                            .into_any_element()
                                    }
                                    _ => div().into_any_element(),
                                })
                                .into_any_element()
                        } else {
                            div()
                                .id("main-content-scroll")
                                .flex_1()
                                .min_w_0()
                                .min_h_0()
                                .overflow_y_scroll()
                                .child(match self.route {
                                    NavRoute::Resources => {
                                        views::resources::render_resources(self, &theme, cx)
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
                                    NavRoute::Dashboard | NavRoute::CreateVm => {
                                        div().into_any_element()
                                    }
                                })
                                .into_any_element()
                        },
                    ),
            )
            .when_some(self.active_toast.as_ref(), |el, toast| {
                let entity = dismiss_entity.clone();
                el.child(toast_overlay(
                    toast.message.clone(),
                    toast.tone,
                    &theme,
                    move |_, cx| {
                        entity.update(cx, |this, cx| this.dismiss_toast(cx));
                    },
                ))
            })
    }
}
