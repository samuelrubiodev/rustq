use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;

use gpui::Context;
use rustq_compat::{AttemptOutcome, CompatRequest, DiagnosticSeverity, LaunchReadiness};
use rustq_core::VmSpec;
use tracing::{error, info};

use crate::app::{
    ActiveVmLaunch, FeedbackNotice, RecoveryTrialState, RustQApp, VmDetailTab, VmDraft,
};
use crate::components::Tone;
use crate::views::NavRoute;

impl RustQApp {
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

    pub(super) fn persist_vm_spec_async(&mut self, spec: VmSpec, cx: &mut Context<Self>) {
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
                        app.vm_draft = VmDraft::from_settings(
                            &app.saved_settings,
                            app.capabilities.default_architecture(),
                        );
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
}
