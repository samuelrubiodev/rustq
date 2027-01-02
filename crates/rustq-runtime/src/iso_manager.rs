use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use rustq_core::{
    AppSettings, CoreError, CoreResult, IsoCatalogEntry, IsoDownloadStage, IsoImageEntry,
    IsoImageManager, IsoImageOrigin, PlatformProvider,
};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::compat_kb::safe_replace_file;
use crate::downloader::{
    DownloadOutcome, DownloadProgress, DownloadRequest, download_file_verified,
};
use crate::iso_catalog::{
    ISO_CATALOG_CACHE_FILENAME, ISO_CATALOG_SCHEMA_VERSION, IsoCatalog, IsoCatalogCache,
    IsoCatalogSeedEntry, REMOTE_ISO_CATALOG_URL,
};
use crate::iso_resolver::{fetch_remote_catalog_toml, resolve_seed_entry_live};
use crate::verify::sha256_bytes;

pub const ISO_INDEX_FILENAME: &str = "iso-index.toml";
const ISO_INDEX_SCHEMA_VERSION: u32 = 1;
const ISO_DOWNLOAD_USER_AGENT: &str = "RustQ-ISO-Manager/0.3";

fn default_index_schema_version() -> u32 {
    ISO_INDEX_SCHEMA_VERSION
}

