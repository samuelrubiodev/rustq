use std::time::Duration;

use rustq_core::{Architecture, CoreError, CoreResult};

use crate::iso_catalog::IsoCatalogSeedEntry;
use crate::verify::is_valid_sha256_hex;

const RESOLVER_TIMEOUT_SECS: u64 = 20;
const RESOLVER_USER_AGENT: &str = "RustQ-ISO-Resolver/1.0";
const UBUNTU_RELEASES_BASE: &str = "https://releases.ubuntu.com";
const MAX_METADATA_BYTES: usize = 4 * 1024 * 1024;

/// Live metadata extracted from an official distribution release endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedIsoRelease {
    pub version: Option<String>,
    pub download_url: String,
    pub sha256: Option<String>,
    pub expected_size_bytes: Option<u64>,
}

/// Compares dotted numeric version tuples (e.g. `24.04.2` vs `24.04.10`).
fn parse_numeric_version(raw: &str) -> Option<Vec<u32>> {
    let trimmed = raw.trim().trim_start_matches('v');
    if trimmed.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    for seg in trimmed.split('.') {
        if seg.is_empty() || !seg.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        parts.push(seg.parse::<u32>().ok()?);
    }
    Some(parts)
}

fn compare_version_vecs(a: &[u32], b: &[u32]) -> std::cmp::Ordering {
    let max_len = a.len().max(b.len());
    for idx in 0..max_len {
        let av = a.get(idx).copied().unwrap_or(0);
        let bv = b.get(idx).copied().unwrap_or(0);
        match av.cmp(&bv) {
            std::cmp::Ordering::Equal => continue,
            ord => return ord,
        }
    }
    std::cmp::Ordering::Equal
}

fn join_url(base_url: &str, filename: &str) -> String {
    let base = base_url.trim_end_matches('/');
    let file = filename.trim_start_matches('/');
    format!("{base}/{file}")
}

fn parent_dir_url(url: &str) -> String {
    let trimmed = url.trim_end_matches('/');
    match trimmed.rsplit_once('/') {
        Some((parent, _)) => format!("{parent}/"),
        None => trimmed.to_string(),
    }
}

/// Parses a single checksum line in GNU (`<hex>  <name>` / `<hex> *<name>`) or BSD
/// (`SHA256 (<name>) = <hex>`) format.
pub fn parse_checksum_line(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }

    if let Some(rest) = trimmed.strip_prefix("SHA256 (") {
        let (filename, after) = rest.split_once(')')?;
        let digest = after.trim().strip_prefix('=')?.trim();
        if is_valid_sha256_hex(digest) && !filename.trim().is_empty() {
            return Some((filename.trim().to_string(), digest.to_ascii_lowercase()));
        }
        return None;
    }

    let mut parts = trimmed.splitn(2, |c: char| c.is_ascii_whitespace());
    let digest = parts.next()?.trim();
    let filename = parts.next()?.trim().trim_start_matches('*');
    if is_valid_sha256_hex(digest) && !filename.is_empty() {
        return Some((filename.to_string(), digest.to_ascii_lowercase()));
    }
    None
}

/// Extracts href targets from simple HTML directory index listings.
fn extract_html_hrefs(html: &str) -> Vec<&str> {
    let mut hrefs = Vec::new();
    let mut cursor = html;
    let lower_bytes = html.as_bytes();
    let mut offset = 0usize;

    while let Some(pos) = find_ascii_case_insensitive(&lower_bytes[offset..], b"href=") {
        let start = offset + pos + 5;
        if start >= lower_bytes.len() {
            break;
        }
        let quote = lower_bytes[start];
        let (val_start, val_end) = if quote == b'"' || quote == b'\'' {
            let rest = &html[start + 1..];
            let Some(end) = rest.find(quote as char) else {
                break;
            };
            (start + 1, start + 1 + end)
        } else {
            let rest = &html[start..];
            let end = rest
                .find(|c: char| c.is_ascii_whitespace() || c == '>')
                .unwrap_or(rest.len());
            (start, start + end)
        };
        if val_end > val_start {
            hrefs.push(&cursor[val_start..val_end]);
        }
        offset = val_end;
        cursor = html;
    }
    hrefs
}

