use super::IsoError;
use std::{fs::File, io::Write, path::Path};
use windows_api::{
    Win32::{
        Foundation::{HGLOBAL, RPC_E_CHANGED_MODE},
        Storage::Imapi::{
            BootOptions, EmulationNone, FsiFileSystemUDF, IBootOptions, IFileSystemImage,
            IFileSystemImage2, MsftFileSystemImage, PlatformEFI, PlatformId, PlatformX86,
        },
        System::{
            Com::StructuredStorage::CreateStreamOnHGlobal,
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize, IDispatch, STREAM_SEEK_SET,
            },
            Ole::{SafeArrayCreateVector, SafeArrayDestroy, SafeArrayPutElement},
            Variant::{VARIANT, VT_VARIANT},
        },
    },
    core::{BSTR, Interface},
};

pub(super) fn write_image(source: &Path, output: &mut impl Write) -> Result<(), IsoError> {
    let _apartment = ComApartment::initialize()?;

    // safety: com is initialized on this thread, including an existing compatible apartment
    let image: IFileSystemImage = map_imapi("CoCreateInstance(MsftFileSystemImage)", unsafe {
        CoCreateInstance(&MsftFileSystemImage, None, CLSCTX_INPROC_SERVER)
    })?;
    let image2: IFileSystemImage2 = image
        .cast()
        .map_err(|error| imapi_error("IFileSystemImage::cast", error))?;

    // IMAPI defaults to 332,800 blocks; zero removes the media-size limit.
    map_imapi("IFileSystemImage::SetFreeMediaBlocks", unsafe {
        image.SetFreeMediaBlocks(0)
    })?;

    // UDF supports the multi-gigabyte install.wim; ISO9660 and Joliet do not.
    map_imapi("IFileSystemImage::SetFileSystemsToCreate", unsafe {
        image.SetFileSystemsToCreate(FsiFileSystemUDF)
    })?;

    let mut boot_options = Vec::new();
    if let Some(options) = make_boot_options(source, "boot/etfsboot.com", PlatformX86)? {
        boot_options.push(options);
    }
    if let Some(options) = make_boot_options(source, "efi/microsoft/boot/efisys.bin", PlatformEFI)?
    {
        boot_options.push(options);
    }

    if !boot_options.is_empty() {
        let array = BootOptionsArray::new(boot_options.len() as u32)?;
        for (index, options) in boot_options.iter().enumerate() {
            let index = index as i32;
            let dispatch: IDispatch = options
                .cast()
                .map_err(|error| imapi_error("IBootOptions::cast", error))?;
            let variant = VARIANT::from(dispatch);

            // safety: the index is in bounds and the variant remains alive through the call
            map_imapi("SafeArrayPutElement", unsafe {
                SafeArrayPutElement(array.0, &index, (&variant as *const VARIANT).cast())
            })?;
        }

        // safety: the safe array and its boot options remain alive through the call
        map_imapi("IFileSystemImage2::SetBootImageOptionsArray", unsafe {
            image2.SetBootImageOptionsArray(array.0)
        })?;
    }

    use std::os::windows::ffi::OsStrExt;
    let source_path: Vec<u16> = source.as_os_str().encode_wide().collect();
    let source_bstr = BSTR::from_wide(&source_path);

    // safety: image is live and source_bstr holds the complete windows path
    let root = map_imapi("IFileSystemImage::Root", unsafe { image.Root() })?;
    // safety: root is live and source_bstr remains valid through the call
    map_imapi("IFsiDirectoryItem::AddTree", unsafe {
        root.AddTree(&source_bstr, false.into())
    })?;
    // safety: image is live on this thread's com apartment
    let result = map_imapi("IFileSystemImage::CreateResultImage", unsafe {
        image.CreateResultImage()
    })?;
    // safety: result is a live interface returned by imapi2
    let stream = map_imapi("IFileSystemResult::ImageStream", unsafe {
        result.ImageStream()
    })?;

    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let mut read = 0u32;
        // safety: buffer is writable for the requested byte count and read is a valid output pointer
        let read_result = unsafe {
            stream.Read(
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                Some(&mut read),
            )
        };
        map_imapi("IStream::Read", read_result.ok())?;
        if read == 0 {
            break;
        }
        output.write_all(&buffer[..read as usize])?;
    }

    Ok(())
}

