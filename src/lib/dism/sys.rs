use std::os::raw::c_void;

use crate::types::*;

#[repr(C, packed(1))]
#[derive(Debug)]
pub(super) struct DismMountedImageInfoRaw {
    pub(super) mount_path: PCWSTR,
    pub(super) image_file_path: PCWSTR,
    pub(super) image_index: u32,
    pub(super) mount_mode: i32,
    pub(super) mount_status: i32,
}

type DismProgressCallback =
    Option<unsafe extern "system" fn(current: u32, total: u32, user_data: *mut c_void)>;

#[link(name = "dismapi", kind = "raw-dylib")]
unsafe extern "system" {
    pub(super) fn DismInitialize(
        dism_log_level: i32,
        log_file_path: PCWSTR,
        scratch_dir: PCWSTR,
    ) -> HRESULT;

    pub(super) fn DismShutdown() -> HRESULT;

    pub(super) fn DismGetMountedImageInfo(
        mounted_image_info: *mut *mut DismMountedImageInfoRaw,
        mounted_countw: *mut u32,
    ) -> HRESULT;

    pub(super) fn DismUnmountImage(
        mount_path: PCWSTR,
        flags: u32,
        cancel_event: HANDLE,
        progress: *mut DismProgressCallback,
        user_data: *mut c_void,
    ) -> HRESULT;

    pub(super) fn DismDelete(dism_structure: *mut VOID) -> HRESULT;

    pub(super) fn DismOpenSession(
        image_path: PCWSTR,
        windows_directory: PCWSTR,
        system_drive: PCWSTR,
        session: *mut u32,
    ) -> HRESULT;

    pub(super) fn DismCloseSession(session: u32) -> HRESULT;

    pub(super) fn DismGetPackages(
        session: u32,
        package: *mut *mut DismPackageRaw,
        count: *mut u32,
    ) -> HRESULT;

    pub(super) fn DismGetPackageInfo(
        session: u32,
        identifier: PCWSTR,
        package_identifier: DismPackageIdentifier,
        package_info: *mut *mut DismPackageInfoRaw,
    ) -> HRESULT;

}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DismPackageIdentifier {
    #[default]
    None = 0,
    Name = 1,
    Path = 2,
}

#[repr(C, packed(1))]
#[derive(Clone, Copy)]
pub(super) struct DismPackageRaw {
    pub package_name: PCWSTR,
    /// DismPackageFeatureState
    pub package_state: i32,
    /// DismReleaseType
    pub release_type: i32,
    pub install_time: SystemTimeRaw,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct SystemTimeRaw {
    pub year: u16,
    pub month: u16,
    pub day_of_week: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub milliseconds: u16,
}

#[repr(C, packed(1))]
#[derive(Debug, Clone, Copy)]
pub(super) struct DismCustomPropertyRaw {
    pub name: PCWSTR,
    pub value: PCWSTR,
    pub path: PCWSTR,
}

#[repr(C, packed(1))]
#[derive(Clone, Copy)]
pub(super) struct DismPackageInfoRaw {
    pub package_name: PCWSTR,
    /// DismPackageFeatureState
    pub package_state: i32,
    /// DismReleaseType
    pub release_type: i32,
    pub install_time: SystemTimeRaw,
    pub applicable: BOOL,
    pub copyright: PCWSTR,
    pub company: PCWSTR,
    pub creation_time: SystemTimeRaw,
    pub display_name: PCWSTR,
    pub description: PCWSTR,
    pub install_client: PCWSTR,
    pub install_package_name: PCWSTR,
    pub last_update_time: SystemTimeRaw,
    pub product_name: PCWSTR,
    pub product_version: PCWSTR,
    /// DismRestartType
    pub restart_required: i32,
    /// DismFullyOfflineInstallableType
    pub fully_offline: i32,
    pub support_information: PCWSTR,
    pub custom_property: *mut DismCustomPropertyRaw,
    pub custom_property_count: u32,
    pub feature: *mut DismFeatureRaw,
    pub feature_count: u32,
}

#[repr(C, packed(1))]
#[derive(Debug, Clone, Copy)]
pub(super) struct DismFeatureRaw {
    pub feature_name: PCWSTR,
    /// DismPackageFeatureState
    pub state: i32,
}

#[repr(C, packed(1))]
#[derive(Debug, Clone, Copy)]
pub(super) struct DismFeatureInfoRaw {
    pub feature_name: PCWSTR,
    pub feature_state: i32,
    pub display_name: PCWSTR,
    pub description: PCWSTR,
    pub restart_required: i32,
    pub custom_property: *mut DismCustomPropertyRaw,
    pub custom_property_count: u32,
}
