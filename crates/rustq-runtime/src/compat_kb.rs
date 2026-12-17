use std::path::{Path, PathBuf};
use std::time::Duration;

use rustq_core::{CoreError, CoreResult};

use crate::verify::{is_valid_sha256_hex, sha256_bytes};

pub const REMOTE_COMPAT_KB_URL: &str =
    "https://github.com/samuelrubiodev/rustq/releases/download/compat-kb/compat-kb.toml";
pub const REMOTE_COMPAT_KB_SHA256_URL: &str =
    "https://github.com/samuelrubiodev/rustq/releases/download/compat-kb/compat-kb.toml.sha256";
pub const REMOTE_COMPAT_KB_FILENAME: &str = "compat-kb-remote.toml";
pub const MAX_COMPAT_KB_BYTES: usize = 512 * 1024;
const REMOTE_KB_TIMEOUT_SECS: u64 = 15;

/// Extracts the first valid 64-character SHA-256 hex digest from a checksum file
/// (supports standard `sha256sum` output such as `<hash>  compat-kb.toml` or `<hash>` alone).
pub fn parse_sha256_checksum_file(content: &str) -> CoreResult<String> {
    let token = content
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .and_then(|line| line.split_whitespace().next())
        .ok_or_else(|| CoreError::Runtime("compat-kb checksum file is empty".to_string()))?;

    if !is_valid_sha256_hex(token) {
        return Err(CoreError::Runtime(format!(
            "invalid SHA-256 digest in compat-kb checksum file: '{token}'"
        )));
    }

    Ok(token.to_ascii_lowercase())
}

/// Validates size, SHA-256 integrity, UTF-8 encoding, and caller-supplied TOML schema/version
/// rules before atomically installing `compat-kb-remote.toml` into `config_dir`.
///
/// If any check fails, any existing valid `compat-kb-remote.toml` is left untouched.
pub fn verify_and_install_remote_kb_bytes<F>(
    config_dir: &Path,
    kb_bytes: &[u8],
    checksum_text: &str,
    validate_toml: F,
) -> CoreResult<PathBuf>
where
    F: FnOnce(&str) -> Result<(), String>,
{
    if kb_bytes.is_empty() {
        return Err(CoreError::Runtime(
            "downloaded compat-kb payload is empty".to_string(),
        ));
    }
    if kb_bytes.len() > MAX_COMPAT_KB_BYTES {
        return Err(CoreError::Runtime(format!(
            "downloaded compat-kb payload exceeds maximum allowed size ({} > {} bytes)",
            kb_bytes.len(),
            MAX_COMPAT_KB_BYTES
        )));
    }

    let expected_sha = parse_sha256_checksum_file(checksum_text)?;
    let actual_sha = sha256_bytes(kb_bytes);
    if actual_sha != expected_sha {
        return Err(CoreError::Runtime(format!(
            "compat-kb SHA-256 mismatch: expected {expected_sha}, got {actual_sha}"
        )));
    }

    let toml_str = std::str::from_utf8(kb_bytes).map_err(|err| {
        CoreError::Runtime(format!("compat-kb payload is not valid UTF-8: {err}"))
    })?;

    validate_toml(toml_str)
        .map_err(|err| CoreError::Runtime(format!("compat-kb validation failed: {err}")))?;

    std::fs::create_dir_all(config_dir).map_err(|err| {
        CoreError::Runtime(format!(
            "failed to create config directory '{}' for compat-kb: {err}",
            config_dir.display()
        ))
    })?;

    let target_path = config_dir.join(REMOTE_COMPAT_KB_FILENAME);
    let tmp_path = config_dir.join(format!(
        "{REMOTE_COMPAT_KB_FILENAME}.tmp.{}",
        std::process::id()
    ));

    std::fs::write(&tmp_path, kb_bytes).map_err(|err| {
        CoreError::Runtime(format!(
            "failed to write temporary compat-kb '{}': {err}",
            tmp_path.display()
        ))
    })?;

    if let Err(err) = std::fs::rename(&tmp_path, &target_path) {
        let _ = std::fs::remove_file(&target_path);
        if let Err(retry_err) = std::fs::rename(&tmp_path, &target_path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(CoreError::Runtime(format!(
                "failed to install compat-kb '{}': {err} (retry: {retry_err})",
                target_path.display()
            )));
        }
    }

    Ok(target_path)
}

/// Downloads the rolling remote `compat-kb` release and its SHA-256 checksum, validates them,
/// and atomically installs `compat-kb-remote.toml` into `config_dir`.
pub fn sync_remote_compat_kb<F>(config_dir: &Path, validate_toml: F) -> CoreResult<PathBuf>
where
    F: FnOnce(&str) -> Result<(), String>,
{
    sync_remote_compat_kb_from_urls(
        config_dir,
        REMOTE_COMPAT_KB_URL,
        REMOTE_COMPAT_KB_SHA256_URL,
        validate_toml,
    )
}

