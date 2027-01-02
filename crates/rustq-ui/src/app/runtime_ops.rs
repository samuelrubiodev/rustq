use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{ClipboardItem, Context, PathPromptOptions};
use rustq_compat::{
    AccelBits, BinaryFingerprint, CompatRequest, CompatResolution, DeviceBits, DisplayBits,
    ProbeCompleteness, QemuFacts, SemVer, TpmBackendBits,
};
use rustq_core::{
    Architecture, QemuDetectionReport, QemuInstallation, RuntimeInstallLocation,
    RuntimeInstallStage, VmSpec,
};

use crate::app::{EngineScanState, FeedbackNotice, RuntimeActionState, RustQApp};
use crate::components::Tone;

impl RustQApp {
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