fn find_ascii_case_insensitive(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle))
}

/// Selects the latest actively supported LTS codename and version from Ubuntu `meta-release-lts`.
pub fn parse_ubuntu_meta_release_lts(raw: &str) -> CoreResult<(String, String)> {
    let normalized = raw.replace("\r\n", "\n");
    let mut best: Option<(Vec<u32>, String, String)> = None;

    for block in normalized.split("\n\n") {
        let mut dist: Option<&str> = None;
        let mut version: Option<&str> = None;
        let mut supported = false;

        for line in block.lines() {
            let line = line.trim();
            if let Some(val) = line.strip_prefix("Dist:") {
                dist = Some(val.trim());
            } else if let Some(val) = line.strip_prefix("Version:") {
                version = Some(val.trim());
            } else if let Some(val) = line.strip_prefix("Supported:") {
                supported = val.trim() == "1";
            }
        }

        if !supported {
            continue;
        }
        let (Some(codename), Some(ver_raw)) = (dist, version) else {
            continue;
        };
        let ver_token = ver_raw.split_whitespace().next().unwrap_or(ver_raw);
        let Some(ver_vec) = parse_numeric_version(ver_token) else {
            continue;
        };

        let is_newer = best
            .as_ref()
            .is_none_or(|(best_vec, _, _)| compare_version_vecs(&ver_vec, best_vec).is_gt());
        if is_newer {
            best = Some((ver_vec, codename.to_string(), ver_token.to_string()));
        }
    }

    best.map(|(_, codename, version)| (codename, version))
        .ok_or_else(|| {
            CoreError::Runtime("no supported LTS release found in Ubuntu meta-release-lts".into())
        })
}

/// Parses an Ubuntu release `SHA256SUMS` file to locate the latest desktop ISO and digest.
pub fn parse_ubuntu_sha256sums(
    sums: &str,
    base_dir_url: &str,
    pattern_hint: Option<&str>,
) -> CoreResult<ResolvedIsoRelease> {
    let needle = pattern_hint.unwrap_or("desktop-amd64.iso");
    for line in sums.lines() {
        let Some((filename, sha256)) = parse_checksum_line(line) else {
            continue;
        };
        if filename.starts_with("ubuntu-") && filename.ends_with(needle) {
            let version = filename
                .strip_prefix("ubuntu-")
                .and_then(|rest| rest.split('-').next())
                .filter(|v| parse_numeric_version(v).is_some())
                .map(str::to_string);
            return Ok(ResolvedIsoRelease {
                version,
                download_url: join_url(base_dir_url, &filename),
                sha256: Some(sha256),
                expected_size_bytes: None,
            });
        }
    }
    Err(CoreError::Runtime(format!(
        "no Ubuntu ISO matching '{needle}' found in SHA256SUMS"
    )))
}

/// Parses Debian `current/amd64/iso-cd/SHA256SUMS` to locate the latest netinst ISO and digest.
pub fn parse_debian_current_sha256sums(
    sums: &str,
    base_dir_url: &str,
    pattern_hint: Option<&str>,
) -> CoreResult<ResolvedIsoRelease> {
    let needle = pattern_hint.unwrap_or("amd64-netinst.iso");
    for line in sums.lines() {
        let Some((filename, sha256)) = parse_checksum_line(line) else {
            continue;
        };
        if filename.starts_with("debian-") && filename.ends_with(needle) {
            let version = filename
                .strip_prefix("debian-")
                .and_then(|rest| rest.split('-').next())
                .filter(|v| parse_numeric_version(v).is_some())
                .map(str::to_string);
            return Ok(ResolvedIsoRelease {
                version,
                download_url: join_url(base_dir_url, &filename),
                sha256: Some(sha256),
                expected_size_bytes: None,
            });
        }
    }
    Err(CoreError::Runtime(format!(
        "no Debian ISO matching '{needle}' found in SHA256SUMS"
    )))
}

