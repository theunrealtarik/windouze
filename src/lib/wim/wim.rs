use getset::Getters;
use std::io;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::Arc;

use super::error::WimError;
use super::flags::*;
use super::metadata::*;
use super::sys::*;

use crate::types::*;

type Result<T> = std::result::Result<T, WimError>;

/// Calls a BOOL-returning API; invocation sites must document the call's safety invariants.
macro_rules! wim_api_err {
    ($api:ident($($arg:expr),* $(,)?)) => {
        if !unsafe { $api($($arg),*).as_bool() } {
            return Err(WimError::Api {
                call: stringify!($api),
                source: io::Error::last_os_error(),
            });
        }
    };
}

struct WimAllocation(PVOID);

impl Drop for WimAllocation {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: WIMGetImageInformation allocates this buffer for LocalFree.
            unsafe {
                let _ = LocalFree(self.0);
            }
        }
    }
}

#[derive(Debug, Getters)]
pub struct Handle(#[getset(get = "pub")] NonNull<VOID>);

impl Handle {
    fn new(raw: HANDLE, call: &'static str) -> Result<Self> {
        NonNull::new(raw.0)
            .map(Self)
            .ok_or_else(|| WimError::last(call))
    }

    fn raw(&self) -> HANDLE {
        HANDLE(self.0.as_ptr())
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: this RAII wrapper uniquely owns the non-null WIMGAPI handle.
        let _ = unsafe { WIMCloseHandle(self.raw()) };
    }
}

#[derive(Debug, Clone, Getters)]
pub struct Wim {
    handle: Arc<Handle>,
    tempdir: Option<PathBuf>,
}

#[derive(Debug, Getters)]
pub struct LoadedImage {
    img_handle: Handle,
    wim_handle: Arc<Handle>,
}

#[derive(Debug, Getters)]
pub struct MountedImage {
    #[getset(get = "pub")]
    loaded_img: LoadedImage,
    #[getset(get = "pub")]
    mount_path: PathBuf,
}

// wim safe implementation
impl Wim {
    pub fn new(
        raw_handle: PVOID,
        tempdir: Option<impl AsRef<Path>>,
        _flags: AccessFlags,
    ) -> Result<Self> {
        Ok(Self {
            handle: Arc::new(Handle(
                NonNull::new(raw_handle).ok_or_else(|| WimError::last("WIMCreateFile"))?,
            )),
            tempdir: tempdir.map(|dir| dir.as_ref().to_path_buf()),
        })
    }

    pub fn raw(&self) -> PVOID {
        self.handle.get().as_ptr()
    }

    pub fn handle(&self) -> WimHandle {
        HANDLE(self.handle.get().as_ptr())
    }

    pub fn image_count(&self) -> u32 {
        // SAFETY: the live WIM handle is owned by self.
        unsafe { WIMGetImageCount(self.handle()) }
    }

    pub fn get_raw_wim_info(raw_handle: PVOID) -> Result<WimInfo> {
        let mut buff = WimInfoRaw::default();
        let buff_size = u32::try_from(std::mem::size_of::<WimInfoRaw>())?;

        // SAFETY: raw_handle is a valid WIM handle and buff is writable for buff_size bytes.
        wim_api_err!(WIMGetAttributes(HANDLE(raw_handle), &mut buff, buff_size));

        Ok(WimInfo::from(buff))
    }

    pub fn get_wim_info(&self) -> Result<WimInfo> {
        Self::get_raw_wim_info(self.raw())
    }

    pub fn from_raw(raw_handle: PVOID, tempdir: impl AsRef<Path>) -> Result<Wim> {
        let handle = Handle::new(HANDLE(raw_handle), "WIMCreateFile")?;
        Self::with_temporary_path(handle, tempdir)
    }

    fn with_temporary_path(handle: Handle, tempdir: impl AsRef<Path>) -> Result<Wim> {
        let tempdir = tempdir.as_ref().to_path_buf();
        let wide_tempdir = tempdir.widen_path();
        // SAFETY: the owned WIM handle is live and wide_tempdir remains alive for the call.
        wim_api_err!(WIMSetTemporaryPath(
            handle.raw(),
            PCWSTR(wide_tempdir.as_ptr())
        ));

        Ok(Wim {
            handle: Arc::new(handle),
            tempdir: Some(tempdir),
        })
    }

    pub fn from_handle(handle: Handle, tempdir: impl AsRef<Path>) -> Result<Wim> {
        Self::with_temporary_path(handle, tempdir)
    }

    pub fn create_file(
        wim_file: impl AsRef<Path>,
        tempdir: impl AsRef<Path>,
        access: AccessFlags,
        creation_disposition: CreationDisposition,
        compression: WimCompression,
    ) -> Result<Self> {
        let tempdir = tempdir.as_ref().to_path_buf();
        let wim_path = wim_file.as_ref().to_path_buf();
        let mut path = wim_path.widen_path();

        // SAFETY: path is a writable, NUL-terminated UTF-16 buffer for the duration of the call.
        let handle = unsafe {
            WIMCreateFile(
                PWSTR(path.as_mut_ptr()),
                access.bits(),
                creation_disposition as u32,
                0,
                compression.into(),
                std::ptr::null_mut(),
            )
        };

        if handle.0.is_null() {
            return Err(WimError::last("WIMCreateFile"));
        }

        match Self::from_raw(handle.0, tempdir) {
            Ok(wim) => Ok(wim),
            Err(operation) => {
                if creation_disposition == CreationDisposition::CreateNew {
                    if let Err(cleanup) = std::fs::remove_file(&wim_path) {
                        return Err(WimError::CleanupFailed {
                            operation: Box::new(operation),
                            cleanup,
                        });
                    }
                }
                Err(operation)
            }
        }
    }

    pub fn create_with_access(
        wim_file: impl AsRef<Path>,
        tempdir: impl AsRef<Path>,
        access: AccessFlags,
    ) -> Result<Self> {
        Self::create_file(
            wim_file,
            tempdir,
            access,
            CreationDisposition::CreateNew,
            WimCompression::None,
        )
    }

    pub fn open_file(
        wim_file: impl AsRef<Path>,
        tempdir: impl AsRef<Path>,
        access: AccessFlags,
    ) -> Result<Self> {
        Self::create_file(
            wim_file,
            tempdir,
            access,
            CreationDisposition::OpenExisting,
            WimCompression::None,
        )
    }

    /// load image
    pub fn load_image(&self, index: impl Into<ImageIndex>) -> Result<LoadedImage> {
        let index = index.into();
        if !index.is_valid() {
            return Err(WimError::InvalidImageIndex {
                index: index.get(),
                image_count: self.image_count(),
            });
        }

        // SAFETY: the source WIM handle is live and index is a 1-based image index.
        let img_handle = unsafe { WIMLoadImage(self.handle(), index.get()) };
        let img_handle = Handle::new(img_handle, "WIMLoadImage")?;

        let wim_handle = self.handle.clone();

        Ok(LoadedImage {
            img_handle,
            wim_handle,
        })
    }

    pub fn images(&self) -> Result<Vec<LoadedImage>> {
        (1..=self.image_count())
            .map(|index| self.load_image(index))
            .collect()
    }

    pub fn get_mounted_image(
        mount_path: impl AsRef<Path>,
        flags: WimFlags,
    ) -> Result<MountedImage> {
        let wide_mount_path = mount_path.as_ref().widen_path();
        let mut wim_handle = HANDLE::default();
        let mut image_handle = HANDLE::default();

        // SAFETY: wide_mount_path is NUL-terminated and both outputs are writable HANDLE slots.
        if !unsafe {
            WIMGetMountedImageHandle(
                PCWSTR(wide_mount_path.as_ptr()),
                flags.bits(),
                &mut wim_handle,
                &mut image_handle,
            )
        }
        .as_bool()
        {
            return Err(WimError::last("WIMGetMountedImageHandle"));
        }

        let wim_handle = Handle::new(wim_handle, "WIMGetMountedImageHandle")?;
        let img_handle = Handle::new(image_handle, "WIMGetMountedImageHandle")?;

        let mut raw_info = WimMountInfoLevel1Raw::default();
        let mut returned_bytes = 0u32;
        let buffer_size = u32::try_from(std::mem::size_of::<WimMountInfoLevel1Raw>())?;
        // SAFETY: img_handle is live and raw_info/returned_bytes are writable output buffers.
        let info_result = unsafe {
            WIMGetMountedImageInfoFromHandle(
                img_handle.raw(),
                1,
                (&mut raw_info as *mut WimMountInfoLevel1Raw).cast(),
                buffer_size,
                &mut returned_bytes,
            )
        };

        if !info_result.as_bool() {
            return Err(WimError::last("WIMGetMountedImageInfoFromHandle"));
        }

        if returned_bytes < buffer_size {
            return Err(WimError::Api {
                call: "WIMGetMountedImageInfoFromHandle",
                source: io::Error::new(
                    io::ErrorKind::InvalidData,
                    "WIMGAPI returned incomplete mount information",
                ),
            });
        }

        let loaded_img = LoadedImage::new(img_handle, Arc::new(wim_handle));
        Ok(MountedImage::new(loaded_img, mount_path))
    }

    pub fn get_boot_index(&self) -> Result<Option<ImageIndex>> {
        let wim_info = self.get_wim_info()?;
        let count = self.image_count();
        match wim_info.boot_index {
            None => Ok(None),
            Some(index) if index.get() <= count => Ok(Some(index)),
            Some(index) => Err(WimError::InvalidBootImageIndex {
                index: index.get(),
                image_count: count,
            }),
        }
    }

    pub fn set_boot_index(&self, index: Option<ImageIndex>) -> Result<()> {
        let index = index.map_or(0, |index| index.get());
        // SAFETY: self owns a live WIM handle; WIMGAPI uses zero for no boot image.
        wim_api_err!(WIMSetBootImage(self.handle(), index));
        Ok(())
    }

    /// Leaves the new destination without a boot image unless the selected source image is bootable.
    pub fn export_single_image(
        source_wim: impl AsRef<Path>,
        source_temp: impl AsRef<Path>,
        destination_wim: impl AsRef<Path>,
        destination_temp: impl AsRef<Path>,
        index: ImageIndex,
        compression: WimCompression,
        flags: ExportFlags,
    ) -> Result<WimExportResult> {
        let source = Self::open_file(source_wim, source_temp, AccessFlags::GENERIC_READ)?;
        source.export_image(index, destination_wim, destination_temp, compression, flags)
    }

    pub fn export_image(
        &self,
        index: ImageIndex,
        wim_dest: impl AsRef<Path>,
        tmp_dest: impl AsRef<Path>,
        compression: WimCompression,
        flags: ExportFlags,
    ) -> Result<WimExportResult> {
        let image_count = self.image_count();
        if !index.is_valid() || index.get() > image_count {
            return Err(WimError::InvalidImageIndex {
                index: index.get(),
                image_count,
            });
        }

        let path = wim_dest.as_ref().to_path_buf();
        let boot = self.get_boot_index()?;
        let destination = match Self::create_file(
            &path,
            tmp_dest.as_ref(),
            AccessFlags::GENERIC_READ | AccessFlags::GENERIC_WRITE,
            CreationDisposition::CreateNew,
            compression,
        ) {
            Ok(destination) => destination,
            Err(WimError::Api { source, .. }) if source.kind() == io::ErrorKind::AlreadyExists => {
                return Err(WimError::DestinationExists { path, source });
            }
            Err(error) => return Err(error),
        };

        let is_boot_image = boot == Some(index);
        let result = (|| {
            self.load_image(index)?.export_to(&destination, flags)?;
            if is_boot_image {
                destination.set_boot_index(Some(ImageIndex::new(1)))?;
            }
            Ok(WimExportResult {
                source_index: index,
                destination_index: ImageIndex::new(1),
                is_boot_image,
            })
        })();

        drop(destination);

        match result {
            Ok(export_result) => Ok(export_result),
            Err(operation) => {
                if let Err(cleanup) = std::fs::remove_file(&path) {
                    return Err(WimError::CleanupFailed {
                        operation: Box::new(operation),
                        cleanup,
                    });
                }
                Err(operation)
            }
        }
    }

    pub fn delete_image_mounts(flags: DeleteMountFlags) -> Result<()> {
        // SAFETY: delete_flags is a bitmask and does not contain borrowed pointers.
        wim_api_err!(WIMDeleteImageMounts(flags.bits()));
        Ok(())
    }
}

impl LoadedImage {
    pub fn new(img_handle: Handle, wim_handle: Arc<Handle>) -> Self {
        Self {
            img_handle,
            wim_handle,
        }
    }

    pub fn raw(&self) -> PVOID {
        self.img_handle.get().as_ptr()
    }

    pub fn handle(&self) -> ImgHandle {
        HANDLE(self.raw())
    }

    pub fn get_loaded_info(&self) -> Result<ImageMetaData> {
        let mut buff: PVOID = std::ptr::null_mut();
        let mut buff_size: u32 = 0;

        // SAFETY: self owns a live image handle and both output pointers are writable.
        let succeeded =
            unsafe { WIMGetImageInformation(self.handle(), &mut buff, &mut buff_size) }.as_bool();
        let _allocation = WimAllocation(buff);
        if !succeeded {
            return Err(WimError::last("WIMGetImageInformation"));
        }

        if buff.is_null() || buff_size == 0 {
            return Err(WimError::Api {
                call: "WIMGetImageInformation",
                source: io::Error::new(
                    io::ErrorKind::InvalidData,
                    "WIMGAPI returned an empty image information buffer",
                ),
            });
        }
        if !buff_size.is_multiple_of(2) {
            return Err(WimError::Api {
                call: "WIMGetImageInformation",
                source: io::Error::new(
                    io::ErrorKind::InvalidData,
                    "WIMGAPI returned a non-word-aligned Unicode image information buffer",
                ),
            });
        }

        // SAFETY: WIMGAPI returned buff_size bytes of aligned UTF-16 data.
        let units =
            unsafe { std::slice::from_raw_parts(buff.cast::<u16>(), (buff_size / 2) as usize) };
        let xml = String::from_utf16_lossy(units)
            .trim_start_matches('\u{feff}')
            .to_owned();

        Ok(quick_xml::de::from_str::<ImageMetaData>(&xml)?)
    }

    pub fn export_to(&self, wim_dest: &Wim, flags: ExportFlags) -> Result<()> {
        // SAFETY: self and wim_dest each keep their respective handles alive for this call.
        wim_api_err!(WIMExportImage(
            self.handle(),
            wim_dest.handle(),
            flags.bits()
        ));
        Ok(())
    }

    pub fn mount(self, path: impl AsRef<Path>, flags: MountFlags) -> Result<MountedImage> {
        let path = path.as_ref().to_path_buf();
        let wide_path = path.widen_path();

        // SAFETY: self owns a live image handle and wide_path is NUL-terminated for this call.
        wim_api_err!(WIMMountImageHandle(
            self.handle(),
            PCWSTR(wide_path.as_ptr()),
            flags.bits()
        ));

        Ok(MountedImage {
            loaded_img: self,
            mount_path: path,
        })
    }

    fn unmount(&self) -> Result<()> {
        // SAFETY: self owns the live loaded-image handle passed to WIMGAPI.
        wim_api_err!(WIMUnmountImageHandle(self.handle(), 0));

        Ok(())
    }
}

impl MountedImage {
    pub fn new(loaded_img: LoadedImage, mount_path: impl AsRef<Path>) -> Self {
        let mount_path = mount_path.as_ref().to_path_buf();
        Self {
            loaded_img,
            mount_path,
        }
    }

    pub fn attach(path: impl AsRef<Path>, flags: MountFlags) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let wide = path.widen_path();

        let mut wim_handle = HANDLE::default();
        let mut img_handle = HANDLE::default();

        // SAFETY: wide is NUL-terminated and both output HANDLE slots are writable.
        if !unsafe {
            WIMGetMountedImageHandle(
                PCWSTR(wide.as_ptr()),
                flags.bits(),
                &mut wim_handle,
                &mut img_handle,
            )
        }
        .as_bool()
        {
            return Err(WimError::last("WIMGetMountedImageHandle"));
        }

        let wim_handle = Handle::new(wim_handle, "WIMGetMountedImageHandle")?;
        let img_handle = Handle::new(img_handle, "WIMGetMountedImageHandle")?;

        Ok(MountedImage {
            loaded_img: LoadedImage::new(img_handle, Arc::new(wim_handle)),
            mount_path: path.to_path_buf(),
        })
    }

    pub fn commit(&self, flags: CommitFlags) -> Result<Option<Handle>> {
        let mut new_handle = HANDLE::default();
        let output = if flags.contains(CommitFlags::APPEND) {
            &mut new_handle as *mut HANDLE
        } else {
            std::ptr::null_mut()
        };

        // SAFETY: loaded_img owns the handle and output is null or a writable HANDLE slot.
        if !unsafe { WIMCommitImageHandle(self.loaded_img.handle(), flags.bits(), output) }
            .as_bool()
        {
            return Err(WimError::last("WIMCommitImageHandle"));
        }

        if !flags.contains(CommitFlags::APPEND) {
            return Ok(None);
        }

        let handle = NonNull::new(new_handle.0).ok_or_else(|| WimError::Api {
            call: "WIMCommitImageHandle",
            source: io::Error::new(
                io::ErrorKind::InvalidData,
                "WIMGAPI did not return the appended image handle",
            ),
        })?;
        Ok(Some(Handle(handle)))
    }

    fn unmount(&self) -> Result<()> {
        self.loaded_img.unmount()
    }
}

