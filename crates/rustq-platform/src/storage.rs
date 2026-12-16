use std::fs;
use std::path::{Path, PathBuf};

use rustq_core::{AppSettings, CoreError, CoreResult, SettingsRepository};

/// TOML-backed persistence for `AppSettings`.
#[derive(Debug, Clone)]
pub struct TomlSettingsRepository {
    settings_path: PathBuf,
    default_machines_dir: PathBuf,
}

impl TomlSettingsRepository {
    pub fn new(settings_path: PathBuf, default_machines_dir: PathBuf) -> Self {
        Self {
            settings_path,
            default_machines_dir,
        }
    }

    pub fn settings_path(&self) -> &Path {
        &self.settings_path
    }
}

impl SettingsRepository for TomlSettingsRepository {
    fn load(&self) -> CoreResult<AppSettings> {
        if !self.settings_path.exists() {
            return Ok(AppSettings::with_default_machines_dir(
                self.default_machines_dir.clone(),
            ));
        }

        let raw = fs::read_to_string(&self.settings_path).map_err(|err| {
            CoreError::Persistence(format!(
                "failed to read '{}': {err}",
                self.settings_path.display()
            ))
        })?;

        let settings: AppSettings = toml::from_str(&raw).map_err(|err| {
            CoreError::Persistence(format!(
                "failed to parse '{}': {err}",
                self.settings_path.display()
            ))
        })?;

        settings.validate()?;
        Ok(settings)
    }

    fn save(&self, settings: &AppSettings) -> CoreResult<()> {
        settings.validate()?;

        if let Some(parent) = self.settings_path.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                CoreError::Persistence(format!(
                    "failed to create settings directory '{}': {err}",
                    parent.display()
                ))
            })?;
        }

        let serialized = toml::to_string_pretty(settings).map_err(|err| {
            CoreError::Persistence(format!("failed to serialize settings: {err}"))
        })?;

        let temp_path = self.settings_path.with_extension("toml.tmp");
        fs::write(&temp_path, serialized).map_err(|err| {
            CoreError::Persistence(format!(
                "failed to write temporary settings file '{}': {err}",
                temp_path.display()
            ))
        })?;

        fs::rename(&temp_path, &self.settings_path).map_err(|err| {
            CoreError::Persistence(format!(
                "failed to commit settings file '{}': {err}",
                self.settings_path.display()
            ))
        })?;

        Ok(())
    }
}
