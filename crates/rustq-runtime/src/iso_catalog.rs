use std::collections::HashSet;

use rustq_core::{CoreError, CoreResult, IsoCatalogEntry};
use serde::{Deserialize, Serialize};

use crate::verify::is_valid_sha256_hex;

/// Embedded catalog of official OS ISO images.
pub const DEFAULT_ISO_CATALOG_TOML: &str = include_str!("../data/iso-catalog.toml");

/// Parsed catalog of downloadable and informational OS ISO images.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IsoCatalog {
    pub schema_version: u32,
    pub entries: Vec<IsoCatalogEntry>,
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
        if self.schema_version != 1 {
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
            if entry.direct_download {
                let Some(url) = entry.download_url.as_deref() else {
                    return Err(CoreError::Runtime(format!(
                        "ISO catalog entry '{id}' has direct_download = true but no download_url"
                    )));
                };
                if !url.starts_with("https://") {
                    return Err(CoreError::Runtime(format!(
                        "ISO catalog entry '{id}' download_url must use https://"
                    )));
                }
            } else if entry.download_url.is_some() {
                return Err(CoreError::Runtime(format!(
                    "ISO catalog entry '{id}' has direct_download = false and must omit download_url"
                )));
            }
            if let Some(sha) = entry.sha256.as_deref()
                && !is_valid_sha256_hex(sha)
            {
                return Err(CoreError::Runtime(format!(
                    "ISO catalog entry '{id}' has an invalid SHA-256 digest"
                )));
            }
        }

        Ok(())
    }

    pub fn find(&self, catalog_id: &str) -> Option<&IsoCatalogEntry> {
        self.entries.iter().find(|entry| entry.id == catalog_id)
    }
}