/// Extracts string value for a JSON key inside a flat JSON object slice.
fn json_object_string_field(obj: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let mut rest = obj;
    while let Some(idx) = rest.find(&needle) {
        let after_key = rest[idx + needle.len()..].trim_start();
        let Some(after_colon) = after_key.strip_prefix(':') else {
            rest = &rest[idx + needle.len()..];
            continue;
        };
        let val = after_colon.trim_start();
        if let Some(quoted) = val.strip_prefix('"') {
            return parse_json_string_literal(quoted);
        }
        return None;
    }
    None
}

fn parse_json_string_literal(input: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = input.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                other => out.push(other),
            },
            other => out.push(other),
        }
    }
    None
}

fn json_object_u64_field(obj: &str, key: &str) -> Option<u64> {
    let needle = format!("\"{key}\"");
    let mut rest = obj;
    while let Some(idx) = rest.find(&needle) {
        let after_key = rest[idx + needle.len()..].trim_start();
        let Some(after_colon) = after_key.strip_prefix(':') else {
            rest = &rest[idx + needle.len()..];
            continue;
        };
        let val = after_colon.trim_start();
        let token = if let Some(quoted) = val.strip_prefix('"') {
            parse_json_string_literal(quoted)?
        } else {
            let end = val.find(|c: char| !c.is_ascii_digit()).unwrap_or(val.len());
            val[..end].to_string()
        };
        return token.parse::<u64>().ok();
    }
    None
}

/// Splits a top-level JSON array of flat objects into individual `{...}` slices, respecting strings.
fn iter_json_objects(raw: &str) -> Vec<&str> {
    let mut objects = Vec::new();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut obj_start: Option<usize> = None;

    for (idx, ch) in raw.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' => {
                if depth == 0 {
                    obj_start = Some(idx);
                }
                depth += 1;
            }
            '}' if depth > 0 => {
                depth -= 1;
                if depth == 0
                    && let Some(start) = obj_start.take()
                {
                    objects.push(&raw[start..=idx]);
                }
            }
            _ => {}
        }
    }
    objects
}

/// Parses Fedora's official `releases.json` to select the latest stable ISO matching the target
/// architecture and variant (defaults to `Workstation`).
pub fn parse_fedora_releases_json(
    raw: &str,
    arch: Architecture,
    variant_hint: Option<&str>,
) -> CoreResult<ResolvedIsoRelease> {
    let target_variant = variant_hint.unwrap_or("Workstation");
    let target_arch = arch.label();

    let mut best: Option<(Vec<u32>, ResolvedIsoRelease)> = None;

    for obj in iter_json_objects(raw) {
        let Some(variant) = json_object_string_field(obj, "variant") else {
            continue;
        };
        if !variant.eq_ignore_ascii_case(target_variant) {
            continue;
        }
        let Some(entry_arch) = json_object_string_field(obj, "arch")
            .or_else(|| json_object_string_field(obj, "architecture"))
        else {
            continue;
        };
        if !entry_arch.eq_ignore_ascii_case(target_arch) {
            continue;
        }
        let Some(version) = json_object_string_field(obj, "version") else {
            continue;
        };
        // Only accept pure numeric stable releases (skips Beta/RC/Rawhide).
        let Some(ver_vec) = parse_numeric_version(&version) else {
            continue;
        };
        let Some(link) =
            json_object_string_field(obj, "link").or_else(|| json_object_string_field(obj, "url"))
        else {
            continue;
        };
        if !link.starts_with("https://") || !link.ends_with(".iso") {
            continue;
        }
        let sha256 = json_object_string_field(obj, "sha256")
            .or_else(|| json_object_string_field(obj, "hash"))
            .filter(|digest| is_valid_sha256_hex(digest))
            .map(|digest| digest.to_ascii_lowercase());
        let expected_size_bytes = json_object_u64_field(obj, "size");

        let is_newer = best
            .as_ref()
            .is_none_or(|(best_vec, _)| compare_version_vecs(&ver_vec, best_vec).is_gt());
        if is_newer {
            best = Some((
                ver_vec,
                ResolvedIsoRelease {
                    version: Some(version),
                    download_url: link,
                    sha256,
                    expected_size_bytes,
                },
            ));
        }
    }

    best.map(|(_, resolved)| resolved).ok_or_else(|| {
        CoreError::Runtime(format!(
            "no stable Fedora '{target_variant}' ({target_arch}) ISO found in releases.json"
        ))
    })
}

