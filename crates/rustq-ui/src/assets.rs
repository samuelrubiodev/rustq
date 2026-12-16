use std::borrow::Cow;

use anyhow::Result;
use gpui::{AssetSource, SharedString};

/// Embedded SVG icon assets so RustQ renders identically in development and portable ZIP distributions.
pub struct EmbeddedAssets;

impl EmbeddedAssets {
    fn lookup(path: &str) -> Option<&'static [u8]> {
        match path {
            "icons/logo.svg" => Some(include_bytes!("../../../resources/icons/logo.svg")),
            "icons/dashboard.svg" => Some(include_bytes!("../../../resources/icons/dashboard.svg")),
            "icons/plus-circle.svg" => {
                Some(include_bytes!("../../../resources/icons/plus-circle.svg"))
            }
            "icons/plus-square.svg" => {
                Some(include_bytes!("../../../resources/icons/plus-square.svg"))
            }
            "icons/download.svg" => Some(include_bytes!("../../../resources/icons/download.svg")),
            "icons/settings.svg" => Some(include_bytes!("../../../resources/icons/settings.svg")),
            "icons/cpu.svg" => Some(include_bytes!("../../../resources/icons/cpu.svg")),
            "icons/hard-drive.svg" => {
                Some(include_bytes!("../../../resources/icons/hard-drive.svg"))
            }
            "icons/monitor.svg" => Some(include_bytes!("../../../resources/icons/monitor.svg")),
            "icons/shield-check.svg" => {
                Some(include_bytes!("../../../resources/icons/shield-check.svg"))
            }
            "icons/refresh-cw.svg" => {
                Some(include_bytes!("../../../resources/icons/refresh-cw.svg"))
            }
            "icons/alert-triangle.svg" => Some(include_bytes!(
                "../../../resources/icons/alert-triangle.svg"
            )),
            "icons/check-circle.svg" => {
                Some(include_bytes!("../../../resources/icons/check-circle.svg"))
            }
            "icons/folder.svg" => Some(include_bytes!("../../../resources/icons/folder.svg")),
            "icons/sun.svg" => Some(include_bytes!("../../../resources/icons/sun.svg")),
            "icons/moon.svg" => Some(include_bytes!("../../../resources/icons/moon.svg")),
            "icons/minus.svg" => Some(include_bytes!("../../../resources/icons/minus.svg")),
            "icons/square.svg" => Some(include_bytes!("../../../resources/icons/square.svg")),
            "icons/x.svg" => Some(include_bytes!("../../../resources/icons/x.svg")),
            "icons/play.svg" => Some(include_bytes!("../../../resources/icons/play.svg")),
            "icons/trash.svg" => Some(include_bytes!("../../../resources/icons/trash.svg")),
            "icons/disc.svg" => Some(include_bytes!("../../../resources/icons/disc.svg")),
            "icons/search.svg" => Some(include_bytes!("../../../resources/icons/search.svg")),
            "icons/terminal.svg" => Some(include_bytes!("../../../resources/icons/terminal.svg")),
            "icons/copy.svg" => Some(include_bytes!("../../../resources/icons/copy.svg")),
            "icons/info.svg" => Some(include_bytes!("../../../resources/icons/info.svg")),
            "icons/plus.svg" => Some(include_bytes!("../../../resources/icons/plus.svg")),
            "icons/sliders.svg" => Some(include_bytes!("../../../resources/icons/sliders.svg")),
            _ => None,
        }
    }
}

impl AssetSource for EmbeddedAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(Self::lookup(path).map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        if path == "icons" || path == "icons/" {
            Ok(vec![
                "icons/logo.svg".into(),
                "icons/dashboard.svg".into(),
                "icons/plus-circle.svg".into(),
                "icons/plus-square.svg".into(),
                "icons/download.svg".into(),
                "icons/settings.svg".into(),
                "icons/cpu.svg".into(),
                "icons/hard-drive.svg".into(),
                "icons/monitor.svg".into(),
                "icons/shield-check.svg".into(),
                "icons/refresh-cw.svg".into(),
                "icons/alert-triangle.svg".into(),
                "icons/check-circle.svg".into(),
                "icons/folder.svg".into(),
                "icons/sun.svg".into(),
                "icons/moon.svg".into(),
                "icons/minus.svg".into(),
                "icons/square.svg".into(),
                "icons/x.svg".into(),
                "icons/play.svg".into(),
                "icons/trash.svg".into(),
                "icons/disc.svg".into(),
                "icons/search.svg".into(),
                "icons/terminal.svg".into(),
                "icons/copy.svg".into(),
                "icons/info.svg".into(),
                "icons/plus.svg".into(),
                "icons/sliders.svg".into(),
            ])
        } else {
            Ok(Vec::new())
        }
    }
}
