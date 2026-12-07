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
use getset::Getters;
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
    #[error("Failed to set image information: {0}")]
    WriteImageInfo(io::Error),
    #[error("Failed to remount image: {0}")]
    RemountImageError(io::Error),
    #[error("Failed to get mounted image information: {0}")]
    GetMountedImageInfoError(io::Error),
    #[error("Failed to get mounted image handles: {0}")]
    GetMountedImageHandleError(io::Error),
    #[error("Failed to delete image mounts: {0}")]
    DeleteImageMountsError(io::Error),
    #[error("Failed to commit mounted image: {0}")]
    CommitImageError(io::Error),
    #[error("Failed to export image: {0}")]
    ExportImageError(io::Error),
    #[error("Failed to set boot image: {0}")]
    SetBootImageError(io::Error),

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
    pub struct DeleteMountFlags: u32 {
        const ALL = 0x0000_0001;
    }
}

bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct CommitFlags: u32 {
        const APPEND = 0x0000_0001;
        const VERIFY = 0x0000_0002;
        const NO_DIRECTORY_ACL = 0x0000_0010;
        const NO_FILE_ACL = 0x0000_0020;
        const NO_REPARSE_POINT_FIX = 0x0000_0100;
    }
}

bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ExportFlags: u32 {
        const ALLOW_DUPLICATES = 0x0000_0001;
        const ONLY_RESOURCES = 0x0000_0002;
        const ONLY_METADATA = 0x0000_0004;
        const VERIFY_SOURCE = 0x0000_0008;
        const VERIFY_DESTINATION = 0x0000_0010;
    }
}

bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct WimAccess: u32 {
        const READ = 0x8000_0000; // WIM_GENERIC_READ
        const WRITE = 0x4000_0000; // WIM_GENERIC_WRITE
        const MOUNT = 0x2000_0000; // WIM_GENERIC_MOUNT
    }
}

