use std::path::Path;
use std::time::{Duration, Instant};

use gpui::Context;
use rustq_compat::{
    AttemptOutcome, CompatActionKind, DiagnosticSeverity, ExecutionSnapshot, IsoFacts,
    LaunchReadiness, PolicyMode, ProbeCompleteness, split_tagged_logs,
};
use rustq_core::{
    AcceleratorKind, Architecture, AssistMediaPolicy, CpuModelPreset, FirmwareMode, GuestOsProfile,
    VmSpec,
};

use crate::app::{
    ActiveRecoveryTrial, ActiveVmLaunch, FeedbackNotice, RecoveryTrialState, RustQApp, VmDetailTab,
};
use crate::compat_ui::{describe_recovery_mutation, policy_mode_for_settings};
use crate::components::Tone;

impl RustQApp {
    /// Returns the active compatibility solver policy (`Strict` only in Advanced Mode with strict policy enabled).
    pub fn active_policy_mode(&self) -> PolicyMode {
        policy_mode_for_settings(&self.saved_settings)
    }

    /// Ensures the active VM detail tab is visible in Simple Mode.
    pub fn ensure_simple_mode_tab(&mut self) {
        if matches!(
            self.active_vm_tab,
            VmDetailTab::Snapshots
                | VmDetailTab::Network
                | VmDetailTab::Logs
                | VmDetailTab::Advanced
        ) {
            self.active_vm_tab = VmDetailTab::General;
        }
    }

    /// Toggles Simple Mode / Advanced Mode and persists it immediately to `settings.toml`.
    pub fn toggle_advanced_mode(&mut self, cx: &mut Context<Self>) {
        let next = !self.saved_settings.advanced_mode;
        self.saved_settings.advanced_mode = next;
        self.draft_settings.advanced_mode = next;
        if !next {
            self.ensure_simple_mode_tab();
        }
        let _ = self.services.settings_repo.save(&self.saved_settings);
        self.invalidate_compat_cache_and_recompute_selected(cx);
        cx.notify();
    }

    /// Toggles expanded details for a compact pre-flight banner identified by `key`.
    pub fn toggle_preflight_details(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.expanded_preflight_details.remove(key) {
            self.expanded_preflight_details.insert(key.to_string());
        }
        cx.notify();
    }

    /// Toggles the discreet `(i)` ISO details card identified by `key`.
    pub fn toggle_iso_details(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.expanded_iso_details.remove(key) {
            self.expanded_iso_details.insert(key.to_string());
        }
        cx.notify();
    }

    /// Updates strict compatibility policy (effective in Advanced Mode) and persists immediately.
    pub fn set_strict_compat_policy(&mut self, strict: bool, cx: &mut Context<Self>) {
        self.saved_settings.strict_compat_policy = strict;
        self.draft_settings.strict_compat_policy = strict;
        let _ = self.services.settings_repo.save(&self.saved_settings);
        self.invalidate_compat_cache_and_recompute_selected(cx);
        cx.notify();
    }

    /// Invalidates cached `rustq-compat` derived state after a policy or mode change and
    /// triggers immediate re-evaluation for the currently selected VM.
    pub fn invalidate_compat_cache_and_recompute_selected(&mut self, cx: &mut Context<Self>) {
        self.expanded_preflight_details.clear();
        if self.active_recovery_trial.is_none() {
            self.vm_recovery_sessions.clear();
        }
        if let Some(vm) = self.selected_vm().cloned() {
            self.ensure_qemu_facts_probed(vm.architecture, cx);
            if let Some(iso_path) = vm.iso_path.clone() {
                self.ensure_iso_inspected(iso_path, false, cx);
            }
            let _ = self.resolve_compat(&vm);
        }
    }

    /// Returns true if a background `QemuFacts` probe is currently running for `arch`.
    pub fn is_probing_qemu(&self, arch: Architecture) -> bool {
        self.probing_qemu_archs.contains(&arch)
    }

    /// Returns true when the command preview is provisional (QEMU probe in flight or fallback-only with QEMU detected).
    pub fn is_preview_provisional(&self, arch: Architecture) -> bool {
        self.is_probing_qemu(arch)
            || (self.detected_qemu().is_some()
                && self.qemu_facts_for(arch).completeness == ProbeCompleteness::FallbackOnly)
    }

