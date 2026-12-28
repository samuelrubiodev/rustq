//! Idempotent FreeDesktop launcher and hicolor icon registration on Linux.
//!
//! Wayland and X11 docks/taskbars look up window icons using the window's
//! `app_id` / `StartupWMClass` (`io.github.samuelrubiodev.rustq`). This module
//! ensures the official icons and `.desktop` entry exist under `XDG_DATA_HOME`
//! (defaulting to `~/.local/share`) before the main window is mapped, and
//! provides a no-op stub on non-Linux platforms.

/// Ensures the FreeDesktop `.desktop` launcher and `hicolor` application icons
/// are installed under `$XDG_DATA_HOME` (or `~/.local/share`) on Linux.
///
/// This is idempotent (files are written only when missing or modified), logs
/// any I/O failure with `tracing::debug!`, and never aborts application startup.
/// On non-Linux platforms this is a no-op.
pub fn ensure_linux_desktop_integration() {
    #[cfg(target_os = "linux")]
    linux_impl::ensure_integration();
}

#[cfg(target_os = "linux")]
mod linux_impl {
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    const APP_ID: &str = "io.github.samuelrubiodev.rustq";
    const ICON_PNG_256: &[u8] =
        include_bytes!("../../../resources/icons/rustq/png/icons/rustq-icon-256.png");
    const ICON_SVG_DARK: &[u8] =
        include_bytes!("../../../resources/icons/rustq/svg/icon/rustq-icon-dark.svg");

    pub(super) fn ensure_integration() {
        let Some(data_home) = resolve_xdg_data_home() else {
            tracing::debug!("skipping Linux desktop integration: unable to resolve XDG_DATA_HOME");
            return;
        };
        let exe_path = match std::env::current_exe() {
            Ok(path) => path,
            Err(err) => {
                tracing::debug!(
                    error = %err,
                    "skipping Linux desktop integration: unable to determine current executable"
                );
                return;
            }
        };

        if install_desktop_integration_in(&data_home, &exe_path) {
            refresh_desktop_caches(&data_home);
        }
    }

    fn resolve_xdg_data_home() -> Option<PathBuf> {
        if let Some(val) = std::env::var_os("XDG_DATA_HOME")
            && !val.is_empty()
        {
            let path = PathBuf::from(val);
            if path.is_absolute() {
                return Some(path);
            }
        }
        std::env::var_os("HOME")
            .filter(|home| !home.is_empty())
            .map(|home| PathBuf::from(home).join(".local/share"))
    }

    fn escape_desktop_exec_quoted(raw: &str) -> String {
        let mut out = String::with_capacity(raw.len());
        for ch in raw.chars() {
            match ch {
                '\\' | '"' | '`' | '$' => {
                    out.push('\\');
                    out.push(ch);
                }
                '%' => out.push_str("%%"),
                _ => out.push(ch),
            }
        }
        out
    }

    fn format_desktop_entry(exe_path: &Path) -> String {
        let escaped_exec = escape_desktop_exec_quoted(&exe_path.to_string_lossy());
        let path_line = exe_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| format!("Path={}\n", p.to_string_lossy()))
            .unwrap_or_default();

