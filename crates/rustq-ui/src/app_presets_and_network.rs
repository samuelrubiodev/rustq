use std::fs;

use gpui::{ClipboardItem, Context};
use rustq_core::{
    CpuModelPreset, NetworkMode, NicModel, PortForwardRule, PortProtocol, QemuTuningConfig,
    VmPreset, WhpxIrqchipMode, split_qemu_args,
};

use crate::app::{FeedbackNotice, InventoryStatusFilter, RustQApp};
use crate::components::Tone;

impl RustQApp {
    /// Applies a quick hardware/firmware profile to the Create VM draft and syncs numeric inputs.
    pub fn apply_vm_preset(&mut self, preset: VmPreset, cx: &mut Context<Self>) {
        let values = preset.defaults_for_host(
            self.capabilities.logical_cpus,
            self.capabilities.total_memory_gib(),
        );
        self.vm_draft.active_preset = Some(preset);
        self.vm_draft.guest_os = preset.guest_os_profile();
        self.vm_draft.cpu_cores = values.cpu_cores;
        self.vm_draft.memory_mib = values.memory_mib;
        self.vm_draft.disk_size_gib = values.disk_size_gib;
        self.vm_draft.firmware = values.firmware;
        if values.firmware != rustq_core::FirmwareMode::Uefi {
            self.vm_draft.security.secure_boot = false;
        }
        self.vm_draft.network.model = values.nic_model;
        self.vm_draft.guest_resolution = values.guest_resolution;
        self.vm_draft.auto_guest_resolution = values.auto_guest_resolution;

        let cpu_str = values.cpu_cores.to_string();
        let ram_str = (values.memory_mib / 1024).max(1).to_string();
        let disk_str = values.disk_size_gib.to_string();
        self.create_cpu_input
            .update(cx, |inp, cx| inp.set_value(cpu_str, cx));
        self.create_ram_input
            .update(cx, |inp, cx| inp.set_value(ram_str, cx));
        self.create_disk_input
            .update(cx, |inp, cx| inp.set_value(disk_str, cx));
        cx.notify();
    }

    pub fn set_inventory_status_filter(
        &mut self,
        filter: InventoryStatusFilter,
        cx: &mut Context<Self>,
    ) {
        self.inventory_status_filter = filter;
        cx.notify();
    }

    pub fn set_fwd_protocol(&mut self, protocol: PortProtocol, cx: &mut Context<Self>) {
        self.fwd_protocol = protocol;
        cx.notify();
    }

