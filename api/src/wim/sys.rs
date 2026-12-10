#![allow(clippy::upper_case_acronyms)]
use crate::types::*;

pub(super) const WIM_ATTRIBUTE_NORMAL: u32 = 0x0000_0000;
pub(super) const WIM_ATTRIBUTE_RESOURCE_ONLY: u32 = 0x0000_0001;
pub(super) const WIM_ATTRIBUTE_METADATA_ONLY: u32 = 0x0000_0002;
pub(super) const WIM_ATTRIBUTE_VERIFY_DATA: u32 = 0x0000_0004;
pub(super) const WIM_ATTRIBUTE_RP_FIX: u32 = 0x0000_0008;
pub(super) const WIM_ATTRIBUTE_SPANNED: u32 = 0x0000_0010;
pub(super) const WIM_ATTRIBUTE_READONLY: u32 = 0x0000_0020;

pub(super) const WIM_OPEN_EXISTING: u32 = 3;
pub(super) const WIM_CREATE_ALWAYS: u32 = 2;
pub(super) const WIM_CREATE_NEW: u32 = 1;
pub(super) const WIM_GENERIC_READ: u32 = 0x8000_0000;
pub(super) const WIM_GENERIC_WRITE: u32 = 0x4000_0000;
pub(super) const WIM_GENERIC_MOUNT: u32 = 0x2000_0000;

pub(super) const WIM_EXPORT_ALLOW_DUPLICATES: u32 = 0x0000_0001;
pub(super) const WIM_EXPORT_ONLY_RESOURCES: u32 = 0x0000_0002;
pub(super) const WIM_EXPORT_ONLY_METADATA: u32 = 0x0000_0004;
pub(super) const WIM_EXPORT_VERIFY_SOURCE: u32 = 0x0000_0008;
pub(super) const WIM_EXPORT_VERIFY_DESTINATION: u32 = 0x0000_0010;

pub(super) const WIM_FLAG_VERIFY: u32 = 0x0000_0002;
pub(super) const WIM_FLAG_NO_DIRACL: u32 = 0x0000_0010;
pub(super) const WIM_FLAG_NO_FILEACL: u32 = 0x0000_0020;
pub(super) const WIM_FLAG_NO_RP_FIX: u32 = 0x0000_0100;
pub(super) const WIM_FLAG_MOUNT_READONLY: u32 = 0x0000_0200;

pub(super) const WIM_COMMIT_FLAG_APPEND: u32 = 0x0000_0001;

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

    pub(super) fn WIMGetAttributes(wim: WimHandle, info: *mut WimInfoRaw, info_size: u32) -> BOOL;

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

    pub(super) fn WIMGetMountedImageInfoFromHandle(
        img_handle: ImgHandle,
        info_level: i32,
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
pub(super) struct WimMountInfoLevel1Raw {
    pub(super) wim_path: [u16; 260],
    pub(super) mount_path: [u16; 260],
    pub(super) image_index: u32,
    pub(super) mount_flags: u32,
}

impl Default for WimMountInfoLevel1Raw {
    fn default() -> Self {
        Self {
            wim_path: [0; 260],
            mount_path: [0; 260],
            image_index: 0,
            mount_flags: 0,
        }
    }
}

#[repr(C)]
#[derive(Debug)]
pub(super) struct WimInfoRaw {
    pub(super) wim_path: [u16; 260],
    pub(super) guid: GUID,
    pub(super) image_count: u32,
    pub(super) compression_type: u32,
    pub(super) part_number: u16,
    pub(super) total_parts: u16,
    pub(super) boot_index: u32,
    pub(super) wim_attributes: u32,
    pub(super) wim_flags_and_attr: u32,
}

impl Default for WimInfoRaw {
    fn default() -> Self {
        Self {
            wim_path: [0; 260],
            guid: GUID::zeroed(),
            image_count: 0,
            compression_type: 0,
            part_number: 0,
            total_parts: 0,
            boot_index: 0,
            wim_attributes: 0,
            wim_flags_and_attr: 0,
        }
    }
}
