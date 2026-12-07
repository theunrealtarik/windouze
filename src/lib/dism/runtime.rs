use super::error::*;
use super::sys::*;
use crate::dism::session::DISMSession;
use crate::macros::*;
use crate::types::*;

use std::path::{Path, PathBuf};
use std::ptr::addr_of;

use windows_api::Win32::Foundation::S_OK;

// dism
impl Drop for DISM {
    fn drop(&mut self) {
        unsafe {
            let _ = DismShutdown();
        }
    }
}

impl DISM {
    pub fn new() -> Result<Self> {
        Self::initialize(DismLogLevel::ErrorsWarningsAndInfo, None, None)
    }

    pub fn initialize(
        log_level: DismLogLevel,
        log_file_path: Option<&Path>,
        scratch_dir: Option<&Path>,
    ) -> Result<Self> {
        let log_file_path = log_file_path.map(|path| path.widen_path());
        let scratch_dir = scratch_dir.map(|path| path.widen_path());
        // SAFETY: Optional path buffers remain alive for the duration of the call.
        let handle = unsafe {
            DismInitialize(
                log_level as i32,
                log_file_path
                    .as_ref()
                    .map_or(PCWSTR::null(), |path| PCWSTR::from_raw(path.as_ptr())),
                scratch_dir
                    .as_ref()
                    .map_or(PCWSTR::null(), |path| PCWSTR::from_raw(path.as_ptr())),
            )
        };
        if handle.is_err() {
            return Err(DismError::InitializeFailed(std::io::Error::last_os_error()));
        }

        Ok(Self { _initialized: () })
    }

    pub fn start_session(
        &self,
        image_path: impl AsRef<Path>,
        windows_directory: Option<&Path>,
        system_drive: Option<&Path>,
    ) -> Result<DISMSession<'_>> {
        DISMSession::new(self, image_path, windows_directory, system_drive)
    }

    pub fn mount_image(
        &self,
        image_file_path: impl AsRef<Path>,
        mount_path: impl AsRef<Path>,
        image_index: ImageIndex,
        flags: ImageMountFlags,
    ) -> Result<MountedDismImage<'_>> {
        let image_file_path = image_file_path.as_ref().widen_path();
        let mount_path = mount_path.as_ref().to_path_buf();
        let wide_mount_path = mount_path.widen_path();

        // SAFETY: Both path buffers remain alive for the call; optional event and callback pointers are null.
        let handle = unsafe {
            DismMountImage(
                PCWSTR::from_raw(image_file_path.as_ptr()),
                PCWSTR::from_raw(wide_mount_path.as_ptr()),
                image_index.get(),
                PCWSTR::null(),
                DismImageIdentifier::Index,
                flags.bits(),
                HANDLE(std::ptr::null_mut()),
                None,
                std::ptr::null_mut(),
            )
        };
        if handle.is_err() {
            return Err(DismError::MountImageFailed(handle));
        }

        Ok(MountedDismImage {
            runtime: self,
            mount_path,
            mounted: true,
        })
    }

    pub fn unmount_image(
        &mut self,
        mount_path: impl AsRef<Path>,
        action: ImageUnmountAction,
    ) -> Result<()> {
        unmount_image_at(mount_path.as_ref(), action)
    }

    pub fn get_mounted_image_info(&self) -> Result<Vec<MountedImage>> {
        let mut raw_info = std::ptr::null_mut::<DismMountedImageInfoRaw>();
        let mut raw_count = 0;

        // SAFETY: Output pointers refer to local variables initialized for the DISM call.
        let handle = unsafe { DismGetMountedImageInfo(&mut raw_info, &mut raw_count) };
        let _guard = DismArray(raw_info);

        if handle != S_OK {
            return Err(DismError::GetMountedImageInfoFailed(handle));
        }

        if raw_count == 0 {
            return Ok(Vec::new());
        }
        if raw_info.is_null() {
            return Err(DismError::InvalidDismOutput("mounted image array"));
        }

        // SAFETY: DISM returned a non-null allocation containing `raw_count` entries.
        let entries = unsafe { std::slice::from_raw_parts(raw_info, raw_count as usize) };
        entries
            .iter()
            .map(|e| {
                let mount_path = read_raw_field!(e, mount_path);
                let image_path = read_raw_field!(e, image_file_path);
                Ok(MountedImage {
                    // SAFETY: DISM-owned strings remain valid until the allocation guard is dropped.
                    mount_path: PathBuf::from(unsafe { mount_path.to_string()? }),
                    // SAFETY: DISM-owned strings remain valid until the allocation guard is dropped.
                    image_path: PathBuf::from(unsafe { image_path.to_string()? }),
                    index: read_raw_field!(e, image_index).into(),
                    mode: MountMode::from(read_raw_field!(e, mount_mode)),
                    status: MountStatus::from(read_raw_field!(e, mount_status)),
                })
            })
            .collect::<Result<Vec<_>>>()
    }

    pub fn get_image_info(&self, image_file_path: impl AsRef<Path>) -> Result<Vec<ImageInfo>> {
        let image_file_path = image_file_path.as_ref().widen_path();
        let mut image_info = std::ptr::null_mut();
        let mut count = 0;
        // SAFETY: The input path outlives the call, and output pointers refer to local variables.
        let handle = unsafe {
            DismGetImageInfo(
                PCWSTR::from_raw(image_file_path.as_ptr()),
                &mut image_info,
                &mut count,
            )
        };
        let _guard = DismArray(image_info);

        if handle.is_err() {
            return Err(DismError::GetImageInfoFailed(handle));
        }
        if count == 0 {
            return Ok(Vec::new());
        }
        if image_info.is_null() {
            return Err(DismError::InvalidDismOutput("image info array"));
        }

        // SAFETY: DISM returned a non-null allocation containing `count` image-info entries.
        unsafe { std::slice::from_raw_parts(image_info, count as usize) }
            .iter()
            .map(|raw| {
                // SAFETY: Each element is initialized DISM-owned memory.
                ImageInfo::try_from(unsafe { std::ptr::read_unaligned(raw) })
            })
            .collect()
    }
}

