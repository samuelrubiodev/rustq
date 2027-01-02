use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use rustq_core::{CoreError, CoreResult};

use crate::verify::verify_sha256_file;

const DOWNLOAD_CHUNK_BYTES: usize = 64 * 1024;

/// Progress notification emitted by the streaming HTTP downloader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadProgress {
    Starting,
    Downloading {
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    },
    Verifying,
}

/// Result of a streaming HTTP download attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadOutcome {
    Completed {
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    },
    Cancelled,
}

/// Parameters controlling a streaming HTTP download to a temporary `.part` file.
pub struct DownloadRequest<'a> {
    pub url: &'a str,
    pub part_path: &'a Path,
    pub expected_sha256: Option<&'a str>,
    pub user_agent: &'a str,
    pub cancel: Option<&'a AtomicBool>,
}

fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::SeqCst))
}

fn cleanup_part_file(part_path: &Path) {
    let _ = fs::remove_file(part_path);
}

/// Streams an HTTP resource into `req.part_path`, checking cancellation between chunks and
/// optionally verifying its SHA-256 digest before returning `Completed`.
///
/// On cancellation, I/O error, HTTP error, or checksum mismatch, `req.part_path` is removed.
pub fn download_to_part_file(
    req: &DownloadRequest<'_>,
    on_progress: &(dyn Fn(DownloadProgress) + Send + Sync),
) -> CoreResult<DownloadOutcome> {
    if is_cancelled(req.cancel) {
        cleanup_part_file(req.part_path);
        return Ok(DownloadOutcome::Cancelled);
    }

    if let Some(parent) = req.part_path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            CoreError::Runtime(format!(
                "failed to create download directory '{}': {err}",
                parent.display()
            ))
        })?;
    }

    on_progress(DownloadProgress::Starting);

    let client = reqwest::blocking::Client::builder()
        .user_agent(req.user_agent)
        .build()
        .map_err(|err| CoreError::Runtime(format!("failed to build HTTP client: {err}")))?;

    let mut response = client
        .get(req.url)
        .send()
        .and_then(|resp| resp.error_for_status())
        .map_err(|err| CoreError::Runtime(format!("download failed: {err}")))?;

    if is_cancelled(req.cancel) {
        cleanup_part_file(req.part_path);
        return Ok(DownloadOutcome::Cancelled);
    }

    let total_bytes = response.content_length();
    let mut out = File::create(req.part_path).map_err(|err| {
        CoreError::Runtime(format!(
            "failed to create temporary file '{}': {err}",
            req.part_path.display()
        ))
    })?;

    let mut downloaded_bytes: u64 = 0;
    let mut buffer = [0u8; DOWNLOAD_CHUNK_BYTES];

    loop {
        if is_cancelled(req.cancel) {
            drop(out);
            cleanup_part_file(req.part_path);
            return Ok(DownloadOutcome::Cancelled);
        }

        let read_len = match response.read(&mut buffer) {
            Ok(len) => len,
            Err(err) => {
                drop(out);
                cleanup_part_file(req.part_path);
                return Err(CoreError::Runtime(format!("network read error: {err}")));
            }
        };

        if read_len == 0 {
            break;
        }

        if let Err(err) = out.write_all(&buffer[..read_len]) {
            drop(out);
            cleanup_part_file(req.part_path);
            return Err(CoreError::Runtime(format!("disk write error: {err}")));
        }

        downloaded_bytes += read_len as u64;
        on_progress(DownloadProgress::Downloading {
            downloaded_bytes,
            total_bytes,
        });
    }

    if let Err(err) = out.flush() {
        drop(out);
        cleanup_part_file(req.part_path);
        return Err(CoreError::Runtime(format!("disk flush error: {err}")));
    }
    let _ = out.sync_all();
    drop(out);

    if is_cancelled(req.cancel) {
        cleanup_part_file(req.part_path);
        return Ok(DownloadOutcome::Cancelled);
    }

    if let Some(expected) = req.expected_sha256 {
        on_progress(DownloadProgress::Verifying);
        if let Err(err) = verify_sha256_file(req.part_path, expected) {
            cleanup_part_file(req.part_path);
            return Err(err);
        }
    }

    Ok(DownloadOutcome::Completed {
        downloaded_bytes,
        total_bytes,
    })
}

/// Atomically moves `part_path` into `destination`, using a backup/rollback step when replacing
/// an existing file on platforms where `rename` does not overwrite directly.
fn replace_file_from_part(part_path: &Path, destination: &Path) -> CoreResult<()> {
    if let Err(first_err) = fs::rename(part_path, destination) {
        if destination.exists() {
            let parent = destination.parent().unwrap_or_else(|| Path::new("."));
            let name = destination
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("download");
            let backup_path = parent.join(format!("{name}.bak.{}", std::process::id()));

            fs::rename(destination, &backup_path).map_err(|backup_err| {
                cleanup_part_file(part_path);
                CoreError::Runtime(format!(
                    "failed to replace '{}': {first_err}; backup failed: {backup_err}",
                    destination.display()
                ))
            })?;

            match fs::rename(part_path, destination) {
                Ok(()) => {
                    let _ = fs::remove_file(&backup_path);
                    return Ok(());
                }
                Err(second_err) => {
                    let _ = fs::rename(&backup_path, destination);
                    cleanup_part_file(part_path);
                    return Err(CoreError::Runtime(format!(
                        "failed to finalize download '{}': {second_err}",
                        destination.display()
                    )));
                }
            }
        }

        cleanup_part_file(part_path);
        return Err(CoreError::Runtime(format!(
            "failed to move completed download to '{}': {first_err}",
            destination.display()
        )));
    }
    Ok(())
}

/// Downloads an HTTP resource to `req.part_path`, verifies its SHA-256 digest when provided,
/// and atomically moves it into `destination`.
pub fn download_file_verified(
    req: &DownloadRequest<'_>,
    destination: &Path,
    on_progress: &(dyn Fn(DownloadProgress) + Send + Sync),
) -> CoreResult<DownloadOutcome> {
    let outcome = download_to_part_file(req, on_progress)?;
    if matches!(outcome, DownloadOutcome::Completed { .. }) {
        replace_file_from_part(req.part_path, destination)?;
    }
    Ok(outcome)
}
