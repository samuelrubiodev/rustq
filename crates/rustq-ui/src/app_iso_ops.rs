use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{Context, PathPromptOptions};
use rustq_core::IsoDownloadStage;

use crate::app::{IsoActiveDownload, IsoViewMode, ResourcesTab, RustQApp};
use crate::components::Tone;
use crate::views::NavRoute;

impl RustQApp {
    /// Returns the currently active managed ISO storage directory based on saved settings.
    pub fn effective_isos_dir(&self) -> PathBuf {
        self.services.platform.isos_dir_for(&self.saved_settings)
    }

    /// Returns the count of indexed ISO images that currently exist on disk.
    pub fn available_iso_count(&self) -> usize {
        self.iso_images.iter().filter(|entry| entry.exists).count()
    }

    /// Switches the active tab inside `Resources`.
    pub fn set_resources_tab(&mut self, tab: ResourcesTab, cx: &mut Context<Self>) {
        self.resources_tab = tab;
        self.confirm_delete_iso_id = None;
        cx.notify();
    }

    /// Switches between local images and the downloadable catalog inside `Resources -> ISO images`.
    pub fn set_iso_view_mode(&mut self, mode: IsoViewMode, cx: &mut Context<Self>) {
        self.iso_view_mode = mode;
        self.confirm_delete_iso_id = None;
        if mode == IsoViewMode::Catalog {
            self.maybe_auto_refresh_iso_catalog(cx);
        }
        cx.notify();
    }

    /// Automatically refreshes the official catalog once when opening it without live-resolved entries.
    pub(crate) fn maybe_auto_refresh_iso_catalog(&mut self, cx: &mut Context<Self>) {
        let has_live = self.iso_catalog.iter().any(|entry| entry.resolved_live);
        if !has_live && !self.iso_catalog_loading {
            self.refresh_iso_catalog(cx);
        }
    }

    /// Reloads the indexed and managed ISO image list off the UI thread.
    pub fn refresh_iso_images(&mut self, cx: &mut Context<Self>) {
        let iso_manager = self.services.iso_manager.clone();
        let settings = self.saved_settings.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { iso_manager.list_images(&settings) })
                .await;

            let _ = this.update(cx, |app, cx| {
                match result {
                    Ok(images) => {
                        app.iso_images = images;
                        if let Some(pending) = app.confirm_delete_iso_id.as_deref()
                            && !app.iso_images.iter().any(|e| e.id == pending)
                        {
                            app.confirm_delete_iso_id = None;
                        }
                    }
                    Err(err) => {
                        app.push_toast(err.to_string(), Tone::Warning, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Resolves official ISO catalog versions and SHA-256 digests off the UI thread.
    pub fn refresh_iso_catalog(&mut self, cx: &mut Context<Self>) {
        if self.iso_catalog_loading {
            return;
        }
        self.iso_catalog_loading = true;
        cx.notify();

        let iso_manager = self.services.iso_manager.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { iso_manager.refresh_catalog() })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.iso_catalog_loading = false;
                match result {
                    Ok(entries) => {
                        app.iso_catalog = entries;
                    }
                    Err(err) => {
                        app.push_toast(err.to_string(), Tone::Warning, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens the native file picker to register an existing local `.iso`/`.img` without copying it.
    pub fn add_local_iso_reference(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                self.translator
                    .t("resources.add_iso_prompt")
                    .to_string()
                    .into(),
            ),
        });

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.register_local_iso_path(path, true, cx);
                });
            }
        })
        .detach();
    }

    /// Registers a local ISO path in `iso_manager` off the UI thread and refreshes `iso_images`.
    pub(crate) fn register_local_iso_path(
        &mut self,
        path: PathBuf,
        announce_success: bool,
        cx: &mut Context<Self>,
    ) {
        let iso_manager = self.services.iso_manager.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { iso_manager.register_local_image(&path) })
                .await;

