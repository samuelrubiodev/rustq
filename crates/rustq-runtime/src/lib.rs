pub mod installer;
pub mod manifest;
pub mod verify;

pub use installer::{DefaultRuntimeManager, extract_zip_safely};
pub use manifest::{DEFAULT_MANIFEST_TOML, ManifestArtifact, RuntimeManifest, current_platform_id};
pub use verify::{is_valid_sha256_hex, sha256_bytes, sha256_file, verify_sha256_file};

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::io::Write;

    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;

    use super::*;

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
    fn safe_zip_extraction_unpacks_valid_archive() {
        let temp = tempdir().expect("tempdir");
        let zip_path = temp.path().join("qemu.zip");
        let out_dir = temp.path().join("extracted");

        {
            let file = File::create(&zip_path).expect("create zip");
            let mut writer = zip::ZipWriter::new(file);
            let options = SimpleFileOptions::default();
            writer
                .start_file("qemu-system-x86_64.exe", options)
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
}