fn default_origin() -> IsoImageOrigin {
    IsoImageOrigin::LocalReference
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IsoIndexFile {
    #[serde(default = "default_index_schema_version")]
    schema_version: u32,
    #[serde(default)]
    entries: Vec<IndexedIsoRecord>,
}

impl Default for IsoIndexFile {
    fn default() -> Self {
        Self {
            schema_version: ISO_INDEX_SCHEMA_VERSION,
            entries: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct IndexedIsoRecord {
    id: String,
    name: String,
    path: PathBuf,
    #[serde(default = "default_origin")]
    origin: IsoImageOrigin,
    #[serde(default)]
    catalog_id: Option<String>,
    #[serde(default)]
    sha256: Option<String>,
}

fn is_supported_image_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("iso") || ext.eq_ignore_ascii_case("img"))
}

fn canonical_or_original(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn stable_image_id(path: &Path) -> String {
    let key = canonical_or_original(path);
    let digest = sha256_bytes(key.to_string_lossy().as_bytes());
    format!("iso-{}", &digest[..12])
}

fn display_name_for_path(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string())
}

fn file_size_if_present(path: &Path) -> (u64, bool) {
    match fs::metadata(path) {
        Ok(meta) if meta.is_file() => (meta.len(), true),
        _ => (0, false),
    }
}

fn is_strictly_inside_dir(candidate: &Path, managed_dir: &Path) -> bool {
    let (Ok(canon_dir), Ok(canon_file)) =
        (fs::canonicalize(managed_dir), fs::canonicalize(candidate))
    else {
        return false;
    };
    canon_file != canon_dir && canon_file.starts_with(&canon_dir)
}

fn part_path_for(destination: &Path) -> PathBuf {
    let name = display_name_for_path(destination);
    let parent = destination.parent().unwrap_or_else(|| Path::new(""));
    parent.join(format!("{name}.part"))
}

fn unique_destination_path(dir: &Path, filename: &str) -> PathBuf {
    let base_candidate = dir.join(filename);
    if !base_candidate.exists() && !part_path_for(&base_candidate).exists() {
        return base_candidate;
    }

    let path = Path::new(filename);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(filename);
    let ext = path.extension().and_then(|e| e.to_str());

    for index in 2u32.. {
        let candidate_name = match ext {
            Some(ext) if !ext.is_empty() => format!("{stem}-{index}.{ext}"),
            _ => format!("{stem}-{index}"),
        };
        let candidate = dir.join(candidate_name);
        if !candidate.exists() && !part_path_for(&candidate).exists() {
            return candidate;
        }
    }

    base_candidate
}

fn safe_filename_from_url(url: &str, catalog_id: &str) -> String {
    let without_query = url.split(['?', '#']).next().unwrap_or(url);
    let candidate = without_query.rsplit('/').next().unwrap_or_default().trim();
    let is_safe = !candidate.is_empty()
        && candidate != "."
        && candidate != ".."
        && !candidate.contains(['/', '\\'])
        && is_supported_image_extension(Path::new(candidate));
    if is_safe {
        candidate.to_string()
    } else {
        format!("{catalog_id}.iso")
    }
}

enum CatalogSource {
    Dynamic {
        seed: IsoCatalog,
        remote_url: Option<String>,
    },
    StaticForTest(Vec<IsoCatalogEntry>),
}

/// Default filesystem-backed ISO storage, reference index, and dynamic catalog download manager.
pub struct DefaultIsoImageManager {
    platform: Arc<dyn PlatformProvider>,
    catalog_source: CatalogSource,
    index_lock: Mutex<()>,
    catalog_lock: Mutex<()>,
    download_reserve_lock: Mutex<()>,
}

impl DefaultIsoImageManager {
    pub fn new(platform: Arc<dyn PlatformProvider>) -> CoreResult<Self> {
        let seed = IsoCatalog::bundled()?;
        Ok(Self {
            platform,
            catalog_source: CatalogSource::Dynamic {
                seed,
                remote_url: Some(REMOTE_ISO_CATALOG_URL.to_string()),
            },
            index_lock: Mutex::new(()),
            catalog_lock: Mutex::new(()),
            download_reserve_lock: Mutex::new(()),
        })
    }

    pub fn with_catalog(
        platform: Arc<dyn PlatformProvider>,
        catalog_entries: Vec<IsoCatalogEntry>,
    ) -> Self {
        Self {
            platform,
            catalog_source: CatalogSource::StaticForTest(catalog_entries),
            index_lock: Mutex::new(()),
            catalog_lock: Mutex::new(()),
            download_reserve_lock: Mutex::new(()),
        }
    }

    pub fn with_seed_catalog(platform: Arc<dyn PlatformProvider>, seed: IsoCatalog) -> Self {
        Self {
            platform,
            catalog_source: CatalogSource::Dynamic {
                seed,
                remote_url: None,
            },
            index_lock: Mutex::new(()),
            catalog_lock: Mutex::new(()),
            download_reserve_lock: Mutex::new(()),
        }
    }

    fn reserve_download_paths(&self, dir: &Path, filename: &str) -> CoreResult<(PathBuf, PathBuf)> {
        let _guard = self
            .download_reserve_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        loop {
            let destination = unique_destination_path(dir, filename);
            let part_path = part_path_for(&destination);
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&part_path)
            {
                Ok(_) => return Ok((destination, part_path)),
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => {
                    return Err(CoreError::Runtime(format!(
                        "failed to reserve temporary file '{}': {err}",
                        part_path.display()
                    )));
                }
            }
        }
    }

    fn index_path(&self) -> PathBuf {
        self.platform
            .directories()
            .config_dir
            .join(ISO_INDEX_FILENAME)
    }

    fn catalog_cache_path(&self) -> PathBuf {
        self.platform
            .directories()
            .config_dir
            .join(ISO_CATALOG_CACHE_FILENAME)
    }

    fn load_index(&self) -> IsoIndexFile {
        let path = self.index_path();
        let raw = match fs::read_to_string(&path) {
            Ok(content) => content,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return IsoIndexFile::default();
            }
            Err(err) => {
                warn!(path = %path.display(), error = %err, "failed to read ISO index file");
                return IsoIndexFile::default();
            }
        };

        match toml::from_str::<IsoIndexFile>(&raw) {
            Ok(index) => index,
            Err(err) => {
                warn!(path = %path.display(), error = %err, "ignoring invalid ISO index file");
                IsoIndexFile::default()
            }
        }
    }

    fn save_index(&self, index: &IsoIndexFile) -> CoreResult<()> {
        let path = self.index_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                CoreError::Runtime(format!(
                    "failed to create config directory '{}' for ISO index: {err}",
                    parent.display()
                ))
            })?;
        }
        let encoded = toml::to_string_pretty(index)
            .map_err(|err| CoreError::Runtime(format!("failed to serialize ISO index: {err}")))?;
        safe_replace_file(&path, encoded.as_bytes()).map_err(|err| {
            CoreError::Runtime(format!(
                "failed to save ISO index '{}': {err}",
                path.display()
            ))
        })
    }

    fn load_catalog_cache(&self) -> IsoCatalogCache {
        let path = self.catalog_cache_path();
        let raw = match fs::read_to_string(&path) {
            Ok(content) => content,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return IsoCatalogCache::default();
            }
            Err(err) => {
                warn!(path = %path.display(), error = %err, "failed to read ISO catalog cache");
                return IsoCatalogCache::default();
            }
        };

        match toml::from_str::<IsoCatalogCache>(&raw) {
            Ok(cache) if cache.schema_version == ISO_CATALOG_SCHEMA_VERSION => cache,
            Ok(_) => IsoCatalogCache::default(),
            Err(err) => {
                warn!(path = %path.display(), error = %err, "ignoring invalid ISO catalog cache");
                IsoCatalogCache::default()
            }
        }
    }

    fn save_catalog_cache(&self, entries: &[IsoCatalogEntry]) -> CoreResult<()> {
        let path = self.catalog_cache_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                CoreError::Runtime(format!(
                    "failed to create config directory '{}' for ISO catalog cache: {err}",
                    parent.display()
                ))
            })?;
        }
        let cache = IsoCatalogCache {
            schema_version: ISO_CATALOG_SCHEMA_VERSION,
            entries: entries.to_vec(),
        };
        let encoded = toml::to_string_pretty(&cache).map_err(|err| {
            CoreError::Runtime(format!("failed to serialize ISO catalog cache: {err}"))
        })?;
        safe_replace_file(&path, encoded.as_bytes()).map_err(|err| {
            CoreError::Runtime(format!(
                "failed to save ISO catalog cache '{}': {err}",
                path.display()
            ))
        })
    }

    fn merge_seed_with_cache(seed: &IsoCatalog, cache: &IsoCatalogCache) -> Vec<IsoCatalogEntry> {
        let cached_by_id: HashMap<&str, &IsoCatalogEntry> = cache
            .entries
            .iter()
            .map(|entry| (entry.id.as_str(), entry))
            .collect();

        seed.entries
            .iter()
            .map(|seed_entry| {
                if seed_entry.direct_download
                    && let Some(cached) = cached_by_id.get(seed_entry.id.as_str())
                    && cached.download_url.is_some()
                {
                    let mut merged = (*cached).clone();
                    merged.name = seed_entry.name.clone();
                    merged.os_family = seed_entry.os_family.clone();
                    merged.architecture = seed_entry.architecture;
                    merged.summary = seed_entry.summary.clone();
                    merged.official_page_url = seed_entry.official_page_url.clone();
                    merged.direct_download = true;
                    return merged;
                }
                seed_entry.to_unresolved_entry()
            })
            .collect()
    }

    fn apply_live_resolution(
        seed_entry: &IsoCatalogSeedEntry,
        previous: Option<&IsoCatalogEntry>,
    ) -> CoreResult<IsoCatalogEntry> {
        if !seed_entry.direct_download {
            return Ok(seed_entry.to_unresolved_entry());
        }

        match resolve_seed_entry_live(seed_entry) {
            Ok(resolved) => Ok(IsoCatalogEntry {
                id: seed_entry.id.clone(),
                name: seed_entry.name.clone(),
                version: resolved.version,
                os_family: seed_entry.os_family.clone(),
                architecture: seed_entry.architecture,
                summary: seed_entry.summary.clone(),
                download_url: Some(resolved.download_url),
                sha256: resolved.sha256,
                expected_size_bytes: resolved.expected_size_bytes,
                official_page_url: seed_entry.official_page_url.clone(),
                direct_download: true,
                resolved_live: true,
            }),
            Err(err) => {
                if let Some(prev) = previous
                    && prev.download_url.is_some()
                {
                    warn!(
                        catalog_id = %seed_entry.id,
                        error = %err,
                        "live ISO resolution failed; keeping cached release"
                    );
                    let mut retained = prev.clone();
                    retained.resolved_live = false;
                    Ok(retained)
                } else {
                    Err(err)
                }
            }
        }
    }

    fn resolve_entry_for_download(&self, catalog_id: &str) -> CoreResult<IsoCatalogEntry> {
        match &self.catalog_source {
            CatalogSource::StaticForTest(entries) => entries
                .iter()
                .find(|item| item.id == catalog_id)
                .cloned()
                .ok_or_else(|| {
                    CoreError::Runtime(format!("ISO catalog entry '{catalog_id}' not found"))
                }),
            CatalogSource::Dynamic { seed, .. } => {
                let seed_entry = seed.find(catalog_id).cloned().ok_or_else(|| {
                    CoreError::Runtime(format!("ISO catalog entry '{catalog_id}' not found"))
                })?;
                if !seed_entry.direct_download {
                    return Ok(seed_entry.to_unresolved_entry());
                }

                let _guard = self
                    .catalog_lock
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let cache = self.load_catalog_cache();
                if let Some(cached) = cache
                    .entries
                    .iter()
                    .find(|item| item.id == catalog_id && item.download_url.is_some())
                {
                    return Ok(cached.clone());
                }

                let resolved = Self::apply_live_resolution(&seed_entry, None)?;
                let mut merged = Self::merge_seed_with_cache(seed, &cache);
                if let Some(slot) = merged.iter_mut().find(|item| item.id == catalog_id) {
                    *slot = resolved.clone();
                }
                let _ = self.save_catalog_cache(&merged);
                Ok(resolved)
            }
        }
    }

    fn scan_managed_dir(managed_dir: &Path) -> Vec<PathBuf> {
        let Ok(read_dir) = fs::read_dir(managed_dir) else {
            return Vec::new();
        };
        let mut files = Vec::new();
        for entry in read_dir.flatten() {
            let path = entry.path();
            if path.is_file() && is_supported_image_extension(&path) {
                files.push(path);
            }
        }
        files
    }

    fn upsert_index_record(&self, record: IndexedIsoRecord) -> CoreResult<()> {
        let _guard = self
            .index_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut index = self.load_index();
        let target_key = canonical_or_original(&record.path);

        if let Some(existing) = index
            .entries
            .iter_mut()
            .find(|item| canonical_or_original(&item.path) == target_key)
        {
            *existing = record;
        } else {
            index.entries.push(record);
        }

        self.save_index(&index)
    }

    fn build_entry_list(&self, settings: &AppSettings) -> Vec<IsoImageEntry> {
        let index = self.load_index();
        let mut indexed_by_key: HashMap<PathBuf, IndexedIsoRecord> = index
            .entries
            .into_iter()
            .map(|record| (canonical_or_original(&record.path), record))
            .collect();

        let managed_dir = self.platform.isos_dir_for(settings);
        let mut results = Vec::new();

        for path in Self::scan_managed_dir(&managed_dir) {
            let key = canonical_or_original(&path);
            let (size_bytes, exists) = file_size_if_present(&path);
            if let Some(record) = indexed_by_key.remove(&key) {
                let origin = match record.origin {
                    IsoImageOrigin::ManagedDownload => IsoImageOrigin::ManagedDownload,
                    IsoImageOrigin::ManagedFolder | IsoImageOrigin::LocalReference => {
                        IsoImageOrigin::ManagedFolder
                    }
                };
                results.push(IsoImageEntry {
                    id: record.id,
                    name: record.name,
                    path,
                    size_bytes,
                    origin,
                    catalog_id: record.catalog_id,
                    sha256: record.sha256,
                    exists,
                });
            } else {
                results.push(IsoImageEntry {
                    id: stable_image_id(&path),
                    name: display_name_for_path(&path),
                    path,
                    size_bytes,
                    origin: IsoImageOrigin::ManagedFolder,
                    catalog_id: None,
                    sha256: None,
                    exists,
                });
            }
        }

        for record in indexed_by_key.into_values() {
            let (size_bytes, exists) = file_size_if_present(&record.path);
            results.push(IsoImageEntry {
                id: record.id,
                name: record.name,
                path: record.path,
                size_bytes,
                origin: record.origin,
                catalog_id: record.catalog_id,
                sha256: record.sha256,
                exists,
            });
        }

        results.sort_by(|a, b| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
                .then_with(|| a.path.cmp(&b.path))
        });
        results
    }
}