            let _ = this.update(cx, |app, cx| {
                match result {
                    Ok(entry) => {
                        app.refresh_iso_images(cx);
                        if announce_success {
                            let msg = format!(
                                "{}: {}",
                                app.translator.t("resources.toast_iso_added"),
                                entry.name
                            );
                            app.push_toast(msg, Tone::Success, cx);
                        }
                    }
                    Err(err) => {
                        if announce_success {
                            app.push_toast(err.to_string(), Tone::Danger, cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Prompts inline confirmation before deleting a managed ISO file, or removes a local reference immediately.
    pub fn request_remove_iso_image(
        &mut self,
        id: String,
        delete_file: bool,
        needs_confirm: bool,
        cx: &mut Context<Self>,
    ) {
        if needs_confirm {
            self.confirm_delete_iso_id = Some(id);
            cx.notify();
            return;
        }
        self.remove_iso_image(id, delete_file, cx);
    }

    /// Cancels an active inline ISO removal confirmation.
    pub fn cancel_remove_iso_image(&mut self, cx: &mut Context<Self>) {
        if self.confirm_delete_iso_id.take().is_some() {
            cx.notify();
        }
    }

    /// Removes an ISO entry from the index (and deletes the file when `delete_file` is true and inside `isos_dir`).
    pub fn remove_iso_image(&mut self, id: String, delete_file: bool, cx: &mut Context<Self>) {
        if self.confirm_delete_iso_id.as_deref() == Some(id.as_str()) {
            self.confirm_delete_iso_id = None;
        }
        let iso_manager = self.services.iso_manager.clone();
        let settings = self.saved_settings.clone();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { iso_manager.remove_image(&settings, &id, delete_file) })
                .await;

            let _ = this.update(cx, |app, cx| {
                match result {
                    Ok(()) => {
                        app.refresh_iso_images(cx);
                        let key = if delete_file {
                            "resources.toast_iso_deleted"
                        } else {
                            "resources.toast_iso_removed"
                        };
                        app.push_toast(app.translator.t(key).to_string(), Tone::Info, cx);
                    }
                    Err(err) => {
                        app.push_toast(err.to_string(), Tone::Danger, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Starts downloading an official catalog ISO image in the background with live progress polling.
    pub fn start_iso_download(&mut self, catalog_id: String, cx: &mut Context<Self>) {
        if self
            .iso_active_downloads
            .iter()
            .any(|dl| dl.catalog_id == catalog_id)
        {
            return;
        }
        let download_id = self.next_iso_download_id;
        self.next_iso_download_id = self.next_iso_download_id.wrapping_add(1).max(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let initial_stage = IsoDownloadStage::Starting;
        self.iso_active_downloads.push(IsoActiveDownload {
            download_id,
            catalog_id: catalog_id.clone(),
            stage: initial_stage.clone(),
            cancel: cancel.clone(),
        });

        let progress_slot = Arc::new(Mutex::new(initial_stage));
        let finished_flag = Arc::new(Mutex::new(false));
        let iso_manager = self.services.iso_manager.clone();
        let settings = self.saved_settings.clone();
        let cancel_worker = cancel.clone();

        self.spawn_iso_download_progress_poller(
            download_id,
            progress_slot.clone(),
            finished_flag.clone(),
            cx,
        );

        cx.spawn(async move |this, cx| {
            let progress_cb = progress_slot.clone();
            let worker_catalog_id = catalog_id.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    iso_manager.download_catalog_image(
                        &settings,
                        &worker_catalog_id,
                        cancel_worker,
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
                let was_cancelled = cancel.load(Ordering::SeqCst);
                app.iso_active_downloads
                    .retain(|dl| dl.download_id != download_id);
                match result {
                    Ok(entry) => {
                        app.refresh_iso_images(cx);
                        let msg = format!(
                            "{}: {}",
                            app.translator.t("resources.toast_download_completed"),
                            entry.name
                        );
                        app.push_toast(msg, Tone::Success, cx);
                    }
                    Err(err) if was_cancelled => {
                        let _ = err;
                        app.push_toast(
                            app.translator
                                .t("resources.toast_download_cancelled")
                                .to_string(),
                            Tone::Info,
                            cx,
                        );
                    }
                    Err(err) => {
                        let msg = format!(
                            "{}: {err}",
                            app.translator.t("resources.toast_download_failed")
                        );
                        app.push_toast(msg, Tone::Danger, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();

        cx.notify();
    }

    /// Signals cancellation for the specified active ISO catalog download.
    pub fn cancel_iso_download(&mut self, download_id: u64, cx: &mut Context<Self>) {
        if let Some(active) = self
            .iso_active_downloads
            .iter()
            .find(|dl| dl.download_id == download_id)
        {
            active.cancel.store(true, Ordering::SeqCst);
            cx.notify();
        }
    }

    fn spawn_iso_download_progress_poller(
        &self,
        download_id: u64,
        progress_slot: Arc<Mutex<IsoDownloadStage>>,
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
                        if let Some(active) = app
                            .iso_active_downloads
                            .iter_mut()
                            .find(|dl| dl.download_id == download_id)
                        {
                            active.stage = stage;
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

    /// Assigns the chosen ISO to the new VM draft, triggers inspection, and navigates to Create VM.
    pub fn start_create_vm_with_iso(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.update_vm_draft(|d| d.iso_path = Some(path.clone()), cx);
        self.ensure_iso_inspected(path, true, cx);
        self.navigate(NavRoute::CreateVm, cx);
    }

    /// Toggles the in-place ISO picker popover inside Create VM.
    pub fn toggle_create_iso_picker(&mut self, cx: &mut Context<Self>) {
        let opening = !self.create_iso_picker_open;
        self.create_iso_picker_open = opening;
        if opening {
            self.edit_iso_picker_open = false;
            self.create_res_dropdown_open = false;
            self.create_accel_dropdown_open = false;
            self.refresh_iso_images(cx);
        }
        cx.notify();
    }

    /// Toggles the in-place ISO picker popover inside Dashboard (Simple and Advanced Summary).
    pub fn toggle_edit_iso_picker(&mut self, cx: &mut Context<Self>) {
        let opening = !self.edit_iso_picker_open;
        self.edit_iso_picker_open = opening;
        if opening {
            self.create_iso_picker_open = false;
            self.compat_popover_open = false;
            self.quick_specs_popover_open = false;
            self.overview_accel_dropdown_open = false;
            self.refresh_iso_images(cx);
        }
        cx.notify();
    }

    /// Applies an ISO picked in-place inside Create VM and triggers background ISO inspection.
    pub fn apply_selected_iso_for_create(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.create_iso_picker_open = false;
        self.update_vm_draft(|d| d.iso_path = Some(path.clone()), cx);
        self.ensure_iso_inspected(path, true, cx);
    }

    /// Applies an ISO picked in-place inside Dashboard and triggers background ISO inspection.
    pub fn apply_selected_iso_for_edit(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.edit_iso_picker_open = false;
        self.apply_tactile_hardware_edit(|d| d.iso_path = Some(path.clone()), cx);
        self.ensure_iso_inspected(path, false, cx);
    }

    /// Navigates directly to `Resources` with the downloadable ISO catalog active.
    pub fn open_iso_catalog_in_resources(&mut self, cx: &mut Context<Self>) {
        self.resources_tab = ResourcesTab::IsoImages;
        self.iso_view_mode = IsoViewMode::Catalog;
        self.navigate(NavRoute::Resources, cx);
    }

    /// Opens the managed ISO directory in the host OS file manager.
    pub fn open_isos_folder(&mut self, cx: &mut Context<Self>) {
        let dir = self.effective_isos_dir();
        if let Err(err) = self.services.platform.open_in_file_manager(&dir) {
            self.push_toast(err.to_string(), Tone::Warning, cx);
        }
    }

    /// Opens an official HTTPS distribution download page in the host OS browser.
    pub fn open_iso_official_page(&mut self, url: String, cx: &mut Context<Self>) {
        if let Err(err) = self.services.platform.open_external_url(&url) {
            self.push_toast(err.to_string(), Tone::Danger, cx);
        }
    }
}
