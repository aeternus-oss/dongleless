//! Values under `HKEY_CURRENT_USER`.

use std::io;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn checked(status: WIN32_ERROR, what: &str) -> io::Result<()> {
    if status == ERROR_SUCCESS {
        return Ok(());
    }
    let error = io::Error::from_raw_os_error(status as i32);
    Err(io::Error::new(error.kind(), format!("{what}: {error}")))
}

/// Writes the string `value` named `name` under `key`, creating the key when needed.
pub fn set_user_string(key: &str, name: &str, value: &str) -> io::Result<()> {
    let (key, name, data) = (wide(key), wide(name), wide(value));
    let bytes = u32::try_from(data.len() * 2)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "the value is too long"))?;
    // SAFETY: the key and name are NUL-terminated and `data` holds `bytes` readable bytes,
    // its terminator included, as REG_SZ wants.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            data.as_ptr().cast(),
            bytes,
        )
    };
    checked(status, "Cannot write the registry value")
}

/// Deletes the value named `name` under `key`; a value that is already gone is fine.
pub fn delete_user_value(key: &str, name: &str) -> io::Result<()> {
    let (key, name) = (wide(key), wide(name));
    // SAFETY: the key and name are NUL-terminated UTF-16 strings that outlive the call.
    let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    checked(status, "Cannot delete the registry value")
}