fn make_boot_options(
    source: &Path,
    relative_path: &str,
    platform: PlatformId,
) -> Result<Option<IBootOptions>, IsoError> {
    use std::io::Read;

    let path = source.join(relative_path);
    if !path.is_file() {
        return Ok(None);
    }

    let mut file = File::open(&path)?;
    // safety: the hglobal stream is owned by the returned com interface
    let stream = map_imapi("CreateStreamOnHGlobal", unsafe {
        CreateStreamOnHGlobal(HGLOBAL::default(), true)
    })?;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        let mut written = 0u32;
        // safety: the input slice remains valid for the requested byte count
        let write_result =
            unsafe { stream.Write(buffer.as_ptr().cast(), read as u32, Some(&mut written)) };
        map_imapi("IStream::Write", write_result.ok())?;
        if written as usize != read {
            return Err(IsoError::BootImageShortWrite {
                path,
                expected: read,
                written: written as usize,
            });
        }
    }

    // safety: stream is live and the seek uses a valid origin
    map_imapi("IStream::Seek", unsafe {
        stream.Seek(0, STREAM_SEEK_SET, None)
    })?;

    // safety: the boot stream is live on the same com apartment
    let options: IBootOptions = map_imapi("CoCreateInstance(BootOptions)", unsafe {
        CoCreateInstance(&BootOptions, None, CLSCTX_INPROC_SERVER)
    })?;
    // safety: options is a live interface on this thread's com apartment
    map_imapi("IBootOptions::SetManufacturer", unsafe {
        options.SetManufacturer(&BSTR::from("Microsoft"))
    })?;
    // safety: options is a live interface on this thread's com apartment
    map_imapi("IBootOptions::SetPlatformId", unsafe {
        options.SetPlatformId(platform)
    })?;
    // safety: options is a live interface on this thread's com apartment
    map_imapi("IBootOptions::SetEmulation", unsafe {
        options.SetEmulation(EmulationNone)
    })?;
    // safety: options and stream remain alive through assignment
    map_imapi("IBootOptions::AssignBootImage", unsafe {
        options.AssignBootImage(&stream)
    })?;

    Ok(Some(options))
}

fn map_imapi<T>(
    operation: &'static str,
    result: windows_api::core::Result<T>,
) -> Result<T, IsoError> {
    result.map_err(|error| imapi_error(operation, error))
}

fn imapi_error(operation: &'static str, error: windows_api::core::Error) -> IsoError {
    IsoError::Imapi {
        operation,
        hresult: error.code().0,
        message: error.message(),
    }
}

struct BootOptionsArray(*mut windows_api::Win32::System::Com::SAFEARRAY);

impl BootOptionsArray {
    fn new(length: u32) -> Result<Self, IsoError> {
        // safety: each element is initialized before the array is passed to imapi2
        let array = unsafe { SafeArrayCreateVector(VT_VARIANT, 0, length) };
        if array.is_null() {
            return Err(IsoError::BootOptionsAllocationFailed);
        }
        Ok(Self(array))
    }
}

impl Drop for BootOptionsArray {
    fn drop(&mut self) {
        // safety: this guard owns the array returned by SafeArrayCreateVector
        let _ = unsafe { SafeArrayDestroy(self.0) };
    }
}

struct ComApartment {
    owns_initialization: bool,
}

impl ComApartment {
    fn initialize() -> Result<Self, IsoError> {
        // safety: this call initializes or inspects the calling thread's com apartment
        let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok();
        match result {
            Ok(()) => Ok(Self {
                owns_initialization: true,
            }),
            Err(error) if error.code() == RPC_E_CHANGED_MODE => Ok(Self {
                owns_initialization: false,
            }),
            Err(error) => Err(imapi_error("CoInitializeEx", error)),
        }
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        if self.owns_initialization {
            // safety: this guard balances its successful CoInitializeEx call
            unsafe { CoUninitialize() };
        }
    }
}
