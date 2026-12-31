use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui::{
    Bounds, ClipboardItem, Context, Entity, Focusable, KeyDownEvent, PathPromptOptions, Render,
    Task, TitlebarOptions, Window, WindowBounds, WindowHandle, WindowOptions, div, prelude::*, px,
    size,
};
use rustq_compat::{
    AccelBits, AttemptOutcome, BinaryFingerprint, CompatKbStatus, CompatRequest, CompatResolution,
    CompatServices, DeviceBits, DiagnosisReport, DiagnosticSeverity, DisplayBits, HostFacts,
    IsoFacts, LaunchPlan, LaunchReadiness, ProbeCompleteness, QemuFacts, RecoverySession, SemVer,
    TpmBackendBits,
};
use rustq_core::{
    AcceleratorKind, AppServices, AppSettings, Architecture, BootOrder, CreateVmRequest,
    DiskFormat, DiskInfo, DisplayWindowMode, FirmwareMode, GuestOsProfile, HostCapabilities,
    IsoCatalogEntry, IsoDownloadStage, IsoImageEntry, IsoStorageLocation, NetworkConfig,
    PortProtocol, QemuDetectionReport, QemuInstallation, Resolution, RuntimeInstallLocation,
    RuntimeInstallPlan, RuntimeInstallStage, SecurityConfig, ThemeMode, VmPreset, VmRunState,
    VmSnapshot, VmSpec,
};
use tracing::{error, info};

use crate::components::{Tone, toast_overlay};
use crate::display_view::{DisplayCaptureChanged, DisplayViewEvent, VmDisplayView};
use crate::i18n::Translator;
use crate::popout_display::{PopoutDisplayConfig, PopoutDisplayWindow};
use crate::text_input::TextInput;
use crate::theme::{ThemePalette, Tokens};
use crate::views::display_menu::{DisplayMenuCategory, TOP_MENU_BEZEL_HEIGHT, TOP_MENU_HIDE_DELAY};
use crate::views::display_toolbar::DISPLAY_TOOLBAR_HEIGHT;
use crate::views::{self, NavRoute};

#[derive(Debug, Clone)]
pub enum EngineScanState {
    Scanning,
    Completed(QemuDetectionReport),
}

#[derive(Debug, Clone)]
pub enum RuntimeActionState {
    Idle,
    Running(RuntimeInstallStage),
    Succeeded(PathBuf),
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VmDetailTab {
    General,
    Hardware,
    Storage,
    Snapshots,
    Network,
    Logs,
    Advanced,
}

impl VmDetailTab {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Hardware => "hardware",
            Self::Storage => "storage",
            Self::Snapshots => "snapshots",
            Self::Network => "network",
            Self::Logs => "logs",
            Self::Advanced => "advanced",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "general" => Some(Self::General),
            "hardware" => Some(Self::Hardware),
            "storage" => Some(Self::Storage),
            "snapshots" => Some(Self::Snapshots),
            "network" => Some(Self::Network),
            "logs" => Some(Self::Logs),
            "advanced" => Some(Self::Advanced),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    EnginePaths,
    Compatibility,
    Defaults,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResourcesTab {
    #[default]
    IsoImages,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IsoViewMode {
    #[default]
    Local,
    Catalog,
}

#[derive(Debug, Clone)]
pub struct IsoActiveDownload {
    pub download_id: u64,
    pub catalog_id: String,
    pub stage: IsoDownloadStage,
    pub cancel: Arc<AtomicBool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LogFilter {
    #[default]
    All,
    WarningsErrors,
    System,
}

#[derive(Debug, Clone)]
pub struct FeedbackNotice {
    pub message: String,
    pub tone: Tone,
}

#[derive(Debug, Clone)]
pub struct ActiveVmLaunch {
    pub plan: LaunchPlan,
    pub resolution: CompatResolution,
    pub started_at: Instant,
    pub user_stopped: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryTrialState {
    Starting,
    Running,
    Failed,
}

#[derive(Debug, Clone)]
pub struct ActiveRecoveryTrial {
    pub vm_id: String,
    pub candidate_label: String,
    pub candidate_spec: VmSpec,
    pub state: RecoveryTrialState,
}

impl ActiveRecoveryTrial {
    pub fn can_commit(&self) -> bool {
        self.state == RecoveryTrialState::Running
    }
}

#[derive(Debug, Clone)]
pub struct VmDraft {
    pub architecture: Architecture,
    pub cpu_cores: u16,
    pub memory_mib: u32,
    pub disk_format: DiskFormat,
    pub disk_size_gib: u32,
    pub iso_path: Option<PathBuf>,
    pub accelerator: AcceleratorKind,
    pub guest_resolution: Resolution,
    pub auto_guest_resolution: bool,
    pub firmware: FirmwareMode,
    pub boot_order: BootOrder,
    pub network: NetworkConfig,
    pub security: SecurityConfig,
    pub active_preset: Option<VmPreset>,
    pub guest_os: GuestOsProfile,
}

impl VmDraft {
    pub fn from_settings(s: &AppSettings, host_arch: Architecture) -> Self {
        Self {
            architecture: host_arch,
            cpu_cores: s.default_cpu_cores,
            memory_mib: s.default_memory_mib,
            disk_format: s.default_disk_format,
            disk_size_gib: s.default_disk_size_gib,
            iso_path: None,
            accelerator: s.preferred_accelerator,
            guest_resolution: s.guest_resolution,
            auto_guest_resolution: s.auto_guest_resolution,
            firmware: FirmwareMode::Bios,
            boot_order: BootOrder::DiskThenIso,
            network: NetworkConfig::default(),
            security: SecurityConfig::default(),
            active_preset: None,
            guest_os: GuestOsProfile::Generic,
        }
    }
}

/// Computes a clean lowercase kebab-case slug for live preview in the Create VM input.
pub fn slugify_preview(name: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "vm-slug".to_string()
    } else {
        trimmed
    }
}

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
        let initial_placeholder = translator.t("create_vm.name_placeholder").to_string();
        let filter_placeholder = translator.t("dashboard.filter_placeholder").to_string();

        let vm_name_input = cx.new(|cx| {
            TextInput::new(
                "create-vm-name-input",
                "",
                initial_placeholder,
                ThemePalette::dark(),
                cx,
            )
        });
        let inventory_filter_input = cx.new(|cx| {
            TextInput::new(
                "inventory-filter-input",
                "",
                filter_placeholder,
                ThemePalette::dark(),
                cx,
            )
            .with_compact(true)
        });

        let app_weak = cx.entity().downgrade();

        let create_cpu_input = {
            let weak = app_weak.clone();
            let initial = vm_draft.cpu_cores.to_string();
            cx.new(|cx| {
                TextInput::new("create-cpu-input", initial, "4", ThemePalette::dark(), cx)
                    .with_numeric_pill("vCPU")
                    .with_on_change(move |text, _, cx| {
                        if let Ok(val) = text.parse::<u16>()
                            && (1..=128).contains(&val)
                        {
                            let _ = weak.update(cx, |app, cx| {
                                app.update_vm_draft(|d| d.cpu_cores = val, cx);
                            });
                        }
                    })
            })
        };

        let create_ram_input = {
            let weak = app_weak.clone();
            let initial = (vm_draft.memory_mib / 1024).max(1).to_string();
            cx.new(|cx| {
                TextInput::new("create-ram-input", initial, "4", ThemePalette::dark(), cx)
                    .with_numeric_pill("GB")
                    .with_on_change(move |text, _, cx| {
                        if let Ok(gib) = text.parse::<u32>()
                            && (1..=256).contains(&gib)
                        {
                            let _ = weak.update(cx, |app, cx| {
                                app.update_vm_draft(|d| d.memory_mib = gib * 1024, cx);
                            });
                        }
                    })
            })
        };

        let create_disk_input = {
            let weak = app_weak.clone();
            let initial = vm_draft.disk_size_gib.to_string();
            cx.new(|cx| {
                TextInput::new("create-disk-input", initial, "40", ThemePalette::dark(), cx)
                    .with_numeric_pill("GB")
                    .with_on_change(move |text, _, cx| {
                        if let Ok(gib) = text.parse::<u32>()
                            && (1..=16_384).contains(&gib)
                        {
                            let _ = weak.update(cx, |app, cx| {
                                app.update_vm_draft(|d| d.disk_size_gib = gib, cx);
                            });
                        }
                    })
            })
        };

        let edit_cpu_input = {
            let weak = app_weak.clone();
            cx.new(|cx| {
                TextInput::new("edit-cpu-input", "4", "4", ThemePalette::dark(), cx)
                    .with_numeric_pill("vCPU")
                    .with_on_change(move |text, _, cx| {
                        if let Ok(val) = text.parse::<u16>()
                            && (1..=128).contains(&val)
                        {
                            let _ = weak.update(cx, |app, cx| {
                                app.apply_hardware_edit_from_input(|s| s.cpu_cores = val, cx);
                            });
                        }
                    })
            })
        };

        let edit_ram_input = {
            let weak = app_weak.clone();
            cx.new(|cx| {
                TextInput::new("edit-ram-input", "4", "4", ThemePalette::dark(), cx)
                    .with_numeric_pill("GB")
                    .with_on_change(move |text, _, cx| {
                        if let Ok(gib) = text.parse::<u32>()
                            && (1..=256).contains(&gib)
                        {
                            let _ = weak.update(cx, |app, cx| {
                                app.apply_hardware_edit_from_input(
                                    |s| s.memory_mib = gib * 1024,
                                    cx,
                                );
                            });
                        }
                    })
            })
        };

        let settings_cpu_input = {
            let weak = app_weak.clone();
            let initial = saved_settings.default_cpu_cores.to_string();
            cx.new(|cx| {
                TextInput::new("settings-cpu-input", initial, "4", ThemePalette::dark(), cx)
                    .with_numeric_pill("vCPU")
                    .with_on_change(move |text, _, cx| {
                        if let Ok(val) = text.parse::<u16>()
                            && (1..=128).contains(&val)
                        {
                            let _ = weak.update(cx, |app, cx| {
                                app.update_draft(|s| s.default_cpu_cores = val, cx);
                            });
                        }
                    })
            })
        };

        let settings_ram_input = {
            let weak = app_weak.clone();
            let initial = (saved_settings.default_memory_mib / 1024)
                .max(1)
                .to_string();
            cx.new(|cx| {
                TextInput::new("settings-ram-input", initial, "4", ThemePalette::dark(), cx)
                    .with_numeric_pill("GB")
                    .with_on_change(move |text, _, cx| {
                        if let Ok(gib) = text.parse::<u32>()
                            && (1..=256).contains(&gib)
                        {
                            let _ = weak.update(cx, |app, cx| {
                                app.update_draft(|s| s.default_memory_mib = gib * 1024, cx);
                            });
                        }
                    })
            })
        };

        let snapshot_placeholder = translator.t("dashboard.snapshots_placeholder").to_string();
        let snapshot_name_input = cx.new(|cx| {
            TextInput::new(
                "snapshot-name-input",
                "",
                snapshot_placeholder,
                ThemePalette::dark(),
                cx,
            )
        });
        let resize_disk_input = cx.new(|cx| {
            TextInput::new("resize-disk-input", "50", "50", ThemePalette::dark(), cx)
                .with_numeric_pill("GB")
        });
        let extra_disk_size_input = cx.new(|cx| {
            TextInput::new(
                "extra-disk-size-input",
                "20",
                "20",
                ThemePalette::dark(),
                cx,
            )
            .with_numeric_pill("GB")
        });
        let clone_placeholder = translator.t("dashboard.clone_vm_placeholder").to_string();
        let fwd_host_port_input = cx.new(|cx| {
            TextInput::new("fwd-host-port", "", "2222", ThemePalette::dark(), cx).with_compact(true)
        });
        let fwd_guest_port_input = cx.new(|cx| {
            TextInput::new("fwd-guest-port", "", "22", ThemePalette::dark(), cx).with_compact(true)
        });
        let fwd_label_input = cx.new(|cx| {
            TextInput::new("fwd-label", "", "SSH", ThemePalette::dark(), cx).with_compact(true)
        });
        let qemu_arg_placeholder = translator
            .t("dashboard.adv_extra_args_placeholder")
            .to_string();
        let qemu_arg_input = cx.new(|cx| {
            TextInput::new(
                "qemu-extra-arg-input",
                "",
                qemu_arg_placeholder,
                ThemePalette::dark(),
                cx,
            )
            .with_compact(true)
        });

        let clone_vm_name_input = cx.new(|cx| {
            TextInput::new(
                "clone-vm-name-input",
                "",
                clone_placeholder,
                ThemePalette::dark(),
                cx,
            )
        });

        let settings_disk_input = {
            let weak = app_weak;
            let initial = saved_settings.default_disk_size_gib.to_string();
            cx.new(|cx| {
                TextInput::new(
                    "settings-disk-input",
                    initial,
                    "40",
                    ThemePalette::dark(),
                    cx,
                )
                .with_numeric_pill("GB")
                .with_on_change(move |text, _, cx| {
                    if let Ok(gib) = text.parse::<u32>()
                        && (4..=16_384).contains(&gib)
                    {
                        let _ = weak.update(cx, |app, cx| {
                            app.update_draft(|s| s.default_disk_size_gib = gib, cx);
                        });
                    }
                })
            })
        };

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
            inventory_filter_input,
            vm_logs_cache: Vec::new(),
            fwd_protocol: PortProtocol::Tcp,
            fwd_host_port_input,
            fwd_guest_port_input,
            fwd_label_input,
            qemu_arg_input,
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
            snapshot_name_input,
            resize_disk_input,
            extra_disk_size_input,
            clone_vm_name_input,
            vm_draft,
            vm_name_input,
            show_create_advanced: false,
            create_vm_show_command: false,
            create_vm_busy: false,
            create_vm_notice: None,
            create_cpu_input,
            create_ram_input,
            create_disk_input,
            edit_cpu_input,
            edit_ram_input,
            settings_cpu_input,
            settings_ram_input,
            settings_disk_input,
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

    /// Updates hover state for the embedded floating action dock with a 300 ms hide grace period.
    pub fn set_float_dock_hover(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if hovered {
            self.float_dock_hide_task = None;
            if !self.float_dock_expanded {
                self.float_dock_expanded = true;
                self.float_dock_anim_epoch = self.float_dock_anim_epoch.wrapping_add(1);
                cx.notify();
            }
        } else {
            if !self.float_dock_expanded {
                self.float_dock_hide_task = None;
                return;
            }
            self.float_dock_hide_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
                let _ = this.update(cx, |app, cx| {
                    app.float_dock_hide_task = None;
                    if app.float_dock_expanded {
                        app.float_dock_expanded = false;
                        cx.notify();
                    }
                });
            }));
        }
    }

