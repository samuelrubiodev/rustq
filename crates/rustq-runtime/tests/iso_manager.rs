use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use rustq_core::{
    AcceleratorKind, AppDirectories, AppSettings, Architecture, HostCapabilities, IsoCatalogEntry,
    IsoDownloadStage, IsoImageManager, IsoImageOrigin, IsoStorageLocation, PlatformProvider,
    StorageMode,
};
use rustq_runtime::{DefaultIsoImageManager, ISO_INDEX_FILENAME, IsoCatalog, sha256_bytes};
use tempfile::tempdir;

struct TestPlatform {
    dirs: AppDirectories,
    persistent_isos: PathBuf,
    portable_isos: PathBuf,
}

impl TestPlatform {
    fn new(root: &Path) -> Arc<Self> {
        let persistent_isos = root.join("persistent-isos");
        let portable_isos = root.join("portable-isos");
        Arc::new(Self {
            dirs: AppDirectories {
                mode: StorageMode::Standard,
                config_dir: root.join("config"),
                data_dir: root.join("data"),
                machines_dir: root.join("machines"),
                isos_dir: persistent_isos.clone(),
                runtime_dir: root.join("runtime"),
                settings_file: root.join("config").join("settings.toml"),
            },
            persistent_isos,
            portable_isos,
        })
    }
}

impl PlatformProvider for TestPlatform {
    fn directories(&self) -> &AppDirectories {
        &self.dirs
    }

    fn persistent_isos_dir(&self) -> PathBuf {
        self.persistent_isos.clone()
    }

    fn portable_isos_dir(&self) -> PathBuf {
        self.portable_isos.clone()
    }

    fn capabilities(&self) -> HostCapabilities {
        HostCapabilities {
            os_name: "test".into(),
            arch: "x86_64".into(),
            logical_cpus: 4,
            total_memory_mib: Some(8192),
            available_accelerators: vec![AcceleratorKind::Tcg],
            cpu_model: None,
            hypervisor_note: None,
        }
    }

    fn executable_name(&self, stem: &str) -> String {
        stem.to_string()
    }

    fn well_known_qemu_dirs(&self) -> Vec<PathBuf> {
        Vec::new()
    }

    fn system_path_dirs(&self) -> Vec<PathBuf> {
        Vec::new()
    }
}

fn spawn_local_http_server(
    body: Vec<u8>,
    chunk_size: usize,
    chunk_delay: Duration,
) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind local test server");
    let addr = listener.local_addr().expect("local addr");
    let url = format!("http://{addr}/test-image.iso");

    let handle = thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut req_buf = [0u8; 1024];
            let _ = stream.read(&mut req_buf);
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
                body.len()
            );
            if stream.write_all(header.as_bytes()).is_err() {
                return;
            }
            for chunk in body.chunks(chunk_size.max(1)) {
                if stream.write_all(chunk).is_err() {
                    return;
                }
                let _ = stream.flush();
                if !chunk_delay.is_zero() {
                    thread::sleep(chunk_delay);
                }
            }
        }
    });

    (url, handle)
}

#[test]
fn bundled_iso_catalog_is_valid_and_covers_linux_bsd_and_windows() {
    let catalog = IsoCatalog::bundled().expect("bundled catalog should parse and validate");
    assert!(catalog.entries.len() >= 8);

    let mut ids = HashSet::new();
    let mut direct_count = 0usize;
    for entry in &catalog.entries {
        assert!(ids.insert(entry.id.as_str()));
        assert!(entry.official_page_url.starts_with("https://"));
        if entry.direct_download {
            direct_count += 1;
            let url = entry
                .download_url
                .as_deref()
                .expect("direct entry must include URL");
            assert!(url.starts_with("https://"));
        } else {
            assert!(entry.download_url.is_none());
        }
        if let Some(sha) = entry.sha256.as_deref() {
            assert_eq!(sha.len(), 64);
            assert!(sha.bytes().all(|b| b.is_ascii_hexdigit()));
        }
    }
    assert!(direct_count >= 7);

    let windows = catalog
        .find("windows-11-official-x86_64")
        .expect("windows informational entry should exist");
    assert!(!windows.direct_download);
    assert!(windows.download_url.is_none());
    assert!(windows.official_page_url.contains("microsoft.com"));
}

