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

#[cfg(test)]
mod tests {
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegDeleteKeyW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ,
        REG_VALUE_TYPE, RRF_RT_ANY,
    };

    use super::{delete_user_value, set_user_string, wide};

    /// A key of its own under `HKEY_CURRENT_USER`, deleted when the test ends.
    struct ScratchKey(String);

    impl Drop for ScratchKey {
        fn drop(&mut self) {
            let key = wide(&self.0);
            // SAFETY: the key name is NUL-terminated and outlives the call.
            unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, key.as_ptr()) };
        }
    }

    /// The type and text of a value, or the Windows error.
    fn read(key: &str, name: &str) -> Result<(REG_VALUE_TYPE, String), u32> {
        let (key, name) = (wide(key), wide(name));
        let mut kind: REG_VALUE_TYPE = 0;
        let mut data = vec![0u16; 1024];
        let mut bytes = (data.len() * 2) as u32;
        // SAFETY: the strings are NUL-terminated; `data` holds `bytes` writable bytes and
        // `kind` and `bytes` are writable.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_ANY,
                &mut kind,
                data.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(status);
        }
        let units = &data[..bytes as usize / 2];
        let text = units.split(|&unit| unit == 0).next().unwrap_or_default();
        Ok((kind, String::from_utf16_lossy(text)))
    }

    fn key_exists(key: &str) -> bool {
        let key = wide(key);
        let mut handle: HKEY = std::ptr::null_mut();
        // SAFETY: the key name is NUL-terminated and `handle` is writable.
        let status =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, key.as_ptr(), 0, KEY_READ, &mut handle) };
        if status == ERROR_SUCCESS {
            // SAFETY: the handle was just opened and is closed once.
            unsafe { windows_sys::Win32::System::Registry::RegCloseKey(handle) };
        }
        status != ERROR_FILE_NOT_FOUND
    }

    #[test]
    fn a_run_value_is_written_as_text_and_deleted_twice_without_traces() {
        let key = format!(r"Software\Dongleless-registry-test-{}", std::process::id());
        let scratch = ScratchKey(key.clone());
        let command = r#""C:\Users\someone\AppData\Local\Dongleless\Dongleless.exe""#;

        set_user_string(&key, "Dongleless", command).unwrap();
        assert_eq!(read(&key, "Dongleless"), Ok((REG_SZ, command.to_owned())));

        delete_user_value(&key, "Dongleless").unwrap();
        delete_user_value(&key, "Dongleless").unwrap();
        assert_eq!(read(&key, "Dongleless"), Err(ERROR_FILE_NOT_FOUND));

        drop(scratch);
        assert!(!key_exists(&key));
    }
}
