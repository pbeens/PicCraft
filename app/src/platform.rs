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

/// The program that starts when this is typed: a path as it is, or a name alone looked for in the
/// folders of `search`, the `PATH` variable. This is how Linux finds it too.
fn find_program(typed: &Path, search: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let can_run = |path: &Path| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            path.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        }
        #[cfg(not(unix))]
        path.is_file()
    };
    if typed.components().count() != 1 || typed.is_absolute() {
        return can_run(typed).then(|| typed.to_path_buf());
    }
    std::env::split_paths(search?).map(|folder| folder.join(typed)).find(|path| can_run(path))
}

/// What to say under the box for a program's location. Only Linux needs it: its programs have no
/// ending such as `.exe` to know them by, but a name alone is enough to start them.
pub fn program_hint(system: PlatformKind, typed: &str) -> Option<String> {
    if system != PlatformKind::Linux { return None; }
    let typed = typed.trim();
    if typed.is_empty() {
        return Some("You can type just the program's name, such as darktable.".into());
    }
    Some(match find_program(Path::new(typed), std::env::var_os("PATH").as_deref()) {
        Some(found) => format!("Found: {}", found.display()),
        None => format!("PicCraft can't find a program called {typed}. Check the spelling, or click Browse..."),
    })
}

/// Where to start looking for a program, if the system's own choice is no help.
pub fn programs_folder(system: PlatformKind) -> Option<&'static Path> {
    (system == PlatformKind::Linux).then(|| Path::new("/usr/bin"))
}

/// A name for the program at this path: `gimp-2.10` for `/usr/bin/gimp-2.10`, `Affinity` for `Affinity.app`.
pub fn program_name(path: &Path) -> String {
    let ending = path.extension().is_some_and(|e| ["exe", "app", "bat", "cmd", "com", "appimage"].iter().any(|known| e.eq_ignore_ascii_case(known)));
    let name = if ending { path.file_stem() } else { path.file_name() };
    name.unwrap_or_default().to_string_lossy().into_owned()
}

/// Opens one or more photo files with a user-configured application.
///
/// The configured application receives each photo as a separate argument, so paths containing
/// spaces and other punctuation do not need shell quoting. macOS application bundles are opened
/// through the system `open` command; Windows and Linux launch the configured executable directly.
pub fn open_with_application(application: &Path, photos: &[PathBuf]) -> Result<(), String> {
    if photos.is_empty() {
        return Err("No photo files are selected.".to_string());
    }
    let mut command = if cfg!(target_os = "macos") && application.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("app")) {
        let mut command = std::process::Command::new("open");
        command.arg("-a").arg(application).arg("--");
        command
    } else {
        std::process::Command::new(application)
    };
    let status = command.args(photos).spawn().map_err(|err| {
        format!("Could not start {}: {err}", application.display())
    })?;
    drop(status);
    Ok(())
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

/// Moves a folder, with everything in it, to the system Trash / Recycle Bin.
///
/// Windows deletes for good what the Recycle Bin can't hold, such as a very large folder or one on
/// a network drive. It is told to ask the person first when that would happen.
pub fn move_folder_to_trash(folder: &Path) -> Result<(), String> {
    if !folder.is_dir() {
        return Err("The folder no longer exists.".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        use std::os::windows::ffi::OsStrExt;
        #[repr(C)]
        struct FileOperation {
            window: *mut c_void,
            function: u32,
            from: *const u16,
            to: *const u16,
            flags: u16,
            aborted: i32,
            name_mappings: *mut c_void,
            progress_title: *const u16,
        }
        #[link(name = "shell32")]
        extern "system" {
            fn SHFileOperationW(operation: *mut FileOperation) -> i32;
        }
        const FO_DELETE: u32 = 3;
        const FOF_NOCONFIRMATION: u16 = 0x10;
        const FOF_ALLOWUNDO: u16 = 0x40;
        const FOF_WANTNUKEWARNING: u16 = 0x4000;

        let path = folder.to_string_lossy().replace('/', "\\");
        // The list of paths ends with an extra zero.
        let from: Vec<u16> = std::ffi::OsStr::new(&path).encode_wide().chain([0, 0]).collect();
        let mut operation = FileOperation {
            window: std::ptr::null_mut(),
            function: FO_DELETE,
            from: from.as_ptr(),
            to: std::ptr::null(),
            flags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING,
            aborted: 0,
            name_mappings: std::ptr::null_mut(),
            progress_title: std::ptr::null(),
        };
        // SAFETY: `operation` is an SHFILEOPSTRUCTW, and `from` outlives the call.
        let code = unsafe { SHFileOperationW(&mut operation) };
        if !folder.exists() {
            return Ok(());
        }
        Err(if operation.aborted != 0 {
            "The folder was not deleted, or not all of it.".to_string()
        } else {
            format!("Windows could not move the folder (code {code}). A file in it may be open in another program.")
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        move_chunk_to_trash(&[folder.to_path_buf()])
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

/// How much memory the computer has, if the system says.
#[cfg(windows)]
pub fn total_memory_bytes() -> Option<u64> {
    #[repr(C)]
    #[derive(Default)]
    struct MemoryStatusEx {
        length: u32,
        load: u32,
        total_physical: u64,
        available_physical: u64,
        page_file: [u64; 2],
        address_space: [u64; 2],
        extended: u64,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(status: *mut MemoryStatusEx) -> i32;
    }
    let mut status = MemoryStatusEx {
        length: std::mem::size_of::<MemoryStatusEx>() as u32,
        ..Default::default()
    };
    // SAFETY: `status` is a MEMORYSTATUSEX with its length filled in, as the call requires.
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then_some(status.total_physical)
}

/// Hides a file or folder in File Explorer. Elsewhere a name that starts with a dot is enough.
pub fn hide_folder(folder: &std::path::Path) {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn SetFileAttributesW(name: *const u16, attributes: u32) -> i32;
        }
        const HIDDEN: u32 = 2;
        let name: Vec<u16> = folder.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        // SAFETY: `name` ends with a zero and outlives the call.
        unsafe { SetFileAttributesW(name.as_ptr(), HIDDEN) };
    }
    #[cfg(not(windows))]
    let _ = folder;
}

/// Whether a file or folder is hidden in File Explorer. Elsewhere its name says so.
pub fn is_hidden(path: &std::path::Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        std::fs::metadata(path).is_ok_and(|m| m.file_attributes() & 2 != 0)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

/// Whether a screen reader is running. NVDA, JAWS and others tell Windows when they start.
/// Narrator doesn't, but keeps a note in the registry.
#[cfg(windows)]
pub fn screen_reader_running() -> bool {
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, value: *mut c_void, flags: u32) -> i32;
    }
    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(key: isize, path: *const u16, name: *const u16, flags: u32, kind: *mut u32, data: *mut c_void, size: *mut u32) -> i32;
    }
    const SPI_GETSCREENREADER: u32 = 0x46;
    const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
    const RRF_RT_REG_DWORD: u32 = 0x10;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (path, name) = (wide("Software\\Microsoft\\Narrator\\NoRoam"), wide("RunningState"));
    let (mut announced, mut narrator, mut size) = (0_i32, 0_u32, 4_u32);
    // SAFETY: each pointer is to a local that outlives the call, `size` is the size of `narrator`,
    // and both strings end with a zero.
    unsafe {
        let told = SystemParametersInfoW(SPI_GETSCREENREADER, 0, (&mut announced as *mut i32).cast(), 0) != 0;
        let read = RegGetValueW(HKEY_CURRENT_USER, path.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&mut narrator as *mut u32).cast(), &mut size) == 0;
        (told && announced != 0) || (read && narrator != 0)
    }
}

