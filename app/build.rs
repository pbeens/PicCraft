use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    stamp_build_time();

    println!("cargo:rerun-if-changed=assets/icons/piccraft-icon.png");
    println!("cargo:rerun-if-changed=assets/icons/piccraft-icon.ico");

    // Only embed a Win32 executable icon resource when targeting Windows MSVC.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = match env::var("CARGO_MANIFEST_DIR") {
        Ok(d) => PathBuf::from(d),
        Err(_) => return,
    };
    let ico_path = manifest_dir.join("assets").join("icons").join("piccraft-icon.ico");
    if !ico_path.is_file() {
        return;
    }

    let Some(rc_exe) = find_windows_rc_exe() else {
        return;
    };

    let out_dir = match env::var("OUT_DIR") {
        Ok(d) => PathBuf::from(d),
        Err(_) => return,
    };
    let rc_file = out_dir.join("piccraft_icon.rc");
    let res_file = out_dir.join("piccraft_icon.res");

    let ico_escaped = ico_path.to_string_lossy().replace('\\', "\\\\");
    let rc_contents = format!("1 ICON \"{}\"\n", ico_escaped);
    if fs::write(&rc_file, rc_contents).is_err() {
        return;
    }

    let status = Command::new(rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_file)
        .arg(&rc_file)
        .status();

    if matches!(status, Ok(s) if s.success()) && res_file.is_file() {
        // Link only into binary targets so unit-test harnesses remain unaffected.
        println!("cargo:rustc-link-arg-bins={}", res_file.display());
    }
}

/// Gives non-release builds the time they were compiled, shown beside the version number.
/// Release packaging sets `PICCRAFT_RELEASE=1` to leave it out.
fn stamp_build_time() {
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-env-changed=PICCRAFT_RELEASE");
    println!("cargo:rerun-if-env-changed=PICCRAFT_BUILD_TIME");

    if env::var("PICCRAFT_RELEASE").as_deref() == Ok("1") {
        return;
    }
    // Set by the macOS packaging script so both halves of the universal app match.
    let time = env::var("PICCRAFT_BUILD_TIME")
        .unwrap_or_else(|_| jiff::ZonedDateTime::now().strftime("%Y-%m-%dT%H:%M").to_string());
    println!("cargo:rustc-env=PICCRAFT_BUILD_TIME={time}");
}

fn find_windows_rc_exe() -> Option<PathBuf> {
    if let Ok(status) = Command::new("rc.exe").arg("/?").output() {
        if status.status.success() || !status.stdout.is_empty() || !status.stderr.is_empty() {
            return Some(PathBuf::from("rc.exe"));
        }
    }

    let arch_dir = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86") => "x86",
        Ok("aarch64") => "arm64",
        _ => "x64",
    };

    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let entries = fs::read_dir(kits_bin).ok()?;
    let mut candidates: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path().join(arch_dir).join("rc.exe"))
        .filter(|p| p.is_file())
        .collect();
    candidates.sort();
    candidates.pop()
}