impl MountedDismImage<'_> {
    pub fn mount_path(&self) -> &Path {
        &self.mount_path
    }

    pub fn start_session(
        &self,
        windows_directory: Option<&Path>,
        system_drive: Option<&Path>,
    ) -> Result<DISMSession<'_>> {
        self.runtime
            .start_session(&self.mount_path, windows_directory, system_drive)
    }

    pub fn unmount(&mut self, action: ImageUnmountAction) -> Result<()> {
        if !self.mounted {
            return Err(DismError::ImageAlreadyUnmounted);
        }
        // A failed call can leave mount state uncertain; do not make Drop retry it.
        self.mounted = false;
        unmount_image_at(&self.mount_path, action)
    }
}

impl Drop for MountedDismImage<'_> {
    fn drop(&mut self) {
        if self.mounted
            && let Err(error) = unmount_image_at(&self.mount_path, ImageUnmountAction::Discard)
        {
            eprintln!(
                "Failed to discard and unmount image at {}: {error}",
                self.mount_path.display()
            );
        }
    }
}

fn unmount_image_at(mount_path: &Path, action: ImageUnmountAction) -> Result<()> {
    let mount_path = mount_path.widen_path();
    // SAFETY: The mount-path buffer remains alive for the call; optional event and callback pointers are null.
    let handle = unsafe {
        DismUnmountImage(
            PCWSTR::from_raw(mount_path.as_ptr()),
            action.flags(),
            HANDLE(std::ptr::null_mut()),
            None,
            std::ptr::null_mut(),
        )
    };
    if handle.is_err() {
        return Err(DismError::UnmountImageFailed(handle));
    }
    Ok(())
}

#[derive(Debug)]
pub struct DISM {
    _initialized: (),
}

#[derive(Debug)]
pub struct MountedDismImage<'runtime> {
    runtime: &'runtime DISM,
    mount_path: PathBuf,
    mounted: bool,
}

#[derive(Debug)]
pub struct MountedImage {
    pub mount_path: PathBuf,
    pub image_path: PathBuf,
    pub index: ImageIndex,
    pub mode: MountMode,
    pub status: MountStatus,
}

#[derive(Debug, Clone, getset::Getters)]
pub struct ImageInfo {
    pub image_type: ImageType,
    pub image_index: ImageIndex,
    pub image_name: String,
    pub image_description: String,
    pub image_size: u64,
    pub architecture: u32,
    pub product_name: String,
    pub edition_id: String,
    pub installation_type: String,
    pub hal: String,
    pub product_type: String,
    pub product_suite: String,
    pub major_version: u32,
    pub minor_version: u32,
    pub build: u32,
    pub sp_build: u32,
    pub sp_level: u32,
    pub bootable: ImageBootable,
    pub system_root: String,
    pub languages: Vec<String>,
    pub default_language_index: u32,
    pub customized_info: Option<WimCustomizedInfo>,
}

impl TryFrom<DismImageInfoRaw> for ImageInfo {
    type Error = DismError;

