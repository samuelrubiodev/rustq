use std::collections::HashSet;
use std::path::PathBuf;

use gpui::Context;
use rustq_core::{DiskFormat, ExtraDiskSpec, VmSpec};
use std::time::Duration;

use tracing::{info, warn};

use crate::app::{FeedbackNotice, RustQApp, VmDetailTab, slugify_preview};
use crate::components::Tone;

impl RustQApp {
    pub fn shutdown_vm_acpi(&mut self, vm_id: String, cx: &mut Context<Self>) {
        if let Some(launch) = self.active_launches.get_mut(&vm_id) {
            launch.user_stopped = true;
        }
        self.paused_vm_ids.remove(&vm_id);
        self.shutting_down_vm_ids.insert(vm_id.clone());
        self.dashboard_notice = Some(FeedbackNotice {
            message: self
                .translator
                .t("dashboard.vm_acpi_sent_notice")
                .to_string(),
            tone: Tone::Info,
        });
        cx.notify();

        let runner = self.services.vm_runner.clone();
        let watcher_runner = self.services.vm_runner.clone();
        let target_id = vm_id.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { runner.shutdown_vm_acpi(&target_id) })
                .await;

            match result {
                Ok(()) => {
                    let watch_id = vm_id.clone();
                    let exited = cx
                        .background_executor()
                        .spawn(async move {
                            for _ in 0..16 {
                                std::thread::sleep(Duration::from_millis(500));
                                if !watcher_runner
                                    .running_vm_ids()
                                    .iter()
                                    .any(|id| id == &watch_id)
                                {
                                    return true;
                                }
                            }
                            false
                        })
                        .await;

                    let _ = this.update(cx, |app, cx| {
                        app.sync_running_vms(cx);
                        if exited {
                            app.shutting_down_vm_ids.remove(&vm_id);
                            if app.selected_vm_id.as_deref() == Some(vm_id.as_str()) {
                                app.dashboard_notice = None;
                            }
                        } else if app.shutting_down_vm_ids.contains(&vm_id)
                            && app.selected_vm_id.as_deref() == Some(vm_id.as_str())
                        {
                            app.dashboard_notice = Some(FeedbackNotice {
                                message: app
                                    .translator
                                    .t("dashboard.vm_shutdown_timeout_notice")
                                    .to_string(),
                                tone: Tone::Warning,
                            });
                        }
                        cx.notify();
                    });
                }
                Err(err) => {
                    warn!("Graceful VM shutdown failed: {err}");
                    let _ = this.update(cx, |app, cx| {
                        app.shutting_down_vm_ids.remove(&vm_id);
                        app.dashboard_notice = Some(FeedbackNotice {
                            message: app.translator.t("dashboard.vm_control_error").to_string(),
                            tone: Tone::Danger,
                        });
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub fn pause_or_resume_vm(&mut self, vm_id: String, cx: &mut Context<Self>) {
        let is_paused = self.paused_vm_ids.contains(&vm_id);
        let runner = self.services.vm_runner.clone();
        let target_id = vm_id.clone();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    if is_paused {
                        runner.resume_vm(&target_id)
                    } else {
                        runner.pause_vm(&target_id)
                    }
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                match result {
                    Ok(()) => {
                        if is_paused {
                            app.paused_vm_ids.remove(&vm_id);
                            app.dashboard_notice = Some(FeedbackNotice {
                                message: app
                                    .translator
                                    .t("dashboard.vm_resumed_notice")
                                    .to_string(),
                                tone: Tone::Success,
                            });
                        } else {
                            app.paused_vm_ids.insert(vm_id);
                            app.dashboard_notice = Some(FeedbackNotice {
                                message: app.translator.t("dashboard.vm_paused_notice").to_string(),
                                tone: Tone::Info,
                            });
                        }
                    }
                    Err(err) => {
                        warn!("VM pause/resume failed: {err}");
                        app.dashboard_notice = Some(FeedbackNotice {
                            message: app.translator.t("dashboard.vm_control_error").to_string(),
                            tone: Tone::Danger,
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn reset_vm_qmp(&mut self, vm_id: String, cx: &mut Context<Self>) {
        let runner = self.services.vm_runner.clone();
        let target_id = vm_id.clone();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { runner.reset_vm(&target_id) })
                .await;

            let _ = this.update(cx, |app, cx| {
                match result {
                    Ok(()) => {
                        app.paused_vm_ids.remove(&vm_id);
                        app.shutting_down_vm_ids.remove(&vm_id);
                        app.dashboard_notice = Some(FeedbackNotice {
                            message: app.translator.t("dashboard.vm_reset_notice").to_string(),
                            tone: Tone::Info,
                        });
                    }
                    Err(err) => {
                        warn!("VM reset failed: {err}");
                        app.dashboard_notice = Some(FeedbackNotice {
                            message: app.translator.t("dashboard.vm_control_error").to_string(),
                            tone: Tone::Danger,
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn refresh_selected_storage_metadata(&mut self, cx: &mut Context<Self>) {
        let Some(installation) = self.detected_qemu().cloned() else {
            return;
        };
        let Some(vm) = self.selected_vm().cloned() else {
            self.selected_disk_info = None;
            self.selected_snapshots.clear();
            return;
        };

        self.storage_inspect_busy = true;
        let disk_manager = self.services.disk_manager.clone();
        let target_vm_id = vm.id.clone();
        let disk_path = vm.disk_path.clone();
        let is_qcow2 = vm.disk_format == DiskFormat::Qcow2;

        cx.spawn(async move |this, cx| {
            let (disk_info, snapshots) = cx
                .background_executor()
                .spawn(async move {
                    let info = disk_manager
                        .inspect_disk(&installation.qemu_img, &disk_path)
                        .ok();
                    let snaps = if is_qcow2 {
                        disk_manager
                            .list_snapshots(&installation.qemu_img, &disk_path)
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    };
                    (info, snaps)
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.storage_inspect_busy = false;
                if app.selected_vm().map(|v| v.id.as_str()) == Some(target_vm_id.as_str()) {
                    app.selected_disk_info = disk_info;
                    app.selected_snapshots = snapshots;
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn create_snapshot(&mut self, cx: &mut Context<Self>) {
        if self.disk_op_busy {
            return;
        }
        let Some(installation) = self.detected_qemu().cloned() else {
            return;
        };
        let Some(vm) = self.selected_vm().cloned() else {
            return;
        };
        if self.running_vm_ids.contains(&vm.id) {
            self.dashboard_notice = Some(FeedbackNotice {
                message: self
                    .translator
                    .t("dashboard.snapshots_running_warning")
                    .to_string(),
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        }
        let name = self.snapshot_name_input.read(cx).value().trim().to_string();
        if name.is_empty() {
            self.dashboard_notice = Some(FeedbackNotice {
                message: self
                    .translator
                    .t("dashboard.snapshot_name_empty_error")
                    .to_string(),
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        }

        self.disk_op_busy = true;
        let disk_manager = self.services.disk_manager.clone();
        let disk_path = vm.disk_path.clone();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    disk_manager.create_snapshot(&installation.qemu_img, &disk_path, &name)
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.disk_op_busy = false;
                match result {
                    Ok(()) => {
                        app.snapshot_name_input
                            .update(cx, |input, cx| input.set_value("", cx));
                        app.dashboard_notice = Some(FeedbackNotice {
                            message: app
                                .translator
                                .t("dashboard.snapshot_created_notice")
                                .to_string(),
                            tone: Tone::Success,
                        });
                        app.refresh_selected_storage_metadata(cx);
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
        cx.notify();
    }

    pub fn restore_snapshot(&mut self, snapshot_name: String, cx: &mut Context<Self>) {
        if self.disk_op_busy {
            return;
        }
        let Some(installation) = self.detected_qemu().cloned() else {
            return;
        };
        let Some(vm) = self.selected_vm().cloned() else {
            return;
        };
        if self.running_vm_ids.contains(&vm.id) {
            self.dashboard_notice = Some(FeedbackNotice {
                message: self
                    .translator
                    .t("dashboard.snapshots_running_warning")
                    .to_string(),
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        }

        self.disk_op_busy = true;
        let disk_manager = self.services.disk_manager.clone();
        let disk_path = vm.disk_path.clone();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    disk_manager.restore_snapshot(
                        &installation.qemu_img,
                        &disk_path,
                        &snapshot_name,
                    )
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.disk_op_busy = false;
                match result {
                    Ok(()) => {
                        app.dashboard_notice = Some(FeedbackNotice {
                            message: app
                                .translator
                                .t("dashboard.snapshot_restored_notice")
                                .to_string(),
                            tone: Tone::Success,
                        });
                        app.refresh_selected_storage_metadata(cx);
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
        cx.notify();
    }

    pub fn delete_snapshot(&mut self, snapshot_name: String, cx: &mut Context<Self>) {
        if self.disk_op_busy {
            return;
        }
        let Some(installation) = self.detected_qemu().cloned() else {
            return;
        };
        let Some(vm) = self.selected_vm().cloned() else {
            return;
        };
        if self.running_vm_ids.contains(&vm.id) {
            self.dashboard_notice = Some(FeedbackNotice {
                message: self
                    .translator
                    .t("dashboard.snapshots_running_warning")
                    .to_string(),
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        }

        self.disk_op_busy = true;
        let disk_manager = self.services.disk_manager.clone();
        let disk_path = vm.disk_path.clone();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    disk_manager.delete_snapshot(&installation.qemu_img, &disk_path, &snapshot_name)
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.disk_op_busy = false;
                match result {
                    Ok(()) => {
                        app.dashboard_notice = Some(FeedbackNotice {
                            message: app
                                .translator
                                .t("dashboard.snapshot_deleted_notice")
                                .to_string(),
                            tone: Tone::Info,
                        });
                        app.refresh_selected_storage_metadata(cx);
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
        cx.notify();
    }

    pub fn resize_primary_disk(&mut self, cx: &mut Context<Self>) {
        if self.disk_op_busy {
            return;
        }
        let Some(installation) = self.detected_qemu().cloned() else {
            return;
        };
        let Some(mut spec) = self.selected_vm().cloned() else {
            return;
        };
        if self.running_vm_ids.contains(&spec.id) {
            self.dashboard_notice = Some(FeedbackNotice {
                message: self
                    .translator
                    .t("dashboard.edit_running_warning")
                    .to_string(),
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        }
        let parsed = self
            .resize_disk_input
            .read(cx)
            .value()
            .trim()
            .parse::<u32>();
        let Ok(new_size_gib) = parsed else {
            self.dashboard_notice = Some(FeedbackNotice {
                message: self
                    .translator
                    .t("dashboard.resize_must_grow_error")
                    .to_string(),
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        };
        if new_size_gib <= spec.disk_size_gib || new_size_gib > 16_384 {
            self.dashboard_notice = Some(FeedbackNotice {
                message: self
                    .translator
                    .t("dashboard.resize_must_grow_error")
                    .to_string(),
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        }

        self.disk_op_busy = true;
        let disk_manager = self.services.disk_manager.clone();
        let catalog = self.services.machine_catalog.clone();
        let storage_dir = self.saved_settings.vm_storage_dir.clone();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    disk_manager.resize_disk(
                        &installation.qemu_img,
                        &spec.disk_path,
                        new_size_gib,
                    )?;
                    spec.disk_size_gib = new_size_gib;
                    catalog.save_machine(&storage_dir, &spec)?;
                    Ok::<VmSpec, rustq_core::CoreError>(spec)
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.disk_op_busy = false;
                match result {
                    Ok(updated) => {
                        app.editing_vm = Some(updated);
                        app.dashboard_notice = Some(FeedbackNotice {
                            message: app
                                .translator
                                .t("dashboard.disk_resized_notice")
                                .to_string(),
                            tone: Tone::Success,
                        });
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
        cx.notify();
    }

    pub fn add_extra_disk(&mut self, cx: &mut Context<Self>) {
        if self.disk_op_busy {
            return;
        }
        let Some(installation) = self.detected_qemu().cloned() else {
            return;
        };
        let Some(mut spec) = self.selected_vm().cloned() else {
            return;
        };
        if self.running_vm_ids.contains(&spec.id) {
            return;
        }
        let size_gib = self
            .extra_disk_size_input
            .read(cx)
            .value()
            .trim()
            .parse::<u32>()
            .unwrap_or(20)
            .clamp(1, 16_384);

        let vm_dir = spec
            .disk_path
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| self.saved_settings.vm_storage_dir.join(&spec.id));
        let ext = spec.disk_format.as_str();
        let mut idx = spec.extra_disks.len() + 1;
        let disk_path = loop {
            let candidate = vm_dir.join(format!("data-{idx}.{ext}"));
            let used = spec.extra_disks.iter().any(|d| d.path == candidate);
            if !used && !candidate.exists() {
                break candidate;
            }
            idx += 1;
        };

        let format = spec.disk_format;
        self.disk_op_busy = true;
        let disk_manager = self.services.disk_manager.clone();
        let catalog = self.services.machine_catalog.clone();
        let storage_dir = self.saved_settings.vm_storage_dir.clone();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    disk_manager.create_disk(
                        &installation.qemu_img,
                        &disk_path,
                        format,
                        size_gib,
                    )?;
                    spec.extra_disks.push(ExtraDiskSpec {
                        path: disk_path,
                        format,
                        size_gib,
                    });
                    catalog.save_machine(&storage_dir, &spec)?;
                    Ok::<VmSpec, rustq_core::CoreError>(spec)
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.disk_op_busy = false;
                match result {
                    Ok(updated) => {
                        app.editing_vm = Some(updated);
                        app.dashboard_notice = Some(FeedbackNotice {
                            message: app
                                .translator
                                .t("dashboard.extra_disk_added_notice")
                                .to_string(),
                            tone: Tone::Success,
                        });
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
        cx.notify();
    }

    pub fn remove_extra_disk(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.disk_op_busy {
            return;
        }
        let Some(mut spec) = self.selected_vm().cloned() else {
            return;
        };
        if self.running_vm_ids.contains(&spec.id) || index >= spec.extra_disks.len() {
            return;
        }

        let removed = spec.extra_disks.remove(index);
        self.disk_op_busy = true;
        let catalog = self.services.machine_catalog.clone();
        let storage_dir = self.saved_settings.vm_storage_dir.clone();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    if removed.path.exists() {
                        let _ = std::fs::remove_file(&removed.path);
                    }
                    catalog.save_machine(&storage_dir, &spec)?;
                    Ok::<VmSpec, rustq_core::CoreError>(spec)
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.disk_op_busy = false;
                match result {
                    Ok(updated) => {
                        app.editing_vm = Some(updated);
                        app.dashboard_notice = Some(FeedbackNotice {
                            message: app
                                .translator
                                .t("dashboard.extra_disk_removed_notice")
                                .to_string(),
                            tone: Tone::Info,
                        });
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
        cx.notify();
    }

    pub fn clone_selected_vm(&mut self, cx: &mut Context<Self>) {
        if self.disk_op_busy {
            return;
        }
        let Some(source) = self.selected_vm().cloned() else {
            return;
        };
        if self.running_vm_ids.contains(&source.id) {
            self.dashboard_notice = Some(FeedbackNotice {
                message: self
                    .translator
                    .t("dashboard.clone_vm_running_warning")
                    .to_string(),
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        }

        let new_name = self.clone_vm_name_input.read(cx).value().trim().to_string();
        if new_name.is_empty() {
            self.dashboard_notice = Some(FeedbackNotice {
                message: self
                    .translator
                    .t("dashboard.clone_name_empty_error")
                    .to_string(),
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        }

        let base_slug = slugify_preview(&new_name);
        let existing_ids: HashSet<String> = self.machines.iter().map(|m| m.id.clone()).collect();
        let mut new_id = base_slug.clone();
        let mut suffix = 2u32;
        while existing_ids.contains(&new_id) {
            new_id = format!("{base_slug}-{suffix}");
            suffix += 1;
        }

        self.disk_op_busy = true;
        let catalog = self.services.machine_catalog.clone();
        let storage_dir = self.saved_settings.vm_storage_dir.clone();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let target_dir = storage_dir.join(&new_id);
                    std::fs::create_dir_all(&target_dir)
                        .map_err(|e| rustq_core::CoreError::Persistence(e.to_string()))?;

                    let primary_name = source
                        .disk_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("disk.qcow2");
                    let new_disk_path = target_dir.join(primary_name);
                    if source.disk_path.exists() {
                        std::fs::copy(&source.disk_path, &new_disk_path)
                            .map_err(|e| rustq_core::CoreError::Persistence(e.to_string()))?;
                    }

                    let mut new_extra_disks = Vec::with_capacity(source.extra_disks.len());
                    for (idx, extra) in source.extra_disks.iter().enumerate() {
                        let fname = extra
                            .path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .map(str::to_string)
                            .unwrap_or_else(|| {
                                format!("data-{}.{}", idx + 1, extra.format.as_str())
                            });
                        let dest = target_dir.join(fname);
                        if extra.path.exists() {
                            std::fs::copy(&extra.path, &dest)
                                .map_err(|e| rustq_core::CoreError::Persistence(e.to_string()))?;
                        }
                        new_extra_disks.push(ExtraDiskSpec {
                            path: dest,
                            format: extra.format,
                            size_gib: extra.size_gib,
                        });
                    }

                    let cloned_spec = VmSpec {
                        id: new_id,
                        name: new_name,
                        architecture: source.architecture,
                        cpu_cores: source.cpu_cores,
                        memory_mib: source.memory_mib,
                        disk_format: source.disk_format,
                        disk_size_gib: source.disk_size_gib,
                        disk_path: new_disk_path,
                        extra_disks: new_extra_disks,
                        iso_path: source.iso_path,
                        accelerator: source.accelerator,
                        guest_resolution: source.guest_resolution,
                        auto_guest_resolution: source.auto_guest_resolution,
                        clipboard_sharing: source.clipboard_sharing,
                        firmware: source.firmware,
                        boot_order: source.boot_order,
                        network: source.network.clone(),
                        qemu_tuning: source.qemu_tuning.clone(),
                        security: source.security,
                        guest_os: source.guest_os,
                    };
                    catalog.save_machine(&storage_dir, &cloned_spec)?;
                    Ok::<VmSpec, rustq_core::CoreError>(cloned_spec)
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.disk_op_busy = false;
                match result {
                    Ok(cloned) => {
                        info!(id = %cloned.id, name = %cloned.name, "cloned VM");
                        app.selected_vm_id = Some(cloned.id.clone());
                        app.active_vm_tab = VmDetailTab::General;
                        app.dashboard_notice = Some(FeedbackNotice {
                            message: app.translator.t("dashboard.vm_cloned_notice").to_string(),
                            tone: Tone::Success,
                        });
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
        cx.notify();
    }
}
