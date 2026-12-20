//! Lists PicCraft under File Explorer's "Open with" for photos, or takes it off (Windows only).
//!
//! It writes the same entries as the setup program, for the current user, so uninstalling removes
//! them too. It never makes PicCraft the default app. On a Mac the list comes from the app bundle,
//! and on Linux from the menu entry, so there is nothing to switch there.

use std::ffi::{c_void, OsStr, OsString};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

const CLASSES: &str = "Software\\Classes";
const PROG_ID: &str = "PicCraft.Photo";
/// Holds [`TURNED_OFF`] after the person unticks the option. The setup program looks for it, so an
/// update doesn't put PicCraft back on the list (see `OpenWithAllowed` in the `.iss` file).
const SETUP_KEY: &str = "Software\\PicCraft";
const TURNED_OFF: &str = "OpenWithTurnedOff";

const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
const REG_SZ: u32 = 1;
const RRF_RT_REG_SZ: u32 = 2;
const ERROR_FILE_NOT_FOUND: i32 = 2;

#[link(name = "advapi32")]
extern "system" {
    fn RegSetKeyValueW(key: isize, sub_key: *const u16, name: *const u16, kind: u32, data: *const c_void, bytes: u32) -> i32;
    fn RegGetValueW(key: isize, sub_key: *const u16, name: *const u16, flags: u32, kind: *mut u32, data: *mut c_void, bytes: *mut u32) -> i32;
    fn RegDeleteTreeW(key: isize, sub_key: *const u16) -> i32;
    fn RegDeleteKeyValueW(key: isize, sub_key: *const u16, name: *const u16) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn SHChangeNotify(event: i32, flags: u32, item1: *const c_void, item2: *const c_void);
}

/// The copy of PicCraft that "Open with" starts, if it is listed and that copy still exists.
pub fn listed_copy() -> Option<PathBuf> {
    listed_copy_in(CLASSES).filter(|exe| exe.is_file())
}

/// Lists the running copy of PicCraft under "Open with", or removes PicCraft from it.
pub fn set_listed(listed: bool) -> io::Result<()> {
    let result = if listed {
        std::env::current_exe().and_then(|exe| add_in(CLASSES, &exe))
    } else {
        remove_in(CLASSES)
    }
    .and_then(|()| remember_choice(SETUP_KEY, listed));
    // SHCNE_ASSOCCHANGED: File Explorer reads the list again without a restart.
    unsafe { SHChangeNotify(0x0800_0000, 0, null(), null()) };
    result
}

fn remember_choice(key: &str, listed: bool) -> io::Result<()> {
    if listed {
        delete_value(key, TURNED_OFF)
    } else {
        set_value(key, Some(TURNED_OFF), OsStr::new("1"))
    }
}

/// The photo types PicCraft offers to open. Snagit captures are left to Snagit.
fn extensions() -> impl Iterator<Item = &'static str> {
    crate::scanner::SUPPORTED_EXTENSIONS.iter().copied().filter(|ext| *ext != "snagx")
}

fn add_in(classes: &str, exe: &Path) -> io::Result<()> {
    let prog = format!("{classes}\\{PROG_ID}");
    let mut icon = exe.as_os_str().to_owned();
    icon.push(",0");
    let mut command = OsString::from("\"");
    command.push(exe);
    command.push("\" \"%1\"");
    set_value(&prog, None, OsStr::new("Photo"))?;
    set_value(&format!("{prog}\\DefaultIcon"), None, &icon)?;
    set_value(&format!("{prog}\\shell\\open"), Some("FriendlyAppName"), OsStr::new("PicCraft"))?;
    set_value(&format!("{prog}\\shell\\open\\command"), None, &command)?;
    for ext in extensions() {
        set_value(&format!("{classes}\\.{ext}\\OpenWithProgids"), Some(PROG_ID), OsStr::new(""))?;
    }
    Ok(())
}

/// Removes only PicCraft's own entries: other programs' entries for the same photo types stay.
fn remove_in(classes: &str) -> io::Result<()> {
    for ext in extensions() {
        delete_value(&format!("{classes}\\.{ext}\\OpenWithProgids"), PROG_ID)?;
    }
    let prog = wide(OsStr::new(&format!("{classes}\\{PROG_ID}")));
    missing_is_fine(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, prog.as_ptr()) })
}