static WIM_OPEN_EXISTING: u32 = 3; // WIM_OPEN_EXISTING
static WIM_CREATE_ALWAYS: u32 = 2; // WIM_CREATE_ALWAYS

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

    pub fn create(path: impl AsRef<Path>, compression: WimCompressionType) -> Result<Self> {
        let tempdir = tempfile::tempdir()?;
        let mut path = path.as_ref().widen_path();

        let handle = unsafe {
            sys::WIMCreateFile(
                PWSTR(path.as_mut_ptr()),
                WimAccess::WRITE.bits(),
                WIM_CREATE_ALWAYS,
                0,
                compression.value(),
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

        let buffer = ImageInformationBuffer::new(buffer);
        if !buffer_size.is_multiple_of(2) {
            return Err(WimError::ReadImageInfo(io::Error::new(
                io::ErrorKind::InvalidData,
                "WIM returned a non-word-aligned Unicode image information buffer",
            )));
        }
        // SAFETY: WIMGAPI returns a live LocalAlloc buffer for the reported byte length.
        // The guard below releases it after the UTF-16 XML has been copied.
        let units = unsafe {
            std::slice::from_raw_parts(buffer.as_ptr().cast::<u16>(), (buffer_size / 2) as usize)
        };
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

    pub fn load_all_images(&self) -> Result<Vec<LoadedImage<'_>>> {
        let mut images: Vec<LoadedImage> = Vec::new();

        for i in 1..=self.images_count() {
            let image_idx = ImageIndex::new(i);
            images.push(self.load_image(image_idx)?);
        }

        Ok(images)
    }

    pub fn set_image_information(&self, xml: &str) -> Result<()> {
        set_image_information(HANDLE(self.handle.as_ptr()), xml)
    }

    pub fn set_boot_image(&self, index: u32) -> Result<()> {
        if !unsafe { sys::WIMSetBootImage(HANDLE(self.handle.as_ptr()), index) }.as_bool() {
            return Err(WimError::SetBootImageError(io::Error::last_os_error()));
        }
        Ok(())
    }

    pub fn remount_image(mount_path: impl AsRef<Path>) -> Result<()> {
        let mount_path = mount_path.as_ref().widen_path();
        if !unsafe { sys::WIMRemountImage(PCWSTR(mount_path.as_ptr()), 0) }.as_bool() {
            return Err(WimError::RemountImageError(io::Error::last_os_error()));
        }
        Ok(())
    }

    pub fn get_mounted_image_handle(
        mount_path: impl AsRef<Path>,
        flags: MountFlags,
    ) -> Result<MountedImageHandles> {
        let mount_path = mount_path.as_ref().widen_path();
        let mut wim_handle = HANDLE::default();
        let mut image_handle = HANDLE::default();

        if !unsafe {
            sys::WIMGetMountedImageHandle(
                PCWSTR(mount_path.as_ptr()),
                flags.bits(),
                &mut wim_handle,
                &mut image_handle,
            )
        }
        .as_bool()
        {
            return Err(WimError::GetMountedImageHandleError(
                io::Error::last_os_error(),
            ));
        }

        let wim_handle = NonNull::new(wim_handle.0).ok_or_else(|| {
            WimError::GetMountedImageHandleError(io::Error::new(
                io::ErrorKind::InvalidData,
                "WIMGetMountedImageHandle returned a null WIM handle",
            ))
        })?;
        let image_handle = NonNull::new(image_handle.0).ok_or_else(|| {
            let _ = unsafe { sys::WIMCloseHandle(HANDLE(wim_handle.as_ptr())) };
            WimError::GetMountedImageHandleError(io::Error::new(
                io::ErrorKind::InvalidData,
                "WIMGetMountedImageHandle returned a null image handle",
            ))
        })?;

        Ok(MountedImageHandles {
            wim_handle,
            image_handle,
        })
    }

    pub fn get_mounted_image_info() -> Result<Vec<MountedImageInfo>> {
        let mut image_count = 0u32;
        let mut return_length = 0u32;

        let first = unsafe {
            sys::WIMGetMountedImageInfo(
                1,
                &mut image_count,
                std::ptr::null_mut(),
                0,
                &mut return_length,
            )
        }
        .as_bool();
        if !first {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(122) {
                return Err(WimError::GetMountedImageInfoError(error));
            }
        }

        if image_count == 0 {
            return Ok(Vec::new());
        }

        let mut buffer = vec![0u8; return_length as usize];
        image_count = 0;
        return_length = 0;

        if !unsafe {
            sys::WIMGetMountedImageInfo(
                1,
                &mut image_count,
                buffer.as_mut_ptr().cast::<c_void>(),
                buffer.len().try_into().unwrap_or(u32::MAX),
                &mut return_length,
            )
        }
        .as_bool()
        {
            return Err(WimError::GetMountedImageInfoError(
                io::Error::last_os_error(),
            ));
        }

        let size = std::mem::size_of::<WimMountInfoLevel1>();
        let count = usize::try_from(image_count).unwrap_or(0);
        if count > buffer.len() / size {
            return Err(WimError::GetMountedImageInfoError(io::Error::new(
                io::ErrorKind::InvalidData,
                "WIMGAPI returned an invalid mounted image count",
            )));
        }

        // SAFETY: The returned byte buffer is WIMGAPI-owned input storage large enough
        // for the reported count, and the count was bounded by the allocation length.
        let entries = unsafe {
            std::slice::from_raw_parts(buffer.as_ptr().cast::<WimMountInfoLevel1>(), count)
        };
        Ok(entries.iter().map(MountedImageInfo::from).collect())
    }

    pub fn delete_image_mounts(flags: DeleteMountFlags) -> Result<()> {
        if !unsafe { sys::WIMDeleteImageMounts(flags.bits()) }.as_bool() {
            return Err(WimError::DeleteImageMountsError(io::Error::last_os_error()));
        }
        Ok(())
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

    pub fn set_image_information(&self, xml: &str) -> Result<()> {
        set_image_information(HANDLE(self.handle.as_ptr()), xml)
    }

    pub fn export_to(&self, destination: &Wim, flags: ExportFlags) -> Result<()> {
        if !unsafe {
            sys::WIMExportImage(
                HANDLE(self.handle.as_ptr()),
                HANDLE(destination.handle.as_ptr()),
                flags.bits(),
            )
        }
        .as_bool()
        {
            return Err(WimError::ExportImageError(io::Error::last_os_error()));
        }
        Ok(())
    }
}

impl Drop for LoadedImage<'_> {
    fn drop(&mut self) {
        unsafe {
            let _ = sys::WIMCloseHandle(HANDLE(self.handle.as_ptr()));
        }
    }
}

fn set_image_information(handle: WimHandle, xml: &str) -> Result<()> {
    let mut buffer = xml.encode_utf16().collect::<Vec<_>>();
    let size = u32::try_from(buffer.len().saturating_mul(2)).map_err(|error| {
        WimError::WriteImageInfo(io::Error::new(io::ErrorKind::InvalidInput, error))
    })?;

    // SAFETY: The UTF-16 buffer remains live and aligned for the complete FFI call.
    if !unsafe { sys::WIMSetImageInformation(handle, buffer.as_mut_ptr().cast::<c_void>(), size) }
        .as_bool()
    {
        return Err(WimError::WriteImageInfo(io::Error::last_os_error()));
    }

    Ok(())
}

#[derive(Debug)]
struct ImageInformationBuffer {
    ptr: PVOID,
}

impl ImageInformationBuffer {
    fn new(ptr: PVOID) -> Self {
        Self { ptr }
    }

    fn as_ptr(&self) -> PVOID {
        self.ptr
    }
}

impl Drop for ImageInformationBuffer {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            // SAFETY: WIMGAPI documents this pointer as memory allocated for LocalFree.
            unsafe {
                let _ = sys::LocalFree(self.ptr);
            }
        }
    }
}