/// Configurable-URL variant of [`sync_remote_compat_kb`] for testing or custom mirrors.
pub fn sync_remote_compat_kb_from_urls<F>(
    config_dir: &Path,
    kb_url: &str,
    sha256_url: &str,
    validate_toml: F,
) -> CoreResult<PathBuf>
where
    F: FnOnce(&str) -> Result<(), String>,
{
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(REMOTE_KB_TIMEOUT_SECS))
        .user_agent("RustQ-CompatKB/1")
        .build()
        .map_err(|err| {
            CoreError::Runtime(format!("failed to build HTTP client for compat-kb: {err}"))
        })?;

    let checksum_resp = client
        .get(sha256_url)
        .send()
        .map_err(|err| {
            CoreError::Runtime(format!(
                "failed to download compat-kb checksum from '{sha256_url}': {err}"
            ))
        })?
        .error_for_status()
        .map_err(|err| {
            CoreError::Runtime(format!(
                "compat-kb checksum endpoint '{sha256_url}' returned error: {err}"
            ))
        })?;
    let checksum_text = checksum_resp.text().map_err(|err| {
        CoreError::Runtime(format!("failed to read compat-kb checksum response: {err}"))
    })?;

    let kb_resp = client
        .get(kb_url)
        .send()
        .map_err(|err| {
            CoreError::Runtime(format!(
                "failed to download compat-kb from '{kb_url}': {err}"
            ))
        })?
        .error_for_status()
        .map_err(|err| {
            CoreError::Runtime(format!(
                "compat-kb endpoint '{kb_url}' returned error: {err}"
            ))
        })?;

    if let Some(content_len) = kb_resp.content_length()
        && content_len > MAX_COMPAT_KB_BYTES as u64
    {
        return Err(CoreError::Runtime(format!(
            "remote compat-kb Content-Length exceeds maximum allowed size ({content_len} > {MAX_COMPAT_KB_BYTES} bytes)"
        )));
    }

    let kb_bytes = kb_resp.bytes().map_err(|err| {
        CoreError::Runtime(format!("failed to read compat-kb payload response: {err}"))
    })?;

    verify_and_install_remote_kb_bytes(config_dir, &kb_bytes, &checksum_text, validate_toml)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("rustq-compat-kb-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn parses_standard_sha256sum_and_bare_digest() {
        let digest = sha256_bytes(b"schema_version = 1\n");
        let sha_line = format!("{digest}  compat-kb.toml\n");
        assert_eq!(parse_sha256_checksum_file(&sha_line).unwrap(), digest);
        assert_eq!(
            parse_sha256_checksum_file(&digest.to_ascii_uppercase()).unwrap(),
            digest
        );
        assert!(parse_sha256_checksum_file("not-a-valid-sha").is_err());
        assert!(parse_sha256_checksum_file("").is_err());
    }

    #[test]
    fn verify_and_install_rejects_bad_sha_oversize_and_invalid_toml_without_clobbering() {
        let dir = temp_test_dir("verify");
        let good_payload = b"schema_version = 1\nrules = []\n";
        let good_sha = format!("{}  compat-kb.toml\n", sha256_bytes(good_payload));

        // 1. Valid install succeeds atomically
        let installed =
            verify_and_install_remote_kb_bytes(&dir, good_payload, &good_sha, |_| Ok(()))
                .expect("valid payload should install");
        assert_eq!(installed, dir.join(REMOTE_COMPAT_KB_FILENAME));
        assert_eq!(std::fs::read(&installed).unwrap(), good_payload);

        // 2. Bad SHA-256 is rejected and does NOT overwrite the good file
        let bad_payload = b"schema_version = 1\n# tampered\n";
        let err = verify_and_install_remote_kb_bytes(&dir, bad_payload, &good_sha, |_| Ok(()))
            .expect_err("bad sha256 must fail");
        assert!(err.to_string().contains("SHA-256 mismatch"));
        assert_eq!(std::fs::read(&installed).unwrap(), good_payload);

        // 3. Oversize payload (> 512 KiB) is rejected
        let oversized = vec![b'a'; MAX_COMPAT_KB_BYTES + 1];
        let oversized_sha = format!("{}  compat-kb.toml\n", sha256_bytes(&oversized));
        let err = verify_and_install_remote_kb_bytes(&dir, &oversized, &oversized_sha, |_| Ok(()))
            .expect_err("oversized payload must fail");
        assert!(err.to_string().contains("exceeds maximum allowed size"));
        assert_eq!(std::fs::read(&installed).unwrap(), good_payload);

        // 4. Validation failure does NOT overwrite the good file
        let invalid_toml = b"schema_version = 99\n";
        let invalid_sha = format!("{}  compat-kb.toml\n", sha256_bytes(invalid_toml));
        let err = verify_and_install_remote_kb_bytes(&dir, invalid_toml, &invalid_sha, |_| {
            Err("unsupported schema_version 99".to_string())
        })
        .expect_err("invalid toml must fail");
        assert!(err.to_string().contains("unsupported schema_version 99"));
        assert_eq!(std::fs::read(&installed).unwrap(), good_payload);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
