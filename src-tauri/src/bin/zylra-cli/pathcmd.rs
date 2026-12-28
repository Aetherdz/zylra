//! Hidden Windows PATH helper: `zylra-cli __path add|remove`.
//!
//! Invoked by the NSIS installer hooks so the user's PATH is edited by Rust
//! instead of NSIS string commands (which have a small fixed buffer and can
//! truncate a long PATH). The pure PATH-editing logic below is platform
//! independent and unit tested everywhere; the registry I/O is Windows only.

#[cfg(not(windows))]
use crate::error::{usage, EXIT_USAGE};

/// Normalise a single PATH entry for case-insensitive comparison: trim surrounding
/// whitespace, drop trailing separators, treat `/` like `\` and lowercase
/// Unicode characters (not just ASCII).
#[cfg(any(windows, test))]
fn entry_key(entry: &str) -> String {
    entry
        .trim()
        .trim_end_matches(['\\', '/'])
        .replace('/', "\\")
        .to_lowercase()
}

/// Split a `;`-separated Windows PATH into trimmed, non-empty entries.
#[cfg(any(windows, test))]
fn split_path(raw: &str) -> Vec<String> {
    raw.split(';')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Append `dir` to `raw` unless an entry matching it (case-insensitively,
/// ignoring trailing separators) is already present.
///
/// Returns `None` when no change is needed so the caller leaves the registry
/// value untouched.
#[cfg(any(windows, test))]
fn merge_path(raw: &str, dir: &str) -> Option<String> {
    let mut entries = split_path(raw);
    let key = entry_key(dir);
    if entries.iter().any(|entry| entry_key(entry) == key) {
        return None;
    }
    let dir = dir.trim();
    if dir.is_empty() {
        return None;
    }
    entries.push(dir.to_owned());
    Some(entries.join(";"))
}

/// Remove every entry matching `dir` (case-insensitively, ignoring trailing
/// separators) while preserving the order of all other entries.
///
/// Returns `None` when no entry matched.
#[cfg(any(windows, test))]
fn remove_from_path(raw: &str, dir: &str) -> Option<String> {
    let mut entries = split_path(raw);
    let key = entry_key(dir);
    let before = entries.len();
    entries.retain(|entry| entry_key(entry) != key);
    if entries.len() == before {
        None
    } else {
        Some(entries.join(";"))
    }
}

#[cfg(not(windows))]
pub fn run(remove: bool) -> i32 {
    let _ = remove;
    eprintln!(
        "{}",
        usage("__path is only supported on Windows").display_message()
    );
    EXIT_USAGE
}

#[cfg(windows)]
mod windows_impl {
    use super::{merge_path, remove_from_path};
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_EXPAND_SZ, REG_SZ,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
    };

    const ENVIRONMENT_KEY: &str = "Environment";
    const PATH_VALUE: &str = "Path";

    fn wide(text: &str) -> Vec<u16> {
        OsStr::new(text).encode_wide().chain(Some(0)).collect()
    }

    /// Decode a raw REG_SZ / REG_EXPAND_SZ buffer up to its first NUL.
    fn decode_reg_sz(bytes: &[u8]) -> String {
        let units: Vec<u16> = (0..bytes.len() / 2)
            .map(|i| u16::from_le_bytes([bytes[i * 2], bytes[i * 2 + 1]]))
            .collect();
        let end = units
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(units.len());
        String::from_utf16_lossy(&units[..end])
    }

    /// Encode a string as a NUL-terminated UTF-16LE buffer for RegSetValueExW.
    fn encode_reg_sz(text: &str) -> Vec<u8> {
        let mut units: Vec<u16> = OsStr::new(text).encode_wide().collect();
        units.push(0);
        units.iter().flat_map(|unit| unit.to_le_bytes()).collect()
    }

    /// Open `HKCU\Environment` for reading and writing, creating it if missing.
    unsafe fn open_environment_key() -> Result<HKEY, u32> {
        let subkey = wide(ENVIRONMENT_KEY);
        let mut key: HKEY = std::ptr::null_mut();
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_READ | KEY_SET_VALUE,
            &mut key,
        );
        if status == ERROR_SUCCESS {
            return Ok(key);
        }
        if status != ERROR_FILE_NOT_FOUND {
            return Err(status);
        }
        let status = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_READ | KEY_SET_VALUE,
            std::ptr::null(),
            &mut key,
            std::ptr::null_mut(),
        );
        if status == ERROR_SUCCESS {
            Ok(key)
        } else {
            Err(status)
        }
    }

    /// Read the raw (unexpanded) `Path` value and its registry type.
    /// A missing value is reported as an empty REG_EXPAND_SZ.
    unsafe fn read_path(key: HKEY) -> Result<(String, u32), u32> {
        let name = wide(PATH_VALUE);
        let mut value_type: u32 = 0;
        let mut len: u32 = 0;
        let status = RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null(),
            &mut value_type,
            std::ptr::null_mut(),
            &mut len,
        );
        if status == ERROR_FILE_NOT_FOUND {
            return Ok((String::new(), REG_EXPAND_SZ));
        }
        if status != ERROR_SUCCESS {
            return Err(status);
        }
        let mut bytes = vec![0u8; len as usize];
        let status = RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null(),
            &mut value_type,
            bytes.as_mut_ptr(),
            &mut len,
        );
        if status != ERROR_SUCCESS {
            return Err(status);
        }
        bytes.truncate(len as usize);
        Ok((decode_reg_sz(&bytes), value_type))
    }

    unsafe fn write_path(key: HKEY, value: &str, value_type: u32) -> Result<(), u32> {
        let name = wide(PATH_VALUE);
        let bytes = encode_reg_sz(value);
        let status = RegSetValueExW(
            key,
            name.as_ptr(),
            0,
            value_type,
            bytes.as_ptr(),
            bytes.len() as u32,
        );
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(status)
        }
    }

    /// Tell running processes (and new ones) that the user environment changed.
    unsafe fn broadcast_environment_change() {
        let environment = wide("Environment");
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            environment.as_ptr() as isize,
            SMTO_ABORTIFHUNG,
            5000,
            std::ptr::null_mut(),
        );
    }

    /// Read, edit and write `Path` under an already-open environment key.
    unsafe fn apply_update(key: HKEY, exe_dir: &str, remove: bool) -> Result<bool, u32> {
        let (raw, found_type) = read_path(key)?;
        let next = if remove {
            remove_from_path(&raw, exe_dir)
        } else {
            merge_path(&raw, exe_dir)
        };
        let Some(next) = next else {
            return Ok(false);
        };
        // Keep REG_EXPAND_SZ when present; preserve REG_SZ when the value was
        // REG_SZ; create missing values as REG_EXPAND_SZ.
        let value_type = match found_type {
            REG_EXPAND_SZ => REG_EXPAND_SZ,
            REG_SZ => REG_SZ,
            _ if raw.is_empty() => REG_EXPAND_SZ,
            _ => REG_SZ,
        };
        write_path(key, &next, value_type)?;
        broadcast_environment_change();
        Ok(true)
    }

    fn update_user_path(remove: bool) -> Result<bool, u32> {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(|dir| dir.to_string_lossy().into_owned()))
            .ok_or(1u32)?;
        if exe_dir.is_empty() {
            return Err(1u32);
        }
        unsafe {
            let key = open_environment_key()?;
            let result = apply_update(key, &exe_dir, remove);
            RegCloseKey(key);
            result
        }
    }

    pub fn run(remove: bool) -> i32 {
        match update_user_path(remove) {
            Ok(_) => 0,
            Err(code) => {
                // Only print a numeric status: never echo registry contents.
                eprintln!("zylra-cli __path: could not update user PATH (error {code})");
                1
            }
        }
    }
}

