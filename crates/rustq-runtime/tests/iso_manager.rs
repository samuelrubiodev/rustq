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
use rustq_runtime::{
    DefaultIsoImageManager, ISO_CATALOG_CACHE_FILENAME, ISO_INDEX_FILENAME, IsoCatalog,
    IsoCatalogCache, parse_alpine_latest_yaml, parse_arch_latest_sha256sums,
    parse_debian_current_sha256sums, parse_fedora_releases_json, parse_freebsd_checksum,
    parse_freebsd_release_listing, parse_linux_mint_sha256sum, parse_linux_mint_version_listing,
    parse_ubuntu_meta_release_lts, parse_ubuntu_sha256sums, sha256_bytes,
};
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
    spawn_local_http_server_requests(body, chunk_size, chunk_delay, 1)
}

fn spawn_local_http_server_requests(
    body: Vec<u8>,
    chunk_size: usize,
    chunk_delay: Duration,
    requests: usize,
) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind local test server");
    let addr = listener.local_addr().expect("local addr");
    let url = format!("http://{addr}/test-image.iso");

    let handle = thread::spawn(move || {
        let mut workers = Vec::new();
        for _ in 0..requests {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let body = body.clone();
            workers.push(thread::spawn(move || {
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
            }));
        }
        for worker in workers {
            let _ = worker.join();
        }
    });

    (url, handle)
}

#[test]
fn bundled_seed_catalog_has_no_frozen_versions_and_validates_resolvers() {
    let catalog = IsoCatalog::bundled().expect("bundled catalog should parse and validate");
    assert!(catalog.entries.len() >= 8);

    let mut ids = HashSet::new();
    let mut direct_count = 0usize;
    for entry in &catalog.entries {
        assert!(ids.insert(entry.id.as_str()));
        assert!(entry.official_page_url.starts_with("https://"));
        assert!(entry.version.is_none());
        assert!(entry.download_url.is_none());
        assert!(entry.sha256.is_none());
        if entry.direct_download {
            direct_count += 1;
            assert!(entry.resolver.as_deref().is_some_and(|r| !r.is_empty()));
            let source_url = entry
                .source_url
                .as_deref()
                .expect("direct seed entry must include source_url");
            assert!(source_url.starts_with("https://"));
        } else {
            assert!(entry.resolver.is_none());
            assert!(entry.source_url.is_none());
        }
    }
    assert!(direct_count >= 7);

    let windows = catalog
        .find("windows-11-official-x86_64")
        .expect("windows informational entry should exist");
    assert!(!windows.direct_download);
    assert!(windows.official_page_url.contains("microsoft.com"));

    let frozen = r#"
schema_version = 1

[[entries]]
id = "frozen-distro"
name = "Frozen"
version = "1.2.3"
os_family = "Linux"
architecture = "x86_64"
summary = "Must be rejected"
official_page_url = "https://example.invalid/"
direct_download = true
resolver = "debian_current_sha256sums"
source_url = "https://example.invalid/SHA256SUMS"
"#;
    assert!(IsoCatalog::from_toml(frozen).is_err());
}