    /// Proactively probes `QemuFacts` in the background for `arch` if not yet cached.
    pub fn ensure_qemu_facts_probed(&mut self, arch: Architecture, cx: &mut Context<Self>) {
        let Some(installation) = self.detected_qemu().cloned() else {
            return;
        };
        let bin = self.qemu_binary_for_arch(&installation, arch);
        if self.qemu_facts.contains_key(&(bin.clone(), arch))
            || self.probing_qemu_archs.contains(&arch)
        {
            return;
        }
        self.probing_qemu_archs.insert(arch);
        let prober = self.compat.qemu_prober.clone();
        cx.spawn(async move |this, cx| {
            let facts = cx
                .background_executor()
                .spawn(async move { prober.probe(&installation, arch) })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.probing_qemu_archs.remove(&arch);
                app.qemu_facts.insert((bin, arch), facts);
                cx.notify();
            });
        })
        .detach();
    }

    /// Returns cached ISO inspection facts if already inspected.
    pub fn cached_iso_facts(&self, path: &Path) -> Option<&IsoFacts> {
        self.iso_facts_cache.get(path)
    }

    /// Inspects an ISO header in the background and caches the resulting [`IsoFacts`].
    /// When `auto_suggest_draft` is true and no manual preset is selected, automatically applies
    /// the suggested guest OS profile to `vm_draft`.
    pub fn ensure_iso_inspected(
        &mut self,
        path: std::path::PathBuf,
        auto_suggest_draft: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(existing) = self.iso_facts_cache.get(&path).cloned() {
            if auto_suggest_draft
                && self.vm_draft.active_preset.is_none()
                && let Some(suggested) = existing.suggested_guest_os()
            {
                self.vm_draft.guest_os = suggested;
                cx.notify();
            }
            return;
        }
        let inspector = self.compat.iso_inspector.clone();
        let path_clone = path.clone();
        cx.spawn(async move |this, cx| {
            let facts = cx
                .background_executor()
                .spawn(async move { inspector.inspect(&path_clone) })
                .await;
            let _ = this.update(cx, |app, cx| {
                if auto_suggest_draft
                    && app.vm_draft.active_preset.is_none()
                    && let Some(suggested) = facts.suggested_guest_os()
                {
                    app.vm_draft.guest_os = suggested;
                }
                app.iso_facts_cache.insert(path, facts);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_vm_draft_guest_os(&mut self, guest_os: GuestOsProfile, cx: &mut Context<Self>) {
        self.vm_draft.guest_os = guest_os;
        if matches!(
            guest_os,
            GuestOsProfile::Windows11 | GuestOsProfile::Windows10
        ) {
            self.vm_draft.firmware = FirmwareMode::Uefi;
        }
        cx.notify();
    }

    pub fn align_vm_guest_os_from_iso(
        &mut self,
        vm_id: &str,
        guest_os: GuestOsProfile,
        cx: &mut Context<Self>,
    ) {
        let Some(mut updated) = self.machines.iter().find(|m| m.id == vm_id).cloned() else {
            return;
        };
        updated.guest_os = guest_os;
        if let Err(err) = self
            .services
            .machine_catalog
            .save_machine(&self.saved_settings.vm_storage_dir, &updated)
        {
            self.dashboard_notice = Some(FeedbackNotice {
                message: err.to_string(),
                tone: Tone::Danger,
            });
            cx.notify();
            return;
        }
        self.replace_machine_in_memory(updated);
        self.dashboard_notice = None;
        self.push_toast(
            self.translator.t("compat.action_applied").to_string(),
            Tone::Success,
            cx,
        );
    }

    /// Applies a 1-click [`CompatActionKind`] remediation to a persisted VM (or displays a host guide).
    pub fn apply_compat_action(
        &mut self,
        vm_id: &str,
        action: CompatActionKind,
        cx: &mut Context<Self>,
    ) {
        match action {
            CompatActionKind::EnableWhpxGuide => {
                self.dashboard_notice = Some(FeedbackNotice {
                    message: self.translator.t("compat.guide_whpx").to_string(),
                    tone: Tone::Warning,
                });
                cx.notify();
                return;
            }
            CompatActionKind::FixKvmPermissionsGuide => {
                self.dashboard_notice = Some(FeedbackNotice {
                    message: self.translator.t("compat.guide_kvm").to_string(),
                    tone: Tone::Warning,
                });
                cx.notify();
                return;
            }
            _ => {}
        }

        let Some(mut updated) = self.machines.iter().find(|m| m.id == vm_id).cloned() else {
            return;
        };

        match action {
            CompatActionKind::AttachWin11Assist => {
                updated.security.win11_assist = AssistMediaPolicy::ForceEnable;
            }
            CompatActionKind::FallbackStandardUefi => {
                updated.firmware = FirmwareMode::Uefi;
                updated.security.secure_boot = false;
            }
            CompatActionKind::SwitchToTcg => {
                updated.accelerator = AcceleratorKind::Tcg;
            }
            CompatActionKind::SwitchToWestmere => {
                updated.qemu_tuning.cpu_model = CpuModelPreset::Westmere;
            }
            CompatActionKind::DisableHyperV => {
                updated.qemu_tuning.hyperv_enlightenments = false;
            }
            CompatActionKind::EnableWhpxGuide | CompatActionKind::FixKvmPermissionsGuide => {}
        }

        if let Err(err) = self
            .services
            .machine_catalog
            .save_machine(&self.saved_settings.vm_storage_dir, &updated)
        {
            self.dashboard_notice = Some(FeedbackNotice {
                message: err.to_string(),
                tone: Tone::Danger,
            });
            cx.notify();
            return;
        }

        self.replace_machine_in_memory(updated);
        self.dashboard_notice = None;
        self.push_toast(
            self.translator.t("compat.action_applied").to_string(),
            Tone::Success,
            cx,
        );
    }

    /// Applies a 1-click [`CompatActionKind`] remediation to `vm_draft` in the Create VM view.
    pub fn apply_draft_compat_action(&mut self, action: CompatActionKind, cx: &mut Context<Self>) {
        match action {
            CompatActionKind::AttachWin11Assist => {
                self.vm_draft.security.win11_assist = AssistMediaPolicy::ForceEnable;
            }
            CompatActionKind::FallbackStandardUefi => {
                self.vm_draft.firmware = FirmwareMode::Uefi;
                self.vm_draft.security.secure_boot = false;
            }
            CompatActionKind::SwitchToTcg => {
                self.vm_draft.accelerator = AcceleratorKind::Tcg;
            }
            CompatActionKind::EnableWhpxGuide => {
                self.create_vm_notice = Some(FeedbackNotice {
                    message: self.translator.t("compat.guide_whpx").to_string(),
                    tone: Tone::Warning,
                });
            }
            CompatActionKind::FixKvmPermissionsGuide => {
                self.create_vm_notice = Some(FeedbackNotice {
                    message: self.translator.t("compat.guide_kvm").to_string(),
                    tone: Tone::Warning,
                });
            }
            CompatActionKind::SwitchToWestmere | CompatActionKind::DisableHyperV => {}
        }
        cx.notify();
    }

    /// Triggers a remote `compat-kb` synchronization in the background and hot-reloads the KB.
    pub fn trigger_kb_sync(&mut self, silent: bool, cx: &mut Context<Self>) {
        let Some(syncer) = self.compat.kb_syncer.clone() else {
            return;
        };
        if self.kb_sync_busy {
            return;
        }
        self.kb_sync_busy = true;
        if !silent {
            cx.notify();
        }

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { syncer.sync_now() })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.kb_sync_busy = false;
                match result {
                    Ok(status) => {
                        app.kb_status = status;
                        if !silent {
                            app.settings_notice = None;
                            app.push_toast(
                                app.translator.t("settings.kb_sync_ok").to_string(),
                                Tone::Success,
                                cx,
                            );
                        }
                    }
                    Err(err) => {
                        if !silent {
                            app.settings_notice = Some(FeedbackNotice {
                                message: format!(
                                    "{}: {err}",
                                    app.translator.t("settings.kb_sync_err")
                                ),
                                tone: Tone::Warning,
                            });
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs evidence-based diagnosis (Level 2) on captured logs and the active or resolved plan for `vm_id`.
    pub fn diagnose_vm(&mut self, vm_id: &str, cx: &mut Context<Self>) {
        let Some(spec) = self.machines.iter().find(|m| m.id == vm_id).cloned() else {
            return;
        };
        let (plan, started_at) = if let Some(active) = self.active_launches.get(vm_id) {
            (active.plan.clone(), Some(active.started_at))
        } else {
            let resolution = self.resolve_compat(&spec);
            (resolution.plan, None)
        };

        let raw_logs = self.services.vm_runner.vm_logs(vm_id);
        let (stdout_lines, stderr_lines) = split_tagged_logs(&raw_logs);
        let exit_code = self.services.vm_runner.last_exit_code(vm_id);
        let run_state = self.services.vm_runner.vm_run_state(vm_id);
        let elapsed = started_at
            .map(|t| t.elapsed())
            .unwrap_or_else(|| Duration::from_secs(0));

        let snapshot = ExecutionSnapshot {
            plan: &plan,
            qmp_state: Some(run_state),
            exit_code,
            stdout_lines,
            stderr_lines,
            elapsed_secs: elapsed.as_secs(),
        };

        let report = self.compat.engine.diagnose(&snapshot);
        self.vm_diagnoses.insert(vm_id.to_string(), report);
        cx.notify();
    }

    /// Starts a reversible single-variable guided recovery session (Level 3) for `vm_id`.
    pub fn start_guided_recovery(&mut self, vm_id: &str, cx: &mut Context<Self>) {
        let Some(spec) = self.machines.iter().find(|m| m.id == vm_id).cloned() else {
            return;
        };
        if !self.vm_diagnoses.contains_key(vm_id) {
            self.diagnose_vm(vm_id, cx);
        }
        let Some(diagnosis) = self.vm_diagnoses.get(vm_id).cloned() else {
            return;
        };
        let resolution = self
            .active_launches
            .get(vm_id)
            .map(|l| l.resolution.clone())
            .unwrap_or_else(|| self.resolve_compat(&spec));

        let session = self
            .compat
            .engine
            .start_recovery(spec, &diagnosis, &resolution);
        self.vm_recovery_sessions.insert(vm_id.to_string(), session);
        cx.notify();
    }

    /// Launches the next single-variable recovery candidate in memory WITHOUT modifying `vm.toml`.
    pub fn try_next_recovery_candidate(&mut self, vm_id: &str, cx: &mut Context<Self>) {
        let Some(installation) = self.detected_qemu().cloned() else {
            self.dashboard_notice = Some(FeedbackNotice {
                message: self.translator.t("dashboard.no_qemu_notice").to_string(),
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        };

        let next = self
            .vm_recovery_sessions
            .get_mut(vm_id)
            .and_then(|session| session.next_attempt())
            .map(|attempt| (attempt.candidate.clone(), attempt.spec.clone()));

        let Some((candidate, candidate_spec)) = next else {
            self.dashboard_notice = Some(FeedbackNotice {
                message: self.translator.t("compat.recovery_exhausted").to_string(),
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        };

        let resolution = self.resolve_compat(&candidate_spec);
        if resolution.readiness == LaunchReadiness::Blocked {
            let reason = resolution
                .diagnostics
                .iter()
                .find(|d| d.severity == DiagnosticSeverity::Blocker)
                .map(|d| d.detail.clone())
                .unwrap_or_else(|| self.translator.t("compat.readiness_blocked").to_string());
            if let Some(session) = self.vm_recovery_sessions.get_mut(vm_id) {
                session.record_outcome(AttemptOutcome::Failed {
                    reason: reason.clone(),
                });
            }
            self.dashboard_notice = Some(FeedbackNotice {
                message: reason,
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        }

        let plan = resolution.plan.clone();
        let launcher = self.compat.planned_launcher.clone();
        let display_mode = self.saved_settings.display_window_mode;
        let vm_id_owned = vm_id.to_string();
        let candidate_label = describe_recovery_mutation(&candidate.mutation, &self.translator);

        self.active_recovery_trial = Some(ActiveRecoveryTrial {
            vm_id: vm_id_owned.clone(),
            candidate_label,
            candidate_spec: candidate_spec.clone(),
            state: RecoveryTrialState::Starting,
        });
        self.active_launches.insert(
            vm_id_owned.clone(),
            ActiveVmLaunch {
                plan: plan.clone(),
                resolution,
                started_at: Instant::now(),
                user_stopped: false,
            },
        );
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result =
                cx.background_executor()
                    .spawn(async move {
                        launcher.start_with_plan_mode(&installation, &plan, display_mode)
                    })
                    .await;

            let _ = this.update(cx, |app, cx| {
                match result {
                    Ok(_) => {
                        app.running_vm_ids.insert(vm_id_owned.clone());
                        app.paused_vm_ids.remove(&vm_id_owned);
                        if let Some(trial) = app.active_recovery_trial.as_mut()
                            && trial.vm_id == vm_id_owned
                        {
                            trial.state = RecoveryTrialState::Running;
                        }
                    }
                    Err(err) => {
                        let reason = err.to_string();
                        if app
                            .active_recovery_trial
                            .as_ref()
                            .is_some_and(|t| t.vm_id == vm_id_owned)
                        {
                            app.active_recovery_trial = None;
                        }
                        if let Some(session) = app.vm_recovery_sessions.get_mut(&vm_id_owned) {
                            session.record_outcome(AttemptOutcome::Failed {
                                reason: reason.clone(),
                            });
                        }
                        app.dashboard_notice = Some(FeedbackNotice {
                            message: reason,
                            tone: Tone::Danger,
                        });
                        app.diagnose_vm(&vm_id_owned, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Commits the successful recovery trial permanently to `vm.toml` and ends the recovery session.
    pub fn commit_active_recovery(&mut self, vm_id: &str, cx: &mut Context<Self>) {
        let can_commit = self
            .active_recovery_trial
            .as_ref()
            .is_some_and(|t| t.vm_id == vm_id && t.can_commit());
        if !can_commit {
            return;
        }
        let Some(mut session) = self.vm_recovery_sessions.remove(vm_id) else {
            self.active_recovery_trial = None;
            cx.notify();
            return;
        };
        session.record_outcome(AttemptOutcome::Succeeded);
        let Some(committed) = session.commit_spec().cloned() else {
            self.active_recovery_trial = None;
            cx.notify();
            return;
        };
        if let Err(err) = self
            .services
            .machine_catalog
            .save_machine(&self.saved_settings.vm_storage_dir, &committed)
        {
            self.dashboard_notice = Some(FeedbackNotice {
                message: err.to_string(),
                tone: Tone::Danger,
            });
            self.vm_recovery_sessions.insert(vm_id.to_string(), session);
            cx.notify();
            return;
        }
        self.replace_machine_in_memory(committed);
        self.active_recovery_trial = None;
        self.vm_diagnoses.remove(vm_id);
        self.dashboard_notice = None;
        self.push_toast(
            self.translator.t("compat.recovery_committed").to_string(),
            Tone::Success,
            cx,
        );
    }

    /// Marks the active recovery trial as failed, stops it if running, and tries the next candidate.
    pub fn reject_and_try_next_recovery(&mut self, vm_id: &str, cx: &mut Context<Self>) {
        if let Some(launch) = self.active_launches.get_mut(vm_id) {
            launch.user_stopped = true;
        }
        let _ = self.services.vm_runner.stop_vm(vm_id);
        self.running_vm_ids.remove(vm_id);
        self.paused_vm_ids.remove(vm_id);
        let already_failed = self
            .active_recovery_trial
            .as_ref()
            .is_some_and(|t| t.vm_id == vm_id && t.state == RecoveryTrialState::Failed);
        self.active_recovery_trial = None;

        if !already_failed && let Some(session) = self.vm_recovery_sessions.get_mut(vm_id) {
            session.record_outcome(AttemptOutcome::Failed {
                reason: "user reported candidate did not resolve issue".to_string(),
            });
        }
        self.try_next_recovery_candidate(vm_id, cx);
    }

    /// Aborts guided recovery, stops any trial VM, and reverts cleanly to the baseline `VmSpec`.
    pub fn revert_recovery(&mut self, vm_id: &str, cx: &mut Context<Self>) {
        if let Some(launch) = self.active_launches.get_mut(vm_id) {
            launch.user_stopped = true;
        }
        let _ = self.services.vm_runner.stop_vm(vm_id);
        self.running_vm_ids.remove(vm_id);
        self.paused_vm_ids.remove(vm_id);
        self.active_recovery_trial = None;

        if let Some(mut session) = self.vm_recovery_sessions.remove(vm_id) {
            let baseline = session.revert_to_baseline();
            self.replace_machine_in_memory(baseline.clone());
        }
        self.dashboard_notice = None;
        self.push_toast(
            self.translator.t("compat.recovery_reverted").to_string(),
            Tone::Info,
            cx,
        );
    }

    fn replace_machine_in_memory(&mut self, updated: VmSpec) {
        if let Some(existing) = self.machines.iter_mut().find(|m| m.id == updated.id) {
            *existing = updated.clone();
        }
        if let Some(editing) = &mut self.editing_vm
            && editing.id == updated.id
        {
            *editing = updated;
        }
    }
}