#[cfg(windows)]
pub fn run(remove: bool) -> i32 {
    windows_impl::run(remove)
}

#[cfg(test)]
mod tests {
    use super::{merge_path, remove_from_path, split_path};

    #[test]
    fn split_path_trims_and_drops_empty_entries() {
        assert_eq!(
            split_path(" C:\\Apps\\Zylra ; ; D:\\Tools\\ ;"),
            vec!["C:\\Apps\\Zylra", "D:\\Tools\\"]
        );
        assert!(split_path("").is_empty());
        assert!(split_path(";;;").is_empty());
    }

    #[test]
    fn merge_path_is_case_insensitive_and_ignores_trailing_separators() {
        let raw = "C:\\Windows\\System32;C:\\Program Files\\App\\;%USERPROFILE%\\bin";
        assert_eq!(merge_path(raw, "c:\\program files\\app"), None);
        assert_eq!(merge_path(raw, "C:\\Program Files\\App\\\\"), None);
        assert_eq!(merge_path("c:/apps/zylra", "C:\\Apps\\Zylra"), None);
        assert_eq!(
            merge_path("C:\\Users\\Ärger\\bin", "c:\\users\\ärger\\bin"),
            None
        );
        assert_eq!(
            merge_path(raw, "C:\\Apps\\Zylra"),
            Some(
                "C:\\Windows\\System32;C:\\Program Files\\App\\;%USERPROFILE%\\bin;C:\\Apps\\Zylra"
                    .to_string()
            )
        );
        assert_eq!(
            merge_path("", "C:\\Apps\\Zylra"),
            Some("C:\\Apps\\Zylra".into())
        );
        assert_eq!(
            merge_path(";;", "C:\\Apps\\Zylra\\"),
            Some("C:\\Apps\\Zylra\\".into())
        );
        assert_eq!(merge_path(raw, "   "), None);
    }

    #[test]
    fn remove_from_path_preserves_order_and_is_idempotent() {
        let raw = "C:\\Windows;C:\\Apps\\Zylra\\;C:\\Tools;c:/apps/zylra;D:\\Data";
        assert_eq!(
            remove_from_path(raw, "C:\\APPS\\ZYLRA"),
            Some("C:\\Windows;C:\\Tools;D:\\Data".to_string())
        );
        assert_eq!(remove_from_path(raw, "C:\\Missing"), None);
        assert_eq!(
            remove_from_path("C:\\Apps\\Zylra;", "C:\\Apps\\Zylra"),
            Some(String::new())
        );
        assert_eq!(remove_from_path("", "C:\\Apps\\Zylra"), None);
    }
}