/// How much memory the computer has, if the system says.
#[cfg(target_os = "macos")]
pub fn total_memory_bytes() -> Option<u64> {
    let out = std::process::Command::new("/usr/sbin/sysctl").args(["-n", "hw.memsize"]).output().ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

/// How much memory the computer has, if the system says.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn total_memory_bytes() -> Option<u64> {
    let info = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kb = info.lines().find_map(|l| l.strip_prefix("MemTotal:"))?;
    kb.trim().trim_end_matches("kB").trim().parse::<u64>().ok().map(|kb| kb * 1024)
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
    fn a_program_is_named_after_its_file() {
        for (path, name) in [("/usr/bin/darktable", "darktable"), ("/usr/bin/gimp-2.10", "gimp-2.10"), ("/Applications/Affinity.app", "Affinity"), ("RawTherapee.AppImage", "RawTherapee"), ("photo.EXE", "photo")] {
            assert_eq!(program_name(Path::new(path)), name);
        }
    }

    #[test]
    fn only_linux_gets_a_hint_and_starts_in_usr_bin() {
        for system in [PlatformKind::Windows, PlatformKind::MacOs] {
            assert!(program_hint(system, "").is_none() && programs_folder(system).is_none());
        }
        assert!(program_hint(PlatformKind::Linux, " ").unwrap().contains("just the program's name"));
        assert_eq!(programs_folder(PlatformKind::Linux), Some(Path::new("/usr/bin")));
    }

    /// Linux and macOS start programs the same way, so this holds for both.
    #[cfg(unix)]
    #[test]
    fn a_name_alone_finds_and_starts_a_program() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("piccraft_program_{}", std::process::id()));
        let (first, second) = (dir.join("a"), dir.join("b"));
        std::fs::create_dir_all(first.join("tool")).unwrap();
        std::fs::create_dir_all(&second).unwrap();
        for (path, mode) in [(second.join("tool"), 0o755), (first.join("notes"), 0o644)] {
            std::fs::write(&path, "").unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        }
        let search = std::env::join_paths([&first, &second]).unwrap();
        let find = |typed: &str| find_program(Path::new(typed), Some(&search));
        // Not the folder of that name, nor a file that isn't a program.
        assert_eq!(find("tool"), Some(second.join("tool")));
        assert_eq!((find("notes"), find("missing")), (None, None));
        assert_eq!(find(second.join("tool").to_str().unwrap()), Some(second.join("tool")));
        assert_eq!(find_program(Path::new("tool"), None), None);

        // `touch` makes the files it is given, each from its own argument.
        let photos = [dir.join("one photo.jpg"), dir.join("two.jpg")];
        open_with_application(Path::new("touch"), &photos).unwrap();
        let began = std::time::Instant::now();
        while !photos.iter().all(|p| p.exists()) {
            assert!(began.elapsed().as_secs() < 10, "the program was not started");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(open_with_application(Path::new("no-such-program-here"), &photos).unwrap_err().contains("no-such-program-here"));
        let _ = std::fs::remove_dir_all(&dir);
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

    /// Manual check (puts one small folder in the real Trash): `cargo test trash_folder -- --ignored`.
    #[test]
    #[ignore]
    fn trash_folder_moves_it_with_everything_inside() {
        let dir = std::env::temp_dir().join(format!("piccraft trash folder {}", std::process::id()));
        std::fs::create_dir_all(dir.join("inner")).unwrap();
        std::fs::write(dir.join("inner/piccraft_trash_test_file.txt"), b"test").unwrap();
        move_folder_to_trash(&dir).unwrap();
        assert!(!dir.exists());
        assert!(move_folder_to_trash(&dir).is_err(), "a missing folder is an error, not a panic");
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
