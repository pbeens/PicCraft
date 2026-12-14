use std::path::{Path, PathBuf};

/// Target operating system family used to select native file-manager terminology
/// and supported OS actions.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformKind {
    Windows,
    MacOs,
    Linux,
}

impl PlatformKind {
    pub const fn current() -> Self {
        #[cfg(target_os = "windows")]
        {
            Self::Windows
        }
        #[cfg(target_os = "macos")]
        {
            Self::MacOs
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            Self::Linux
        }
    }

    #[allow(dead_code)]
    pub const fn file_manager_name(self) -> &'static str {
        match self {
            Self::Windows => "File Explorer",
            Self::MacOs => "Finder",
            Self::Linux => "File Manager",
        }
    }

    pub const fn open_folder_label(self) -> &'static str {
        match self {
            Self::Windows => "Open in File Explorer",
            Self::MacOs => "Open in Finder",
            Self::Linux => "Open in File Manager",
        }
    }

    pub const fn reveal_file_label(self) -> &'static str {
        match self {
            Self::Windows => "Show in File Explorer",
            Self::MacOs => "Reveal in Finder",
            Self::Linux => "Show in File Manager",
        }
    }

    /// Native OS file/folder properties menu label (`None` when the OS has no
    /// uniform standalone properties dialog).
    pub const fn os_properties_label(self) -> Option<&'static str> {
        match self {
            Self::Windows => Some("Properties (File Explorer)..."),
            Self::MacOs => Some("Get Info in Finder"),
            Self::Linux => None,
        }
    }

    pub const fn open_terminal_label(self) -> &'static str {
        "Open in Terminal"
    }

    pub const fn open_default_app_label(self) -> &'static str {
        "Open with Default App"
    }
}

pub fn open_folder_label() -> &'static str {
    PlatformKind::current().open_folder_label()
}

/// Name of the system's recoverable-delete place, for menus and dialogs.
pub fn trash_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "Recycle Bin"
    } else {
        "Trash"
    }
}

/// Moves a file to the system Trash / Recycle Bin (recoverable; never a permanent delete).
pub fn move_file_to_trash(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err("The file no longer exists.".to_string());
    }
    #[cfg(target_os = "macos")]
    {
        move_chunk_to_trash(&[path.to_path_buf()])
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // The path travels in an environment variable so no quoting or escaping can go wrong.
        let out = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($env:PICCRAFT_TRASH_PATH, 'OnlyErrorDialogs', 'SendToRecycleBin')",
            ])
            .env("PICCRAFT_TRASH_PATH", path)
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .output()
            .map_err(|e| format!("Could not move the file to the Recycle Bin: {}", e))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let out = std::process::Command::new("gio")
            .arg("trash")
            .arg("--")
            .arg(path)
            .output()
            .map_err(|e| format!("Could not move the file to the Trash: {}", e))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
}

/// Moves many files to the Trash / Recycle Bin in a few batched calls instead of one call per file.
/// On macOS this uses the file manager directly (not Finder), so there is no Trash sound.
/// `on_progress` receives the number of files finished so far after each batch.
/// The result list matches `paths` in order. A failed batch is retried file by file so one bad
/// file cannot hide the others.
pub fn move_files_to_trash(
    paths: &[std::path::PathBuf],
    mut on_progress: impl FnMut(usize),
) -> Vec<Result<(), String>> {
    let mut results: Vec<Result<(), String>> = Vec::with_capacity(paths.len());
    for chunk in paths.chunks(200) {
        let all_exist = chunk.iter().all(|p| p.exists());
        let attempted = all_exist && chunk.len() > 1;
        let bulk_ok = attempted && move_chunk_to_trash(chunk).is_ok();
        for p in chunk {
            if bulk_ok {
                results.push(Ok(()));
            } else if attempted && !p.exists() {
                // A partly finished batch already trashed this one.
                results.push(Ok(()));
            } else {
                results.push(move_file_to_trash(p));
            }
        }
        on_progress(results.len());
    }
    results
}

fn move_chunk_to_trash(paths: &[std::path::PathBuf]) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        // NSFileManager moves files to the Trash silently (no Finder, so no Trash sound).
        let script = r#"ObjC.import('Foundation');
