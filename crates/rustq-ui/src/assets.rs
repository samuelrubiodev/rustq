use std::borrow::Cow;

use anyhow::Result;
use gpui::{AssetSource, SharedString};

/// Embedded SVG icon assets so RustQ renders identically in development and portable ZIP distributions.
pub struct EmbeddedAssets;

const ICON_ENTRIES: &[(&str, &[u8])] = &[
    (
        "icons/logo.svg",
        include_bytes!("../../../resources/icons/logo.svg"),
    ),
    (
        "icons/dashboard.svg",
        include_bytes!("../../../resources/icons/dashboard.svg"),
    ),
    (
        "icons/plus-circle.svg",
        include_bytes!("../../../resources/icons/plus-circle.svg"),
    ),
    (
        "icons/plus-square.svg",
        include_bytes!("../../../resources/icons/plus-square.svg"),
    ),
    (
        "icons/download.svg",
        include_bytes!("../../../resources/icons/download.svg"),
    ),
    (
        "icons/settings.svg",
        include_bytes!("../../../resources/icons/settings.svg"),
    ),
    (
        "icons/cpu.svg",
        include_bytes!("../../../resources/icons/cpu.svg"),
    ),
    (
        "icons/hard-drive.svg",
        include_bytes!("../../../resources/icons/hard-drive.svg"),
    ),
    (
        "icons/monitor.svg",
        include_bytes!("../../../resources/icons/monitor.svg"),
    ),
    (
        "icons/shield-check.svg",
        include_bytes!("../../../resources/icons/shield-check.svg"),
    ),
    (
        "icons/shield.svg",
        include_bytes!("../../../resources/icons/shield.svg"),
    ),
    (
        "icons/refresh-cw.svg",
        include_bytes!("../../../resources/icons/refresh-cw.svg"),
    ),
    (
        "icons/alert-triangle.svg",
        include_bytes!("../../../resources/icons/alert-triangle.svg"),
    ),
    (
        "icons/alert-mark.svg",
        include_bytes!("../../../resources/icons/alert-mark.svg"),
    ),
    (
        "icons/check-circle.svg",
        include_bytes!("../../../resources/icons/check-circle.svg"),
    ),
    (
        "icons/check.svg",
        include_bytes!("../../../resources/icons/check.svg"),
    ),
    (
        "icons/folder.svg",
        include_bytes!("../../../resources/icons/folder.svg"),
    ),
    (
        "icons/sun.svg",
        include_bytes!("../../../resources/icons/sun.svg"),
    ),
    (
        "icons/moon.svg",
        include_bytes!("../../../resources/icons/moon.svg"),
    ),
    (
        "icons/minus.svg",
        include_bytes!("../../../resources/icons/minus.svg"),
    ),
    (
        "icons/square.svg",
        include_bytes!("../../../resources/icons/square.svg"),
    ),
    (
        "icons/x.svg",
        include_bytes!("../../../resources/icons/x.svg"),
    ),
    (
        "icons/play.svg",
        include_bytes!("../../../resources/icons/play.svg"),
    ),
    (
        "icons/play-fill.svg",
        include_bytes!("../../../resources/icons/play-fill.svg"),
    ),
    (
        "icons/pause.svg",
        include_bytes!("../../../resources/icons/pause.svg"),
    ),
    (
        "icons/power.svg",
        include_bytes!("../../../resources/icons/power.svg"),
    ),
    (
        "icons/camera.svg",
        include_bytes!("../../../resources/icons/camera.svg"),
    ),
    (
        "icons/maximize-2.svg",
        include_bytes!("../../../resources/icons/maximize-2.svg"),
    ),
    (
        "icons/panel-left-close.svg",
        include_bytes!("../../../resources/icons/panel-left-close.svg"),
    ),
    (
        "icons/panel-left-open.svg",
        include_bytes!("../../../resources/icons/panel-left-open.svg"),
    ),
    (
        "icons/edit-2.svg",
        include_bytes!("../../../resources/icons/edit-2.svg"),
    ),
    (
        "icons/chevron-down.svg",
        include_bytes!("../../../resources/icons/chevron-down.svg"),
    ),
    (
        "icons/chevron-up.svg",
        include_bytes!("../../../resources/icons/chevron-up.svg"),
    ),
    (
        "icons/chevron-right.svg",
        include_bytes!("../../../resources/icons/chevron-right.svg"),
    ),
    (
        "icons/globe.svg",
        include_bytes!("../../../resources/icons/globe.svg"),
    ),
    (
        "icons/zap.svg",
        include_bytes!("../../../resources/icons/zap.svg"),
    ),
    (
        "icons/database.svg",
        include_bytes!("../../../resources/icons/database.svg"),
    ),
    (
        "icons/memory-stick.svg",
        include_bytes!("../../../resources/icons/memory-stick.svg"),
    ),
    (
        "icons/trash.svg",
        include_bytes!("../../../resources/icons/trash.svg"),
    ),
    (
        "icons/disc.svg",
        include_bytes!("../../../resources/icons/disc.svg"),
    ),
    (
        "icons/search.svg",
        include_bytes!("../../../resources/icons/search.svg"),
    ),
    (
        "icons/terminal.svg",
        include_bytes!("../../../resources/icons/terminal.svg"),
    ),
    (
        "icons/copy.svg",
        include_bytes!("../../../resources/icons/copy.svg"),
    ),
    (
        "icons/clipboard.svg",
        include_bytes!("../../../resources/icons/clipboard.svg"),
    ),
    (
        "icons/keyboard.svg",
        include_bytes!("../../../resources/icons/keyboard.svg"),
    ),
    (
        "icons/info.svg",
        include_bytes!("../../../resources/icons/info.svg"),
    ),
    (
        "icons/plus.svg",
        include_bytes!("../../../resources/icons/plus.svg"),
    ),
    (
        "icons/sliders.svg",
        include_bytes!("../../../resources/icons/sliders.svg"),
    ),
    (
        "icons/os-windows.svg",
        include_bytes!("../../../resources/icons/os-windows.svg"),
    ),
    (
        "icons/os-ubuntu.svg",
        include_bytes!("../../../resources/icons/os-ubuntu.svg"),
    ),
    (
        "icons/os-linux.svg",
        include_bytes!("../../../resources/icons/os-linux.svg"),
    ),
    (
        "icons/os-bsd.svg",
        include_bytes!("../../../resources/icons/os-bsd.svg"),
    ),
];

