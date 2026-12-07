// refer to wimgapi.h

mod metadata;
mod sys;

use std::{
    ffi::c_void,
    io,
    marker::PhantomData,
    path::{Path, PathBuf},
    ptr::NonNull,
};

use crate::types::*;
use metadata::*;
use sys::*;

type Result<T> = std::result::Result<T, WimError>;

#[derive(Debug, thiserror::Error)]
pub enum WimError {
    #[error("Failed to create WIM file: {0}")]
    CreateFileError(io::Error),
    #[error("Failed to set temporary path: {0}")]
    SetTemporaryPathError(io::Error),
    #[error("Failed to close WIM handle: {0}")]
    CloseHandleError(io::Error),

    #[error("Failed to load image: {0}")]
    LoadImageError(io::Error),
    #[error("Invalid image index: {0}")]
    ImageIndexError(String),
    #[error("Failed to mount image: {0}")]
    ImageMountError(io::Error),
    #[error("Failed to get image information: {0}")]
    ReadImageInfo(io::Error),

    #[error("I/O error: {0}")]
    IoError(#[from] io::Error),

    #[error("Deserialization failed")]
    DeError(#[from] quick_xml::de::DeError),
}

bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct MountFlags: u32 {
        const VERIFY = 0x0000_0002;
        const NO_DIRECTORY_ACL= 0x0000_0010;
        const NO_FILE_ACL = 0x0000_0020;
        const NO_REPARSE_POINT_FIX = 0x0000_0100;
        const READ_ONLY = 0x0000_0200;
    }
}

bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct WimAccess: u32 {
        const READ = 0x8000_0000; // WIM_GENERIC_READ
        const MOUNT = 0x2000_0000; // WIM_GENERIC_MOUNT
    }
}

static WIM_OPEN_EXISTING: u32 = 3; // WIM_OPEN_EXISTING

#[derive(Debug)]
pub struct Wim {
    handle: NonNull<c_void>,
    tempdir: tempfile::TempDir,
}

impl Wim {
    pub fn handle(&self) -> NonNull<c_void> {
        self.handle
    }

    pub fn open(path: impl AsRef<Path>, flags: WimAccess) -> Result<Self> {
        let tempdir = tempfile::tempdir()?;
        let mut path = path.as_ref().widen_path();

        let handle = unsafe {
            sys::WIMCreateFile(
                PWSTR(path.as_mut_ptr()),
                flags.bits(),
                WIM_OPEN_EXISTING,
                0,
                0,
                std::ptr::null_mut(),
            )
        };
        let handle = NonNull::new(handle.0)
            .ok_or_else(|| WimError::CreateFileError(io::Error::last_os_error()))?;

        let wim = Wim { handle, tempdir };
        let temporary_path = wim.tempdir.path().widen_path();

        if !unsafe {
            sys::WIMSetTemporaryPath(HANDLE(wim.handle.as_ptr()), PCWSTR(temporary_path.as_ptr()))
        }
        .as_bool()
        {
            return Err(WimError::SetTemporaryPathError(io::Error::last_os_error()));
        }

        Ok(wim)
    }

    pub fn images_count(&self) -> u32 {
        unsafe { WIMGetImageCount(HANDLE(self.handle.as_ptr())) }
    }

    pub fn load_image(&self, index: impl Into<ImageIndex>) -> Result<LoadedImage<'_>> {
        let index = index.into();
        if !index.is_valid() {
            return Err(WimError::ImageIndexError(format!(
                "Invalid image index: {}",
                index
            )));
        }

        let handle = unsafe { sys::WIMLoadImage(HANDLE(self.handle.as_ptr()), index.get()) };
        let handle = NonNull::new(handle.0)
            .ok_or_else(|| WimError::LoadImageError(io::Error::last_os_error()))?;

        let mut buffer: PVOID = std::ptr::null_mut();
        let mut buffer_size: u32 = 0;

        if !unsafe {
            sys::WIMGetImageInformation(HANDLE(handle.as_ptr()), &mut buffer, &mut buffer_size)
        }
        .as_bool()
        {
            return Err(WimError::ReadImageInfo(io::Error::last_os_error()));
        }

        let units =
            unsafe { std::slice::from_raw_parts(buffer.cast::<u16>(), (buffer_size / 2) as usize) };
        let xml = String::from_utf16_lossy(units)
            .trim_start_matches('\u{feff}')
            .to_owned();

        let info = quick_xml::de::from_str::<WimImageMetadata>(&xml)?;

        Ok(LoadedImage {
            handle,
            index,
            info,
            _wim: PhantomData,
        })
    }

    pub fn mount_image(
        &self,
        index: impl Into<ImageIndex>,
        mount_path: impl AsRef<Path>,
        flags: MountFlags,
    ) -> Result<MountedImage<'_>> {
        let image = self.load_image(index)?;
        let mount_path = mount_path.as_ref().to_path_buf();
        let wide_mount_path = &mount_path.widen_path();

        if !unsafe {
            WIMMountImageHandle(
                HANDLE(image.handle.as_ptr()),
                PCWSTR(wide_mount_path.as_ptr()),
                flags.bits(),
            )
        }
        .as_bool()
        {
            return Err(WimError::ImageMountError(io::Error::last_os_error()));
        }

        Ok(MountedImage { image, mount_path })
    }

    pub fn unmount_image(&self) -> Result<()> {
        if !unsafe { WIMUnmountImageHandle(HANDLE(self.handle.as_ptr()), 0) }.as_bool() {
            return Err(WimError::ImageMountError(io::Error::last_os_error()));
        }

        Ok(())
    }

    pub fn load_all_images(&self) -> Result<Vec<LoadedImage<'_>>> {
        let mut images: Vec<LoadedImage> = Vec::new();

        for i in 1..=self.images_count() {
            let image_idx = ImageIndex::new(i);
            images.push(self.load_image(image_idx)?);
        }

        Ok(images)
    }
}

impl Drop for Wim {
    fn drop(&mut self) {
        unsafe {
            let _ = sys::WIMCloseHandle(HANDLE(self.handle.as_ptr()));
        }
    }
}

#[derive(Debug)]
pub struct LoadedImage<'wim> {
    handle: NonNull<c_void>,
    index: ImageIndex,
    info: WimImageMetadata,
    _wim: PhantomData<&'wim Wim>,
}

impl LoadedImage<'_> {
    pub fn index(&self) -> ImageIndex {
        self.index
    }

    pub fn info(&self) -> &WimImageMetadata {
        &self.info
    }
}

impl Drop for LoadedImage<'_> {
    fn drop(&mut self) {
        unsafe {
            let _ = sys::WIMCloseHandle(HANDLE(self.handle.as_ptr()));
        }
    }
}

pub struct MountedImage<'wim> {
    image: LoadedImage<'wim>,
    mount_path: PathBuf,
}

impl Drop for MountedImage<'_> {
    fn drop(&mut self) {
        if !unsafe { WIMUnmountImageHandle(HANDLE(self.image.handle.as_ptr()), 0) }.as_bool() {
            eprintln!(
                "Failed to unmount image from {}: {}",
                self.mount_path.display(),
                io::Error::last_os_error()
            );
        }
    }
}
