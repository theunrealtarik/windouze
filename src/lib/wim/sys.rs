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

    pub(super) fn WIMSetImageInformation(
        img_handle: ImgHandle,
        img_info: PVOID,
        img_buffer_size: u32,
    ) -> BOOL;

    pub(super) fn WIMGetImageCount(wim: WimHandle) -> u32;

    pub(super) fn WIMMountImageHandle(
        wim_handle: WimHandle,
        mount_path: PCWSTR,
        flags: u32,
    ) -> BOOL;

    pub(super) fn WIMUnmountImageHandle(img_handle: ImgHandle, flags: u32) -> BOOL;

    pub(super) fn WIMRemountImage(mount_path: PCWSTR, flags: u32) -> BOOL;

    pub(super) fn WIMGetMountedImageInfo(
        info_level: i32,
        image_count: PDWORD,
        mount_info: PVOID,
        mount_info_size: u32,
        return_length: PDWORD,
    ) -> BOOL;

    pub(super) fn WIMGetMountedImageHandle(
        mount_path: PCWSTR,
        flags: u32,
        wim_handle: *mut WimHandle,
        image_handle: *mut ImgHandle,
    ) -> BOOL;

    pub(super) fn WIMDeleteImageMounts(delete_flags: u32) -> BOOL;

    pub(super) fn WIMCommitImageHandle(
        image_handle: ImgHandle,
        commit_flags: u32,
        new_image_handle: *mut ImgHandle,
    ) -> BOOL;

    pub(super) fn WIMExportImage(
        image_handle: ImgHandle,
        wim_handle: WimHandle,
        export_flags: u32,
    ) -> BOOL;

    pub(super) fn WIMSetBootImage(wim_handle: WimHandle, image_index: u32) -> BOOL;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub(super) fn LocalFree(mem: PVOID) -> PVOID;
}

#[repr(C)]
pub(super) struct WimMountInfoLevel1 {
    pub(super) wim_path: [u16; 260],
    pub(super) mount_path: [u16; 260],
    pub(super) image_index: u32,
    pub(super) mount_flags: u32,
}