fn listed_copy_in(classes: &str) -> Option<PathBuf> {
    // One photo type stands for all of them: they are always written and removed together.
    get_value(&format!("{classes}\\.jpg\\OpenWithProgids"), Some(PROG_ID))?;
    let command = get_value(&format!("{classes}\\{PROG_ID}\\shell\\open\\command"), None)?;
    let text: Vec<u16> = command.encode_wide().collect();
    let quote = u16::from(b'"');
    let inside = text.strip_prefix(&[quote])?;
    let end = inside.iter().position(|c| *c == quote)?;
    Some(PathBuf::from(OsString::from_wide(&inside[..end])))
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

fn check(code: i32) -> io::Result<()> {
    if code == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(code)) }
}

fn missing_is_fine(code: i32) -> io::Result<()> {
    if code == ERROR_FILE_NOT_FOUND { Ok(()) } else { check(code) }
}

fn set_value(key: &str, name: Option<&str>, value: &OsStr) -> io::Result<()> {
    let key = wide(OsStr::new(key));
    let name = name.map(|n| wide(OsStr::new(n)));
    let value = wide(value);
    check(unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ref().map_or(null(), |n| n.as_ptr()),
            REG_SZ,
            value.as_ptr().cast(),
            (value.len() * 2) as u32,
        )
    })
}

fn delete_value(key: &str, name: &str) -> io::Result<()> {
    let key = wide(OsStr::new(key));
    let name = wide(OsStr::new(name));
    missing_is_fine(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) })
}

fn get_value(key: &str, name: Option<&str>) -> Option<OsString> {
    let key = wide(OsStr::new(key));
    let name = name.map(|n| wide(OsStr::new(n)));
    let name = name.as_ref().map_or(null(), |n| n.as_ptr());
    let read = |data: *mut c_void, bytes: &mut u32| unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name, RRF_RT_REG_SZ, null_mut(), data, bytes)
    };
    let mut bytes = 0u32;
    if read(null_mut(), &mut bytes) != 0 {
        return None;
    }
    let mut buffer = vec![0u16; (bytes as usize).div_ceil(2)];
    if read(buffer.as_mut_ptr().cast(), &mut bytes) != 0 {
        return None;
    }
    let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    Some(OsString::from_wide(&buffer[..end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_and_removes_only_its_own_entries() {
        // A key of its own, so the real "Open with" list is never touched.
        let root = format!("Software\\PicCraft-test-{}", std::process::id());
        let exe = Path::new("C:\\Some folder\\Été\\piccraft.exe");
        let other = format!("{root}\\.jpg\\OpenWithProgids");

        assert_eq!(listed_copy_in(&root), None);
        remove_in(&root).expect("removing what isn't there is fine");

        set_value(&other, Some("Other.Photo"), OsStr::new("")).unwrap();
        add_in(&root, exe).unwrap();
        let listed = listed_copy_in(&root);
        let command = get_value(&format!("{root}\\PicCraft.Photo\\shell\\open\\command"), None);
        let snagit = get_value(&format!("{root}\\.snagx\\OpenWithProgids"), Some(PROG_ID));

        remove_in(&root).unwrap();
        let after = listed_copy_in(&root);
        let prog_left = get_value(&format!("{root}\\PicCraft.Photo"), None);
        let others_left = get_value(&other, Some("Other.Photo"));
        remember_choice(&root, false).unwrap();
        let noted = get_value(&root, Some(TURNED_OFF));
        remember_choice(&root, true).unwrap();
        let note_left = get_value(&root, Some(TURNED_OFF));
        let key = wide(OsStr::new(&root));
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) };

        assert_eq!(listed.as_deref(), Some(exe));
        assert_eq!(command.unwrap(), "\"C:\\Some folder\\Été\\piccraft.exe\" \"%1\"");
        assert_eq!(snagit, None);
        assert_eq!(after, None);
        assert_eq!(prog_left, None);
        assert_eq!(noted.unwrap(), "1");
        assert_eq!(note_left, None);
        assert!(others_left.is_some(), "another program's entry must stay");
    }
}