    fn persist_selected_vm_network(
        &mut self,
        mutate: impl FnOnce(&mut rustq_core::NetworkConfig),
        success_key: &'static str,
        cx: &mut Context<Self>,
    ) {
        let Some(mut spec) = self.selected_vm().cloned() else {
            return;
        };
        if self.running_vm_ids.contains(&spec.id) {
            self.dashboard_notice = Some(FeedbackNotice {
                message: self
                    .translator
                    .t("dashboard.net_running_locked")
                    .to_string(),
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        }
        mutate(&mut spec.network);
        if let Err(err) = spec.validate() {
            self.dashboard_notice = Some(FeedbackNotice {
                message: err.to_string(),
                tone: Tone::Danger,
            });
            cx.notify();
            return;
        }
        let storage_dir = self.saved_settings.vm_storage_dir.clone();
        match self
            .services
            .machine_catalog
            .save_machine(&storage_dir, &spec)
        {
            Ok(()) => {
                if let Some(slot) = self.machines.iter_mut().find(|m| m.id == spec.id) {
                    *slot = spec.clone();
                }
                if let Some(editing) = &mut self.editing_vm
                    && editing.id == spec.id
                {
                    editing.network = spec.network.clone();
                }
                self.dashboard_notice = None;
                self.push_toast(
                    self.translator.t(success_key).to_string(),
                    Tone::Success,
                    cx,
                );
            }
            Err(err) => {
                self.dashboard_notice = Some(FeedbackNotice {
                    message: err.to_string(),
                    tone: Tone::Danger,
                });
            }
        }
        cx.notify();
    }

    pub fn set_vm_network_mode(&mut self, mode: NetworkMode, cx: &mut Context<Self>) {
        self.persist_selected_vm_network(|net| net.mode = mode, "dashboard.net_saved", cx);
    }

    pub fn set_vm_nic_model(&mut self, model: NicModel, cx: &mut Context<Self>) {
        self.persist_selected_vm_network(|net| net.model = model, "dashboard.net_saved", cx);
    }

    pub fn add_port_forward_rule(&mut self, cx: &mut Context<Self>) {
        let host_raw = self.fwd_host_port_input.read(cx).value().trim().to_string();
        let guest_raw = self
            .fwd_guest_port_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let label = self.fwd_label_input.read(cx).value().trim().to_string();

        let (Ok(host_port), Ok(guest_port)) = (host_raw.parse::<u16>(), guest_raw.parse::<u16>())
        else {
            self.dashboard_notice = Some(FeedbackNotice {
                message: self.translator.t("dashboard.net_invalid_ports").to_string(),
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        };

        let rule = PortForwardRule {
            protocol: self.fwd_protocol,
            host_port,
            guest_port,
            label,
        };
        if let Err(err) = rule.validate() {
            self.dashboard_notice = Some(FeedbackNotice {
                message: err.to_string(),
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        }

        self.persist_selected_vm_network(
            |net| net.port_forwards.push(rule),
            "dashboard.net_rule_added",
            cx,
        );
        self.fwd_host_port_input
            .update(cx, |inp, cx| inp.set_value("", cx));
        self.fwd_guest_port_input
            .update(cx, |inp, cx| inp.set_value("", cx));
        self.fwd_label_input
            .update(cx, |inp, cx| inp.set_value("", cx));
    }

    pub fn remove_port_forward_rule(&mut self, index: usize, cx: &mut Context<Self>) {
        self.persist_selected_vm_network(
            |net| {
                if index < net.port_forwards.len() {
                    net.port_forwards.remove(index);
                }
            },
            "dashboard.net_rule_removed",
            cx,
        );
    }

    pub fn refresh_selected_vm_logs(&mut self, cx: &mut Context<Self>) {
        if let Some(vm) = self.selected_vm() {
            let fresh = self.services.vm_runner.vm_logs(&vm.id);
            if self.vm_logs_cache != fresh {
                self.vm_logs_cache = fresh;
                cx.notify();
            }
        } else if !self.vm_logs_cache.is_empty() {
            self.vm_logs_cache.clear();
            cx.notify();
        }
    }

    pub fn copy_selected_vm_logs(&mut self, cx: &mut Context<Self>) {
        let joined = self.vm_logs_cache.join("\n");
        cx.write_to_clipboard(ClipboardItem::new_string(joined));
        self.dashboard_notice = None;
        self.push_toast(
            self.translator.t("dashboard.logs_copied").to_string(),
            Tone::Success,
            cx,
        );
    }

    pub fn export_selected_vm_logs(&mut self, cx: &mut Context<Self>) {
        let Some(vm) = self.selected_vm().cloned() else {
            return;
        };
        let target_dir = vm
            .disk_path
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| self.saved_settings.vm_storage_dir.join(&vm.id));
        let log_file = target_dir.join("qemu-last.log");
        let content = self.vm_logs_cache.join("\n");

        match fs::write(&log_file, content) {
            Ok(()) => {
                self.dashboard_notice = None;
                self.push_toast(
                    format!(
                        "{} {}",
                        self.translator.t("dashboard.logs_exported"),
                        log_file.display()
                    ),
                    Tone::Success,
                    cx,
                );
            }
            Err(err) => {
                self.dashboard_notice = Some(FeedbackNotice {
                    message: err.to_string(),
                    tone: Tone::Danger,
                });
            }
        }
        cx.notify();
    }

    pub fn clear_selected_vm_logs(&mut self, cx: &mut Context<Self>) {
        if let Some(vm) = self.selected_vm().cloned() {
            self.services.vm_runner.clear_vm_logs(&vm.id);
        }
        self.vm_logs_cache.clear();
        self.dashboard_notice = None;
        self.push_toast(
            self.translator.t("dashboard.logs_cleared").to_string(),
            Tone::Info,
            cx,
        );
    }

    fn persist_selected_vm_tuning(
        &mut self,
        mutate: impl FnOnce(&mut QemuTuningConfig),
        success_key: &'static str,
        cx: &mut Context<Self>,
    ) {
        let Some(mut spec) = self.selected_vm().cloned() else {
            return;
        };
        if self.running_vm_ids.contains(&spec.id) {
            self.dashboard_notice = Some(FeedbackNotice {
                message: self
                    .translator
                    .t("dashboard.adv_tuning_running_locked")
                    .to_string(),
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        }
        mutate(&mut spec.qemu_tuning);
        if let Err(err) = spec.validate() {
            self.dashboard_notice = Some(FeedbackNotice {
                message: err.to_string(),
                tone: Tone::Danger,
            });
            cx.notify();
            return;
        }
        let storage_dir = self.saved_settings.vm_storage_dir.clone();
        match self
            .services
            .machine_catalog
            .save_machine(&storage_dir, &spec)
        {
            Ok(()) => {
                if let Some(slot) = self.machines.iter_mut().find(|m| m.id == spec.id) {
                    *slot = spec.clone();
                }
                if let Some(editing) = &mut self.editing_vm
                    && editing.id == spec.id
                {
                    editing.qemu_tuning = spec.qemu_tuning.clone();
                }
                self.dashboard_notice = None;
                self.push_toast(
                    self.translator.t(success_key).to_string(),
                    Tone::Success,
                    cx,
                );
            }
            Err(err) => {
                self.dashboard_notice = Some(FeedbackNotice {
                    message: err.to_string(),
                    tone: Tone::Danger,
                });
            }
        }
        cx.notify();
    }

    pub fn set_vm_cpu_model(&mut self, preset: CpuModelPreset, cx: &mut Context<Self>) {
        self.persist_selected_vm_tuning(|t| t.cpu_model = preset, "dashboard.adv_tuning_saved", cx);
    }

    pub fn set_vm_whpx_irqchip(&mut self, mode: WhpxIrqchipMode, cx: &mut Context<Self>) {
        self.persist_selected_vm_tuning(
            |t| t.whpx_irqchip = mode,
            "dashboard.adv_tuning_saved",
            cx,
        );
    }

    pub fn toggle_vm_hyperv(&mut self, cx: &mut Context<Self>) {
        self.persist_selected_vm_tuning(
            |t| t.hyperv_enlightenments = !t.hyperv_enlightenments,
            "dashboard.adv_tuning_saved",
            cx,
        );
    }

    pub fn add_vm_extra_qemu_args_from_input(&mut self, cx: &mut Context<Self>) {
        let raw = self.qemu_arg_input.read(cx).value().trim().to_string();
        let tokens = split_qemu_args(&raw);
        if tokens.is_empty() {
            self.dashboard_notice = Some(FeedbackNotice {
                message: self
                    .translator
                    .t("dashboard.adv_tuning_empty_input")
                    .to_string(),
                tone: Tone::Warning,
            });
            cx.notify();
            return;
        }
        self.persist_selected_vm_tuning(
            |t| t.extra_args.extend(tokens),
            "dashboard.adv_tuning_saved",
            cx,
        );
        self.qemu_arg_input
            .update(cx, |inp, cx| inp.set_value("", cx));
    }

    pub fn toggle_quick_qemu_flag(&mut self, tokens: Vec<String>, cx: &mut Context<Self>) {
        if tokens.is_empty() {
            return;
        }
        self.persist_selected_vm_tuning(
            |t| {
                if let Some(pos) = t
                    .extra_args
                    .windows(tokens.len())
                    .position(|w| w == tokens.as_slice())
                {
                    t.extra_args.drain(pos..pos + tokens.len());
                } else {
                    t.extra_args.extend(tokens);
                }
            },
            "dashboard.adv_tuning_saved",
            cx,
        );
    }

    pub fn remove_vm_extra_qemu_arg(&mut self, index: usize, cx: &mut Context<Self>) {
        self.persist_selected_vm_tuning(
            |t| {
                if index < t.extra_args.len() {
                    t.extra_args.remove(index);
                }
            },
            "dashboard.adv_tuning_saved",
            cx,
        );
    }

    pub fn reset_vm_qemu_tuning(&mut self, cx: &mut Context<Self>) {
        self.persist_selected_vm_tuning(
            |t| *t = QemuTuningConfig::default(),
            "dashboard.adv_tuning_reset",
            cx,
        );
    }
}
