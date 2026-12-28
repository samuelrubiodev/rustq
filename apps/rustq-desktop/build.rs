use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico_path = manifest_dir.join("../../resources/icons/rustq/os/windows/rustq.ico");
    println!("cargo:rerun-if-changed={}", ico_path.display());

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let ico_abs = fs::canonicalize(&ico_path).unwrap_or(ico_path);
    // Strip Windows extended-length prefix (\\?\) if canonicalize added it, and use forward slashes
    // so rc.exe / windres / llvm-rc all parse the path identically without escaping issues.
    let ico_str = ico_abs.to_string_lossy();
    let ico_clean = ico_str
        .strip_prefix(r"\\?\")
        .unwrap_or(&ico_str)
        .replace('\\', "/");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let rc_path = out_dir.join("rustq_icon.rc");
    let rc_contents = format!("1 ICON \"{ico_clean}\"\n");
    fs::write(&rc_path, rc_contents).expect("failed to write rustq_icon.rc");

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "gnu" {
        let obj_path = out_dir.join("rustq_icon.o");
        let status = Command::new("windres")
            .arg(&rc_path)
            .args(["-O", "coff", "-o"])
            .arg(&obj_path)
            .status()
            .expect("failed to invoke windres to embed RustQ Windows icon");
        assert!(status.success(), "windres failed with status {status}");
        println!("cargo:rustc-link-arg-bins={}", obj_path.display());
    } else {
        let res_path = out_dir.join("rustq_icon.res");
        let rc_bin = find_windows_rc().expect(
            "could not find rc.exe or llvm-rc to embed RustQ Windows icon; install Windows SDK",
        );
        let status = Command::new(&rc_bin)
            .arg("/nologo")
            .arg("/fo")
            .arg(&res_path)
            .arg(&rc_path)
            .status()
            .unwrap_or_else(|err| panic!("failed to invoke {}: {err}", rc_bin.display()));
        assert!(
            status.success(),
            "{} failed with status {status}",
            rc_bin.display()
        );
        println!("cargo:rustc-link-arg-bins={}", res_path.display());
    }
}

fn find_windows_rc() -> Option<PathBuf> {
    if command_exists("rc.exe") {
        return Some(PathBuf::from("rc.exe"));
    }

    let arch_dir = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86") => "x86",
        _ => "x64",
    };

    for root in [
        r"C:\Program Files (x86)\Windows Kits\10\bin",
        r"C:\Program Files\Windows Kits\10\bin",
    ] {
        let root_path = Path::new(root);
        let Ok(entries) = fs::read_dir(root_path) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|entry| entry.path()))
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        versions.reverse();

        for ver in versions {
            let candidate = ver.join(arch_dir).join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    if command_exists("llvm-rc") {
        return Some(PathBuf::from("llvm-rc"));
    }

    None
}

fn command_exists(program: &str) -> bool {
    Command::new(program)
        .arg("/?")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
}
