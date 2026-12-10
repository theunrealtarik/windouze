use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;

pub use windows_api::{
    Win32::Foundation::HANDLE,
    core::{BOOL, HRESULT, HSTRING, PCWSTR, PWSTR},
};

pub use windows_api::core::GUID;

pub type VOID = c_void;

pub type PVOID = *mut c_void;
pub type PDWORD = *mut u32;

pub type WimHandle = HANDLE;
pub type ImgHandle = HANDLE;

pub trait PathExt {
    fn widen_path(&self) -> Vec<u16>;
    fn to_pcwstr(&self) -> PCWSTR;
}

impl PathExt for std::path::Path {
    fn widen_path(&self) -> Vec<u16> {
        self.as_os_str().encode_wide().chain(Some(0)).collect()
    }

    fn to_pcwstr(&self) -> PCWSTR {
        PCWSTR::from_raw(self.widen_path().as_ptr())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, getset::CopyGetters)]
pub struct ImageIndex(#[getset(get_copy = "pub")] u32);

impl std::fmt::Display for ImageIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<u32> for ImageIndex {
    fn from(index: u32) -> Self {
        ImageIndex::new(index)
    }
}

impl ImageIndex {
    pub fn new(index: u32) -> Self {
        if index == 0 {
            panic!("Image index must be greater than 0");
        }

        ImageIndex(index)
    }

    pub fn is_valid(&self) -> bool {
        self.0 > 0
    }
}
