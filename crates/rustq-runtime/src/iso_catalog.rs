use std::collections::HashSet;

use rustq_core::{Architecture, CoreError, CoreResult, IsoCatalogEntry};
use serde::{Deserialize, Serialize};

use crate::verify::is_valid_sha256_hex;

/// Official rolling release URL for updating the declarative ISO catalog seed remotely.
pub const REMOTE_ISO_CATALOG_URL: &str =
    "https://github.com/samuelrubiodev/rustq/releases/download/iso-catalog/iso-catalog.toml";

/// Local cache file storing resolved ISO catalog entries inside `config_dir`.
pub const ISO_CATALOG_CACHE_FILENAME: &str = "iso-catalog-cache.toml";

/// Embedded seed catalog of official OS ISO images.
pub const DEFAULT_ISO_CATALOG_TOML: &str = include_str!("../data/iso-catalog.toml");

pub const ISO_CATALOG_SCHEMA_VERSION: u32 = 1;

fn default_schema_version() -> u32 {
    ISO_CATALOG_SCHEMA_VERSION
}

/// Declarative seed entry specifying how to resolve the latest official release dynamically.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IsoCatalogSeedEntry {
    pub id: String,
    pub name: String,
    pub os_family: String,
    pub architecture: Architecture,
    pub summary: String,
    pub official_page_url: String,
    #[serde(default)]
    pub direct_download: bool,
    /// Dynamic resolver identifier (required when `direct_download == true`).
    #[serde(default)]
    pub resolver: Option<String>,
    /// Official HTTPS endpoint consumed by the resolver.
    #[serde(default)]
    pub source_url: Option<String>,
    /// Optional flavor or filename filter hint for the resolver.
    #[serde(default)]
    pub pattern_hint: Option<String>,
    /// Disallowed in seed catalogs so direct entries never freeze stale versions.
    #[serde(default)]
    pub version: Option<String>,
    /// Disallowed in seed catalogs so direct entries resolve URLs live.
    #[serde(default)]
    pub download_url: Option<String>,
    /// Disallowed in seed catalogs so direct entries resolve checksums live.
    #[serde(default)]
    pub sha256: Option<String>,
}

impl IsoCatalogSeedEntry {
    /// Converts a seed entry into an unresolved domain entry suitable for UI display before sync.
    pub fn to_unresolved_entry(&self) -> IsoCatalogEntry {
        IsoCatalogEntry {
            id: self.id.clone(),
            name: self.name.clone(),
            version: None,
            os_family: self.os_family.clone(),
            architecture: self.architecture,
            summary: self.summary.clone(),
            download_url: None,
            sha256: None,
            expected_size_bytes: None,
            official_page_url: self.official_page_url.clone(),
            direct_download: self.direct_download,
            resolved_live: false,
        }
    }
}

/// Parsed seed catalog of dynamically resolvable and informational OS ISO images.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IsoCatalog {
    pub schema_version: u32,
    pub entries: Vec<IsoCatalogSeedEntry>,
}

impl IsoCatalog {
    pub fn from_toml(raw: &str) -> CoreResult<Self> {
        let catalog: Self = toml::from_str(raw)
            .map_err(|err| CoreError::Runtime(format!("invalid ISO catalog: {err}")))?;
        catalog.validate()?;
        Ok(catalog)
    }

    pub fn bundled() -> CoreResult<Self> {
        Self::from_toml(DEFAULT_ISO_CATALOG_TOML)
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != ISO_CATALOG_SCHEMA_VERSION {
            return Err(CoreError::Runtime(format!(
                "unsupported ISO catalog schema version: {}",
                self.schema_version
            )));
        }

        let mut seen_ids = HashSet::new();
        for entry in &self.entries {
            let id = entry.id.trim();
            if id.is_empty() {
                return Err(CoreError::Runtime(
                    "ISO catalog entry id cannot be empty".into(),
                ));
            }
            if !seen_ids.insert(id.to_string()) {
                return Err(CoreError::Runtime(format!(
                    "duplicate ISO catalog entry id: '{id}'"
                )));
            }
            if !entry.official_page_url.starts_with("https://") {
                return Err(CoreError::Runtime(format!(
                    "ISO catalog entry '{id}' official_page_url must use https://"
                )));
            }
            if entry.version.is_some() {
                return Err(CoreError::Runtime(format!(
                    "ISO catalog seed entry '{id}' must not freeze a static version"
                )));
            }
            if entry.download_url.is_some() {
                return Err(CoreError::Runtime(format!(
                    "ISO catalog seed entry '{id}' must not freeze a static download_url"
                )));
            }
            if let Some(sha) = entry.sha256.as_deref() {
                if !is_valid_sha256_hex(sha) {
                    return Err(CoreError::Runtime(format!(
                        "ISO catalog entry '{id}' has an invalid SHA-256 digest"
                    )));
                }
                return Err(CoreError::Runtime(format!(
                    "ISO catalog seed entry '{id}' must not freeze a static sha256"
                )));
            }
            if entry.direct_download {
                let resolver = entry.resolver.as_deref().unwrap_or("").trim();
                if resolver.is_empty() {
                    return Err(CoreError::Runtime(format!(
                        "ISO catalog entry '{id}' has direct_download = true but no resolver"
                    )));
                }
                let Some(source_url) = entry.source_url.as_deref() else {
                    return Err(CoreError::Runtime(format!(
                        "ISO catalog entry '{id}' has direct_download = true but no source_url"
                    )));
                };
                if !source_url.starts_with("https://") {
                    return Err(CoreError::Runtime(format!(
                        "ISO catalog entry '{id}' source_url must use https://"
                    )));
                }
            } else if entry.resolver.is_some() || entry.source_url.is_some() {
                return Err(CoreError::Runtime(format!(
                    "ISO catalog entry '{id}' has direct_download = false and must omit resolver/source_url"
                )));
            }
        }

        Ok(())
    }

    pub fn find(&self, catalog_id: &str) -> Option<&IsoCatalogSeedEntry> {
        self.entries.iter().find(|entry| entry.id == catalog_id)
    }

    pub fn to_unresolved_entries(&self) -> Vec<IsoCatalogEntry> {
        self.entries
            .iter()
            .map(IsoCatalogSeedEntry::to_unresolved_entry)
            .collect()
    }
}

/// Persisted cache of resolved official ISO catalog entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IsoCatalogCache {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub entries: Vec<IsoCatalogEntry>,
}

impl Default for IsoCatalogCache {
    fn default() -> Self {
        Self {
            schema_version: ISO_CATALOG_SCHEMA_VERSION,
            entries: Vec::new(),
        }
    }
}
