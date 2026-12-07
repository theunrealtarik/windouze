#![allow(clippy::upper_case_acronyms)]
use crate::types::*;

#[link(name = "wimgapi", kind = "raw-dylib")]
unsafe extern "system" {
    pub(super) fn WIMCreateFile(
        path: PWSTR,
        desired_access: u32,
        creation_disposition: u32,
        flags_and_attributes: u32,
        compression_type: u32,
        creation_result: *mut u32,
    ) -> WimHandle;

    pub(super) fn WIMSetTemporaryPath(wim: WimHandle, path: PCWSTR) -> BOOL;
    pub(super) fn WIMLoadImage(wim_handle: WimHandle, image_index: u32) -> ImgHandle;
    pub(super) fn WIMCloseHandle(wim_handle: WimHandle) -> BOOL;

    pub(super) fn WIMGetImageInformation(
        img_handle: ImgHandle,
        img_info: *mut PVOID,
        img_buffer_size: PDWORD,
    ) -> BOOL;

    pub(super) fn WIMGetImageCount(wim: WimHandle) -> u32;

    pub(super) fn WIMMountImageHandle(
        wim_handle: WimHandle,
        mount_path: PCWSTR,
        flags: u32,
    ) -> BOOL;

    pub(super) fn WIMUnmountImageHandle(img_handle: ImgHandle, flags: u32) -> BOOL;
}