#[test]
fn scans_managed_dir_registers_local_reference_deduplicates_and_removes_safely() {
    let temp = tempdir().expect("tempdir");
    let platform = TestPlatform::new(temp.path());
    let settings = AppSettings::default();
    let managed_dir = platform.isos_dir_for(&settings);
    fs::create_dir_all(&managed_dir).expect("mkdir managed");

    let managed_iso = managed_dir.join("debian.iso");
    let managed_img = managed_dir.join("alpine.img");
    fs::write(&managed_iso, b"debian-bytes").expect("write iso");
    fs::write(&managed_img, b"img").expect("write img");
    fs::write(managed_dir.join("ignored.iso.part"), b"partial").expect("write part");
    fs::write(managed_dir.join("notes.txt"), b"txt").expect("write txt");

    let external_dir = temp.path().join("external");
    fs::create_dir_all(&external_dir).expect("mkdir external");
    let external_iso = external_dir.join("ubuntu-external.iso");
    fs::write(&external_iso, b"external-ubuntu-payload").expect("write external");

    let manager = DefaultIsoImageManager::new(platform.clone()).expect("manager");

    // Register local reference twice to verify deduplication without copying into managed_dir.
    let ref_first = manager
        .register_local_image(&external_iso)
        .expect("register local");
    let ref_second = manager
        .register_local_image(&external_iso)
        .expect("re-register local");
    assert_eq!(ref_first.id, ref_second.id);
    assert_eq!(ref_first.origin, IsoImageOrigin::LocalReference);
    assert!(!managed_dir.join("ubuntu-external.iso").exists());
    assert!(
        platform
            .directories()
            .config_dir
            .join(ISO_INDEX_FILENAME)
            .is_file()
    );

    let listed = manager.list_images(&settings).expect("list");
    assert_eq!(listed.len(), 3);
    assert!(listed.iter().any(|e| e.name == "debian.iso" && e.exists));
    assert!(listed.iter().any(|e| e.name == "alpine.img" && e.exists));
    assert!(listed.iter().any(|e| e.id == ref_first.id && e.exists));

    // Attempt to delete external reference with delete_file = true: index entry removed, file kept.
    manager
        .remove_image(&settings, &ref_first.id, true)
        .expect("remove external ref");
    assert!(external_iso.is_file());
    assert_eq!(manager.list_images(&settings).expect("list").len(), 2);

    // Re-register and delete external file manually -> list marks exists = false.
    let ref_missing = manager
        .register_local_image(&external_iso)
        .expect("re-register");
    fs::remove_file(&external_iso).expect("delete external");
    let listed_after_move = manager.list_images(&settings).expect("list");
    let missing_entry = listed_after_move
        .iter()
        .find(|e| e.id == ref_missing.id)
        .expect("missing entry should remain indexed");
    assert!(!missing_entry.exists);
    assert_eq!(missing_entry.size_bytes, 0);

    // Remove managed ISO with delete_file = true -> physical file deleted.
    let debian_entry = listed_after_move
        .iter()
        .find(|e| e.name == "debian.iso")
        .expect("debian entry");
    manager
        .remove_image(&settings, &debian_entry.id, true)
        .expect("remove managed");
    assert!(!managed_iso.exists());

    // Remove managed IMG with delete_file = false -> physical file kept and rediscovered by scan.
    let alpine_entry = listed_after_move
        .iter()
        .find(|e| e.name == "alpine.img")
        .expect("alpine entry");
    manager
        .remove_image(&settings, &alpine_entry.id, false)
        .expect("remove managed without delete");
    assert!(managed_img.is_file());
}

#[test]
fn verified_catalog_download_succeeds_and_records_metadata() {
    let payload = vec![b'R'; 128 * 1024];
    let expected_sha = sha256_bytes(&payload);
    let (url, server) = spawn_local_http_server(payload.clone(), 32 * 1024, Duration::ZERO);

    let temp = tempdir().expect("tempdir");
    let platform = TestPlatform::new(temp.path());
    let custom_dir = temp.path().join("custom-isos");
    let settings = AppSettings {
        iso_storage_location: IsoStorageLocation::Custom,
        custom_iso_dir: Some(custom_dir.clone()),
        ..AppSettings::default()
    };

    let catalog = vec![IsoCatalogEntry {
        id: "test-distro".into(),
        name: "Test Distro".into(),
        version: "1.0".into(),
        os_family: "Linux".into(),
        architecture: Architecture::X86_64,
        summary: "Test fixture ISO".into(),
        download_url: Some(url),
        sha256: Some(expected_sha.clone()),
        expected_size_bytes: Some(payload.len() as u64),
        official_page_url: "https://example.invalid/test".into(),
        direct_download: true,
    }];

    let manager = DefaultIsoImageManager::with_catalog(platform, catalog);
    let stages = std::sync::Mutex::new(Vec::new());
    let cancel = Arc::new(AtomicBool::new(false));

    let entry = manager
        .download_catalog_image(&settings, "test-distro", cancel, &|stage| {
            stages.lock().expect("stages lock").push(stage);
        })
        .expect("download should succeed");

    server.join().expect("server join");

    assert_eq!(entry.origin, IsoImageOrigin::ManagedDownload);
    assert_eq!(entry.catalog_id.as_deref(), Some("test-distro"));
    assert_eq!(entry.sha256.as_deref(), Some(expected_sha.as_str()));
    assert_eq!(entry.size_bytes, payload.len() as u64);
    assert!(entry.exists);
    assert_eq!(fs::read(&entry.path).expect("read iso"), payload);
    assert!(!custom_dir.join("test-image.iso.part").exists());

    let recorded = stages.into_inner().expect("stages");
    assert!(
        recorded
            .iter()
            .any(|s| matches!(s, IsoDownloadStage::Starting))
    );
    assert!(
        recorded
            .iter()
            .any(|s| matches!(s, IsoDownloadStage::Downloading { .. }))
    );
    assert!(
        recorded
            .iter()
            .any(|s| matches!(s, IsoDownloadStage::Verifying))
    );
    assert!(
        recorded
            .iter()
            .any(|s| matches!(s, IsoDownloadStage::Completed(_)))
    );

    let listed = manager.list_images(&settings).expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].origin, IsoImageOrigin::ManagedDownload);
    assert_eq!(listed[0].catalog_id.as_deref(), Some("test-distro"));
}