#[test]
fn offline_parsers_resolve_latest_versions_urls_and_sha256() {
    // 1. Ubuntu LTS meta-release + SHA256SUMS
    let ubuntu_meta = "\
Dist: jammy\r\n\
Version: 22.04.5 LTS\r\n\
Supported: 1\r\n\
\r\n\
Dist: noble\r\n\
Version: 24.04.2 LTS\r\n\
Supported: 1\r\n\
\r\n\
Dist: future\r\n\
Version: 26.04 LTS\r\n\
Supported: 0\r\n";
    let (codename, meta_ver) =
        parse_ubuntu_meta_release_lts(ubuntu_meta).expect("ubuntu meta parse");
    assert_eq!(codename, "noble");
    assert_eq!(meta_ver, "24.04.2");

    let ubuntu_sha = "1".repeat(64);
    let ubuntu_sums = format!(
        "{} *ubuntu-24.04.2-live-server-amd64.iso\n{ubuntu_sha} *ubuntu-24.04.2-desktop-amd64.iso\n",
        "2".repeat(64)
    );
    let ubuntu_rel = parse_ubuntu_sha256sums(
        &ubuntu_sums,
        "https://releases.ubuntu.com/noble/",
        Some("desktop-amd64.iso"),
    )
    .expect("ubuntu sums parse");
    assert_eq!(ubuntu_rel.version.as_deref(), Some("24.04.2"));
    assert_eq!(
        ubuntu_rel.download_url,
        "https://releases.ubuntu.com/noble/ubuntu-24.04.2-desktop-amd64.iso"
    );
    assert_eq!(ubuntu_rel.sha256.as_deref(), Some(ubuntu_sha.as_str()));

    // 2. Debian current SHA256SUMS
    let debian_sha = "a".repeat(64);
    let debian_sums = format!("{debian_sha}  debian-13.8.0-amd64-netinst.iso\n");
    let debian_rel = parse_debian_current_sha256sums(
        &debian_sums,
        "https://cdimage.debian.org/debian-cd/current/amd64/iso-cd/",
        Some("amd64-netinst.iso"),
    )
    .expect("debian sums parse");
    assert_eq!(debian_rel.version.as_deref(), Some("13.8.0"));
    assert_eq!(
        debian_rel.download_url,
        "https://cdimage.debian.org/debian-cd/current/amd64/iso-cd/debian-13.8.0-amd64-netinst.iso"
    );
    assert_eq!(debian_rel.sha256.as_deref(), Some(debian_sha.as_str()));

    // 3. Fedora releases.json (skips Beta/Rawhide, selects highest numeric stable Workstation)
    let fedora_old_sha = "b".repeat(64);
    let fedora_new_sha = "c".repeat(64);
    let fedora_json = format!(
        r#"[
  {{"version":"43","arch":"x86_64","variant":"Workstation","link":"https://dl.fedoraproject.org/pub/fedora/43/Fedora-43.iso","sha256":"{fedora_old_sha}","size":"2100000000"}},
  {{"version":"45 Beta","arch":"x86_64","variant":"Workstation","link":"https://dl.fedoraproject.org/pub/fedora/45b/Fedora-45-Beta.iso","sha256":"{fedora_old_sha}","size":"2200000000"}},
  {{"version":"44","arch":"x86_64","variant":"Server","link":"https://dl.fedoraproject.org/pub/fedora/44/Fedora-Server-44.iso","sha256":"{fedora_old_sha}","size":"2300000000"}},
  {{"version":"44","arch":"x86_64","variant":"Workstation","link":"https://dl.fedoraproject.org/pub/fedora/44/Fedora-Workstation-Live-44-1.2.x86_64.iso","sha256":"{fedora_new_sha}","size":"2400000000"}}
]"#
    );
    let fedora_rel =
        parse_fedora_releases_json(&fedora_json, Architecture::X86_64, Some("Workstation"))
            .expect("fedora json parse");
    assert_eq!(fedora_rel.version.as_deref(), Some("44"));
    assert_eq!(
        fedora_rel.download_url,
        "https://dl.fedoraproject.org/pub/fedora/44/Fedora-Workstation-Live-44-1.2.x86_64.iso"
    );
    assert_eq!(fedora_rel.sha256.as_deref(), Some(fedora_new_sha.as_str()));
    assert_eq!(fedora_rel.expected_size_bytes, Some(2_400_000_000));

    // 4. Arch Linux latest sha256sums.txt (prefers versioned snapshot)
    let arch_sha = "d".repeat(64);
    let arch_sums =
        format!("{arch_sha}  archlinux-x86_64.iso\n{arch_sha}  archlinux-2026.12.01-x86_64.iso\n");
    let arch_rel =
        parse_arch_latest_sha256sums(&arch_sums, "https://geo.mirror.pkgbuild.com/iso/latest/")
            .expect("arch sums parse");
    assert_eq!(arch_rel.version.as_deref(), Some("2026.12.01"));
    assert_eq!(
        arch_rel.download_url,
        "https://geo.mirror.pkgbuild.com/iso/latest/archlinux-2026.12.01-x86_64.iso"
    );
    assert_eq!(arch_rel.sha256.as_deref(), Some(arch_sha.as_str()));

    // 5. Alpine Linux latest-releases.yaml
    let alpine_sha = "e".repeat(64);
    let alpine_yaml = format!(
        "---\n- title: Standard\n  flavor: alpine-standard\n  version: 3.25.1\n  iso: alpine-standard-3.25.1-x86_64.iso\n  size: 200000000\n  sha256: {}\n- title: Virtual\n  flavor: alpine-virt\n  version: 3.25.1\n  iso: alpine-virt-3.25.1-x86_64.iso\n  size: 71303168\n  sha256: {alpine_sha}\n",
        "f".repeat(64)
    );
    let alpine_rel = parse_alpine_latest_yaml(
        &alpine_yaml,
        "https://dl-cdn.alpinelinux.org/alpine/latest-stable/releases/x86_64/",
        Some("alpine-virt"),
    )
    .expect("alpine yaml parse");
    assert_eq!(alpine_rel.version.as_deref(), Some("3.25.1"));
    assert_eq!(
        alpine_rel.download_url,
        "https://dl-cdn.alpinelinux.org/alpine/latest-stable/releases/x86_64/alpine-virt-3.25.1-x86_64.iso"
    );
    assert_eq!(alpine_rel.sha256.as_deref(), Some(alpine_sha.as_str()));
    assert_eq!(alpine_rel.expected_size_bytes, Some(71_303_168));

    // 6. Linux Mint directory listing + sha256sum.txt
    let mint_html = r#"<a href="../">../</a><a href="21.3/">21.3/</a><a href="22.3/">22.3/</a><a href="22.10/">22.10/</a>"#;
    let mint_ver = parse_linux_mint_version_listing(mint_html).expect("mint listing parse");
    assert_eq!(mint_ver, "22.10");
    let mint_sha = "3".repeat(64);
    let mint_sums = format!(
        "{} *linuxmint-22.10-xfce-64bit.iso\n{mint_sha} *linuxmint-22.10-cinnamon-64bit.iso\n",
        "4".repeat(64)
    );
    let mint_rel = parse_linux_mint_sha256sum(
        &mint_sums,
        &mint_ver,
        "https://mirrors.edge.kernel.org/linuxmint/stable/22.10/",
        Some("cinnamon-64bit.iso"),
    )
    .expect("mint sums parse");
    assert_eq!(mint_rel.version.as_deref(), Some("22.10"));
    assert_eq!(
        mint_rel.download_url,
        "https://mirrors.edge.kernel.org/linuxmint/stable/22.10/linuxmint-22.10-cinnamon-64bit.iso"
    );
    assert_eq!(mint_rel.sha256.as_deref(), Some(mint_sha.as_str()));

    // 7. FreeBSD release listing + BSD CHECKSUM.SHA256
    let bsd_html = r#"<a href="14.5/">14.5/</a><a href="15.2/">15.2/</a><a href="15.3-BETA1/">15.3-BETA1/</a>"#;
    let bsd_ver = parse_freebsd_release_listing(bsd_html).expect("freebsd listing parse");
    assert_eq!(bsd_ver, "15.2");
    let bsd_sha = "5".repeat(64);
    let bsd_sums = format!("SHA256 (FreeBSD-15.2-RELEASE-amd64-disc1.iso) = {bsd_sha}\n");
    let bsd_rel = parse_freebsd_checksum(
        &bsd_sums,
        "https://download.freebsd.org/releases/amd64/amd64/ISO-IMAGES/15.2/",
        Some("disc1.iso"),
    )
    .expect("freebsd checksum parse");
    assert_eq!(bsd_rel.version.as_deref(), Some("15.2-RELEASE"));
    assert_eq!(
        bsd_rel.download_url,
        "https://download.freebsd.org/releases/amd64/amd64/ISO-IMAGES/15.2/FreeBSD-15.2-RELEASE-amd64-disc1.iso"
    );
    assert_eq!(bsd_rel.sha256.as_deref(), Some(bsd_sha.as_str()));
}

