use gpui::{Context, PathPromptOptions};
use rustq_core::{AppSettings, CreateVmRequest, IsoStorageLocation, VmSpec};
use tracing::info;

use crate::app::{FeedbackNotice, LogFilter, RustQApp, SettingsTab, VmDraft};
use crate::components::Tone;
use crate::i18n::Translator;

impl RustQApp {
    pub(super) fn ensure_editing_selected_vm(&mut self) {
        if let Some(vm) = self.selected_vm().cloned()
            && self.editing_vm.as_ref().map(|e| e.id.as_str()) != Some(vm.id.as_str())
        {
            self.editing_vm = Some(vm);
        }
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

    pub fn toggle_create_advanced(&mut self, cx: &mut Context<Self>) {
        self.show_create_advanced = !self.show_create_advanced;
        cx.notify();
    }

    pub fn toggle_create_vm_command(&mut self, cx: &mut Context<Self>) {
        self.create_vm_show_command = !self.create_vm_show_command;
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
}
