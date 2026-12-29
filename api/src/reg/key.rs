use std::{collections::HashMap, marker::PhantomData};

use bitflags::bitflags;
use windows::{
    Win32::{
        Foundation::WIN32_ERROR,
        System::Registry::{
            HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_CONFIG, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
            HKEY_USERS, REG_OPTION_NON_VOLATILE, REG_SAM_FLAGS, REG_VALUE_TYPE, RegCloseKey,
            RegCreateKeyExW, RegDeleteKeyW, RegDeleteValueW, RegEnumKeyExW, RegEnumValueW,
            RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
        },
    },
    core::{PCWSTR, PWSTR},
};

use crate::reg::{RegistryError, RegistryValue};

bitflags! {
    /// Permissions requested when opening or creating a registry key.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct RegistryAccess: u32 {
        const QUERY_VALUE = 0x0001;
        const SET_VALUE = 0x0002;
        const CREATE_SUBKEY = 0x0004;
        const ENUMERATE_SUBKEYS = 0x0008;
        const NOTIFY = 0x0010;
        const CREATE_LINK = 0x0020;
        const DELETE = 0x0001_0000;
        const READ_CONTROL = 0x0002_0000;
        const WRITE_DAC = 0x0004_0000;
        const WRITE_OWNER = 0x0008_0000;
        const READ = 0x0002_0019;
        const WRITE = 0x0002_0006;
        const READ_WRITE = 0x0002_001f;
        const ALL_ACCESS = 0x000f_003f;
    }
}

/// A predefined Windows registry root.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegistryRoot {
    ClassesRoot,
    CurrentUser,
    LocalMachine,
    Users,
    CurrentConfig,
}

impl RegistryRoot {
    pub(crate) fn raw(self) -> HKEY {
        match self {
            Self::ClassesRoot => HKEY_CLASSES_ROOT,
            Self::CurrentUser => HKEY_CURRENT_USER,
            Self::LocalMachine => HKEY_LOCAL_MACHINE,
            Self::Users => HKEY_USERS,
            Self::CurrentConfig => HKEY_CURRENT_CONFIG,
        }
    }
}

/// An owned registry key handle. Child keys borrow their parent for their lifetime.
pub struct RegistryKey<'parent> {
    handle: HKEY,
    owned: bool,
    _parent: PhantomData<&'parent ()>,
}

impl std::fmt::Debug for RegistryKey<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RegistryKey")
            .field("owned", &self.owned)
            .finish_non_exhaustive()
    }
}

impl RegistryKey<'static> {
    /// Open a path below a predefined registry root.
    pub fn open(
        root: RegistryRoot,
        path: &str,
        access: RegistryAccess,
    ) -> Result<Self, RegistryError> {
        open_raw(root.raw(), path, access)
    }

    /// Create a path below a predefined registry root.
    pub fn create(
        root: RegistryRoot,
        path: &str,
        access: RegistryAccess,
    ) -> Result<Self, RegistryError> {
        create_raw(root.raw(), path, access)
    }

    /// Return whether a path exists below a predefined registry root.
    pub fn exists(root: RegistryRoot, path: &str) -> Result<bool, RegistryError> {
        match Self::open(root, path, RegistryAccess::READ) {
            Ok(_) => Ok(true),
            Err(error) if error.is_not_found() => Ok(false),
            Err(error) => Err(error),
        }
    }
}