#[test]
fn catalog_entries_merges_local_cache_without_network() {
    let temp = tempdir().expect("tempdir");
    let platform = TestPlatform::new(temp.path());
    fs::create_dir_all(&platform.directories().config_dir).expect("mkdir config");

    let cached_sha = "7".repeat(64);
    let cache = IsoCatalogCache {
        schema_version: 1,
        entries: vec![IsoCatalogEntry {
            id: "debian-stable-netinst-x86_64".into(),
            name: "Old Name".into(),
            version: Some("13.8.0".into()),
            os_family: "Linux".into(),
            architecture: Architecture::X86_64,
            summary: "Old summary".into(),
            download_url: Some(
                "https://cdimage.debian.org/debian-cd/current/amd64/iso-cd/debian-13.8.0-amd64-netinst.iso"
                    .into(),
            ),
            sha256: Some(cached_sha.clone()),
            expected_size_bytes: Some(700_000_000),
            official_page_url: "https://www.debian.org/download".into(),
            direct_download: true,
            resolved_live: true,
        }],
    };
    fs::write(
        platform
            .directories()
            .config_dir
            .join(ISO_CATALOG_CACHE_FILENAME),
        toml::to_string_pretty(&cache).expect("serialize cache"),
    )
    .expect("write cache");

    let seed = IsoCatalog::bundled().expect("seed");
    let manager = DefaultIsoImageManager::with_seed_catalog(platform, seed);
    let entries = manager.catalog_entries().expect("catalog entries");

    let debian = entries
        .iter()
        .find(|e| e.id == "debian-stable-netinst-x86_64")
        .expect("debian entry");
    assert_eq!(debian.name, "Debian Netinst");
    assert_eq!(debian.version.as_deref(), Some("13.8.0"));
    assert_eq!(debian.sha256.as_deref(), Some(cached_sha.as_str()));
    assert!(debian.resolved_live);

    let arch = entries
        .iter()
        .find(|e| e.id == "arch-linux-x86_64")
        .expect("arch entry");
    assert!(arch.version.is_none());
    assert!(arch.download_url.is_none());
    assert!(!arch.resolved_live);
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
        version: Some("1.0".into()),
        os_family: "Linux".into(),
        architecture: Architecture::X86_64,
        summary: "Test fixture ISO".into(),
        download_url: Some(url),
        sha256: Some(expected_sha.clone()),
        expected_size_bytes: Some(payload.len() as u64),
        official_page_url: "https://example.invalid/test".into(),
        direct_download: true,
        resolved_live: true,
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
fn repeated_catalog_download_keeps_both_independent_copies_and_index_entries() {
    let payload = vec![b'K'; 64 * 1024];
    let expected_sha = sha256_bytes(&payload);
    let (url, server) =
        spawn_local_http_server_requests(payload.clone(), 16 * 1024, Duration::ZERO, 2);

    let temp = tempdir().expect("tempdir");
    let platform = TestPlatform::new(temp.path());
    let settings = AppSettings::default();
    let isos_dir = platform.isos_dir_for(&settings);

    let catalog = vec![IsoCatalogEntry {
        id: "repeat-distro".into(),
        name: "Repeat Distro".into(),
        version: Some("1.0".into()),
        os_family: "Linux".into(),
        architecture: Architecture::X86_64,
        summary: "Repeated download fixture".into(),
        download_url: Some(url),
        sha256: Some(expected_sha.clone()),
        expected_size_bytes: Some(payload.len() as u64),
        official_page_url: "https://example.invalid/repeat".into(),
        direct_download: true,
        resolved_live: true,
    }];

    let manager = DefaultIsoImageManager::with_catalog(platform.clone(), catalog);
    let first = manager
        .download_catalog_image(
            &settings,
            "repeat-distro",
            Arc::new(AtomicBool::new(false)),
            &|_| {},
        )
        .expect("first download should succeed");
    let second = manager
        .download_catalog_image(
            &settings,
            "repeat-distro",
            Arc::new(AtomicBool::new(false)),
            &|_| {},
        )
        .expect("second download should succeed");

    server.join().expect("server join");

    assert_ne!(first.id, second.id);
    assert_ne!(first.path, second.path);
    assert_eq!(first.name, "test-image.iso");
    assert_eq!(second.name, "test-image-2.iso");
    assert_eq!(fs::read(&first.path).expect("read first"), payload);
    assert_eq!(fs::read(&second.path).expect("read second"), payload);
    assert!(!isos_dir.join("test-image.iso.part").exists());
    assert!(!isos_dir.join("test-image-2.iso.part").exists());

    let listed = manager.list_images(&settings).expect("list");
    assert_eq!(listed.len(), 2);
    for expected_entry in [&first, &second] {
        let found = listed
            .iter()
            .find(|item| item.id == expected_entry.id)
            .expect("entry must be listed");
        assert_eq!(found.name, expected_entry.name);
        assert_eq!(found.path, expected_entry.path);
        assert_eq!(found.origin, IsoImageOrigin::ManagedDownload);
        assert_eq!(found.catalog_id.as_deref(), Some("repeat-distro"));
        assert_eq!(found.sha256.as_deref(), Some(expected_sha.as_str()));
        assert!(found.exists);
    }

    let index_raw = fs::read_to_string(platform.directories().config_dir.join(ISO_INDEX_FILENAME))
        .expect("read index");
    assert!(index_raw.contains("test-image.iso"));
    assert!(index_raw.contains("test-image-2.iso"));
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
        version: Some("1.0".into()),
        os_family: "Linux".into(),
        architecture: Architecture::X86_64,
        summary: "Bad checksum test".into(),
        download_url: Some(bad_url),
        sha256: Some("0".repeat(64)),
        expected_size_bytes: Some(4096),
        official_page_url: "https://example.invalid/tampered".into(),
        direct_download: true,
        resolved_live: true,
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
        version: Some("1.0".into()),
        os_family: "Linux".into(),
        architecture: Architecture::X86_64,
        summary: "Cancellation test".into(),
        download_url: Some(slow_url),
        sha256: None,
        expected_size_bytes: None,
        official_page_url: "https://example.invalid/cancel".into(),
        direct_download: true,
        resolved_live: true,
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