/// Parses Arch Linux `iso/latest/sha256sums.txt`, preferring the versioned snapshot filename
/// (e.g. `archlinux-2026.12.01-x86_64.iso`) and falling back to `archlinux-x86_64.iso`.
pub fn parse_arch_latest_sha256sums(
    sums: &str,
    base_dir_url: &str,
) -> CoreResult<ResolvedIsoRelease> {
    let mut fallback: Option<ResolvedIsoRelease> = None;

    for line in sums.lines() {
        let Some((filename, sha256)) = parse_checksum_line(line) else {
            continue;
        };
        if !filename.starts_with("archlinux-") || !filename.ends_with("-x86_64.iso") {
            continue;
        }
        let middle = filename
            .strip_prefix("archlinux-")
            .and_then(|rest| rest.strip_suffix("-x86_64.iso"))
            .unwrap_or_default();
        if !middle.is_empty() && parse_numeric_version(middle).is_some() {
            return Ok(ResolvedIsoRelease {
                version: Some(middle.to_string()),
                download_url: join_url(base_dir_url, &filename),
                sha256: Some(sha256),
                expected_size_bytes: None,
            });
        }
        fallback = Some(ResolvedIsoRelease {
            version: None,
            download_url: join_url(base_dir_url, &filename),
            sha256: Some(sha256),
            expected_size_bytes: None,
        });
    }

    fallback.ok_or_else(|| {
        CoreError::Runtime("no Arch Linux x86_64 ISO found in sha256sums.txt".into())
    })
}

/// Parses Alpine Linux `latest-releases.yaml` for the requested flavor (e.g. `alpine-virt`).
pub fn parse_alpine_latest_yaml(
    yaml: &str,
    base_dir_url: &str,
    flavor_hint: Option<&str>,
) -> CoreResult<ResolvedIsoRelease> {
    let target_flavor = flavor_hint.unwrap_or("alpine-virt");

    for block in yaml.split("\n- ") {
        let cleaned = block.strip_prefix("- ").unwrap_or(block);
        let mut flavor: Option<String> = None;
        let mut version: Option<String> = None;
        let mut iso: Option<String> = None;
        let mut sha256: Option<String> = None;
        let mut size: Option<u64> = None;

        for line in cleaned.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some((key, raw_val)) = trimmed.split_once(':') else {
                continue;
            };
            let val = raw_val
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .to_string();
            match key.trim() {
                "flavor" => flavor = Some(val),
                "version" => version = Some(val),
                "iso" => iso = Some(val),
                "sha256" => {
                    if is_valid_sha256_hex(&val) {
                        sha256 = Some(val.to_ascii_lowercase());
                    }
                }
                "size" => size = val.parse::<u64>().ok(),
                _ => {}
            }
        }

        if flavor.as_deref() == Some(target_flavor)
            && let Some(iso_file) = iso
            && iso_file.ends_with(".iso")
        {
            return Ok(ResolvedIsoRelease {
                version,
                download_url: join_url(base_dir_url, &iso_file),
                sha256,
                expected_size_bytes: size,
            });
        }
    }

    Err(CoreError::Runtime(format!(
        "Alpine Linux flavor '{target_flavor}' not found in latest-releases.yaml"
    )))
}

/// Selects the highest numeric stable version folder from a Linux Mint `stable/` HTML index.
pub fn parse_linux_mint_version_listing(html: &str) -> CoreResult<String> {
    let mut best: Option<(Vec<u32>, String)> = None;
    for href in extract_html_hrefs(html) {
        let trimmed = href.trim_matches('/');
        if trimmed.contains('/') {
            continue;
        }
        let Some(ver_vec) = parse_numeric_version(trimmed) else {
            continue;
        };
        let is_newer = best
            .as_ref()
            .is_none_or(|(best_vec, _)| compare_version_vecs(&ver_vec, best_vec).is_gt());
        if is_newer {
            best = Some((ver_vec, trimmed.to_string()));
        }
    }
    best.map(|(_, ver)| ver).ok_or_else(|| {
        CoreError::Runtime("no stable version directory found in Linux Mint listing".into())
    })
}