    fn try_from(raw: DismImageInfoRaw) -> std::result::Result<Self, Self::Error> {
        let language = read_raw_field!(raw, language);
        let language_count = read_raw_field!(raw, language_count);
        let customized_info = read_raw_field!(raw, customized_info);
        let languages = if language_count == 0 {
            Vec::new()
        } else if language.is_null() {
            return Err(DismError::InvalidDismOutput("image language array"));
        } else {
            // SAFETY: The language array belongs to the DISM-owned image-info allocation.
            unsafe { std::slice::from_raw_parts(language, language_count as usize) }
                .iter()
                .map(|language| {
                    // SAFETY: Each language string remains valid until the caller frees the root allocation.
                    unsafe {
                        addr_of!(language.value)
                            .read_unaligned()
                            .to_string()
                            .map_err(DismError::from)
                    }
                })
                .collect::<Result<Vec<_>>>()?
        };
        let customized_info = if customized_info.is_null() {
            None
        } else {
            // SAFETY: The optional customized-info record is nested in the DISM-owned image-info allocation.
            Some(WimCustomizedInfo::try_from(unsafe {
                customized_info.read_unaligned()
            })?)
        };

        Ok(Self {
            image_type: ImageType::from(read_raw_field!(raw, image_type)),
            image_index: read_raw_field!(raw, image_index).into(),
            image_name: read_string!(raw, image_name),
            image_description: read_string!(raw, image_description),
            image_size: read_raw_field!(raw, image_size),
            architecture: read_raw_field!(raw, architecture),
            product_name: read_string!(raw, product_name),
            edition_id: read_string!(raw, edition_id),
            installation_type: read_string!(raw, installation_type),
            hal: read_string!(raw, hal),
            product_type: read_string!(raw, product_type),
            product_suite: read_string!(raw, product_suite),
            major_version: read_raw_field!(raw, major_version),
            minor_version: read_raw_field!(raw, minor_version),
            build: read_raw_field!(raw, build),
            sp_build: read_raw_field!(raw, sp_build),
            sp_level: read_raw_field!(raw, sp_level),
            bootable: ImageBootable::from(read_raw_field!(raw, bootable)),
            system_root: read_string!(raw, system_root),
            languages,
            default_language_index: read_raw_field!(raw, default_language_index),
            customized_info,
        })
    }
}

#[derive(Debug, Clone, getset::Getters)]
pub struct WimCustomizedInfo {
    pub size: u32,
    pub directory_count: u32,
    pub file_count: u32,
    pub created_time: Option<time::PlainDateTime>,
    pub modified_time: Option<time::PlainDateTime>,
}

impl TryFrom<DismWimCustomizedInfoRaw> for WimCustomizedInfo {
    type Error = DismError;

    fn try_from(raw: DismWimCustomizedInfoRaw) -> std::result::Result<Self, Self::Error> {
        Ok(Self {
            size: read_raw_field!(raw, size),
            directory_count: read_raw_field!(raw, directory_count),
            file_count: read_raw_field!(raw, file_count),
            created_time: read_raw_field!(raw, created_time).try_into()?,
            modified_time: read_raw_field!(raw, modified_time).try_into()?,
        })
    }
}

struct DismArray<T>(*mut T);

impl<T> Drop for DismArray<T> {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: This pointer came from a DISM API output allocation and is freed exactly once.
            unsafe {
                let _ = DismDelete(self.0 as *mut core::ffi::c_void);
            };
        }
    }
}

type Result<T> = std::result::Result<T, DismError>;

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DismLogLevel {
    Errors = 0,
    ErrorsAndWarnings = 1,
    ErrorsWarningsAndInfo = 2,
}

bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ImageMountFlags: u32 {
        const READ_WRITE = DISM_MOUNT_READWRITE;
        const READ_ONLY = DISM_MOUNT_READONLY;
        const OPTIMIZE = DISM_MOUNT_OPTIMIZE;
        const CHECK_INTEGRITY = DISM_MOUNT_CHECK_INTEGRITY;
        const SUPPORT_EA = DISM_MOUNT_SUPPORT_EA;
    }
}

bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ImageCommitFlags: u32 {
        const GENERATE_INTEGRITY = DISM_COMMIT_GENERATE_INTEGRITY;
        const APPEND = DISM_COMMIT_APPEND;
        const SUPPORT_EA = DISM_COMMIT_SUPPORT_EA;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageUnmountAction {
    Commit,
    Discard,
}

impl ImageUnmountAction {
    fn flags(self) -> u32 {
        match self {
            Self::Commit => DISM_COMMIT_IMAGE,
            Self::Discard => DISM_DISCARD_IMAGE,
        }
    }
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, num_enum::FromPrimitive)]
pub enum MountMode {
    #[num_enum(default)]
    ReadWrite = 0,
    ReadOnly = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, num_enum::IntoPrimitive, num_enum::FromPrimitive)]
#[repr(i32)]
pub enum MountStatus {
    Ok = 0,
    NeedsRemount = 1,
    #[default]
    Invalid = 2,
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, num_enum::FromPrimitive)]
pub enum ImageType {
    #[num_enum(default)]
    Unsupported = -1,
    Wim = 0,
    Vhd = 1,
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, num_enum::FromPrimitive)]
pub enum ImageBootable {
    Yes = 0,
    No = 1,
    #[num_enum(default)]
    Unknown = 2,
}