        format!(
            "[Desktop Entry]\n\
Type=Application\n\
Name=RustQ\n\
GenericName=QEMU Virtual Machine Manager\n\
Comment=Manage and run QEMU virtual machines\n\
Exec=\"{escaped_exec}\"\n\
{path_line}\
Icon={APP_ID}\n\
Terminal=false\n\
Categories=System;Emulator;Utility;\n\
StartupNotify=true\n\
StartupWMClass={APP_ID}\n"
        )
    }

    fn write_if_changed(path: &Path, expected: &[u8]) -> io::Result<bool> {
        let unchanged = fs::metadata(path)
            .ok()
            .filter(|meta| meta.is_file() && meta.len() == expected.len() as u64)
            .and_then(|_| fs::read(path).ok())
            .is_some_and(|existing| existing == expected);
        if unchanged {
            return Ok(false);
        }

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        fs::write(path, expected)?;
        Ok(true)
    }

    /// Writes the hicolor icons and FreeDesktop `.desktop` file under `data_home`
    /// targeting `exe_path`. Returns `true` if at least one file was created or updated.
    pub(super) fn install_desktop_integration_in(data_home: &Path, exe_path: &Path) -> bool {
        let png_path = data_home
            .join("icons/hicolor/256x256/apps")
            .join(format!("{APP_ID}.png"));
        let svg_path = data_home
            .join("icons/hicolor/scalable/apps")
            .join(format!("{APP_ID}.svg"));
        let desktop_path = data_home
            .join("applications")
            .join(format!("{APP_ID}.desktop"));
        let desktop_contents = format_desktop_entry(exe_path);

        let targets: [(&Path, &[u8]); 3] = [
            (&png_path, ICON_PNG_256),
            (&svg_path, ICON_SVG_DARK),
            (&desktop_path, desktop_contents.as_bytes()),
        ];

        let mut changed = false;
        for (path, bytes) in targets {
            match write_if_changed(path, bytes) {
                Ok(wrote) => {
                    if wrote {
                        changed = true;
                        tracing::debug!(path = %path.display(), "installed Linux desktop asset");
                    }
                }
                Err(err) => {
                    tracing::debug!(
                        path = %path.display(),
                        error = %err,
                        "failed to install Linux desktop asset"
                    );
                }
            }
        }
        changed
    }

    fn run_cache_command(program: &str, args: &[&Path]) {
        match Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            Ok(status) if status.success() => {}
            Ok(status) => {
                tracing::debug!(program, %status, "desktop cache refresh command exited non-zero");
            }
            Err(err) => {
                tracing::debug!(program, error = %err, "desktop cache refresh command unavailable");
            }
        }
    }

    fn refresh_desktop_caches(data_home: &Path) {
        let hicolor_dir = data_home.join("icons/hicolor");
        let apps_dir = data_home.join("applications");

        if let Err(err) = std::thread::Builder::new()
            .name("desktop-cache-refresh".into())
            .spawn(move || {
                let icon_args = [Path::new("-f"), Path::new("-t"), hicolor_dir.as_path()];
                run_cache_command("gtk-update-icon-cache", &icon_args);

                run_cache_command("update-desktop-database", &[apps_dir.as_path()]);
            })
        {
            tracing::debug!(error = %err, "failed to spawn desktop cache refresh thread");
        }
    }

    #[cfg(test)]
    mod tests {
        use tempfile::tempdir;

        use super::*;

        #[test]
        fn installs_icons_and_desktop_entry_idempotently() {
            let temp = tempdir().expect("tempdir");
            let data_home = temp.path().join("share");
            let exe_path = temp.path().join("bin/RustQ");

            let first = install_desktop_integration_in(&data_home, &exe_path);
            assert!(first, "first run should write all assets");

            let png_path = data_home
                .join("icons/hicolor/256x256/apps")
                .join(format!("{APP_ID}.png"));
            let svg_path = data_home
                .join("icons/hicolor/scalable/apps")
                .join(format!("{APP_ID}.svg"));
            let desktop_path = data_home
                .join("applications")
                .join(format!("{APP_ID}.desktop"));

            assert_eq!(fs::read(&png_path).expect("read png"), ICON_PNG_256);
            assert_eq!(fs::read(&svg_path).expect("read svg"), ICON_SVG_DARK);

            let desktop = fs::read_to_string(&desktop_path).expect("read desktop entry");
            assert!(desktop.contains("Name=RustQ\n"));
            assert!(desktop.contains(&format!("Icon={APP_ID}\n")));
            assert!(desktop.contains(&format!("StartupWMClass={APP_ID}\n")));
            assert!(desktop.contains(&format!("Exec=\"{}\"\n", exe_path.display())));
            assert!(desktop.contains(&format!(
                "Path={}\n",
                exe_path.parent().expect("parent").display()
            )));

            let second = install_desktop_integration_in(&data_home, &exe_path);
            assert!(
                !second,
                "second run with identical assets should be a no-op"
            );
        }

        #[test]
        fn updates_modified_assets_and_escapes_exec_path() {
            let temp = tempdir().expect("tempdir");
            let data_home = temp.path().join("share");
            let exe_path = temp.path().join("apps \"100%\"/$RustQ/RustQ");

            assert!(install_desktop_integration_in(&data_home, &exe_path));

            let desktop_path = data_home
                .join("applications")
                .join(format!("{APP_ID}.desktop"));
            let desktop = fs::read_to_string(&desktop_path).expect("read desktop entry");
            let expected_exec = format!(
                "Exec=\"{}/apps \\\"100%%\\\"/\\$RustQ/RustQ\"\n",
                temp.path().display()
            );
            assert!(
                desktop.contains(&expected_exec),
                "unexpected entry: {desktop}"
            );

            // Corrupt the PNG icon and verify the next run repairs only what changed.
            let png_path = data_home
                .join("icons/hicolor/256x256/apps")
                .join(format!("{APP_ID}.png"));
            fs::write(&png_path, b"stale").expect("corrupt png");

            assert!(install_desktop_integration_in(&data_home, &exe_path));
            assert_eq!(
                fs::read(&png_path).expect("read repaired png"),
                ICON_PNG_256
            );
        }
    }
}