#[test]
fn catalog_download_cleans_part_file_on_sha_mismatch_and_cancellation() {
    // 1. SHA-256 mismatch
    let payload = vec![b'A'; 4096];
    let (bad_url, bad_server) = spawn_local_http_server(payload, 1024, Duration::ZERO);
    let temp = tempdir().expect("tempdir");
    let platform = TestPlatform::new(temp.path());
    let settings = AppSettings::default();
    let isos_dir = platform.isos_dir_for(&settings);

    let bad_catalog = vec![IsoCatalogEntry {
        id: "tampered".into(),
        name: "Tampered".into(),
        version: "1.0".into(),
        os_family: "Linux".into(),
        architecture: Architecture::X86_64,
        summary: "Bad checksum test".into(),
        download_url: Some(bad_url),
        sha256: Some("0".repeat(64)),
        expected_size_bytes: Some(4096),
        official_page_url: "https://example.invalid/tampered".into(),
        direct_download: true,
    }];
    let bad_manager = DefaultIsoImageManager::with_catalog(platform.clone(), bad_catalog);
    let failed_stage = std::sync::Mutex::new(false);
    let err = bad_manager
        .download_catalog_image(
            &settings,
            "tampered",
            Arc::new(AtomicBool::new(false)),
            &|s| {
                if matches!(s, IsoDownloadStage::Failed(_)) {
                    *failed_stage.lock().expect("lock") = true;
                }
            },
        )
        .expect_err("tampered download must fail");
    bad_server.join().expect("server join");
    assert!(err.to_string().contains("SHA-256"));
    assert!(*failed_stage.lock().expect("lock"));
    assert!(!isos_dir.join("test-image.iso").exists());
    assert!(!isos_dir.join("test-image.iso.part").exists());

    // 2. Mid-stream cancellation
    let slow_payload = vec![b'B'; 256 * 1024];
    let (slow_url, slow_server) =
        spawn_local_http_server(slow_payload, 16 * 1024, Duration::from_millis(15));
    let cancel_catalog = vec![IsoCatalogEntry {
        id: "cancel-me".into(),
        name: "Cancel Me".into(),
        version: "1.0".into(),
        os_family: "Linux".into(),
        architecture: Architecture::X86_64,
        summary: "Cancellation test".into(),
        download_url: Some(slow_url),
        sha256: None,
        expected_size_bytes: None,
        official_page_url: "https://example.invalid/cancel".into(),
        direct_download: true,
    }];
    let cancel_manager = DefaultIsoImageManager::with_catalog(platform, cancel_catalog);
    let cancel_flag = Arc::new(AtomicBool::new(false));
    let cancel_in_cb = cancel_flag.clone();
    let saw_cancelled = std::sync::Mutex::new(false);

    let err = cancel_manager
        .download_catalog_image(&settings, "cancel-me", cancel_flag, &|stage| match stage {
            IsoDownloadStage::Downloading { .. } => {
                cancel_in_cb.store(true, Ordering::SeqCst);
            }
            IsoDownloadStage::Cancelled => {
                *saw_cancelled.lock().expect("lock") = true;
            }
            _ => {}
        })
        .expect_err("cancelled download must return error");
    let _ = slow_server.join();
    assert!(err.to_string().contains("cancelled"));
    assert!(*saw_cancelled.lock().expect("lock"));
    assert!(!isos_dir.join("test-image.iso").exists());
    assert!(!isos_dir.join("test-image.iso.part").exists());
}
