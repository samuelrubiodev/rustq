use gpui::{Context, Entity, prelude::*};
use rustq_core::AppSettings;

use crate::app::{RustQApp, VmDraft};
use crate::i18n::Translator;
use crate::text_input::TextInput;
use crate::theme::ThemePalette;

pub(super) struct AppInputs {
    pub vm_name_input: Entity<TextInput>,
    pub inventory_filter_input: Entity<TextInput>,
    pub create_cpu_input: Entity<TextInput>,
    pub create_ram_input: Entity<TextInput>,
    pub create_disk_input: Entity<TextInput>,
    pub edit_cpu_input: Entity<TextInput>,
    pub edit_ram_input: Entity<TextInput>,
    pub settings_cpu_input: Entity<TextInput>,
    pub settings_ram_input: Entity<TextInput>,
    pub settings_disk_input: Entity<TextInput>,
    pub snapshot_name_input: Entity<TextInput>,
    pub resize_disk_input: Entity<TextInput>,
    pub extra_disk_size_input: Entity<TextInput>,
    pub clone_vm_name_input: Entity<TextInput>,
    pub fwd_host_port_input: Entity<TextInput>,
    pub fwd_guest_port_input: Entity<TextInput>,
    pub fwd_label_input: Entity<TextInput>,
    pub qemu_arg_input: Entity<TextInput>,
}

pub(super) fn build_app_inputs(
    saved_settings: &AppSettings,
    vm_draft: &VmDraft,
    translator: &Translator,
    cx: &mut Context<RustQApp>,
) -> AppInputs {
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
                            app.apply_hardware_edit_from_input(|s| s.memory_mib = gib * 1024, cx);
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

    AppInputs {
        vm_name_input,
        inventory_filter_input,
        create_cpu_input,
        create_ram_input,
        create_disk_input,
        edit_cpu_input,
        edit_ram_input,
        settings_cpu_input,
        settings_ram_input,
        settings_disk_input,
        snapshot_name_input,
        resize_disk_input,
        extra_disk_size_input,
        clone_vm_name_input,
        fwd_host_port_input,
        fwd_guest_port_input,
        fwd_label_input,
        qemu_arg_input,
    }
}