function run(argv) {
  var fm = $.NSFileManager.defaultManager;
  var failed = [];
  for (var i = 0; i < argv.length; i++) {
    var ok = fm.trashItemAtURLResultingItemURLError($.NSURL.fileURLWithPath(argv[i]), null, null);
    if (!ok) { failed.push(argv[i]); }
  }
  if (failed.length > 0) { throw new Error('Could not trash: ' + failed.join(', ')); }
}"#;
        let out = std::process::Command::new("osascript")
            .arg("-l")
            .arg("JavaScript")
            .arg("-e")
            .arg(script)
            .args(paths)
            .output()
            .map_err(|e| format!("Could not move the files to the Trash: {}", e))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let joined = paths
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let out = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Add-Type -AssemblyName Microsoft.VisualBasic; foreach ($f in ($env:PICCRAFT_TRASH_PATHS -split \"`n\")) { if ($f) { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($f, 'OnlyErrorDialogs', 'SendToRecycleBin') } }",
            ])
            .env("PICCRAFT_TRASH_PATHS", joined)
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .output()
            .map_err(|e| format!("Could not move the files to the Recycle Bin: {}", e))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let out = std::process::Command::new("gio")
            .arg("trash")
            .arg("--")
            .args(paths)
            .output()
            .map_err(|e| format!("Could not move the files to the Trash: {}", e))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
}

pub fn reveal_file_label() -> &'static str {
    PlatformKind::current().reveal_file_label()
}

pub fn os_properties_label() -> Option<&'static str> {
    PlatformKind::current().os_properties_label()
}

pub fn open_terminal_label() -> &'static str {
    PlatformKind::current().open_terminal_label()
}

pub fn open_default_app_label() -> &'static str {
    PlatformKind::current().open_default_app_label()
}

/// Opens a folder directly in the operating system's native file manager.
pub fn open_folder_in_file_manager(folder: &Path) -> Result<(), String> {
    if !folder.exists() {
        return Err(format!("Folder does not exist: {}", folder.display()));
    }

    #[cfg(target_os = "windows")]
    {
        let canonical = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
        let win_path = normalize_windows_shell_path(&canonical);
        std::process::Command::new("explorer.exe")
            .arg(win_path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not open File Explorer: {}", e))
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(folder)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not open Finder: {}", e))
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(folder)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not open File Manager: {}", e))
    }
}

/// Normalizes a path for Windows Shell APIs (`SHOpenFolderAndSelectItems` and `explorer.exe`),
/// converting forward slashes to backslashes and stripping `\\?\` extended-path prefixes that
/// Windows File Explorer does not accept in `/select` or `ILCreateFromPathW`.
// Only Windows calls this; the tests check it on every platform.
#[cfg(any(windows, test))]
pub fn normalize_windows_shell_path(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('/', "\\");
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{}", unc)
    } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        raw
    }
}