#[derive(Debug, Getters)]
pub struct MountedImage<'wim> {
    #[getset(get = "pub")]
    image: LoadedImage<'wim>,
    #[getset(get = "pub")]
    mount_path: PathBuf,
}

impl MountedImage<'_> {
    pub fn commit(&self, flags: CommitFlags) -> Result<Option<CommittedImageHandle>> {
        let mut new_handle = HANDLE::default();
        let output = if flags.contains(CommitFlags::APPEND) {
            &mut new_handle as *mut HANDLE
        } else {
            std::ptr::null_mut()
        };

        if !unsafe {
            sys::WIMCommitImageHandle(HANDLE(self.image.handle.as_ptr()), flags.bits(), output)
        }
        .as_bool()
        {
            return Err(WimError::CommitImageError(io::Error::last_os_error()));
        }

        if !flags.contains(CommitFlags::APPEND) {
            return Ok(None);
        }

        let handle = NonNull::new(new_handle.0).ok_or_else(|| {
            WimError::CommitImageError(io::Error::new(
                io::ErrorKind::InvalidData,
                "WIMCommitImageHandle did not return the appended image handle",
            ))
        })?;
        Ok(Some(CommittedImageHandle { handle }))
    }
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

#[derive(Debug)]
pub struct MountedImageHandles {
    wim_handle: NonNull<c_void>,
    image_handle: NonNull<c_void>,
}

impl MountedImageHandles {
    pub fn wim_handle(&self) -> WimHandle {
        HANDLE(self.wim_handle.as_ptr())
    }

    pub fn image_handle(&self) -> ImgHandle {
        HANDLE(self.image_handle.as_ptr())
    }
}

impl Drop for MountedImageHandles {
    fn drop(&mut self) {
        unsafe {
            let _ = sys::WIMCloseHandle(HANDLE(self.image_handle.as_ptr()));
            let _ = sys::WIMCloseHandle(HANDLE(self.wim_handle.as_ptr()));
        }
    }
}

#[derive(Debug)]
pub struct CommittedImageHandle {
    handle: NonNull<c_void>,
}

impl CommittedImageHandle {
    pub fn handle(&self) -> ImgHandle {
        HANDLE(self.handle.as_ptr())
    }
}

impl Drop for CommittedImageHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = sys::WIMCloseHandle(HANDLE(self.handle.as_ptr()));
        }
    }
}

#[derive(Debug)]
pub struct MountedImageInfo {
    wim_path: PathBuf,
    mount_path: PathBuf,
    image_index: ImageIndex,
    mount_flags: MountFlags,
}

impl MountedImageInfo {
    pub fn wim_path(&self) -> &Path {
        &self.wim_path
    }

    pub fn mount_path(&self) -> &Path {
        &self.mount_path
    }

    pub fn image_index(&self) -> ImageIndex {
        self.image_index
    }

    pub fn mount_flags(&self) -> MountFlags {
        self.mount_flags
    }
}

impl From<&WimMountInfoLevel1> for MountedImageInfo {
    fn from(info: &WimMountInfoLevel1) -> Self {
        Self {
            wim_path: wide_to_path(&info.wim_path),
            mount_path: wide_to_path(&info.mount_path),
            image_index: ImageIndex::new(info.image_index),
            mount_flags: MountFlags::from_bits_truncate(info.mount_flags),
        }
    }
}

fn wide_to_path(buffer: &[u16]) -> PathBuf {
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    PathBuf::from(String::from_utf16_lossy(&buffer[..end]))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WimCompressionType {
    None,
    Xpress,
    Lzx,
    Lzms,
}

impl WimCompressionType {
    fn value(self) -> u32 {
        match self {
            Self::None => 0,
            Self::Xpress => 1,
            Self::Lzx => 2,
            Self::Lzms => 3,
        }
    }
}
