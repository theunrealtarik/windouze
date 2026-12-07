use super::error::*;
use super::sys::*;
use crate::types::*;

use std::path::{Path, PathBuf};

use windows_api::Win32::Foundation::S_OK;

type Result<T> = std::result::Result<T, DismError>;

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DismLogLevel {
    Errors = 0,
    ErrorsAndWarnings = 1,
    ErrorsWarningsAndInfo = 2,
}

struct DismArray<T>(*mut T);

impl<T> Drop for DismArray<T> {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = DismDelete(self.0 as *mut core::ffi::c_void);
            };
        }
    }
}

// dism
#[derive(Debug)]
pub struct DISM;

impl Drop for DISM {
    fn drop(&mut self) {
        unsafe {
            let _ = DismShutdown();
        }
    }
}

impl DISM {
    pub fn new() -> Result<Self> {
        todo!()
    }

    pub fn initialize(
        log_level: DismLogLevel,
        log_file_path: Option<&Path>,
        scratch_dir: Option<&Path>,
    ) -> Result<()> {
        if unsafe {
            DismInitialize(
                log_level as i32,
                match &log_file_path {
                    Some(p) => {
                        let this = p.widen_path();
                        PCWSTR(this.as_ptr())
                    }
                    None => PCWSTR::null(),
                },
                match &scratch_dir {
                    Some(p) => {
                        let this = p.widen_path();
                        PCWSTR(this.as_ptr())
                    }
                    None => PCWSTR::null(),
                },
            )
        }
        .is_err()
        {
            return Err(DismError::InitializeFailed(std::io::Error::last_os_error()));
        }

        Ok(())
    }

    pub fn get_mounted_image_info(&self) -> Result<Vec<MountedImage>> {
        let mut raw_info = std::ptr::null_mut::<DismMountedImageInfoRaw>();
        let mut raw_count = 0;

        let handle = unsafe { DismGetMountedImageInfo(&mut raw_info, &mut raw_count) };
        let _guard = DismArray(raw_info);

        if handle != S_OK {
            return Err(DismError::GetMountedImageInfoFailed(handle));
        }

        if raw_info.is_null() || raw_count == 0 {
            return Ok(Vec::new());
        }

        let entries = unsafe { std::slice::from_raw_parts(raw_info, raw_count as usize) };
        entries
            .iter()
            .map(|e| {
                let mount_path = e.mount_path;
                let image_path = e.image_file_path;
                Ok(MountedImage {
                    image_path: PathBuf::from(unsafe { mount_path.to_string()? }),
                    mount_path: PathBuf::from(unsafe { image_path.to_string()? }),
                    index: e.image_index.into(),
                    mode: e.mount_mode.into(),
                    status: e.mount_status.into(),
                })
            })
            .collect::<Result<Vec<_>>>()
    }
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, num_enum::FromPrimitive)]
pub enum MountMode {
    ReadOnly = 0,
    #[num_enum(default)]
    ReadWrite = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, num_enum::IntoPrimitive, num_enum::FromPrimitive)]
#[repr(i32)]
pub enum MountStatus {
    Ok = 0,
    NeedsRemount = 1,
    #[default]
    Invalid = 2,
}

#[derive(Debug)]
pub struct MountedImage {
    pub mount_path: PathBuf,
    pub image_path: PathBuf,
    pub index: ImageIndex,
    pub mode: MountMode,
    pub status: MountStatus,
}

impl MountedImage {
    pub fn unmount(&self) -> Result<()> {
        let handle = unsafe {
            DismUnmountImage(
                PCWSTR::from_raw(self.mount_path.widen_path().as_ptr()),
                0,
                HANDLE(std::ptr::null_mut()),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if handle != S_OK {
            return Err(DismError::UnmountImageFailed(handle));
        }
        Ok(())
    }
}