/// Parses a Linux Mint `sha256sum.txt` file for the requested edition (defaults to `cinnamon-64bit.iso`).
pub fn parse_linux_mint_sha256sum(
    sums: &str,
    version: &str,
    version_dir_url: &str,
    pattern_hint: Option<&str>,
) -> CoreResult<ResolvedIsoRelease> {
    let needle = pattern_hint.unwrap_or("cinnamon-64bit.iso");
    for line in sums.lines() {
        let Some((filename, sha256)) = parse_checksum_line(line) else {
            continue;
        };
        if filename.starts_with("linuxmint-") && filename.ends_with(needle) {
            return Ok(ResolvedIsoRelease {
                version: Some(version.to_string()),
                download_url: join_url(version_dir_url, &filename),
                sha256: Some(sha256),
                expected_size_bytes: None,
            });
        }
    }
    Err(CoreError::Runtime(format!(
        "no Linux Mint ISO matching '{needle}' found in sha256sum.txt"
    )))
}

/// Selects the highest numeric release folder from FreeBSD's `ISO-IMAGES/` HTML listing.
pub fn parse_freebsd_release_listing(html: &str) -> CoreResult<String> {
    let mut best: Option<(Vec<u32>, String)> = None;
    for href in extract_html_hrefs(html) {
        let trimmed = href.trim_matches('/');
        if trimmed.contains('/') {
            continue;
        }
        let Some(ver_vec) = parse_numeric_version(trimmed) else {
            continue;
        };
        let is_newer = best
            .as_ref()
            .is_none_or(|(best_vec, _)| compare_version_vecs(&ver_vec, best_vec).is_gt());
        if is_newer {
            best = Some((ver_vec, trimmed.to_string()));
        }
    }
    best.map(|(_, ver)| ver).ok_or_else(|| {
        CoreError::Runtime("no stable release directory found in FreeBSD ISO-IMAGES listing".into())
    })
}

/// Parses FreeBSD `CHECKSUM.SHA256-FreeBSD-<ver>-RELEASE-amd64` (BSD or GNU format) for `disc1.iso`.
pub fn parse_freebsd_checksum(
    sums: &str,
    version_dir_url: &str,
    pattern_hint: Option<&str>,
) -> CoreResult<ResolvedIsoRelease> {
    let needle = pattern_hint.unwrap_or("disc1.iso");
    for line in sums.lines() {
        let Some((filename, sha256)) = parse_checksum_line(line) else {
            continue;
        };
        if filename.starts_with("FreeBSD-")
            && filename.contains("-RELEASE-")
            && filename.ends_with(needle)
        {
            let version = filename
                .strip_prefix("FreeBSD-")
                .and_then(|rest| rest.split("-amd64").next())
                .map(str::to_string);
            return Ok(ResolvedIsoRelease {
                version,
                download_url: join_url(version_dir_url, &filename),
                sha256: Some(sha256),
                expected_size_bytes: None,
            });
        }
    }
    Err(CoreError::Runtime(format!(
        "no FreeBSD RELEASE ISO matching '{needle}' found in CHECKSUM.SHA256"
    )))
}

fn build_http_client() -> CoreResult<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .user_agent(RESOLVER_USER_AGENT)
        .timeout(Duration::from_secs(RESOLVER_TIMEOUT_SECS))
        .build()
        .map_err(|err| CoreError::Runtime(format!("failed to build HTTP client: {err}")))
}

fn fetch_text_bounded(client: &reqwest::blocking::Client, url: &str) -> CoreResult<String> {
    let resp = client
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|err| CoreError::Runtime(format!("failed to fetch '{url}': {err}")))?;
    let bytes = crate::compat_kb::read_bounded(resp, MAX_METADATA_BYTES, url)?;
    String::from_utf8(bytes)
        .map_err(|err| CoreError::Runtime(format!("response from '{url}' is not UTF-8: {err}")))
}