impl IsoImageManager for DefaultIsoImageManager {
    fn list_images(&self, settings: &AppSettings) -> CoreResult<Vec<IsoImageEntry>> {
        let _guard = self
            .index_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Ok(self.build_entry_list(settings))
    }

    fn register_local_image(&self, path: &Path) -> CoreResult<IsoImageEntry> {
        if !path.is_file() {
            return Err(CoreError::Runtime(format!(
                "ISO image '{}' does not exist or is not a file",
                path.display()
            )));
        }
        if !is_supported_image_extension(path) {
            return Err(CoreError::Runtime(format!(
                "unsupported image extension for '{}' (expected .iso or .img)",
                path.display()
            )));
        }

        let canonical_path = canonical_or_original(path);
        let (size_bytes, exists) = file_size_if_present(&canonical_path);

        let _guard = self
            .index_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut index = self.load_index();

        if let Some(existing) = index
            .entries
            .iter()
            .find(|item| canonical_or_original(&item.path) == canonical_path)
        {
            return Ok(IsoImageEntry {
                id: existing.id.clone(),
                name: existing.name.clone(),
                path: existing.path.clone(),
                size_bytes,
                origin: existing.origin,
                catalog_id: existing.catalog_id.clone(),
                sha256: existing.sha256.clone(),
                exists,
            });
        }

        let entry = IsoImageEntry {
            id: stable_image_id(&canonical_path),
            name: display_name_for_path(&canonical_path),
            path: canonical_path.clone(),
            size_bytes,
            origin: IsoImageOrigin::LocalReference,
            catalog_id: None,
            sha256: None,
            exists,
        };

        index.entries.push(IndexedIsoRecord {
            id: entry.id.clone(),
            name: entry.name.clone(),
            path: canonical_path,
            origin: IsoImageOrigin::LocalReference,
            catalog_id: None,
            sha256: None,
        });
        self.save_index(&index)?;

        Ok(entry)
    }