/// Opens the containing folder in the native file manager and highlights/selects `file`
/// where supported by the OS (Windows Shell `SHOpenFolderAndSelectItems`, macOS Finder `open -R`).
pub fn reveal_file_in_file_manager(file: &Path) -> Result<(), String> {
    if !file.exists() {
        if let Some(parent) = file.parent() {
            if parent.exists() {
                return open_folder_in_file_manager(parent);
            }
        }
        return Err(format!("File does not exist: {}", file.display()));
    }

    #[cfg(target_os = "windows")]
    {
        use std::ffi::{c_void, OsStr};
        use std::os::windows::ffi::OsStrExt;
        use std::os::windows::process::CommandExt;

        #[link(name = "shell32")]
        extern "system" {
            fn ILCreateFromPathW(psz_path: *const u16) -> *mut c_void;
            fn SHOpenFolderAndSelectItems(
                pidl_folder: *const c_void,
                cidl: u32,
                apidl: *const *const c_void,
                dw_flags: u32,
            ) -> i32;
            fn ILFree(pidl: *mut c_void);
        }

        let canonical = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
        let win_path = normalize_windows_shell_path(&canonical);
        let wide: Vec<u16> = OsStr::new(&win_path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let shell_ok = unsafe {
            let pidl = ILCreateFromPathW(wide.as_ptr());
            if !pidl.is_null() {
                let hr = SHOpenFolderAndSelectItems(pidl, 0, std::ptr::null(), 0);
                ILFree(pidl);
                hr >= 0
            } else {
                false
            }
        };
        if shell_ok {
            return Ok(());
        }

        let escaped = win_path.replace('"', "");
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", escaped))
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not show file in File Explorer: {}", e))
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("-R")
            .arg(file)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not reveal file in Finder: {}", e))
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let target = file.parent().unwrap_or(file);
        std::process::Command::new("xdg-open")
            .arg(target)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not open File Manager: {}", e))
    }
}

/// Reveals several files at once. On macOS one Finder window selects them all; elsewhere one
/// window is opened per distinct folder with that folder's first file selected.
pub fn reveal_files_in_file_manager(files: &[PathBuf]) -> Result<(), String> {
    match files {
        [] => return Ok(()),
        [one] => return reveal_file_in_file_manager(one),
        _ => {}
    }

    #[cfg(target_os = "macos")]
    {
        let existing: Vec<&PathBuf> = files.iter().filter(|f| f.exists()).collect();
        if existing.is_empty() {
            return Err("None of the selected files exist.".to_string());
        }
        std::process::Command::new("open")
            .arg("-R")
            .args(existing)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not reveal files in Finder: {}", e))
    }

    #[cfg(not(target_os = "macos"))]
    {
        let mut seen: Vec<&Path> = Vec::new();
        let mut result = Ok(());
        for f in files {
            let parent = f.parent().unwrap_or(f);
            if seen.contains(&parent) {
                continue;
            }
            seen.push(parent);
            if let Err(e) = reveal_file_in_file_manager(f) {
                result = Err(e);
            }
        }
        result
    }
}

/// Opens the operating system's native Properties / Get Info dialog for a file or folder.
pub fn open_os_properties(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("Path does not exist: {}", path.display()));
    }

    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;

        const SHOP_FILEPATH: u32 = 0x0000_0002;
        #[link(name = "shell32")]
        extern "system" {
            fn SHObjectProperties(
                hwnd: *mut std::ffi::c_void,
                shop_object_type: u32,
                psz_object_name: *const u16,
                psz_property_page: *const u16,
            ) -> i32;
        }

        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let win_path = normalize_windows_shell_path(&canonical);
        let wide: Vec<u16> = OsStr::new(&win_path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let ok = unsafe {
            SHObjectProperties(
                std::ptr::null_mut(),
                SHOP_FILEPATH,
                wide.as_ptr(),
                std::ptr::null(),
            )
        };
        if ok != 0 {
            Ok(())
        } else {
            Err("Windows could not open the Properties dialog for this item.".to_string())
        }
    }

    #[cfg(target_os = "macos")]
    {
        let escaped = path
            .to_string_lossy()
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        let script = format!(
            "tell application \"Finder\"\nopen information window of (POSIX file \"{}\" as alias)\nactivate\nend tell",
            escaped
        );
        std::process::Command::new("osascript")
            .arg("-e")
            .arg(script)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not open Finder Get Info: {}", e))
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        Err("Native OS Properties dialog is not available on this platform.".to_string())
    }
}

/// Opens a file with the user's OS-configured default application.
pub fn open_with_default_app(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("File does not exist: {}", path.display()));
    }

    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;

        const SW_SHOWNORMAL: i32 = 1;
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: *mut std::ffi::c_void,
                lp_operation: *const u16,
                lp_file: *const u16,
                lp_parameters: *const u16,
                lp_directory: *const u16,
                n_show_cmd: i32,
            ) -> isize;
        }

        let verb: Vec<u16> = OsStr::new("open")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let wide_path: Vec<u16> = OsStr::new(path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let res = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                wide_path.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if res > 32 {
            Ok(())
        } else {
            Err("Windows could not open this file with its default application.".to_string())
        }
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not open file: {}", e))
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not open file: {}", e))
    }
}

/// Opens an OS terminal window at `folder`.
pub fn open_in_terminal(folder: &Path) -> Result<(), String> {
    if !folder.exists() {
        return Err(format!("Folder does not exist: {}", folder.display()));
    }

    #[cfg(target_os = "windows")]
    {
        if std::process::Command::new("wt.exe")
            .arg("-d")
            .arg(folder)
            .spawn()
            .is_ok()
        {
            return Ok(());
        }
        std::process::Command::new("cmd.exe")
            .args(["/C", "start", "", "/D"])
            .arg(folder)
            .arg("cmd.exe")
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not open Terminal: {}", e))
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .args(["-a", "Terminal"])
            .arg(folder)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not open Terminal: {}", e))
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        for term in [
            "x-terminal-emulator",
            "gnome-terminal",
            "konsole",
            "xfce4-terminal",
            "xterm",
        ] {
            if std::process::Command::new(term)
                .current_dir(folder)
                .spawn()
                .is_ok()
            {
                return Ok(());
            }
        }
        Err("Could not find a supported terminal emulator.".to_string())
    }
}