impl RegistryKey<'_> {
    /// Close this key immediately and return any `RegCloseKey` error.
    ///
    /// If closing fails, `Drop` makes one final best-effort attempt.
    pub fn close(mut self) -> Result<(), RegistryError> {
        self.close_handle()
    }

    fn close_handle(&mut self) -> Result<(), RegistryError> {
        if !self.owned {
            return Ok(());
        }

        // SAFETY: this wrapper uniquely owns the key handle.
        check_status("RegCloseKey", unsafe { RegCloseKey(self.handle) })?;
        self.owned = false;
        Ok(())
    }

    /// Open a relative subkey. The returned handle cannot outlive this key.
    pub fn open_subkey(
        &self,
        path: &str,
        access: RegistryAccess,
    ) -> Result<RegistryKey<'_>, RegistryError> {
        open_raw(self.handle, path, access)
    }

    /// Create a relative subkey. The returned handle cannot outlive this key.
    pub fn create_subkey(
        &self,
        path: &str,
        access: RegistryAccess,
    ) -> Result<RegistryKey<'_>, RegistryError> {
        create_raw(self.handle, path, access)
    }

    /// Return whether a relative subkey exists.
    pub fn subkey_exists(&self, path: &str) -> Result<bool, RegistryError> {
        match self.open_subkey(path, RegistryAccess::READ) {
            Ok(_) => Ok(true),
            Err(error) if error.is_not_found() => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Delete a relative subkey. Windows only deletes keys with no subkeys.
    pub fn delete_subkey(&self, path: &str) -> Result<(), RegistryError> {
        let path = wide(path, "registry key path")?;
        // SAFETY: self owns a valid key handle and path is NUL-terminated for this call.
        check_status("RegDeleteKeyW", unsafe {
            RegDeleteKeyW(self.handle, pcwstr(&path))
        })
    }

    /// Enumerate immediate child key names.
    pub fn subkeys(&self) -> Result<Vec<String>, RegistryError> {
        let mut names = Vec::new();
        let mut index = 0_u32;

        loop {
            let mut capacity = 256_usize;
            loop {
                let mut name = vec![0_u16; capacity];
                let mut name_length =
                    u32::try_from(capacity).map_err(|_| RegistryError::ValueTooLarge)?;

                // SAFETY: the name buffer is writable, its capacity is supplied, and the
                // handle remains valid for the duration of this call.
                let status = unsafe {
                    RegEnumKeyExW(
                        self.handle,
                        index,
                        Some(pwstr(&mut name)),
                        &mut name_length,
                        None,
                        None,
                        None,
                        None,
                    )
                };
                if status.0 == 259 {
                    return Ok(names);
                }

                if status.0 == 234 {
                    capacity = next_capacity(capacity, name_length as usize)?;
                    continue;
                }

                check_status("RegEnumKeyExW", status)?;
                name.truncate(name_length as usize);
                names.push(String::from_utf16(&name)?);
                break;
            }

            index = index.checked_add(1).ok_or(RegistryError::TooManyEntries)?;
        }
    }

    /// Read and convert a named value, including the default value when `name` is empty.
    ///
    /// The requested type must implement `TryFrom<RegistryValue>`.
    pub fn get_value<T>(&self, name: &str) -> Result<T, RegistryError>
    where
        T: TryFrom<RegistryValue>,
        RegistryError: From<T::Error>,
    {
        let name = wide(name, "registry value name")?;
        let mut type_code = REG_VALUE_TYPE(0);
        let mut data_length = 0_u32;

        // SAFETY: the handle is valid, output pointers are writable, and the name is
        // NUL-terminated and remains alive for the call.
        let status = unsafe {
            RegQueryValueExW(
                self.handle,
                pcwstr(&name),
                None,
                Some(&mut type_code),
                None,
                Some(&mut data_length),
            )
        };
        if status.0 != 0 && status.0 != 234 {
            return Err(RegistryError::from_status("RegQueryValueExW", status.0));
        }

        let mut data = vec![0_u8; data_length as usize];
        loop {
            let mut actual_length =
                u32::try_from(data.len()).map_err(|_| RegistryError::ValueTooLarge)?;
            // SAFETY: the output buffer is writable for `actual_length` bytes (or null
            // when empty), and all other pointers remain valid for this call.
            let status = unsafe {
                RegQueryValueExW(
                    self.handle,
                    pcwstr(&name),
                    None,
                    Some(&mut type_code),
                    (!data.is_empty()).then_some(data.as_mut_ptr()),
                    Some(&mut actual_length),
                )
            };
            if status.0 == 234 {
                data.resize(next_capacity(data.len(), actual_length as usize)?, 0);
                continue;
            }

            check_status("RegQueryValueExW", status)?;
            data.truncate(actual_length as usize);
            return Ok(RegistryValue::from_raw(type_code.0, &data)?.try_into()?);
        }
    }

    /// Create or replace a named value, including the default value when `name` is empty.
    pub fn set_value(&self, name: &str, value: &RegistryValue) -> Result<(), RegistryError> {
        let name = wide(name, "registry value name")?;
        let (type_code, data) = value.to_raw()?;
        let _data_length = u32::try_from(data.len()).map_err(|_| RegistryError::ValueTooLarge)?;

        // SAFETY: the handle is valid, the value name is NUL-terminated, and the data
        // slice remains valid for the duration of this call.
        check_status("RegSetValueExW", unsafe {
            RegSetValueExW(
                self.handle,
                pcwstr(&name),
                None,
                REG_VALUE_TYPE(type_code),
                Some(&data),
            )
        })?;
        Ok(())
    }

    /// Delete a named value, including the default value when `name` is empty.
    pub fn delete_value(&self, name: &str) -> Result<(), RegistryError> {
        let name = wide(name, "registry value name")?;
        // SAFETY: self owns a valid key handle and name is NUL-terminated for this call.
        check_status("RegDeleteValueW", unsafe {
            RegDeleteValueW(self.handle, pcwstr(&name))
        })
    }

    /// Enumerate values by name. The default value has an empty name.
    pub fn values(&self) -> Result<HashMap<String, RegistryValue>, RegistryError> {
        let mut values = HashMap::new();
        let mut index = 0_u32;

        loop {
            let mut name_capacity = 256_usize;
            let mut data_capacity = 0_usize;
            loop {
                let mut name = vec![0_u16; name_capacity];
                let mut data = vec![0_u8; data_capacity];
                let mut name_length =
                    u32::try_from(name_capacity).map_err(|_| RegistryError::ValueTooLarge)?;
                let mut data_length =
                    u32::try_from(data_capacity).map_err(|_| RegistryError::ValueTooLarge)?;
                let mut type_code = 0_u32;

                // SAFETY: both buffers are writable for their supplied capacities and all
                // pointers remain valid for this call.
                let status = unsafe {
                    RegEnumValueW(
                        self.handle,
                        index,
                        Some(pwstr(&mut name)),
                        &mut name_length,
                        None,
                        Some(&mut type_code),
                        (!data.is_empty()).then_some(data.as_mut_ptr()),
                        Some(&mut data_length),
                    )
                };
                if status.0 == 259 {
                    return Ok(values);
                }

                if status.0 == 234 {
                    name_capacity = next_capacity(name_capacity, name_length as usize)?;
                    data_capacity = next_capacity(data_capacity, data_length as usize)?;
                    continue;
                }

                check_status("RegEnumValueW", status)?;
                if data_length as usize > data.len() {
                    data_capacity = next_capacity(data_capacity, data_length as usize)?;
                    continue;
                }

                name.truncate(name_length as usize);
                data.truncate(data_length as usize);
                let name = String::from_utf16(&name)?;
                let value = RegistryValue::from_raw(type_code, &data).map_err(|source| {
                    RegistryError::ValueDecode {
                        name: name.clone(),
                        type_code,
                        data_length: data.len(),
                        source: Box::new(source),
                    }
                })?;
                values.insert(name, value);
                break;
            }

            index = index.checked_add(1).ok_or(RegistryError::TooManyEntries)?;
        }
    }
}

impl Drop for RegistryKey<'_> {
    fn drop(&mut self) {
        let _ = self.close_handle();
    }
}