    fn remove_image(&self, settings: &AppSettings, id: &str, delete_file: bool) -> CoreResult<()> {
        let _guard = self
            .index_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let entries = self.build_entry_list(settings);
        let Some(target) = entries.into_iter().find(|entry| entry.id == id) else {
            return Err(CoreError::Runtime(format!("ISO image '{id}' not found")));
        };

        if delete_file && target.exists {
            let managed_dir = self.platform.isos_dir_for(settings);
            if is_strictly_inside_dir(&target.path, &managed_dir) {
                fs::remove_file(&target.path).map_err(|err| {
                    CoreError::Runtime(format!(
                        "failed to delete ISO image '{}': {err}",
                        target.path.display()
                    ))
                })?;
                info!(path = %target.path.display(), "deleted managed ISO image");
            } else {
                warn!(
                    path = %target.path.display(),
                    managed_dir = %managed_dir.display(),
                    "refusing to delete ISO file outside managed ISO directory"
                );
            }
        }

        let mut index = self.load_index();
        let target_key = canonical_or_original(&target.path);
        let prev_len = index.entries.len();
        index
            .entries
            .retain(|record| record.id != id && canonical_or_original(&record.path) != target_key);
        if index.entries.len() != prev_len {
            self.save_index(&index)?;
        }

        Ok(())
    }