    /// Immediately collapses the embedded floating action dock and cancels any pending hide timer.
    pub(crate) fn reset_float_dock(&mut self) {
        self.float_dock_hide_task = None;
        self.float_dock_expanded = false;
    }

    fn schedule_top_menu_hide(&mut self, cx: &mut Context<Self>) {
        if !self.top_menu_expanded || self.active_display_menu.is_some() {
            self.top_menu_hide_task = None;
            return;
        }
        self.top_menu_hide_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOP_MENU_HIDE_DELAY).await;
            let _ = this.update(cx, |app, cx| {
                app.top_menu_hide_task = None;
                if app.top_menu_expanded
                    && !app.top_menu_hovered
                    && app.active_display_menu.is_none()
                {
                    app.top_menu_expanded = false;
                    cx.notify();
                }
            });
        }));
    }

    /// Updates hover state for the embedded top categorized display menu.
    /// Keeps the menu open while a category popover is active.
    pub fn set_top_menu_hover(&mut self, hovered: bool, cx: &mut Context<Self>) {
        self.top_menu_hovered = hovered;
        if hovered {
            self.top_menu_hide_task = None;
            if !self.top_menu_expanded {
                self.top_menu_expanded = true;
                self.top_menu_anim_epoch = self.top_menu_anim_epoch.wrapping_add(1);
                cx.notify();
            }
        } else {
            self.schedule_top_menu_hide(cx);
        }
    }

    /// Opens a category popover inside the embedded top display menu, switches directly
    /// to another category, or closes it when clicked again.
    pub fn select_display_menu_category(
        &mut self,
        category: DisplayMenuCategory,
        cx: &mut Context<Self>,
    ) {
        if self.active_display_menu == Some(category) {
            self.active_display_menu = None;
            if !self.top_menu_hovered {
                self.schedule_top_menu_hide(cx);
            }
        } else {
            self.active_display_menu = Some(category);
            self.top_menu_hide_task = None;
            self.top_menu_expanded = true;
            self.compat_popover_open = false;
            self.quick_specs_popover_open = false;
        }
        cx.notify();
    }

    /// Closes the active category popover in the embedded top display menu and
    /// schedules collapse after the grace period when the pointer is outside.
    pub fn close_display_menu(&mut self, cx: &mut Context<Self>) {
        if self.active_display_menu.is_some() {
            self.active_display_menu = None;
            if !self.top_menu_hovered {
                self.schedule_top_menu_hide(cx);
            }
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

    /// Immediately resets the embedded top display menu state and cancels any pending hide timer.
    pub(crate) fn reset_top_display_menu(&mut self) {
        self.top_menu_hide_task = None;
        self.top_menu_expanded = false;
        self.top_menu_hovered = false;
        self.active_display_menu = None;
    }

    /// Persists the active VM selection and detail tab without dirtying the Settings draft.
    pub(crate) fn persist_session_selection(&mut self) {
        let next_vm_id = self.selected_vm_id.clone();
        let next_tab = Some(self.active_vm_tab.as_str().to_string());
        if self.saved_settings.last_selected_vm_id == next_vm_id
            && self.saved_settings.last_vm_tab == next_tab
        {
            return;
        }
        self.saved_settings.last_selected_vm_id = next_vm_id.clone();
        self.saved_settings.last_vm_tab = next_tab.clone();
        self.draft_settings.last_selected_vm_id = next_vm_id;
        self.draft_settings.last_vm_tab = next_tab;
        let _ = self.services.settings_repo.save(&self.saved_settings);
    }

    pub fn select_vm(&mut self, vm_id: String, cx: &mut Context<Self>) {
        if self.selected_vm_id.as_deref() != Some(vm_id.as_str()) {
            self.selected_vm_id = Some(vm_id);
            self.persist_session_selection();
            self.reset_float_dock();
            self.reset_top_display_menu();
            self.editing_vm = None;
            self.confirm_delete_vm_id = None;
            self.show_vm_command = false;
            self.compat_popover_open = false;
            self.quick_specs_popover_open = false;
            self.edit_iso_picker_open = false;
            self.storage_expand_open = false;
            self.storage_add_disk_open = false;
            self.snapshots_new_open = false;
            self.net_add_rule_open = false;
            self.overview_accel_dropdown_open = false;
            self.adv_cpu_dropdown_open = false;
            self.net_nic_dropdown_open = false;
            self.dashboard_notice = None;
            self.selected_disk_info = None;
            self.selected_snapshots.clear();
            self.refresh_selected_vm_logs(cx);
            if matches!(
                self.active_vm_tab,
                VmDetailTab::Hardware | VmDetailTab::Storage
            ) {
                self.ensure_editing_selected_vm();
            }
            if let Some(vm) = self.selected_vm().cloned() {
                self.ensure_qemu_facts_probed(vm.architecture, cx);
                if let Some(iso) = vm.iso_path {
                    self.ensure_iso_inspected(iso, false, cx);
                }
            }
            self.sync_edit_vm_inputs(cx);
            self.sync_storage_and_clone_inputs(cx);
            self.refresh_selected_storage_metadata(cx);
            self.sync_display_preview(cx);
            cx.notify();
        }
    }

    pub fn set_vm_tab(&mut self, tab: VmDetailTab, cx: &mut Context<Self>) {
        self.active_vm_tab = tab;
        self.persist_session_selection();
        self.confirm_delete_vm_id = None;
        self.edit_iso_picker_open = false;
        self.storage_expand_open = false;
        self.storage_add_disk_open = false;
        self.snapshots_new_open = false;
        self.net_add_rule_open = false;
        self.overview_accel_dropdown_open = false;
        self.adv_cpu_dropdown_open = false;
        self.net_nic_dropdown_open = false;
        if matches!(tab, VmDetailTab::Hardware | VmDetailTab::Storage) {
            self.ensure_editing_selected_vm();
            self.sync_edit_vm_inputs(cx);
        }
        if matches!(
            tab,
            VmDetailTab::General | VmDetailTab::Storage | VmDetailTab::Snapshots
        ) {
            self.refresh_selected_storage_metadata(cx);
        }
        if tab == VmDetailTab::Advanced {
            self.sync_storage_and_clone_inputs(cx);
        }
        cx.notify();
    }

    pub fn sync_storage_and_clone_inputs(&self, cx: &mut Context<Self>) {
        if let Some(vm) = self.selected_vm() {
            let next_size = (vm.disk_size_gib.saturating_add(10)).to_string();
            let clone_name = format!("{} Clone", vm.name);
            self.resize_disk_input
                .update(cx, |input, cx| input.set_value(next_size, cx));
            self.clone_vm_name_input
                .update(cx, |input, cx| input.set_value(clone_name, cx));
        }
    }

    fn ensure_editing_selected_vm(&mut self) {
        if let Some(vm) = self.selected_vm().cloned()
            && self.editing_vm.as_ref().map(|e| e.id.as_str()) != Some(vm.id.as_str())
        {
            self.editing_vm = Some(vm);
        }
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

    /// Formats live VM uptime as `HH:MM:SS` if launch timestamp is tracked.
    pub fn format_vm_uptime(&self, vm_id: &str) -> Option<String> {
        let secs = self
            .active_launches
            .get(vm_id)?
            .started_at
            .elapsed()
            .as_secs();
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        let s = secs % 60;
        Some(format!("{h:02}:{m:02}:{s:02}"))
    }

    pub fn toggle_compat_popover(&mut self, cx: &mut Context<Self>) {
        self.compat_popover_open = !self.compat_popover_open;
        if self.compat_popover_open {
            self.quick_specs_popover_open = false;
            self.edit_iso_picker_open = false;
        }
        cx.notify();
    }

    pub fn toggle_quick_specs_popover(&mut self, cx: &mut Context<Self>) {
        self.quick_specs_popover_open = !self.quick_specs_popover_open;
        if self.quick_specs_popover_open {
            self.compat_popover_open = false;
            self.edit_iso_picker_open = false;
            self.ensure_editing_selected_vm();
            self.sync_edit_vm_inputs(cx);
        }
        cx.notify();
    }

    pub fn close_popovers(&mut self, cx: &mut Context<Self>) {
        let had_display_menu = self.active_display_menu.is_some();
        let any_open = self.compat_popover_open
            || self.quick_specs_popover_open
            || had_display_menu
            || self.overview_accel_dropdown_open
            || self.adv_cpu_dropdown_open
            || self.net_nic_dropdown_open
            || self.settings_res_dropdown_open
            || self.settings_accel_dropdown_open
            || self.create_res_dropdown_open
            || self.create_accel_dropdown_open
            || self.create_iso_picker_open
            || self.edit_iso_picker_open;
        if any_open {
            self.compat_popover_open = false;
            self.quick_specs_popover_open = false;
            self.active_display_menu = None;
            if had_display_menu && !self.top_menu_hovered {
                self.schedule_top_menu_hide(cx);
            }
            self.overview_accel_dropdown_open = false;
            self.adv_cpu_dropdown_open = false;
            self.net_nic_dropdown_open = false;
            self.settings_res_dropdown_open = false;
            self.settings_accel_dropdown_open = false;
            self.create_res_dropdown_open = false;
            self.create_accel_dropdown_open = false;
            self.create_iso_picker_open = false;
            self.edit_iso_picker_open = false;
            cx.notify();
        }
    }

    pub fn set_settings_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        self.settings_tab = tab;
        self.settings_res_dropdown_open = false;
        self.settings_accel_dropdown_open = false;
        cx.notify();
    }

    pub fn set_log_filter(&mut self, filter: LogFilter, cx: &mut Context<Self>) {
        self.log_filter = filter;
        cx.notify();
    }

    pub fn toggle_engine_alt_install(&mut self, cx: &mut Context<Self>) {
        self.engine_alt_install_open = !self.engine_alt_install_open;
        cx.notify();
    }

    pub fn toggle_engine_tech_details(&mut self, cx: &mut Context<Self>) {
        self.engine_tech_details_open = !self.engine_tech_details_open;
        cx.notify();
    }

    pub fn toggle_storage_expand(&mut self, cx: &mut Context<Self>) {
        self.storage_expand_open = !self.storage_expand_open;
        if self.storage_expand_open {
            self.storage_add_disk_open = false;
        }
        cx.notify();
    }

    pub fn toggle_storage_add_disk(&mut self, cx: &mut Context<Self>) {
        self.storage_add_disk_open = !self.storage_add_disk_open;
        if self.storage_add_disk_open {
            self.storage_expand_open = false;
        }
        cx.notify();
    }

    pub fn toggle_snapshots_new(&mut self, cx: &mut Context<Self>) {
        self.snapshots_new_open = !self.snapshots_new_open;
        cx.notify();
    }

    pub fn toggle_net_add_rule(&mut self, cx: &mut Context<Self>) {
        self.net_add_rule_open = !self.net_add_rule_open;
        cx.notify();
    }

    pub fn toggle_overview_accel_dropdown(&mut self, cx: &mut Context<Self>) {
        self.overview_accel_dropdown_open = !self.overview_accel_dropdown_open;
        cx.notify();
    }

    pub fn toggle_adv_cpu_dropdown(&mut self, cx: &mut Context<Self>) {
        self.adv_cpu_dropdown_open = !self.adv_cpu_dropdown_open;
        cx.notify();
    }

    pub fn toggle_net_nic_dropdown(&mut self, cx: &mut Context<Self>) {
        self.net_nic_dropdown_open = !self.net_nic_dropdown_open;
        cx.notify();
    }

    pub fn toggle_settings_res_dropdown(&mut self, cx: &mut Context<Self>) {
        self.settings_res_dropdown_open = !self.settings_res_dropdown_open;
        self.settings_accel_dropdown_open = false;
        cx.notify();
    }

    pub fn toggle_settings_accel_dropdown(&mut self, cx: &mut Context<Self>) {
        self.settings_accel_dropdown_open = !self.settings_accel_dropdown_open;
        self.settings_res_dropdown_open = false;
        cx.notify();
    }

    pub fn toggle_create_res_dropdown(&mut self, cx: &mut Context<Self>) {
        self.create_res_dropdown_open = !self.create_res_dropdown_open;
        self.create_accel_dropdown_open = false;
        cx.notify();
    }

    pub fn toggle_create_accel_dropdown(&mut self, cx: &mut Context<Self>) {
        self.create_accel_dropdown_open = !self.create_accel_dropdown_open;
        self.create_res_dropdown_open = false;
        cx.notify();
    }

    pub fn toggle_create_cmd_preview(&mut self, cx: &mut Context<Self>) {
        self.show_create_cmd_preview = !self.show_create_cmd_preview;
        cx.notify();
    }

    /// Returns whether the active hardware draft differs from the persisted VM spec.
    pub fn hardware_has_pending_changes(&self, vm: &VmSpec) -> bool {
        let Some(draft) = self.editing_vm.as_ref().filter(|e| e.id == vm.id) else {
            return false;
        };
        draft.cpu_cores != vm.cpu_cores
            || draft.memory_mib != vm.memory_mib
            || draft.firmware != vm.firmware
            || draft.security != vm.security
            || draft.network != vm.network
            || draft.accelerator != vm.accelerator
            || draft.architecture != vm.architecture
            || draft.guest_resolution != vm.guest_resolution
            || draft.auto_guest_resolution != vm.auto_guest_resolution
            || draft.clipboard_sharing != vm.clipboard_sharing
            || draft.iso_path != vm.iso_path
            || draft.boot_order != vm.boot_order
            || draft.qemu_tuning != vm.qemu_tuning
    }

    /// Applies an immediate hardware edit triggered from an inline `TextInput` without
    /// re-entering `sync_edit_vm_inputs` on the input currently firing `on_change`.
    pub fn apply_hardware_edit_from_input(
        &mut self,
        mutate: impl FnOnce(&mut VmSpec),
        cx: &mut Context<Self>,
    ) {
        let Some(vm) = self.selected_vm().cloned() else {
            return;
        };
        let is_running = self.running_vm_ids.contains(&vm.id);
        self.ensure_editing_selected_vm();
        if let Some(draft) = self.editing_vm.as_mut() {
            mutate(draft);
        }
        if !is_running {
            self.save_editing_vm(cx);
        } else {
            cx.notify();
        }
    }

    /// Applies an immediate hardware edit: persists directly when stopped, or stages as pending
    /// cold-edit when the VM is currently running.
    pub fn apply_tactile_hardware_edit(
        &mut self,
        mutate: impl FnOnce(&mut VmSpec),
        cx: &mut Context<Self>,
    ) {
        let Some(vm) = self.selected_vm().cloned() else {
            return;
        };
        let is_running = self.running_vm_ids.contains(&vm.id);
        self.ensure_editing_selected_vm();
        if let Some(draft) = self.editing_vm.as_mut() {
            mutate(draft);
        }
        self.sync_edit_vm_inputs(cx);
        if !is_running {
            self.save_editing_vm(cx);
        } else {
            cx.notify();
        }
    }

    /// Persists pending cold-edit hardware changes and restarts the running VM.
    pub fn apply_hardware_and_restart(&mut self, cx: &mut Context<Self>) {
        let vm_id = self.selected_vm().map(|vm| vm.id.clone());
        self.save_editing_vm(cx);
        if let Some(id) = vm_id {
            self.restart_vm(id, cx);
        }
    }

    /// Discards staged cold-edit hardware changes and restores the persisted VM spec.
    pub fn discard_hardware_changes(&mut self, cx: &mut Context<Self>) {
        if let Some(vm) = self.selected_vm().cloned() {
            self.editing_vm = Some(vm);
            self.sync_edit_vm_inputs(cx);
            cx.notify();
        }
    }

    pub fn toggle_vm_command(&mut self, cx: &mut Context<Self>) {
        self.show_vm_command = !self.show_vm_command;
        cx.notify();
    }

    pub fn toggle_advanced_stage_collapsed(&mut self, cx: &mut Context<Self>) {
        self.advanced_stage_collapsed = !self.advanced_stage_collapsed;
        let epoch = self.advanced_stage_anim_epoch.wrapping_add(1);
        self.advanced_stage_anim_epoch = epoch;
        self.advanced_stage_animating = true;
        self.advanced_stage_anim_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(230))
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.advanced_stage_anim_epoch == epoch {
                    app.advanced_stage_anim_task = None;
                    app.advanced_stage_animating = false;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub fn toggle_create_advanced(&mut self, cx: &mut Context<Self>) {
        self.show_create_advanced = !self.show_create_advanced;
        cx.notify();
    }

    pub fn toggle_create_vm_command(&mut self, cx: &mut Context<Self>) {
        self.create_vm_show_command = !self.create_vm_show_command;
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

    pub fn open_vm_folder(&mut self, vm_disk_path: PathBuf, cx: &mut Context<Self>) {
        if let Err(err) = self.services.platform.open_in_file_manager(&vm_disk_path) {
            let notice = Some(FeedbackNotice {
                message: err.to_string(),
                tone: Tone::Danger,
            });
            if self.route == NavRoute::Downloads {
                self.manifest_notice = notice;
            } else {
                self.dashboard_notice = notice;
            }
            cx.notify();
        }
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
            let placeholder = self.translator.t("create_vm.name_placeholder").to_string();
            let filter_placeholder = self
                .translator
                .t("dashboard.filter_placeholder")
                .to_string();
            self.vm_name_input
                .update(cx, |input, cx| input.set_placeholder(placeholder, cx));
            self.inventory_filter_input.update(cx, |input, cx| {
                input.set_placeholder(filter_placeholder, cx)
            });
            let snap_ph = self
                .translator
                .t("dashboard.snapshots_placeholder")
                .to_string();
            let clone_ph = self
                .translator
                .t("dashboard.clone_vm_placeholder")
                .to_string();
            self.snapshot_name_input
                .update(cx, |input, cx| input.set_placeholder(snap_ph, cx));
            self.clone_vm_name_input
                .update(cx, |input, cx| input.set_placeholder(clone_ph, cx));
        }
        self.settings_notice = None;
        cx.notify();
    }

    pub fn update_vm_draft<F>(&mut self, mutate: F, cx: &mut Context<Self>)
    where
        F: FnOnce(&mut VmDraft),
    {
        mutate(&mut self.vm_draft);
        self.create_vm_notice = None;
        cx.notify();
    }

    pub fn set_vm_draft_cpu(&mut self, cores: u16, cx: &mut Context<Self>) {
        let clamped = cores.clamp(1, 128);
        self.vm_draft.cpu_cores = clamped;
        self.create_cpu_input
            .update(cx, |input, cx| input.set_value(clamped.to_string(), cx));
        self.create_vm_notice = None;
        cx.notify();
    }

    pub fn set_vm_draft_ram_gib(&mut self, gib: u32, cx: &mut Context<Self>) {
        let clamped = gib.clamp(1, 256);
        self.vm_draft.memory_mib = clamped * 1024;
        self.create_ram_input
            .update(cx, |input, cx| input.set_value(clamped.to_string(), cx));
        self.create_vm_notice = None;
        cx.notify();
    }

    pub fn set_vm_draft_disk_gib(&mut self, gib: u32, cx: &mut Context<Self>) {
        let clamped = gib.clamp(1, 16_384);
        self.vm_draft.disk_size_gib = clamped;
        self.create_disk_input
            .update(cx, |input, cx| input.set_value(clamped.to_string(), cx));
        self.create_vm_notice = None;
        cx.notify();
    }

    pub fn set_edit_vm_cpu(&mut self, cores: u16, cx: &mut Context<Self>) {
        let clamped = cores.clamp(1, 128);
        self.update_editing_vm(|s| s.cpu_cores = clamped, cx);
        self.edit_cpu_input
            .update(cx, |input, cx| input.set_value(clamped.to_string(), cx));
    }

    pub fn set_edit_vm_ram_gib(&mut self, gib: u32, cx: &mut Context<Self>) {
        let clamped = gib.clamp(1, 256);
        self.update_editing_vm(|s| s.memory_mib = clamped * 1024, cx);
        self.edit_ram_input
            .update(cx, |input, cx| input.set_value(clamped.to_string(), cx));
    }

    pub fn set_settings_cpu(&mut self, cores: u16, cx: &mut Context<Self>) {
        let clamped = cores.clamp(1, 128);
        self.update_draft(|s| s.default_cpu_cores = clamped, cx);
        self.settings_cpu_input
            .update(cx, |input, cx| input.set_value(clamped.to_string(), cx));
    }

    pub fn set_settings_ram_gib(&mut self, gib: u32, cx: &mut Context<Self>) {
        let clamped = gib.clamp(1, 256);
        self.update_draft(|s| s.default_memory_mib = clamped * 1024, cx);
        self.settings_ram_input
            .update(cx, |input, cx| input.set_value(clamped.to_string(), cx));
    }

    pub fn set_settings_disk_gib(&mut self, gib: u32, cx: &mut Context<Self>) {
        let clamped = gib.clamp(4, 16_384);
        self.update_draft(|s| s.default_disk_size_gib = clamped, cx);
        self.settings_disk_input
            .update(cx, |input, cx| input.set_value(clamped.to_string(), cx));
    }

    pub fn sync_create_vm_inputs(&self, cx: &mut Context<Self>) {
        let cpu = self.vm_draft.cpu_cores.to_string();
        let ram = (self.vm_draft.memory_mib / 1024).max(1).to_string();
        let disk = self.vm_draft.disk_size_gib.to_string();
        self.create_cpu_input
            .update(cx, |input, cx| input.set_value(cpu, cx));
        self.create_ram_input
            .update(cx, |input, cx| input.set_value(ram, cx));
        self.create_disk_input
            .update(cx, |input, cx| input.set_value(disk, cx));
    }

    pub fn sync_edit_vm_inputs(&self, cx: &mut Context<Self>) {
        if let Some(vm) = self.editing_vm.as_ref().or_else(|| self.selected_vm()) {
            let cpu = vm.cpu_cores.to_string();
            let ram = (vm.memory_mib / 1024).max(1).to_string();
            self.edit_cpu_input
                .update(cx, |input, cx| input.set_value(cpu, cx));
            self.edit_ram_input
                .update(cx, |input, cx| input.set_value(ram, cx));
        }
    }

    pub fn sync_settings_inputs(&self, cx: &mut Context<Self>) {
        let cpu = self.draft_settings.default_cpu_cores.to_string();
        let ram = (self.draft_settings.default_memory_mib / 1024)
            .max(1)
            .to_string();
        let disk = self.draft_settings.default_disk_size_gib.to_string();
        self.settings_cpu_input
            .update(cx, |input, cx| input.set_value(cpu, cx));
        self.settings_ram_input
            .update(cx, |input, cx| input.set_value(ram, cx));
        self.settings_disk_input
            .update(cx, |input, cx| input.set_value(disk, cx));
    }

    pub fn build_create_vm_request(&self, cx: &Context<Self>) -> CreateVmRequest {
        let name = self.vm_name_input.read(cx).value().to_string();
        CreateVmRequest {
            name,
            architecture: self.vm_draft.architecture,
            cpu_cores: self.vm_draft.cpu_cores,
            memory_mib: self.vm_draft.memory_mib,
            disk_format: self.vm_draft.disk_format,
            disk_size_gib: self.vm_draft.disk_size_gib,
            iso_path: self.vm_draft.iso_path.clone(),
            accelerator: self.vm_draft.accelerator,
            guest_resolution: self.vm_draft.guest_resolution,
            auto_guest_resolution: self.vm_draft.auto_guest_resolution,
            storage_dir: self.saved_settings.vm_storage_dir.clone(),
            firmware: self.vm_draft.firmware,
            boot_order: self.vm_draft.boot_order,
            network: self.vm_draft.network.clone(),
            security: self.vm_draft.security,
            guest_os: self.vm_draft.guest_os,
        }
    }

    fn fallback_qemu_facts_for_path(binary_path: &Path, arch: Architecture) -> QemuFacts {
        QemuFacts {
            fingerprint: BinaryFingerprint {
                path: binary_path.to_path_buf(),
                size_bytes: 0,
                mtime_unix_secs: 0,
            },
            version: SemVer::new(0, 0, 0),
            target_arch: arch,
            completeness: ProbeCompleteness::FallbackOnly,
            accelerators: AccelBits::EMPTY,
            machines: BTreeSet::new(),
            cpu_models: BTreeSet::new(),
            devices: DeviceBits::EMPTY,
            tpm_backends: TpmBackendBits::EMPTY,
            displays: DisplayBits::EMPTY,
            firmwares: Vec::new(),
            swtpm: None,
            has_chardev_qemu_vdagent: false,
        }
    }

    pub fn qemu_binary_for_arch(
        &self,
        installation: &QemuInstallation,
        arch: Architecture,
    ) -> PathBuf {
        match arch {
            Architecture::X86_64 => installation.system_x86_64.clone(),
            Architecture::Aarch64 => {
                let bin = self
                    .services
                    .platform
                    .executable_name("qemu-system-aarch64");
                installation
                    .system_x86_64
                    .parent()
                    .map(|p| p.join(&bin))
                    .unwrap_or_else(|| installation.root_dir.join(&bin))
            }
        }
    }

    pub fn qemu_facts_for(&self, arch: Architecture) -> QemuFacts {
        if let Some(inst) = self.detected_qemu() {
            let bin = self.qemu_binary_for_arch(inst, arch);
            if let Some(cached) = self.qemu_facts.get(&(bin.clone(), arch)) {
                return cached.clone();
            }
            return Self::fallback_qemu_facts_for_path(&bin, arch);
        }
        let fallback_bin = PathBuf::from(
            self.services
                .platform
                .executable_name(arch.qemu_binary_stem()),
        );
        Self::fallback_qemu_facts_for_path(&fallback_bin, arch)
    }

    pub fn resolve_compat(&self, spec: &VmSpec) -> CompatResolution {
        let qemu = self.qemu_facts_for(spec.architecture);
        let iso_facts = spec.iso_path.as_deref().map(|path| {
            self.iso_facts_cache
                .get(path)
                .cloned()
                .unwrap_or_else(|| self.compat.iso_inspector.inspect(path))
        });
        self.compat.engine.resolve(&CompatRequest {
            host: &self.host_facts,
            qemu: &qemu,
            spec,
            iso_facts: iso_facts.as_ref(),
            policy: self.active_policy_mode(),
        })
    }

    pub fn preview_command(&self, spec: &VmSpec) -> String {
        let resolution = self.resolve_compat(spec);
        self.compat
            .planned_launcher
            .preview_plan(self.detected_qemu(), &resolution.plan)
            .unwrap_or_else(|_| {
                self.services
                    .platform
                    .executable_name(spec.architecture.qemu_binary_stem())
            })
    }

    pub fn save_settings(&mut self, cx: &mut Context<Self>) {
        match self.services.settings_repo.save(&self.draft_settings) {
            Ok(()) => {
                let qemu_changed = self.saved_settings.manual_qemu_path
                    != self.draft_settings.manual_qemu_path
                    || self.saved_settings.auto_detect_qemu != self.draft_settings.auto_detect_qemu;
                let storage_changed =
                    self.saved_settings.vm_storage_dir != self.draft_settings.vm_storage_dir;
                let iso_storage_changed = self.saved_settings.iso_storage_location
                    != self.draft_settings.iso_storage_location
                    || self.saved_settings.custom_iso_dir != self.draft_settings.custom_iso_dir;
                let compat_policy_changed = self.saved_settings.strict_compat_policy
                    != self.draft_settings.strict_compat_policy
                    || self.saved_settings.advanced_mode != self.draft_settings.advanced_mode;
                self.saved_settings = self.draft_settings.clone();
                if !self.saved_settings.advanced_mode {
                    self.ensure_simple_mode_tab();
                }
                if compat_policy_changed {
                    self.invalidate_compat_cache_and_recompute_selected(cx);
                }
                self.vm_draft = VmDraft::from_settings(
                    &self.saved_settings,
                    self.capabilities.default_architecture(),
                );
                self.sync_create_vm_inputs(cx);
                self.settings_notice = None;
                info!("saved settings.toml");
                if qemu_changed {
                    self.trigger_qemu_scan(cx);
                }
                if storage_changed {
                    self.refresh_machines(cx);
                }
                if iso_storage_changed {
                    self.refresh_iso_images(cx);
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
        self.sync_settings_inputs(cx);
        self.settings_notice = None;
        self.push_toast(
            self.translator.t("settings.reset_notice").to_string(),
            Tone::Info,
            cx,
        );
    }

    pub fn pick_manual_qemu_dir(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(
                self.translator
                    .t("settings.manual_qemu_label")
                    .to_string()
                    .into(),
            ),
        });

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.update_draft(|s| s.manual_qemu_path = Some(dir), cx);
                });
            }
        })
        .detach();
    }

    pub fn pick_vm_storage_dir(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(
                self.translator
                    .t("settings.vm_storage_label")
                    .to_string()
                    .into(),
            ),
        });

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.update_draft(|s| s.vm_storage_dir = dir, cx);
                });
            }
        })
        .detach();
    }

    pub fn pick_iso_storage_dir(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(
                self.translator
                    .t("settings.iso_storage_label")
                    .to_string()
                    .into(),
            ),
        });

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.update_draft(
                        |s| {
                            s.iso_storage_location = IsoStorageLocation::Custom;
                            s.custom_iso_dir = Some(dir);
                        },
                        cx,
                    );
                });
            }
        })
        .detach();
    }

    pub fn pick_iso_file(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(self.translator.t("create_vm.iso_label").to_string().into()),
        });

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(iso) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.create_iso_picker_open = false;
                    app.update_vm_draft(|d| d.iso_path = Some(iso.clone()), cx);
                    app.ensure_iso_inspected(iso.clone(), true, cx);
                    app.register_local_iso_path(iso, false, cx);
                });
            }
        })
        .detach();
    }

    pub fn cancel_edit_vm(&mut self, cx: &mut Context<Self>) {
        self.editing_vm = None;
        self.ensure_editing_selected_vm();
        self.sync_edit_vm_inputs(cx);
        cx.notify();
    }

    pub fn update_editing_vm<F>(&mut self, mutate: F, cx: &mut Context<Self>)
    where
        F: FnOnce(&mut VmSpec),
    {
        self.ensure_editing_selected_vm();
        if let Some(spec) = &mut self.editing_vm {
            mutate(spec);
            cx.notify();
        }
    }

    pub fn pick_edit_iso_file(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(self.translator.t("create_vm.iso_label").to_string().into()),
        });

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(iso) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.apply_selected_iso_for_edit(iso.clone(), cx);
                    app.register_local_iso_path(iso, false, cx);
                });
            }
        })
        .detach();
    }

    pub fn save_editing_vm(&mut self, cx: &mut Context<Self>) {
        let Some(spec) = self.editing_vm.clone() else {
            return;
        };
        if spec.name.trim().is_empty() {
            self.dashboard_notice = Some(FeedbackNotice {
                message: self.translator.t("create_vm.name_empty_error").to_string(),
                tone: Tone::Danger,
            });
            cx.notify();
            return;
        }
        if let Err(err) = spec.validate() {
            self.dashboard_notice = Some(FeedbackNotice {
                message: err.to_string(),
                tone: Tone::Danger,
            });
            cx.notify();
            return;
        }

        let catalog = self.services.machine_catalog.clone();
        let storage_dir = self.saved_settings.vm_storage_dir.clone();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    catalog.save_machine(&storage_dir, &spec)?;
                    Ok::<VmSpec, rustq_core::CoreError>(spec)
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                match result {
                    Ok(saved) => {
                        info!(id = %saved.id, "updated VM configuration");
                        app.editing_vm = Some(saved);
                        app.dashboard_notice = None;
                        app.refresh_machines(cx);
                    }
                    Err(err) => {
                        app.dashboard_notice = Some(FeedbackNotice {
                            message: err.to_string(),
                            tone: Tone::Danger,
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn refresh_machines(&mut self, cx: &mut Context<Self>) {
        let catalog = self.services.machine_catalog.clone();
        let storage_dir = self.saved_settings.vm_storage_dir.clone();
        self.sync_running_vms(cx);

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { catalog.list_machines(&storage_dir) })
                .await;

            let _ = this.update(cx, |app, cx| {
                match result {
                    Ok(list) => {
                        app.machines = list;
                        let selection_valid = app
                            .selected_vm_id
                            .as_ref()
                            .is_some_and(|id| app.machines.iter().any(|m| &m.id == id));
                        if !selection_valid {
                            app.selected_vm_id = app.machines.first().map(|m| m.id.clone());
                        }
                        if matches!(
                            app.active_vm_tab,
                            VmDetailTab::Hardware | VmDetailTab::Storage
                        ) {
                            app.ensure_editing_selected_vm();
                        }
                        app.sync_edit_vm_inputs(cx);
                        app.sync_storage_and_clone_inputs(cx);
                        app.refresh_selected_storage_metadata(cx);
                        app.sync_display_preview(cx);
                    }
                    Err(err) => {
                        app.dashboard_notice = Some(FeedbackNotice {
                            message: err.to_string(),
                            tone: Tone::Danger,
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn invalidate_recovery_trial_on_unexpected_exit(&mut self, vm_id: &str) {
        if let Some(trial) = self.active_recovery_trial.as_mut()
            && trial.vm_id == vm_id
            && trial.state != RecoveryTrialState::Failed
        {
            trial.state = RecoveryTrialState::Failed;
            if let Some(session) = self.vm_recovery_sessions.get_mut(vm_id) {
                session.record_outcome(AttemptOutcome::Failed {
                    reason: "VM exited unexpectedly during recovery trial".to_string(),
                });
            }
        }
    }

    /// Resolves the active UI color palette for the given window's system appearance.
    pub fn active_theme(&self, window: &Window) -> ThemePalette {
        ThemePalette::resolve(self.draft_settings.theme, window.appearance())
    }

    /// Returns `true` when the given VM currently has an open (or opening) pop-out display window.
    pub fn is_vm_popped_out(&self, vm_id: &str) -> bool {
        self.popout_windows.contains_key(vm_id) || self.popout_opening.contains(vm_id)
    }

    /// Called when a pop-out display window closes (via OS close button or "Re-embed")
    /// to drop its tracking handle and restore the embedded preview in the main window.
    pub fn on_popout_closed(&mut self, vm_id: &str, cx: &mut Context<Self>) {
        self.popout_opening.remove(vm_id);
        self.popout_windows.remove(vm_id);
        self.sync_display_preview(cx);
        cx.notify();
    }

    /// Programmatically closes a VM's pop-out display window, releasing its GPU texture
    /// and VNC session before restoring the embedded preview.
    pub fn close_popout_window(&mut self, vm_id: &str, cx: &mut Context<Self>) {
        self.popout_opening.remove(vm_id);
        if let Some(handle) = self.popout_windows.remove(vm_id) {
            let _ = handle.update(cx, |popout, window, cx| {
                popout.cleanup_and_close(window, cx);
            });
        }
        self.sync_display_preview(cx);
        cx.notify();
    }

    /// Toggles bidirectional clipboard sharing (`vm.clipboard_sharing`) immediately,
    /// persists it to `vm.toml`, and syncs active display viewers.
    pub fn toggle_vm_clipboard_sharing(&mut self, vm_id: String, cx: &mut Context<Self>) {
        let Some(index) = self.machines.iter().position(|vm| vm.id == vm_id) else {
            return;
        };
        let next = !self.machines[index].clipboard_sharing;
        self.machines[index].clipboard_sharing = next;
        let spec = self.machines[index].clone();
        if let Some(draft) = self.editing_vm.as_mut()
            && draft.id == vm_id
        {
            draft.clipboard_sharing = next;
        }
        self.sync_display_preview(cx);
        self.persist_vm_spec_async(spec, cx);
        cx.notify();
    }

    /// Toggles automatic 1:1 guest desktop resizing (`vm.auto_guest_resolution`) immediately,
    /// persists it to `vm.toml`, and syncs active display viewers.
    pub fn toggle_vm_auto_guest_resolution(&mut self, vm_id: String, cx: &mut Context<Self>) {
        let Some(index) = self.machines.iter().position(|vm| vm.id == vm_id) else {
            return;
        };
        let next = !self.machines[index].auto_guest_resolution;
        self.machines[index].auto_guest_resolution = next;
        let spec = self.machines[index].clone();
        if let Some(draft) = self.editing_vm.as_mut()
            && draft.id == vm_id
        {
            draft.auto_guest_resolution = next;
        }
        self.sync_display_preview(cx);
        self.persist_vm_spec_async(spec, cx);
        cx.notify();
    }

    fn persist_vm_spec_async(&mut self, spec: VmSpec, cx: &mut Context<Self>) {
        let catalog = self.services.machine_catalog.clone();
        let storage_dir = self.saved_settings.vm_storage_dir.clone();
        cx.spawn(async move |this, cx| {
            let vm_id = spec.id.clone();
            let result = cx
                .background_executor()
                .spawn(async move { catalog.save_machine(&storage_dir, &spec) })
                .await;
            if let Err(err) = result {
                error!(id = %vm_id, "failed to persist VM display option: {err}");
                let _ = this.update(cx, |app, cx| {
                    app.dashboard_notice = Some(FeedbackNotice {
                        message: err.to_string(),
                        tone: Tone::Danger,
                    });
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn sync_display_preview(&mut self, cx: &mut Context<Self>) {
        let (target, interactive_enabled, auto_resize, clipboard_sharing) =
            if self.route == NavRoute::Dashboard {
                self.selected_vm()
                    .and_then(|vm| {
                        let active = self.running_vm_ids.contains(&vm.id)
                            || self.paused_vm_ids.contains(&vm.id);
                        if active && !self.is_vm_popped_out(&vm.id) {
                            let interactive = self.services.vm_runner.display_mode(&vm.id)
                                == DisplayWindowMode::Embedded;
                            self.services.vm_runner.vnc_port(&vm.id).map(|port| {
                                (
                                    Some((vm.id.clone(), port)),
                                    interactive,
                                    vm.auto_guest_resolution,
                                    vm.clipboard_sharing,
                                )
                            })
                        } else {
                            None
                        }
                    })
                    .unwrap_or((None, false, false, false))
            } else {
                (None, false, false, false)
            };
        self.display_view.update(cx, |view, cx| {
            view.set_clipboard_sharing(clipboard_sharing);
            view.sync_target(target, interactive_enabled, auto_resize, cx);
        });
    }

    /// Opens or focuses an independent graphical window for a running VM:
    /// - In `DisplayWindowMode::Embedded`, opens (or focuses) a native GPUI pop-out window
    ///   running at 60 FPS against the VM's local VNC port, pausing the main embedded viewport.
    /// - In `DisplayWindowMode::ExternalQemu`, brings the native QEMU window to the foreground by PID.
    pub fn open_vm_display(&mut self, vm_id: String, cx: &mut Context<Self>) {
        let mode = self.services.vm_runner.display_mode(&vm_id);
        match mode {
            DisplayWindowMode::Embedded => {
                if let Some(handle) = self.popout_windows.get(&vm_id).copied() {
                    if handle
                        .update(cx, |_, window, _| {
                            window.activate_window();
                        })
                        .is_ok()
                    {
                        return;
                    }
                    self.popout_windows.remove(&vm_id);
                }
                if self.popout_opening.contains(&vm_id) {
                    return;
                }
                let Some(vnc_port) = self.services.vm_runner.vnc_port(&vm_id) else {
                    self.dashboard_notice = None;
                    self.push_toast(
                        self.translator
                            .t("dashboard.external_display_notice")
                            .to_string(),
                        Tone::Info,
                        cx,
                    );
                    return;
                };

                let (vm_name, auto_resize, clipboard_sharing, win_w, win_h) = self
                    .machines
                    .iter()
                    .find(|vm| vm.id == vm_id)
                    .map(|vm| {
                        if vm.auto_guest_resolution {
                            (
                                vm.name.clone(),
                                true,
                                vm.clipboard_sharing,
                                1280.0,
                                720.0 + DISPLAY_TOOLBAR_HEIGHT + TOP_MENU_BEZEL_HEIGHT,
                            )
                        } else {
                            let w = (vm.guest_resolution.width as f32).clamp(800.0, 1280.0);
                            let h = (vm.guest_resolution.height as f32
                                + DISPLAY_TOOLBAR_HEIGHT
                                + TOP_MENU_BEZEL_HEIGHT)
                                .clamp(540.0, 800.0);
                            (vm.name.clone(), false, vm.clipboard_sharing, w, h)
                        }
                    })
                    .unwrap_or_else(|| {
                        (
                            vm_id.clone(),
                            true,
                            true,
                            1280.0,
                            720.0 + DISPLAY_TOOLBAR_HEIGHT + TOP_MENU_BEZEL_HEIGHT,
                        )
                    });

                // Disconnect the main embedded VNC session before opening the pop-out
                // so we never hold two concurrent VNC clients for the same VM.
                self.popout_opening.insert(vm_id.clone());
                self.reset_float_dock();
                self.reset_top_display_menu();
                self.sync_display_preview(cx);
                cx.notify();

                let bounds = Bounds::centered(None, size(px(win_w), px(win_h)), cx);
                let title = format!("{vm_name} — RustQ");
                let weak_app = cx.weak_entity();
                let vm_id_for_view = vm_id.clone();
                let open_task = cx.open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        titlebar: Some(TitlebarOptions {
                            title: Some(title.into()),
                            appears_transparent: false,
                            traffic_light_position: None,
                        }),
                        app_id: Some("io.github.samuelrubiodev.rustq".to_string()),
                        window_min_size: Some(size(px(640.0), px(420.0))),
                        ..Default::default()
                    },
                    move |window, cx| {
                        cx.new(|cx| {
                            PopoutDisplayWindow::new(
                                PopoutDisplayConfig {
                                    vm_id: vm_id_for_view,
                                    vm_name,
                                    vnc_port,
                                    auto_resize,
                                    clipboard_sharing,
                                },
                                weak_app,
                                window,
                                cx,
                            )
                        })
                    },
                );

                cx.spawn(async move |this, cx| {
                    let result = open_task.await;
                    let _ = this.update(cx, |app, cx| {
                        app.popout_opening.remove(&vm_id);
                        match result {
                            Ok(handle) => {
                                let still_active = app.running_vm_ids.contains(&vm_id)
                                    || app.paused_vm_ids.contains(&vm_id);
                                if still_active {
                                    app.popout_windows.insert(vm_id.clone(), handle);
                                    let _ = handle.update(cx, |_, window, _| {
                                        window.activate_window();
                                    });
                                } else {
                                    let _ = handle.update(cx, |popout, window, cx| {
                                        popout.cleanup_and_close(window, cx);
                                    });
                                }
                            }
                            Err(err) => {
                                error!("failed to open pop-out display window for {vm_id}: {err}");
                                app.sync_display_preview(cx);
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            DisplayWindowMode::ExternalQemu => {
                let Some(pid) = self.services.vm_runner.pid(&vm_id) else {
                    self.dashboard_notice = None;
                    self.push_toast(
                        self.translator
                            .t("dashboard.external_display_notice")
                            .to_string(),
                        Tone::Info,
                        cx,
                    );
                    return;
                };
                let platform = self.services.platform.clone();
                let fallback_msg = self
                    .translator
                    .t("dashboard.focus_window_failed")
                    .to_string();
                cx.spawn(async move |this, cx| {
                    let result = cx
                        .background_executor()
                        .spawn(async move { platform.focus_window_by_pid(pid) })
                        .await;
                    if result.is_err() {
                        let _ = this.update(cx, |app, cx| {
                            app.dashboard_notice = None;
                            app.push_toast(fallback_msg, Tone::Info, cx);
                        });
                    }
                })
                .detach();
            }
        }
    }

    pub fn sync_running_vms(&mut self, cx: &mut Context<Self>) {
        let live_ids: HashSet<String> = self
            .services
            .vm_runner
            .running_vm_ids()
            .into_iter()
            .collect();
        let exited_ids: Vec<String> = self.running_vm_ids.difference(&live_ids).cloned().collect();
        self.running_vm_ids = live_ids;
        self.paused_vm_ids
            .retain(|id| self.running_vm_ids.contains(id));
        self.shutting_down_vm_ids
            .retain(|id| self.running_vm_ids.contains(id));
        for exited_id in exited_ids {
            let unexpected = self
                .active_launches
                .get(&exited_id)
                .is_some_and(|l| !l.user_stopped);
            if unexpected {
                self.invalidate_recovery_trial_on_unexpected_exit(&exited_id);
            } else if self.selected_vm_id.as_deref() == Some(exited_id.as_str()) {
                self.dashboard_notice = None;
            }
            if self.selected_vm_id.as_deref() == Some(exited_id.as_str()) {
                self.reset_float_dock();
                self.reset_top_display_menu();
            }
        }
        self.close_stale_popout_windows(cx);
        self.sync_display_preview(cx);
    }

    fn close_stale_popout_windows(&mut self, cx: &mut Context<Self>) {
        let stale_popouts: Vec<String> = self
            .popout_windows
            .keys()
            .filter(|id| !self.running_vm_ids.contains(*id) && !self.paused_vm_ids.contains(*id))
            .cloned()
            .collect();
        for vm_id in stale_popouts {
            self.popout_opening.remove(&vm_id);
            if let Some(handle) = self.popout_windows.remove(&vm_id) {
                let _ = handle.update(cx, |popout, window, cx| {
                    popout.cleanup_and_close(window, cx);
                });
            }
        }
    }

    pub fn create_virtual_machine(&mut self, cx: &mut Context<Self>) {
        if self.create_vm_busy {
            return;
        }

        let Some(installation) = self.detected_qemu().cloned() else {
            self.create_vm_notice = Some(FeedbackNotice {
                message: self.translator.t("create_vm.no_qemu_warning").to_string(),
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        };

        let request = self.build_create_vm_request(cx);
        if request.name.trim().is_empty() {
            self.create_vm_notice = Some(FeedbackNotice {
                message: self.translator.t("create_vm.name_empty_error").to_string(),
                tone: Tone::Danger,
            });
            cx.notify();
            return;
        }
        let spec = match request.into_spec() {
            Ok(spec) => spec,
            Err(err) => {
                self.create_vm_notice = Some(FeedbackNotice {
                    message: err.to_string(),
                    tone: Tone::Danger,
                });
                cx.notify();
                return;
            }
        };

        self.create_vm_busy = true;
        self.create_vm_notice = None;

        let disk_manager = self.services.disk_manager.clone();
        let catalog = self.services.machine_catalog.clone();
        let storage_dir = self.saved_settings.vm_storage_dir.clone();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    disk_manager.create_disk(
                        &installation.qemu_img,
                        &spec.disk_path,
                        spec.disk_format,
                        spec.disk_size_gib,
                    )?;
                    catalog.save_machine(&storage_dir, &spec)?;
                    Ok::<VmSpec, rustq_core::CoreError>(spec)
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.create_vm_busy = false;
                match result {
                    Ok(created) => {
                        info!(id = %created.id, name = %created.name, "created VM and virtual disk");
                        app.selected_vm_id = Some(created.id.clone());
                        app.active_vm_tab = VmDetailTab::General;
                        app.persist_session_selection();
                        app.vm_name_input
                            .update(cx, |input, cx| input.set_value("", cx));
                        app.vm_draft = VmDraft::from_settings(&app.saved_settings, app.capabilities.default_architecture());
                        app.sync_create_vm_inputs(cx);
                        app.dashboard_notice = None;
                        app.refresh_machines(cx);
                        app.route = NavRoute::Dashboard;
                    }
                    Err(err) => {
                        app.create_vm_notice = Some(FeedbackNotice {
                            message: err.to_string(),
                            tone: Tone::Danger,
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();

        cx.notify();
    }

    pub fn start_vm(&mut self, vm_id: String, cx: &mut Context<Self>) {
        if self.editing_vm.as_ref().map(|v| v.id.as_str()) == Some(vm_id.as_str()) {
            self.editing_vm = None;
        }
        let Some(installation) = self.detected_qemu().cloned() else {
            self.dashboard_notice = Some(FeedbackNotice {
                message: self.translator.t("dashboard.no_engine_banner").to_string(),
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        };

        let Some(spec) = self.machines.iter().find(|m| m.id == vm_id).cloned() else {
            return;
        };

        let qemu_bin = self.qemu_binary_for_arch(&installation, spec.architecture);
        let cached_qemu = self
            .qemu_facts
            .get(&(qemu_bin.clone(), spec.architecture))
            .cloned();
        let host_facts = self.host_facts.clone();
        let policy = self.active_policy_mode();
        let prober = self.compat.qemu_prober.clone();
        let engine = self.compat.engine.clone();
        let iso_inspector = self.compat.iso_inspector.clone();
        let launcher = self.compat.planned_launcher.clone();
        let display_mode = self.saved_settings.display_window_mode;
        let vm_id_for_launch = vm_id.clone();

        cx.spawn(async move |this, cx| {
            let (result, probed_entry, resolution) = cx
                .background_executor()
                .spawn(async move {
                    let (qemu_facts, freshly_probed) = match cached_qemu {
                        Some(facts) => (facts, false),
                        None => (prober.probe(&installation, spec.architecture), true),
                    };
                    let probed =
                        freshly_probed.then(|| (qemu_bin, spec.architecture, qemu_facts.clone()));
                    let iso_facts = spec
                        .iso_path
                        .as_deref()
                        .map(|path| iso_inspector.inspect(path));
                    let resolution = engine.resolve(&CompatRequest {
                        host: &host_facts,
                        qemu: &qemu_facts,
                        spec: &spec,
                        iso_facts: iso_facts.as_ref(),
                        policy,
                    });
                    if resolution.readiness == LaunchReadiness::Blocked {
                        let reason = resolution
                            .diagnostics
                            .iter()
                            .find(|d| d.severity == DiagnosticSeverity::Blocker)
                            .map(|d| d.detail.clone())
                            .unwrap_or_else(|| {
                                "VM launch blocked by compatibility check".to_string()
                            });
                        return (Err(rustq_core::CoreError::Qemu(reason)), probed, resolution);
                    }
                    let res = launcher.start_with_plan_mode(
                        &installation,
                        &resolution.plan,
                        display_mode,
                    );
                    (res, probed, resolution)
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                if let Some((bin, arch, facts)) = probed_entry {
                    app.qemu_facts.insert((bin, arch), facts);
                }
                app.active_launches.insert(
                    vm_id_for_launch.clone(),
                    ActiveVmLaunch {
                        plan: resolution.plan.clone(),
                        resolution,
                        started_at: Instant::now(),
                        user_stopped: false,
                    },
                );
                app.sync_running_vms(cx);
                match result {
                    Ok(info_proc) => {
                        info!(vm = %info_proc.vm_id, pid = info_proc.pid, "started QEMU VM");
                        app.vm_diagnoses.remove(&vm_id_for_launch);
                        app.dashboard_notice = None;
                    }
                    Err(err) => {
                        app.dashboard_notice = Some(FeedbackNotice {
                            message: err.to_string(),
                            tone: Tone::Danger,
                        });
                        app.diagnose_vm(&vm_id_for_launch, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn stop_vm(&mut self, vm_id: String, cx: &mut Context<Self>) {
        if let Some(launch) = self.active_launches.get_mut(&vm_id) {
            launch.user_stopped = true;
        }
        if self.selected_vm_id.as_deref() == Some(vm_id.as_str()) {
            self.reset_float_dock();
            self.reset_top_display_menu();
        }
        let runner = self.services.vm_runner.clone();
        let vm_id_for_cleanup = vm_id.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { runner.stop_vm(&vm_id) })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.shutting_down_vm_ids.remove(&vm_id_for_cleanup);
                app.sync_running_vms(cx);
                match result {
                    Ok(()) => {
                        app.dashboard_notice = None;
                    }
                    Err(err) => {
                        app.dashboard_notice = Some(FeedbackNotice {
                            message: err.to_string(),
                            tone: Tone::Danger,
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn restart_vm(&mut self, vm_id: String, cx: &mut Context<Self>) {
        let Some(installation) = self.detected_qemu().cloned() else {
            return;
        };
        let Some(spec) = self.machines.iter().find(|m| m.id == vm_id).cloned() else {
            return;
        };
        let qemu_bin = self.qemu_binary_for_arch(&installation, spec.architecture);
        let cached_qemu = self
            .qemu_facts
            .get(&(qemu_bin.clone(), spec.architecture))
            .cloned();
        let host_facts = self.host_facts.clone();
        let policy = self.active_policy_mode();
        let prober = self.compat.qemu_prober.clone();
        let engine = self.compat.engine.clone();
        let iso_inspector = self.compat.iso_inspector.clone();
        let launcher = self.compat.planned_launcher.clone();
        let display_mode = self.saved_settings.display_window_mode;
        let runner = self.services.vm_runner.clone();
        let vm_id_for_launch = vm_id.clone();

        cx.spawn(async move |this, cx| {
            let (result, probed_entry, resolution) = cx
                .background_executor()
                .spawn(async move {
                    let _ = runner.stop_vm(&vm_id);
                    let (qemu_facts, freshly_probed) = match cached_qemu {
                        Some(facts) => (facts, false),
                        None => (prober.probe(&installation, spec.architecture), true),
                    };
                    let probed =
                        freshly_probed.then(|| (qemu_bin, spec.architecture, qemu_facts.clone()));
                    let iso_facts = spec
                        .iso_path
                        .as_deref()
                        .map(|path| iso_inspector.inspect(path));
                    let resolution = engine.resolve(&CompatRequest {
                        host: &host_facts,
                        qemu: &qemu_facts,
                        spec: &spec,
                        iso_facts: iso_facts.as_ref(),
                        policy,
                    });
                    if resolution.readiness == LaunchReadiness::Blocked {
                        let reason = resolution
                            .diagnostics
                            .iter()
                            .find(|d| d.severity == DiagnosticSeverity::Blocker)
                            .map(|d| d.detail.clone())
                            .unwrap_or_else(|| {
                                "VM launch blocked by compatibility check".to_string()
                            });
                        return (Err(rustq_core::CoreError::Qemu(reason)), probed, resolution);
                    }
                    let res = launcher.start_with_plan_mode(
                        &installation,
                        &resolution.plan,
                        display_mode,
                    );
                    (res, probed, resolution)
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                if let Some((bin, arch, facts)) = probed_entry {
                    app.qemu_facts.insert((bin, arch), facts);
                }
                app.active_launches.insert(
                    vm_id_for_launch.clone(),
                    ActiveVmLaunch {
                        plan: resolution.plan.clone(),
                        resolution,
                        started_at: Instant::now(),
                        user_stopped: false,
                    },
                );
                app.sync_running_vms(cx);
                match result {
                    Ok(_) => {
                        app.vm_diagnoses.remove(&vm_id_for_launch);
                        app.dashboard_notice = None;
                    }
                    Err(err) => {
                        app.dashboard_notice = Some(FeedbackNotice {
                            message: err.to_string(),
                            tone: Tone::Danger,
                        });
                        app.diagnose_vm(&vm_id_for_launch, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn request_delete_vm(&mut self, vm_id: String, cx: &mut Context<Self>) {
        self.editing_vm = None;
        self.confirm_delete_vm_id = Some(vm_id);
        cx.notify();
    }

    pub fn cancel_delete_vm(&mut self, cx: &mut Context<Self>) {
        self.confirm_delete_vm_id = None;
        cx.notify();
    }

    pub fn confirm_delete_vm(&mut self, vm_id: String, cx: &mut Context<Self>) {
        self.confirm_delete_vm_id = None;
        if self.editing_vm.as_ref().map(|v| v.id.as_str()) == Some(vm_id.as_str()) {
            self.editing_vm = None;
        }
        let runner = self.services.vm_runner.clone();
        let catalog = self.services.machine_catalog.clone();
        let storage_dir = self.saved_settings.vm_storage_dir.clone();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let _ = runner.stop_vm(&vm_id);
                    catalog.delete_machine(&storage_dir, &vm_id)
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.sync_running_vms(cx);
                match result {
                    Ok(()) => {
                        app.dashboard_notice = None;
                        app.refresh_machines(cx);
                    }
                    Err(err) => {
                        app.dashboard_notice = Some(FeedbackNotice {
                            message: err.to_string(),
                            tone: Tone::Danger,
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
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
                let detected_inst = match &report {
                    QemuDetectionReport::Found(inst) => Some(inst.clone()),
                    QemuDetectionReport::Missing { .. } => None,
                };
                app.engine_state = EngineScanState::Completed(report);
                app.refresh_selected_storage_metadata(cx);
                if let Some(inst) = detected_inst {
                    app.trigger_qemu_facts_probe(inst, cx);
                }
                cx.notify();
            });
        })
        .detach();

        cx.notify();
    }

    fn trigger_qemu_facts_probe(&mut self, installation: QemuInstallation, cx: &mut Context<Self>) {
        let prober = self.compat.qemu_prober.clone();
        let x86_bin = self.qemu_binary_for_arch(&installation, Architecture::X86_64);
        let arm_bin = self.qemu_binary_for_arch(&installation, Architecture::Aarch64);
        self.probing_qemu_archs.insert(Architecture::X86_64);
        if arm_bin.is_file() {
            self.probing_qemu_archs.insert(Architecture::Aarch64);
        }

        cx.spawn(async move |this, cx| {
            let probed = cx
                .background_executor()
                .spawn(async move {
                    let mut entries = Vec::new();
                    let x86_facts = prober.probe(&installation, Architecture::X86_64);
                    entries.push((x86_bin, Architecture::X86_64, x86_facts));
                    if arm_bin.is_file() {
                        let arm_facts = prober.probe(&installation, Architecture::Aarch64);
                        entries.push((arm_bin, Architecture::Aarch64, arm_facts));
                    }
                    entries
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.probing_qemu_archs.remove(&Architecture::X86_64);
                app.probing_qemu_archs.remove(&Architecture::Aarch64);
                for (bin, arch, facts) in probed {
                    app.qemu_facts.insert((bin, arch), facts);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn target_runtime_dir(&self) -> PathBuf {
        self.services
            .platform
            .runtime_dir_for(self.saved_settings.runtime_install_location)
    }

    pub fn set_runtime_install_location(
        &mut self,
        location: RuntimeInstallLocation,
        cx: &mut Context<Self>,
    ) {
        if self.saved_settings.runtime_install_location == location {
            return;
        }
        self.saved_settings.runtime_install_location = location;
        self.draft_settings.runtime_install_location = location;
        let _ = self.services.settings_repo.save(&self.saved_settings);
        let dest = self.target_runtime_dir();
        if let Some(ref mut plan) = self.install_plan {
            plan.destination_dir = dest;
        }
        self.trigger_qemu_scan(cx);
    }

    pub fn trigger_runtime_install(&mut self, cx: &mut Context<Self>) {
        if matches!(self.runtime_state, RuntimeActionState::Running(_)) {
            return;
        }

        let initial_stage = RuntimeInstallStage::Downloading {
            downloaded_bytes: 0,
            total_bytes: self
                .install_plan
                .as_ref()
                .and_then(|p| (p.archive_size_bytes > 0).then_some(p.archive_size_bytes)),
        };
        self.runtime_state = RuntimeActionState::Running(initial_stage.clone());

        let progress_slot = Arc::new(Mutex::new(initial_stage));
        let finished_flag = Arc::new(Mutex::new(false));
        let runtime_manager = self.services.runtime_manager.clone();
        let target_dir = self.target_runtime_dir();

        self.spawn_runtime_progress_poller(progress_slot.clone(), finished_flag.clone(), cx);

        cx.spawn(async move |this, cx| {
            let progress_cb = progress_slot.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    runtime_manager.install_runtime_to(&target_dir, &|stage| {
                        if let Ok(mut guard) = progress_cb.lock() {
                            *guard = stage;
                        }
                    })
                })
                .await;

            if let Ok(mut done) = finished_flag.lock() {
                *done = true;
            }

            let _ = this.update(cx, |app, cx| {
                if let Ok(mut plan) = app.services.runtime_manager.current_install_plan() {
                    plan.destination_dir = app.target_runtime_dir();
                    app.install_plan = Some(plan);
                }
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

    pub fn copy_downloads_command(&mut self, command: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(command));
        self.manifest_notice = None;
        self.push_toast(
            self.translator.t("downloads.cmd_copied_notice").to_string(),
            Tone::Info,
            cx,
        );
    }

    /// Silently fetches the remote runtime manifest on startup so the UI reflects
    /// the real published QEMU version without showing a noisy startup banner.
    pub fn refresh_runtime_manifest_silent(&mut self, cx: &mut Context<Self>) {
        let runtime_manager = self.services.runtime_manager.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { runtime_manager.refresh_remote_manifest() })
                .await;

            if let Ok(mut plan) = result {
                let _ = this.update(cx, |app, cx| {
                    plan.destination_dir = app.target_runtime_dir();
                    app.install_plan = Some(plan);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn trigger_refresh_runtime_manifest(&mut self, cx: &mut Context<Self>) {
        if self.manifest_refresh_busy {
            return;
        }
        self.manifest_refresh_busy = true;
        self.manifest_notice = None;
        self.push_toast(
            self.translator
                .t("downloads.manifest_refreshing")
                .to_string(),
            Tone::Info,
            cx,
        );

        let runtime_manager = self.services.runtime_manager.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { runtime_manager.refresh_remote_manifest() })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.manifest_refresh_busy = false;
                match result {
                    Ok(mut plan) => {
                        plan.destination_dir = app.target_runtime_dir();
                        let msg = if plan.published {
                            format!(
                                "{} {} ({})",
                                app.translator.t("downloads.manifest_updated_ready"),
                                plan.version,
                                plan.platform_id
                            )
                        } else {
                            app.translator
                                .t("downloads.manifest_updated_pending")
                                .to_string()
                        };
                        app.install_plan = Some(plan);
                        app.manifest_notice = None;
                        app.push_toast(msg, Tone::Success, cx);
                    }
                    Err(err) => {
                        app.manifest_notice = Some(FeedbackNotice {
                            message: err.to_string(),
                            tone: Tone::Warning,
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();

        cx.notify();
    }

    pub fn pick_local_runtime_archive(&mut self, cx: &mut Context<Self>) {
        if matches!(self.runtime_state, RuntimeActionState::Running(_)) {
            return;
        }

        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                self.translator
                    .t("downloads.action_import_zip")
                    .to_string()
                    .into(),
            ),
        });

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(archive_path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.trigger_local_runtime_install(archive_path, cx);
                });
            }
        })
        .detach();
    }

    fn trigger_local_runtime_install(&mut self, archive_path: PathBuf, cx: &mut Context<Self>) {
        let initial_stage = RuntimeInstallStage::VerifyingIntegrity;
        self.runtime_state = RuntimeActionState::Running(initial_stage.clone());

        let progress_slot = Arc::new(Mutex::new(initial_stage));
        let finished_flag = Arc::new(Mutex::new(false));
        let runtime_manager = self.services.runtime_manager.clone();
        let target_dir = self.target_runtime_dir();

        self.spawn_runtime_progress_poller(progress_slot.clone(), finished_flag.clone(), cx);

        cx.spawn(async move |this, cx| {
            let progress_cb = progress_slot.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    runtime_manager.install_from_local_archive_to(
                        &archive_path,
                        &target_dir,
                        None,
                        &|stage| {
                            if let Ok(mut guard) = progress_cb.lock() {
                                *guard = stage;
                            }
                        },
                    )
                })
                .await;

            if let Ok(mut done) = finished_flag.lock() {
                *done = true;
            }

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

    fn spawn_runtime_progress_poller(
        &self,
        progress_slot: Arc<Mutex<RuntimeInstallStage>>,
        finished_flag: Arc<Mutex<bool>>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                let is_done = finished_flag.lock().map(|g| *g).unwrap_or(true);
                if is_done {
                    break;
                }
                let latest = progress_slot.lock().ok().map(|g| g.clone());
                if let Some(stage) = latest {
                    let res = this.update(cx, |app, cx| {
                        if matches!(app.runtime_state, RuntimeActionState::Running(_)) {
                            app.runtime_state = RuntimeActionState::Running(stage);
                            cx.notify();
                        }
                    });
                    if res.is_err() {
                        break;
                    }
                }
            }
        })
        .detach();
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
