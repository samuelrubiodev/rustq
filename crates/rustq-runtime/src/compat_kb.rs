use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rustq_core::{CoreError, CoreResult};

use crate::verify::{is_valid_sha256_hex, sha256_bytes};

pub const REMOTE_COMPAT_KB_URL: &str =
    "https://github.com/samuelrubiodev/rustq/releases/download/compat-kb/compat-kb.toml";
pub const REMOTE_COMPAT_KB_SHA256_URL: &str =
    "https://github.com/samuelrubiodev/rustq/releases/download/compat-kb/compat-kb.toml.sha256";
pub const REMOTE_COMPAT_KB_FILENAME: &str = "compat-kb-remote.toml";
pub const MAX_COMPAT_KB_BYTES: usize = 512 * 1024;
const MAX_CHECKSUM_BYTES: usize = 4 * 1024;
const REMOTE_KB_TIMEOUT_SECS: u64 = 15;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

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
    safe_replace_file(&target_path, kb_bytes).map_err(|err| {
        CoreError::Runtime(format!(
            "failed to install compat-kb '{}': {err}",
            target_path.display()
        ))
    })?;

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
    let checksum_bytes = read_bounded(checksum_resp, MAX_CHECKSUM_BYTES, "compat-kb checksum")?;
    let checksum_text = String::from_utf8(checksum_bytes).map_err(|err| {
        CoreError::Runtime(format!(
            "compat-kb checksum response is not valid UTF-8: {err}"
        ))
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

    let kb_bytes = read_bounded(kb_resp, MAX_COMPAT_KB_BYTES, "remote compat-kb payload")?;

    verify_and_install_remote_kb_bytes(config_dir, &kb_bytes, &checksum_text, validate_toml)
}

/// Reads at most `max_bytes` from `reader`, aborting immediately if the stream yields more bytes
/// (protects against oversized responses lacking a `Content-Length` header).
pub fn read_bounded<R: Read>(reader: R, max_bytes: usize, label: &str) -> CoreResult<Vec<u8>> {
    let mut buf = Vec::new();
    reader
        .take((max_bytes + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|err| CoreError::Runtime(format!("failed to read {label}: {err}")))?;
    if buf.len() > max_bytes {
        return Err(CoreError::Runtime(format!(
            "{label} exceeds maximum allowed size (> {max_bytes} bytes)"
        )));
    }
    Ok(buf)
}

fn unique_temp_suffix() -> String {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}.{seq}.{nanos}", std::process::id())
}

/// Safely replaces `target_path` with `payload` using a unique temporary file, best-effort
/// `sync_all()`, and backup/rollback so an existing valid file is never lost if replacement fails.
pub(crate) fn safe_replace_file(target_path: &Path, payload: &[u8]) -> std::io::Result<()> {
    let parent = target_path.parent().unwrap_or_else(|| Path::new("."));
    let base_name = target_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(REMOTE_COMPAT_KB_FILENAME);
    let suffix = unique_temp_suffix();
    let tmp_path = parent.join(format!("{base_name}.tmp.{suffix}"));

    {
        let mut file = std::fs::File::create(&tmp_path)?;
        file.write_all(payload)?;
        let _ = file.sync_all();
    }

    if let Err(first_err) = std::fs::rename(&tmp_path, target_path) {
        if target_path.exists() {
            let backup_path = parent.join(format!("{base_name}.bak.{suffix}"));
            if let Err(backup_err) = std::fs::rename(target_path, &backup_path) {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(std::io::Error::new(
                    backup_err.kind(),
                    format!("replace failed ({first_err}); backup move failed ({backup_err})"),
                ));
            }
            match std::fs::rename(&tmp_path, target_path) {
                Ok(()) => {
                    let _ = std::fs::remove_file(&backup_path);
                    return Ok(());
                }
                Err(second_err) => {
                    let _ = std::fs::rename(&backup_path, target_path);
                    let _ = std::fs::remove_file(&tmp_path);
                    return Err(second_err);
                }
            }
        }
        let _ = std::fs::remove_file(&tmp_path);
        return Err(first_err);
    }

    Ok(())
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

    #[test]
    fn read_bounded_aborts_immediately_on_oversized_stream_without_content_length() {
        use std::io::Cursor;

        let oversized = vec![b'x'; MAX_COMPAT_KB_BYTES + 128 * 1024];
        let mut cursor = Cursor::new(oversized);
        let err = read_bounded(&mut cursor, MAX_COMPAT_KB_BYTES, "remote compat-kb payload")
            .expect_err("oversized stream must fail immediately");
        assert!(err.to_string().contains("exceeds maximum allowed size"));
        assert_eq!(cursor.position() as usize, MAX_COMPAT_KB_BYTES + 1);
    }

    #[test]
    fn safe_replace_preserves_existing_file_and_leaves_no_temp_debris() {
        let dir = temp_test_dir("safe_replace");
        let target = dir.join(REMOTE_COMPAT_KB_FILENAME);
        let v1 = b"schema_version = 1
rules = []
";
        let v2 = b"schema_version = 1
min_rustq_version = \"0.1.0\"
rules = []
";

        safe_replace_file(&target, v1).expect("initial write");
        assert_eq!(std::fs::read(&target).unwrap(), v1);

        safe_replace_file(&target, v2).expect("safe replace overwrite");
        assert_eq!(std::fs::read(&target).unwrap(), v2);

        let entries: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(entries, vec![REMOTE_COMPAT_KB_FILENAME.to_string()]);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