const BRAND_ENTRIES: &[(&str, &[u8])] = &[
    (
        "icons/rustq/wordmark-dark.png",
        include_bytes!("../../../resources/icons/rustq/png/wordmark/rustq-wordmark-dark-1024.png"),
    ),
    (
        "icons/rustq/wordmark-light.png",
        include_bytes!("../../../resources/icons/rustq/png/wordmark/rustq-wordmark-light-1024.png"),
    ),
    (
        "icons/rustq/icon-dark-256.png",
        include_bytes!("../../../resources/icons/rustq/png/icons/rustq-icon-256.png"),
    ),
    (
        "icons/rustq/icon-light-256.png",
        include_bytes!("../../../resources/icons/rustq/png/icons/rustq-icon-light-256.png"),
    ),
];

impl EmbeddedAssets {
    fn lookup(path: &str) -> Option<&'static [u8]> {
        ICON_ENTRIES
            .iter()
            .chain(BRAND_ENTRIES.iter())
            .find_map(|(name, bytes)| (*name == path).then_some(*bytes))
    }
}

impl AssetSource for EmbeddedAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(Self::lookup(path).map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        if path == "icons" || path == "icons/" {
            Ok(ICON_ENTRIES
                .iter()
                .map(|(name, _)| (*name).into())
                .collect())
        } else {
            Ok(Vec::new())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_embedded_icons_load_valid_svg() {
        let listed = EmbeddedAssets.list("icons").expect("list icons");
        assert_eq!(listed.len(), ICON_ENTRIES.len());
        for path in listed {
            let bytes = EmbeddedAssets
                .load(path.as_ref())
                .expect("load icon")
                .expect("icon present");
            let text = std::str::from_utf8(&bytes).expect("utf-8 svg");
            assert!(
                text.contains("<svg") && text.contains("</svg>"),
                "invalid SVG in {path}"
            );
        }
    }

    #[test]
    fn all_embedded_brand_pngs_are_valid() {
        const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
        for (path, _) in BRAND_ENTRIES {
            let bytes = EmbeddedAssets
                .load(path)
                .expect("load brand asset")
                .expect("brand asset present");
            assert!(bytes.starts_with(PNG_MAGIC), "invalid PNG header in {path}");
        }
    }
}