    fn catalog_entries(&self) -> CoreResult<Vec<IsoCatalogEntry>> {
        match &self.catalog_source {
            CatalogSource::StaticForTest(entries) => Ok(entries.clone()),
            CatalogSource::Dynamic { seed, .. } => {
                let _guard = self
                    .catalog_lock
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let cache = self.load_catalog_cache();
                Ok(Self::merge_seed_with_cache(seed, &cache))
            }
        }
    }

    fn refresh_catalog(&self) -> CoreResult<Vec<IsoCatalogEntry>> {
        match &self.catalog_source {
            CatalogSource::StaticForTest(entries) => Ok(entries.clone()),
            CatalogSource::Dynamic { seed, remote_url } => {
                let active_seed = match remote_url
                    .as_deref()
                    .map(fetch_remote_catalog_toml)
                    .transpose()
                {
                    Ok(Some(raw)) => match IsoCatalog::from_toml(&raw) {
                        Ok(remote_seed) => {
                            info!("loaded updated remote ISO catalog seed");
                            remote_seed
                        }
                        Err(err) => {
                            warn!(error = %err, "ignoring invalid remote ISO catalog seed");
                            seed.clone()
                        }
                    },
                    Ok(None) => seed.clone(),
                    Err(err) => {
                        warn!(error = %err, "remote ISO catalog sync unavailable; using bundled seed");
                        seed.clone()
                    }
                };

                let _guard = self
                    .catalog_lock
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let previous_cache = self.load_catalog_cache();
                let previous_by_id: HashMap<&str, &IsoCatalogEntry> = previous_cache
                    .entries
                    .iter()
                    .map(|entry| (entry.id.as_str(), entry))
                    .collect();

                let mut refreshed = Vec::with_capacity(active_seed.entries.len());
                for seed_entry in &active_seed.entries {
                    let previous = previous_by_id.get(seed_entry.id.as_str()).copied();
                    match Self::apply_live_resolution(seed_entry, previous) {
                        Ok(resolved) => refreshed.push(resolved),
                        Err(err) => {
                            warn!(
                                catalog_id = %seed_entry.id,
                                error = %err,
                                "could not resolve ISO catalog entry; keeping unresolved entry"
                            );
                            refreshed.push(seed_entry.to_unresolved_entry());
                        }
                    }
                }

                self.save_catalog_cache(&refreshed)?;
                Ok(refreshed)
            }
        }
    }

