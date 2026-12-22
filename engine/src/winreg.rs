//! A few small helpers around the Windows registry, built on windows-sys only.
//!
//! Keys are opened read-only. The one write, [`set_binary`], is used to turn a
//! startup item on or off the way Task Manager does, and only under HKEY_CURRENT_USER.

use std::ffi::c_void;

use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    REG_BINARY, REG_DWORD, REG_EXPAND_SZ, REG_SAM_FLAGS, REG_SZ, RegCloseKey, RegEnumKeyExW,
    RegEnumValueW, RegOpenKeyExW, RegQueryValueExW, RegSetKeyValueW,
};

/// The two registry hives AllClean reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Root {
    CurrentUser,
    LocalMachine,
}

impl Root {
    fn handle(self) -> HKEY {
        match self {
            Root::CurrentUser => HKEY_CURRENT_USER,
            Root::LocalMachine => HKEY_LOCAL_MACHINE,
        }
    }
}

/// Which copy of a key to read on 64-bit Windows, where 32-bit programs get their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Default,
    Bits64,
    Bits32,
}

impl View {
    fn flag(self) -> REG_SAM_FLAGS {
        match self {
            View::Default => 0,
            View::Bits64 => KEY_WOW64_64KEY,
            View::Bits32 => KEY_WOW64_32KEY,
        }
    }
}

/// The longest value name the registry allows, plus the ending zero.
const MAX_VALUE_NAME: usize = 16_384;
/// The longest key name the registry allows, plus the ending zero.
const MAX_KEY_NAME: usize = 256;

/// A value read from the registry.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Binary(Vec<u8>),
    Number(u32),
    Other,
}

/// An open registry key, closed when dropped.
pub struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the handle came from RegOpenKeyExW and is closed only here.
        unsafe { RegCloseKey(self.0) };
    }
}

/// Text as a zero-ended UTF-16 string for the Windows API.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

fn decode(kind: u32, bytes: &[u8]) -> Value {
    match kind {
        REG_SZ | REG_EXPAND_SZ => {
            let units: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            Value::Text(from_wide(&units))
        }
        REG_BINARY => Value::Binary(bytes.to_vec()),
        REG_DWORD => match bytes.first_chunk::<4>() {
            Some(word) => Value::Number(u32::from_le_bytes(*word)),
            None => Value::Other,
        },
        _ => Value::Other,
    }
}

impl Key {
    /// Opens `path` under `root` for reading.
    pub fn open(root: Root, path: &str, view: View) -> Option<Key> {
        let path = wide(path);
        let mut handle: HKEY = std::ptr::null_mut();
        // SAFETY: `path` is zero-ended and `handle` is a valid place for the result.
        let status = unsafe {
            RegOpenKeyExW(
                root.handle(),
                path.as_ptr(),
                0,
                KEY_READ | view.flag(),
                &mut handle,
            )
        };
        (status == ERROR_SUCCESS).then_some(Key(handle))
    }

    /// The names of the keys right under this one.
    pub fn subkeys(&self) -> Vec<String> {
        let mut names = Vec::new();
        for index in 0u32.. {
            let mut buffer = vec![0u16; MAX_KEY_NAME];
            let mut length = buffer.len() as u32;
            // SAFETY: the buffer holds `length` UTF-16 units; the optional outputs are null.
            let status = unsafe {
                RegEnumKeyExW(
                    self.0,
                    index,
                    buffer.as_mut_ptr(),
                    &mut length,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if status != ERROR_SUCCESS {
                break;
            }
            names.push(from_wide(&buffer[..length as usize]));
        }
        names
    }

    /// Every value of this key with its name.
    pub fn values(&self) -> Vec<(String, Value)> {
        let mut values = Vec::new();
        for index in 0u32.. {
            match self.value_at(index) {
                Some(entry) => values.push(entry),
                None => break,
            }
        }
        values
    }

    fn value_at(&self, index: u32) -> Option<(String, Value)> {
        let mut data = vec![0u8; 1024];
        loop {
            let mut name = vec![0u16; MAX_VALUE_NAME];
            let mut name_length = name.len() as u32;
            let mut kind = 0u32;
            let mut data_length = data.len() as u32;
            // SAFETY: both buffers are as long as the lengths passed with them.
            let status = unsafe {
                RegEnumValueW(
                    self.0,
                    index,
                    name.as_mut_ptr(),
                    &mut name_length,
                    std::ptr::null(),
                    &mut kind,
                    data.as_mut_ptr(),
                    &mut data_length,
                )
            };
            if status == ERROR_MORE_DATA && (data_length as usize) > data.len() {
                data.resize(data_length as usize, 0);
                continue;
            }
            if status != ERROR_SUCCESS {
                return None;
            }
            let name = from_wide(&name[..name_length as usize]);
            return Some((name, decode(kind, &data[..data_length as usize])));
        }
    }

    /// One value by name.
    pub fn value(&self, name: &str) -> Option<Value> {
        let name = wide(name);
        let mut data = vec![0u8; 1024];
        loop {
            let mut kind = 0u32;
            let mut length = data.len() as u32;
            // SAFETY: `name` is zero-ended and `data` holds `length` bytes.
            let status = unsafe {
                RegQueryValueExW(
                    self.0,
                    name.as_ptr(),
                    std::ptr::null(),
                    &mut kind,
                    data.as_mut_ptr(),
                    &mut length,
                )
            };
            if status == ERROR_MORE_DATA && (length as usize) > data.len() {
                data.resize(length as usize, 0);
                continue;
            }
            if status != ERROR_SUCCESS {
                return None;
            }
            return Some(decode(kind, &data[..length as usize]));
        }
    }

    /// A text value by name.
    pub fn text(&self, name: &str) -> Option<String> {
        match self.value(name)? {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }
}

/// Writes a binary value under HKEY_CURRENT_USER, making the key if it is missing.
/// Returns the Windows error code on failure.
pub fn set_binary(path: &str, name: &str, data: &[u8]) -> Result<(), u32> {
    let path = wide(path);
    let name = wide(name);
    // SAFETY: both strings are zero-ended and `data` holds `data.len()` bytes.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            path.as_ptr(),
            name.as_ptr(),
            REG_BINARY,
            data.as_ptr() as *const c_void,
            data.len() as u32,
        )
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(status)
    }
}
