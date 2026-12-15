use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use rustq_core::{CoreError, CoreResult};
use sha2::{Digest, Sha256};

/// Computes the lowercase hexadecimal SHA-256 digest of a byte slice.
pub fn sha256_bytes(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

/// Computes the lowercase hexadecimal SHA-256 digest of a file on disk using streaming I/O.
pub fn sha256_file(path: &Path) -> CoreResult<String> {
    let file = File::open(path).map_err(|err| {
        CoreError::Runtime(format!(
            "failed to open '{}' for SHA-256 verification: {err}",
            path.display()
        ))
    })?;

    let mut reader = BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];

    loop {
        let bytes_read = reader.read(&mut buffer).map_err(|err| {
            CoreError::Runtime(format!(
                "failed to read '{}' during SHA-256 verification: {err}",
                path.display()
            ))
        })?;
        if bytes_read == 0 {
            break;
        }
        hasher.update(&buffer[..bytes_read]);
    }

    Ok(hex::encode(hasher.finalize()))
}

/// Validates that a SHA-256 string is a well-formed 64-character hexadecimal digest.
pub fn is_valid_sha256_hex(digest: &str) -> bool {
    digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Verifies that a file matches an expected SHA-256 digest (case-insensitive).
pub fn verify_sha256_file(path: &Path, expected_hex: &str) -> CoreResult<()> {
    if !is_valid_sha256_hex(expected_hex) {
        return Err(CoreError::Runtime(
            "manifest does not contain a valid 64-character SHA-256 digest".into(),
        ));
    }

    let actual = sha256_file(path)?;
    if !actual.eq_ignore_ascii_case(expected_hex) {
        return Err(CoreError::Runtime(format!(
            "SHA-256 integrity check failed: expected {expected_hex}, got {actual}"
        )));
    }

    Ok(())
}