    fn download_catalog_image(
        &self,
        settings: &AppSettings,
        catalog_id: &str,
        cancel: Arc<AtomicBool>,
        on_progress: &(dyn Fn(IsoDownloadStage) + Send + Sync),
    ) -> CoreResult<IsoImageEntry> {
        let entry = self.resolve_entry_for_download(catalog_id)?;

        let Some(download_url) = entry.download_url.as_deref() else {
            return Err(CoreError::Runtime(format!(
                "'{}' does not support direct download. Visit {}",
                entry.name, entry.official_page_url
            )));
        };
        if !entry.direct_download {
            return Err(CoreError::Runtime(format!(
                "'{}' does not support direct download. Visit {}",
                entry.name, entry.official_page_url
            )));
        }

        let isos_dir = self.platform.isos_dir_for(settings);
        fs::create_dir_all(&isos_dir).map_err(|err| {
            CoreError::Runtime(format!(
                "failed to create ISO directory '{}': {err}",
                isos_dir.display()
            ))
        })?;

        let filename = safe_filename_from_url(download_url, &entry.id);
        let (destination, part_path) = self.reserve_download_paths(&isos_dir, &filename)?;
        let final_name = display_name_for_path(&destination);

        info!(
            catalog_id = %entry.id,
            url = download_url,
            dest = %destination.display(),
            "starting catalog ISO download"
        );

        let request = DownloadRequest {
            url: download_url,
            part_path: &part_path,
            expected_sha256: entry.sha256.as_deref(),
            user_agent: ISO_DOWNLOAD_USER_AGENT,
            cancel: Some(cancel.as_ref()),
        };

        let progress_adapter = |stage: DownloadProgress| match stage {
            DownloadProgress::Starting => on_progress(IsoDownloadStage::Starting),
            DownloadProgress::Downloading {
                downloaded_bytes,
                total_bytes,
            } => on_progress(IsoDownloadStage::Downloading {
                downloaded_bytes,
                total_bytes,
            }),
            DownloadProgress::Verifying => on_progress(IsoDownloadStage::Verifying),
        };

        match download_file_verified(&request, &destination, &progress_adapter) {
            Ok(DownloadOutcome::Cancelled) => {
                on_progress(IsoDownloadStage::Cancelled);
                Err(CoreError::Runtime("ISO download cancelled".into()))
            }
            Ok(DownloadOutcome::Completed {
                downloaded_bytes, ..
            }) => {
                let (actual_size, exists) = file_size_if_present(&destination);
                let size_bytes = if exists {
                    actual_size
                } else {
                    downloaded_bytes
                };
                let image = IsoImageEntry {
                    id: stable_image_id(&destination),
                    name: final_name,
                    path: destination.clone(),
                    size_bytes,
                    origin: IsoImageOrigin::ManagedDownload,
                    catalog_id: Some(entry.id.clone()),
                    sha256: entry.sha256.clone(),
                    exists,
                };
                self.upsert_index_record(IndexedIsoRecord {
                    id: image.id.clone(),
                    name: image.name.clone(),
                    path: destination.clone(),
                    origin: IsoImageOrigin::ManagedDownload,
                    catalog_id: image.catalog_id.clone(),
                    sha256: image.sha256.clone(),
                })?;
                on_progress(IsoDownloadStage::Completed(destination));
                Ok(image)
            }
            Err(err) => {
                on_progress(IsoDownloadStage::Failed(err.to_string()));
                Err(err)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_destination_path_preserves_extension_and_avoids_existing_or_part_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();

        let first = unique_destination_path(root, "archlinux-x86_64.iso");
        assert_eq!(first, root.join("archlinux-x86_64.iso"));

        fs::write(&first, b"copy-1").expect("write copy-1");
        let second = unique_destination_path(root, "archlinux-x86_64.iso");
        assert_eq!(second, root.join("archlinux-x86_64-2.iso"));

        fs::write(part_path_for(&second), b"in-flight").expect("write part-2");
        let third = unique_destination_path(root, "archlinux-x86_64.iso");
        assert_eq!(third, root.join("archlinux-x86_64-3.iso"));

        let no_ext_first = unique_destination_path(root, "diskimage");
        assert_eq!(no_ext_first, root.join("diskimage"));
        fs::write(&no_ext_first, b"raw").expect("write diskimage");
        let no_ext_second = unique_destination_path(root, "diskimage");
        assert_eq!(no_ext_second, root.join("diskimage-2"));
    }
}