pub(super) fn open_raw<'parent>(
    parent: HKEY,
    path: &str,
    access: RegistryAccess,
) -> Result<RegistryKey<'parent>, RegistryError> {
    let path = wide(path, "registry key path")?;
    let mut handle = HKEY(std::ptr::null_mut());
    // SAFETY: the parent handle is valid, the output handle pointer is writable, and
    // the path buffer is NUL-terminated and alive for the duration of the call.
    check_status("RegOpenKeyExW", unsafe {
        RegOpenKeyExW(
            parent,
            pcwstr(&path),
            None,
            REG_SAM_FLAGS(access.bits()),
            &mut handle,
        )
    })?;
    RegistryKey::from_owned_handle(handle)
}

pub(super) fn create_raw<'parent>(
    parent: HKEY,
    path: &str,
    access: RegistryAccess,
) -> Result<RegistryKey<'parent>, RegistryError> {
    let path = wide(path, "registry key path")?;
    let mut handle = HKEY(std::ptr::null_mut());
    // SAFETY: the parent handle is valid, the output handle pointer is writable, and
    // the path buffer is NUL-terminated and alive for the duration of the call.
    check_status("RegCreateKeyExW", unsafe {
        RegCreateKeyExW(
            parent,
            pcwstr(&path),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            REG_SAM_FLAGS(access.bits()),
            None,
            &mut handle,
            None,
        )
    })?;
    RegistryKey::from_owned_handle(handle)
}

