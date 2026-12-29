use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use windows::Win32::{
    Foundation::{ERROR_NOT_ALL_ASSIGNED, GetLastError, HANDLE, SetLastError, WIN32_ERROR},
    Security::{
        AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_BACKUP_NAME,
        SE_PRIVILEGE_ENABLED, SE_RESTORE_NAME, TOKEN_ACCESS_MASK, TOKEN_ADJUST_PRIVILEGES,
        TOKEN_PRIVILEGES, TOKEN_QUERY,
    },
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

use crate::reg::RegistryError;

/// A privilege required to load a hive under HKLM or HKU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistryPrivilege {
    Backup,
    Restore,
}

impl RegistryPrivilege {
    fn name(self) -> (&'static str, windows::core::PCWSTR) {
        match self {
            Self::Backup => ("SeBackupPrivilege", SE_BACKUP_NAME),
            Self::Restore => ("SeRestorePrivilege", SE_RESTORE_NAME),
        }
    }

    pub fn enable(self) -> Result<EnabledRegistryPrivilege, RegistryError> {
        let process = unsafe { GetCurrentProcess() };
        let access = TOKEN_ACCESS_MASK(TOKEN_ADJUST_PRIVILEGES.0 | TOKEN_QUERY.0);
        let mut raw_token = HANDLE(std::ptr::null_mut());

        unsafe { OpenProcessToken(process, access, &mut raw_token) }.map_err(|_| {
            RegistryError::from_status("OpenProcessToken", unsafe { GetLastError().0 })
        })?;

        if raw_token.0.is_null() {
            return Err(RegistryError::NullHandle);
        }

        // SAFETY: OpenProcessToken succeeded and transferred ownership of this valid token handle.
        let token = unsafe { OwnedHandle::from_raw_handle(raw_token.0) };

        let (name, privilege_name) = self.name();
        let mut luid = Default::default();
        // SAFETY: `privilege_name` is a static NUL-terminated Windows string and `luid` is writable.
        unsafe { LookupPrivilegeValueW(None, privilege_name, &mut luid) }.map_err(|_| {
            RegistryError::from_status("LookupPrivilegeValueW", unsafe { GetLastError().0 })
        })?;

        let mut previous_state = TOKEN_PRIVILEGES::default();
        let mut return_length = 0;
        let new_state = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: luid,
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };

        adjust_token_privileges(
            &token,
            &new_state,
            Some(&mut previous_state),
            Some(&mut return_length),
            name,
        )?;

        Ok(EnabledRegistryPrivilege {
            token,
            previous_state,
        })
    }
}

pub struct EnabledRegistryPrivilege {
    token: OwnedHandle,
    previous_state: TOKEN_PRIVILEGES,
}

impl Drop for EnabledRegistryPrivilege {
    fn drop(&mut self) {
        if self.previous_state.PrivilegeCount == 0 {
            return;
        }

        if let Err(error) = adjust_token_privileges(
            &self.token,
            &self.previous_state,
            None,
            None,
            "registry privilege",
        ) {
            eprintln!("Failed to restore registry privilege state: {error}");
        }
    }
}

fn adjust_token_privileges(
    token: &OwnedHandle,
    state: &TOKEN_PRIVILEGES,
    previous_state: Option<&mut TOKEN_PRIVILEGES>,
    return_length: Option<&mut u32>,
    privilege_name: &'static str,
) -> Result<(), RegistryError> {
    let token = HANDLE(token.as_raw_handle() as _);
    unsafe { SetLastError(WIN32_ERROR(0)) };
    let result = unsafe {
        AdjustTokenPrivileges(
            token,
            false,
            Some(state),
            std::mem::size_of::<TOKEN_PRIVILEGES>() as u32,
            previous_state.map(|state| state as *mut _),
            return_length.map(|length| length as *mut _),
        )
    };

    if result.is_err() {
        return Err(RegistryError::from_status(
            "AdjustTokenPrivileges",
            unsafe { GetLastError().0 },
        ));
    }

    let status = unsafe { GetLastError() };
    if status == ERROR_NOT_ALL_ASSIGNED {
        return Err(RegistryError::PrivilegeNotAssigned { privilege_name });
    }

    if status.0 != 0 {
        return Err(RegistryError::from_status(
            "AdjustTokenPrivileges",
            status.0,
        ));
    }

    Ok(())
}