/// Rewrites keyboard-modifier names in user-facing hint text for the current OS.
///
/// Source strings are written with Windows/Linux names (`Ctrl`, `Alt`). On macOS these
/// become `Cmd` and `Option` so hints match the real keys; elsewhere the text is unchanged.
/// `F2` becomes `Fn+F2`, because Mac keyboards use F2 alone for screen brightness.
pub fn keys(text: &str) -> String {
    #[cfg(target_os = "macos")]
    {
        text.replace("Ctrl", "Cmd").replace("Alt", "Option").replace("F2", "Fn+F2")
    }
    #[cfg(not(target_os = "macos"))]
    {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_labels_use_correct_os_terminology() {
        assert_eq!(PlatformKind::Windows.file_manager_name(), "File Explorer");
        assert_eq!(PlatformKind::Windows.open_folder_label(), "Open in File Explorer");
        assert_eq!(PlatformKind::Windows.reveal_file_label(), "Show in File Explorer");
        assert_eq!(
            PlatformKind::Windows.os_properties_label(),
            Some("Properties (File Explorer)...")
        );

        assert_eq!(PlatformKind::MacOs.file_manager_name(), "Finder");
        assert_eq!(PlatformKind::MacOs.open_folder_label(), "Open in Finder");
        assert_eq!(PlatformKind::MacOs.reveal_file_label(), "Reveal in Finder");
        assert_eq!(
            PlatformKind::MacOs.os_properties_label(),
            Some("Get Info in Finder")
        );

        assert_eq!(PlatformKind::Linux.file_manager_name(), "File Manager");
        assert_eq!(PlatformKind::Linux.open_folder_label(), "Open in File Manager");
        assert_eq!(PlatformKind::Linux.reveal_file_label(), "Show in File Manager");
        assert_eq!(PlatformKind::Linux.os_properties_label(), None);
    }

    #[test]
    fn missing_paths_return_clear_errors_without_panicking() {
        let bogus = Path::new("Z:\\__piccraft_nonexistent_path_test_12345__");
        assert!(open_folder_in_file_manager(bogus).is_err());
        assert!(reveal_file_in_file_manager(bogus).is_err());
        assert!(open_os_properties(bogus).is_err());
        assert!(open_with_default_app(bogus).is_err());
        assert!(open_in_terminal(bogus).is_err());
    }

    #[test]
    fn windows_shell_path_normalizes_slashes_and_extended_prefixes() {
        assert_eq!(
            normalize_windows_shell_path(Path::new("D:/Pictures/1973xx Scanned/img, 01.jpg")),
            r"D:\Pictures\1973xx Scanned\img, 01.jpg"
        );
        assert_eq!(
            normalize_windows_shell_path(Path::new(r"\\?\D:\Pictures\Trips\photo.jpg")),
            r"D:\Pictures\Trips\photo.jpg"
        );
        assert_eq!(
            normalize_windows_shell_path(Path::new(r"\\?\UNC\nas\photos\img.jpg")),
            r"\\nas\photos\img.jpg"
        );
    }

    /// Manual check (puts three small temp files in the real Trash): `cargo test trash_batch -- --ignored`.
    #[test]
    #[ignore]
    fn trash_batch_moves_many_files_in_one_call() {
        let dir = std::env::temp_dir().join(format!("piccraft_trash_batch_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files: Vec<std::path::PathBuf> = (0..3)
            .map(|i| {
                let f = dir.join(format!("piccraft_batch_test_{}.txt", i));
                std::fs::write(&f, b"test").unwrap();
                f
            })
            .collect();
        let res = move_files_to_trash(&files, |_| {});
        assert!(res.iter().all(|r| r.is_ok()), "{:?}", res);
        assert!(files.iter().all(|f| !f.exists()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Manual check (puts one small temp file in the real Trash): `cargo test trash_roundtrip -- --ignored`.
    #[test]
    #[ignore]
    fn trash_roundtrip_moves_a_file_out_of_its_folder() {
        let dir = std::env::temp_dir().join(format!("piccraft_trash_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("piccraft_trash_test_file.txt");
        std::fs::write(&f, b"test").unwrap();
        move_file_to_trash(&f).unwrap();
        assert!(!f.exists());
        assert!(move_file_to_trash(&f).is_err(), "a missing file is an error, not a panic");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