impl<'parent> RegistryKey<'parent> {
    fn from_owned_handle(handle: HKEY) -> Result<Self, RegistryError> {
        if handle.0.is_null() {
            return Err(RegistryError::NullHandle);
        }

        Ok(Self {
            handle,
            owned: true,
            _parent: PhantomData,
        })
    }
}

pub(super) fn wide(value: &str, context: &'static str) -> Result<Vec<u16>, RegistryError> {
    if value.contains('\0') {
        return Err(RegistryError::InvalidName { context });
    }

    Ok(value.encode_utf16().chain(std::iter::once(0)).collect())
}

pub(super) fn pcwstr(value: &[u16]) -> PCWSTR {
    PCWSTR::from_raw(value.as_ptr())
}

fn pwstr(value: &mut [u16]) -> PWSTR {
    PWSTR::from_raw(value.as_mut_ptr())
}

fn next_capacity(current: usize, required: usize) -> Result<usize, RegistryError> {
    let next = current
        .saturating_mul(2)
        .max(required.saturating_add(1))
        .max(1);
    if next > u32::MAX as usize {
        return Err(RegistryError::ValueTooLarge);
    }

    Ok(next)
}

pub(super) fn check_status(call: &'static str, status: WIN32_ERROR) -> Result<(), RegistryError> {
    if status.0 == 0 {
        Ok(())
    } else {
        Err(RegistryError::from_status(call, status.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enumerates_values_after_a_null_data_probe() -> Result<(), Box<dyn std::error::Error>> {
        let parent = RegistryKey::open(
            RegistryRoot::CurrentUser,
            "Software",
            RegistryAccess::ALL_ACCESS,
        )?;
        let name = format!("WindouzeRegistryApiTest_{}", std::process::id());
        let key = parent.create_subkey(&name, RegistryAccess::ALL_ACCESS)?;
        key.set_value("DwordValue", &RegistryValue::Dword(42))?;
        key.set_value(
            "StringValue",
            &RegistryValue::String(String::from("C:\\Program Files")),
        )?;
        let values = key.values()?;
        let value: u32 = key.get_value("DwordValue")?;
        assert_eq!(value, 42);
        let value: String = key.get_value("StringValue")?;
        assert_eq!(value, "C:\\Program Files");
        drop(key);
        parent.delete_subkey(&name)?;

        assert_eq!(
            values,
            HashMap::from([
                (String::from("DwordValue"), RegistryValue::Dword(42)),
                (
                    String::from("StringValue"),
                    RegistryValue::String(String::from("C:\\Program Files"))
                )
            ])
        );
        Ok(())
    }
}