/// Fetches the optional remote ISO catalog seed TOML.
pub fn fetch_remote_catalog_toml(url: &str) -> CoreResult<String> {
    let client = build_http_client()?;
    fetch_text_bounded(&client, url)
}

/// Resolves the latest official stable release and SHA-256 checksum for a declarative seed entry.
pub fn resolve_seed_entry_live(entry: &IsoCatalogSeedEntry) -> CoreResult<ResolvedIsoRelease> {
    let resolver = entry
        .resolver
        .as_deref()
        .ok_or_else(|| CoreError::Runtime(format!("entry '{}' has no resolver", entry.id)))?;
    let source_url = entry
        .source_url
        .as_deref()
        .ok_or_else(|| CoreError::Runtime(format!("entry '{}' has no source_url", entry.id)))?;

    let client = build_http_client()?;
    let resolved = match resolver {
        "ubuntu_lts_meta" => {
            let meta = fetch_text_bounded(&client, source_url)?;
            let (codename, meta_version) = parse_ubuntu_meta_release_lts(&meta)?;
            let dir_url = format!("{UBUNTU_RELEASES_BASE}/{codename}/");
            let sums_url = join_url(&dir_url, "SHA256SUMS");
            let sums = fetch_text_bounded(&client, &sums_url)?;
            let mut release =
                parse_ubuntu_sha256sums(&sums, &dir_url, entry.pattern_hint.as_deref())?;
            if release.version.is_none() {
                release.version = Some(meta_version);
            }
            release
        }
        "debian_current_sha256sums" => {
            let sums = fetch_text_bounded(&client, source_url)?;
            let dir_url = parent_dir_url(source_url);
            parse_debian_current_sha256sums(&sums, &dir_url, entry.pattern_hint.as_deref())?
        }
        "fedora_releases_json" => {
            let json = fetch_text_bounded(&client, source_url)?;
            parse_fedora_releases_json(&json, entry.architecture, entry.pattern_hint.as_deref())?
        }
        "arch_latest_sha256sums" => {
            let sums = fetch_text_bounded(&client, source_url)?;
            let dir_url = parent_dir_url(source_url);
            parse_arch_latest_sha256sums(&sums, &dir_url)?
        }
        "alpine_latest_yaml" => {
            let yaml = fetch_text_bounded(&client, source_url)?;
            let dir_url = parent_dir_url(source_url);
            parse_alpine_latest_yaml(&yaml, &dir_url, entry.pattern_hint.as_deref())?
        }
        "linux_mint_latest" => {
            let listing = fetch_text_bounded(&client, source_url)?;
            let version = parse_linux_mint_version_listing(&listing)?;
            let version_dir_url = format!("{}/", join_url(source_url, &version));
            let sums_url = join_url(&version_dir_url, "sha256sum.txt");
            let sums = fetch_text_bounded(&client, &sums_url)?;
            parse_linux_mint_sha256sum(
                &sums,
                &version,
                &version_dir_url,
                entry.pattern_hint.as_deref(),
            )?
        }
        "freebsd_latest_checksum" => {
            let listing = fetch_text_bounded(&client, source_url)?;
            let version = parse_freebsd_release_listing(&listing)?;
            let version_dir_url = format!("{}/", join_url(source_url, &version));
            let checksum_url = join_url(
                &version_dir_url,
                &format!("CHECKSUM.SHA256-FreeBSD-{version}-RELEASE-amd64"),
            );
            let sums = fetch_text_bounded(&client, &checksum_url)?;
            parse_freebsd_checksum(&sums, &version_dir_url, entry.pattern_hint.as_deref())?
        }
        other => {
            return Err(CoreError::Runtime(format!(
                "unknown ISO catalog resolver '{other}' for entry '{}'",
                entry.id
            )));
        }
    };

    if !resolved.download_url.starts_with("https://") {
        return Err(CoreError::Runtime(format!(
            "resolved download URL for '{}' must use https://",
            entry.id
        )));
    }
    if let Some(ref sha) = resolved.sha256
        && !is_valid_sha256_hex(sha)
    {
        return Err(CoreError::Runtime(format!(
            "resolved SHA-256 digest for '{}' is invalid",
            entry.id
        )));
    }

    Ok(resolved)
}