#[derive(Debug, Getters)]
pub struct MountedInfo {
    #[getset(get = "pub")]
    wim_path: PathBuf,
    #[getset(get = "pub")]
    mount_path: PathBuf,
    #[getset(get = "pub")]
    image_index: ImageIndex,
    #[getset(get = "pub")]
    mount_flags: WimFlags,
}

#[derive(Debug, Getters)]
pub struct WimInfo {
    path: PathBuf,
    guid: GUID,
    image_count: u32,
    compression: WimCompression,
    part_number: u16,
    total_parts: u16,
    boot_index: Option<ImageIndex>,
    wim_attributes: Option<WimAttributes>,
    wim_flags_and_attr: Option<WimFlags>,
}

impl From<WimInfoRaw> for WimInfo {
    fn from(raw: WimInfoRaw) -> Self {
        let boot_index = (raw.boot_index != 0).then(|| ImageIndex::new(raw.boot_index));
        Self {
            path: wide_to_path(&raw.wim_path),
            guid: raw.guid,
            image_count: raw.image_count,
            compression: WimCompression::from(raw.compression_type),
            part_number: raw.part_number,
            total_parts: raw.total_parts,
            boot_index,
            wim_attributes: WimAttributes::from_bits(raw.wim_attributes),
            wim_flags_and_attr: WimFlags::from_bits(raw.wim_flags_and_attr),
        }
    }
}

#[derive(Debug, Clone, Copy, Getters)]
pub struct WimExportResult {
    #[getset(get = "pub")]
    source_index: ImageIndex,
    #[getset(get = "pub")]
    destination_index: ImageIndex,
    #[getset(get = "pub")]
    is_boot_image: bool,
}

impl From<&WimMountInfoLevel1Raw> for MountedInfo {
    fn from(info: &WimMountInfoLevel1Raw) -> Self {
        Self {
            wim_path: wide_to_path(&info.wim_path),
            mount_path: wide_to_path(&info.mount_path),
            image_index: ImageIndex::new(info.image_index),
            mount_flags: WimFlags::from_bits_truncate(info.mount_flags),
        }
    }
}

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, num_enum::FromPrimitive, num_enum::IntoPrimitive)]
pub enum WimCompression {
    #[default]
    None,
    Xpress,
    Lzx,
    Lzms,
}

fn wide_to_path(buffer: &[u16]) -> PathBuf {
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    PathBuf::from(String::from_utf16_lossy(&buffer[..end]))
}
