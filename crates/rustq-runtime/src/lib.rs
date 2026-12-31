#![forbid(unsafe_code)]

pub mod compat_kb;
pub mod downloader;
pub mod installer;
pub mod iso_catalog;
pub mod iso_manager;
pub mod iso_resolver;
pub mod manifest;
pub mod verify;

pub use compat_kb::{
    MAX_COMPAT_KB_BYTES, REMOTE_COMPAT_KB_FILENAME, REMOTE_COMPAT_KB_SHA256_URL,
    REMOTE_COMPAT_KB_URL, parse_sha256_checksum_file, sync_remote_compat_kb,
    sync_remote_compat_kb_from_urls, verify_and_install_remote_kb_bytes,
};
pub use downloader::{
    DownloadOutcome, DownloadProgress, DownloadRequest, download_file_verified,
    download_to_part_file,
};
pub use installer::{DefaultRuntimeManager, extract_zip_safely};
pub use iso_catalog::{
    DEFAULT_ISO_CATALOG_TOML, ISO_CATALOG_CACHE_FILENAME, ISO_CATALOG_SCHEMA_VERSION, IsoCatalog,
    IsoCatalogCache, IsoCatalogSeedEntry, REMOTE_ISO_CATALOG_URL,
};
pub use iso_manager::{DefaultIsoImageManager, ISO_INDEX_FILENAME};
pub use iso_resolver::{
    ResolvedIsoRelease, parse_alpine_latest_yaml, parse_arch_latest_sha256sums,
    parse_checksum_line, parse_debian_current_sha256sums, parse_fedora_releases_json,
    parse_freebsd_checksum, parse_freebsd_release_listing, parse_linux_mint_sha256sum,
    parse_linux_mint_version_listing, parse_ubuntu_meta_release_lts, parse_ubuntu_sha256sums,
    resolve_seed_entry_live,
};
pub use manifest::{
    DEFAULT_MANIFEST_TOML, ManifestArtifact, REMOTE_MANIFEST_URL, RuntimeManifest,
    current_platform_id,
};
pub use verify::{is_valid_sha256_hex, sha256_bytes, sha256_file, verify_sha256_file};

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::Arc;

    use rustq_core::{
        AcceleratorKind, AppDirectories, HostCapabilities, PlatformProvider, RuntimeManager,
        StorageMode,
    };
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;

    use super::*;

    struct TestPlatform {
        dirs: AppDirectories,
        exe_ext: &'static str,
    }

    impl PlatformProvider for TestPlatform {
        fn directories(&self) -> &AppDirectories {
            &self.dirs
        }

        fn capabilities(&self) -> HostCapabilities {
            HostCapabilities {
                os_name: "test".into(),
                arch: "x86_64".into(),
                logical_cpus: 4,
                total_memory_mib: Some(16_384),
                available_accelerators: vec![AcceleratorKind::Tcg],
                cpu_model: None,
                hypervisor_note: None,
            }
        }

        fn executable_name(&self, stem: &str) -> String {
            format!("{stem}{}", self.exe_ext)
        }

        fn well_known_qemu_dirs(&self) -> Vec<PathBuf> {
            Vec::new()
        }

        fn system_path_dirs(&self) -> Vec<PathBuf> {
            Vec::new()
        }
    }

    fn make_test_platform(root: &std::path::Path, exe_ext: &'static str) -> Arc<TestPlatform> {
        Arc::new(TestPlatform {
            dirs: AppDirectories {
                mode: StorageMode::Portable,
                config_dir: root.join("config"),
                data_dir: root.join("data"),
                machines_dir: root.join("machines"),
                isos_dir: root.join("isos"),
                runtime_dir: root.join("runtime"),
                settings_file: root.join("config").join("settings.toml"),
            },
            exe_ext,
        })
    }

    #[test]
    fn bundled_manifest_parses_and_contains_windows_entry() {
        let manifest = RuntimeManifest::bundled().expect("bundled manifest");
        let win = manifest
            .for_platform("windows-x86_64")
            .expect("windows-x86_64 entry");
        assert_eq!(win.version, "9.2.0");
        assert!(
            win.expected_binaries
                .contains(&"qemu-system-x86_64.exe".to_string())
        );
        assert!(win.expected_binaries.contains(&"qemu-img.exe".to_string()));
    }

    #[test]
    fn sha256_verification_succeeds_for_matching_file_and_rejects_tampered_file() {
        let temp = tempdir().expect("tempdir");
        let file_path = temp.path().join("payload.bin");
        let payload = b"rustq-verified-runtime-payload";
        fs::write(&file_path, payload).expect("write");

        let expected = sha256_bytes(payload);
        assert!(verify_sha256_file(&file_path, &expected).is_ok());

        let wrong = "a".repeat(64);
        assert!(verify_sha256_file(&file_path, &wrong).is_err());
    }

    #[test]
    fn safe_zip_extraction_unpacks_valid_archive_and_strips_single_wrapper_dir() {
        let temp = tempdir().expect("tempdir");
        let zip_path = temp.path().join("qemu.zip");
        let out_dir = temp.path().join("extracted");

        {
            let file = File::create(&zip_path).expect("create zip");
            let mut writer = zip::ZipWriter::new(file);
            let options = SimpleFileOptions::default();
            writer
                .start_file("qemu-9.2.0/qemu-system-x86_64.exe", options)
                .expect("start file");
            writer.write_all(b"binary-stub").expect("write");
            writer.finish().expect("finish");
        }

        extract_zip_safely(&zip_path, &out_dir).expect("extract");
        assert_eq!(
            fs::read(out_dir.join("qemu-system-x86_64.exe")).expect("read"),
            b"binary-stub"
        );
    }

    #[test]
    fn local_archive_install_verifies_required_binaries_and_sha256() {
        let temp = tempdir().expect("tempdir");
        let platform = make_test_platform(temp.path(), ".exe");
        let manager = DefaultRuntimeManager::new(platform.clone()).expect("manager");

        let zip_path = temp.path().join("qemu-portable.zip");
        {
            let file = File::create(&zip_path).expect("create zip");
            let mut writer = zip::ZipWriter::new(file);
            let options = SimpleFileOptions::default();
            writer
                .start_file("qemu-9.2.0/qemu-system-x86_64.exe", options)
                .expect("start");
            writer.write_all(b"qemu-bin").expect("write");
            writer
                .start_file("qemu-9.2.0/qemu-img.exe", options)
                .expect("start");
            writer.write_all(b"img-bin").expect("write");
            writer.finish().expect("finish");
        }

        let digest = sha256_file(&zip_path).expect("sha256");
        let installed_dir = manager
            .install_from_local_archive(&zip_path, Some(&digest), &|_| {})
            .expect("local install should succeed");

        assert_eq!(installed_dir, platform.directories().runtime_dir);
        assert!(installed_dir.join("qemu-system-x86_64.exe").is_file());
        assert!(installed_dir.join("qemu-img.exe").is_file());
    }

    #[test]
    fn local_archive_install_rejects_missing_qemu_binaries() {
        let temp = tempdir().expect("tempdir");
        let platform = make_test_platform(temp.path(), ".exe");
        let manager = DefaultRuntimeManager::new(platform).expect("manager");

        let zip_path = temp.path().join("incomplete.zip");
        {
            let file = File::create(&zip_path).expect("create zip");
            let mut writer = zip::ZipWriter::new(file);
            let options = SimpleFileOptions::default();
            writer.start_file("README.txt", options).expect("start");
            writer.write_all(b"not qemu").expect("write");
            writer.finish().expect("finish");
        }

        let err = manager
            .install_from_local_archive(&zip_path, None, &|_| {})
            .expect_err("should fail without qemu binaries");
        let msg = err.to_string();
        assert!(
            msg.contains("qemu-system-x86_64.exe") || msg.contains("qemu-system-aarch64.exe"),
            "unexpected error message: {msg}"
        );
    }

    #[test]
    fn runtime_manager_loads_override_manifest_when_present() {
        let temp = tempdir().expect("tempdir");
        let platform = make_test_platform(temp.path(), "");
        fs::create_dir_all(&platform.directories().config_dir).expect("mkdir");

        let override_toml = r#"
schema_version = 1

[[artifacts]]
platform_id = "linux-x86_64"
version = "9.2.1-custom"
source_name = "Custom Local Mirror"
download_url = "https://example.invalid/qemu.zip"
sha256 = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
archive_size_bytes = 123456
expected_binaries = ["qemu-system-x86_64", "qemu-img"]
published = true
"#;
        fs::write(
            platform
                .directories()
                .config_dir
                .join("runtime-manifest.toml"),
            override_toml,
        )
        .expect("write override");

        let manager = DefaultRuntimeManager::with_manifest(
            platform.clone(),
            RuntimeManifest::from_toml(override_toml).expect("parse"),
            "linux-x86_64".into(),
        );
        let plan = manager.current_install_plan().expect("plan");
        assert_eq!(plan.version, "9.2.1-custom");
        assert_eq!(plan.source_name, "Custom Local Mirror");
    }

    #[test]
    fn bundled_manifest_covers_all_desktop_platforms() {
        let manifest = RuntimeManifest::bundled().expect("bundled manifest");
        for platform_id in [
            "windows-x86_64",
            "linux-x86_64",
            "linux-aarch64",
            "macos-aarch64",
            "macos-x86_64",
        ] {
            let entry = manifest
                .for_platform(platform_id)
                .unwrap_or_else(|| panic!("missing manifest entry for {platform_id}"));
            assert!(!entry.expected_binaries.is_empty());
            assert!(entry.download_url.starts_with("https://"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn safe_zip_extraction_sets_executable_bit_for_unix_qemu_binaries() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempdir().expect("tempdir");
        let zip_path = temp.path().join("qemu-unix.zip");
        let out_dir = temp.path().join("extracted");

        {
            let file = File::create(&zip_path).expect("create zip");
            let mut writer = zip::ZipWriter::new(file);
            let options = SimpleFileOptions::default().unix_permissions(0o644);
            writer
                .start_file("qemu-9.2.0/bin/qemu-system-x86_64", options)
                .expect("start file");
            writer
                .write_all(
                    b"#!/bin/sh
echo ok
",
                )
                .expect("write");
            writer
                .start_file("qemu-9.2.0/share/qemu/edk2-x86_64-code.fd", options)
                .expect("start fd");
            writer.write_all(b"firmware").expect("write fd");
            writer.finish().expect("finish");
        }

        extract_zip_safely(&zip_path, &out_dir).expect("extract");
        let bin_mode = fs::metadata(out_dir.join("bin/qemu-system-x86_64"))
            .expect("bin meta")
            .permissions()
            .mode();
        let fw_mode = fs::metadata(out_dir.join("share/qemu/edk2-x86_64-code.fd"))
            .expect("fw meta")
            .permissions()
            .mode();
        assert_ne!(
            bin_mode & 0o111,
            0,
            "qemu binary must be executable on Unix"
        );
        assert_eq!(
            fw_mode & 0o111,
            0,
            "firmware image must not be marked executable"
        );
    }
}

#[cfg(test)]
mod settings_compat_tests {
    use rustq_core::AppSettings;

    #[test]
    fn legacy_settings_toml_defaults_compat_fields() {
        let legacy_toml = r#"
theme = "dark"
language = "es"
vm_storage_dir = "/tmp/rustq-vms"
default_cpu_cores = 4
default_memory_mib = 4096
default_disk_size_gib = 40
default_disk_format = "qcow2"
preferred_accelerator = "auto"
"#;
        let parsed: AppSettings =
            toml::from_str(legacy_toml).expect("legacy settings.toml should parse");
        assert!(!parsed.advanced_mode);
        assert!(!parsed.strict_compat_policy);
    }
}
