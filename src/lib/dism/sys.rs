use std::os::raw::c_void;

use crate::types::*;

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
        count: *mut u32,
    ) -> HRESULT;

    pub(super) fn DismUnmountImage(
        mount_path: PCWSTR,
        flags: u32,
        cancel_event: HANDLE,
        progress: DismProgressCallback,
        user_data: PVOID,
    ) -> HRESULT;

    pub(super) fn DismDelete(dism_structure: *mut VOID) -> HRESULT;

    pub(super) fn DismOpenSession(
        image_path: PCWSTR,
        windows_directory: PCWSTR,
        system_drive: PCWSTR,
        session: *mut u32,
    ) -> HRESULT;

    pub(super) fn DismCloseSession(session: u32) -> HRESULT;

    pub(super) fn DismMountImage(
        image_file_path: PCWSTR,
        mount_path: PCWSTR,
        image_index: u32,
        image_name: PCWSTR,
        image_identifier: DismImageIdentifier,
        flags: u32,
        cancel_event: HANDLE,
        progress: DismProgressCallback,
        user_data: PVOID,
    ) -> HRESULT;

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

    pub(super) fn DismGetFeatures(
        session: u32,
        identifier: PCWSTR,
        package_identifier: DismPackageIdentifier,
        feature: *mut *mut DismFeatureRaw,
        count: *mut u32,
    ) -> HRESULT;

    pub(super) fn DismGetFeatureInfo(
        session: u32,
        feature_name: PCWSTR,
        identifier: PCWSTR,
        package_identifier: DismPackageIdentifier,
        feature_info: *mut *mut DismFeatureInfoRaw,
    ) -> HRESULT;

    pub(super) fn DismGetFeatureParent(
        session: u32,
        feature_name: PCWSTR,
        identifier: PCWSTR,
        package_identifier: DismPackageIdentifier,
        feature: *mut *mut DismFeatureRaw,
        count: *mut u32,
    ) -> HRESULT;

    pub(super) fn DismDisableFeature(
        session: u32,
        feature_name: PCWSTR,
        package_name: PCWSTR,
        remove_payload: BOOL,
        cancel_event: HANDLE,
        progress: DismProgressCallback,
        user_data: PVOID,
    ) -> HRESULT;

    pub(super) fn DismEnableFeature(
        session: u32,
        feature_name: PCWSTR,
        identifier: PCWSTR,
        package_identifier: DismPackageIdentifier,
        limit_access: BOOL,
        source_paths: *const PCWSTR,
        source_path_count: u32,
        enable_all: BOOL,
        cancel_event: HANDLE,
        progress: DismProgressCallback,
        user_data: PVOID,
    ) -> HRESULT;

    pub(super) fn DismGetCapabilities(
        session: u32,
        capability: *mut *mut DismCapabilityRaw,
        count: *mut u32,
    ) -> HRESULT;

    pub(super) fn DismGetCapabilityInfo(
        session: u32,
        name: PCWSTR,
        info: *mut *mut DismCapabilityInfoRaw,
    ) -> HRESULT;

    pub(super) fn DismRemoveCapability(
        session: u32,
        name: PCWSTR,
        cancel_event: HANDLE,
        progress: DismProgressCallback,
        user_data: PVOID,
    ) -> HRESULT;

    pub(super) fn DismAddCapability(
        session: u32,
        name: PCWSTR,
        limit_access: BOOL,
        source_paths: *const PCWSTR,
        source_path_count: u32,
        cancel_event: HANDLE,
        progress: DismProgressCallback,
        user_data: PVOID,
    ) -> HRESULT;

    pub(super) fn DismGetDrivers(
        session: u32,
        all_drivers: BOOL,
        driver_package: *mut *mut DismDriverPackageRaw,
        count: *mut u32,
    ) -> HRESULT;

    pub(super) fn DismGetDriverInfo(
        session: u32,
        driver_path: PCWSTR,
        driver: *mut *mut DismDriverRaw,
        count: *mut u32,
        driver_package: *mut *mut DismDriverPackageRaw,
    ) -> HRESULT;

    pub(super) fn DismRemoveDriver(session: u32, driver_path: PCWSTR) -> HRESULT;

    pub(super) fn DismAddDriver(session: u32, driver_path: PCWSTR, force_unsigned: BOOL)
    -> HRESULT;

    pub(super) fn DismRemovePackage(
        session: u32,
        identifier_literal: PCWSTR,
        package_identifier: DismPackageIdentifier,
        cancel_event: HANDLE,
        progress: DismProgressCallback,
        user_data: PVOID,
    ) -> HRESULT;

    pub(super) fn DismAddPackage(
        session: u32,
        package_path: PCWSTR,
        ignore_check: BOOL,
        prevent_pending: BOOL,
        cancel_event: HANDLE,
        progress: DismProgressCallback,
        user_data: PVOID,
    ) -> HRESULT;

    pub(super) fn DismApplyUnattend(
        session: u32,
        unattend_file: PCWSTR,
        single_session: BOOL,
    ) -> HRESULT;

    pub(super) fn DismCommitImage(
        session: u32,
        flags: u32,
        cancel_event: HANDLE,
        progress: DismProgressCallback,
        user_data: PVOID,
    ) -> HRESULT;

    pub(super) fn DismGetImageInfo(
        image_file_path: PCWSTR,
        image_info: *mut *mut DismImageInfoRaw,
        count: *mut u32,
    ) -> HRESULT;

    pub(super) fn DismRestoreImageHealth(
        session: u32,
        source_paths: *const PCWSTR,
        source_path_count: u32,
        limit_access: BOOL,
        cancel_event: HANDLE,
        progress: DismProgressCallback,
        user_data: PVOID,
    ) -> HRESULT;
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
#[derive(Debug, Clone, Copy)]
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

#[repr(C, packed(1))]
#[derive(Debug, Clone, Copy)]
pub(super) struct DismCapabilityRaw {
    pub name: PCWSTR,
    /// DismPackageFeatureState
    pub state: i32,
}

#[repr(C, packed(1))]
#[derive(Debug, Clone, Copy)]
pub(super) struct DismCapabilityInfoRaw {
    pub name: PCWSTR,
    /// DismPackageFeatureState
    pub state: i32,
    pub display_name: PCWSTR,
    pub description: PCWSTR,
    pub download_size: u32,
    pub install_size: u32,
}

#[repr(C, packed(1))]
#[derive(Debug, Clone, Copy)]
pub(super) struct DismDriverRaw {
    pub manufacturer_name: PCWSTR,
    pub hardware_description: PCWSTR,
    pub hardware_id: PCWSTR,
    pub architecture: u32,
    pub service_name: PCWSTR,
    pub compatible_ids: PCWSTR,
    pub exclude_ids: PCWSTR,
}

#[repr(C, packed(1))]
#[derive(Debug, Clone, Copy)]
pub(super) struct DismDriverPackageRaw {
    pub published_name: PCWSTR,
    pub original_file_name: PCWSTR,
    pub in_box: BOOL,
    pub catalog_file: PCWSTR,
    pub class_name: PCWSTR,
    pub class_guid: PCWSTR,
    pub class_description: PCWSTR,
    pub boot_critical: BOOL,
    /// DismDriverSignature
    pub driver_signature: i32,
    pub provider_name: PCWSTR,
    pub date: SystemTimeRaw,
    pub major_version: u32,
    pub minor_version: u32,
    pub build: u32,
    pub revision: u32,
}

#[repr(C, packed(1))]
#[derive(Debug, Clone, Copy)]
pub(super) struct DismLanguageRaw {
    pub value: PCWSTR,
}

#[repr(C, packed(1))]
#[derive(Debug, Clone, Copy)]
pub(super) struct DismImageInfoRaw {
    /// DismImageType
    pub image_type: i32,
    pub image_index: u32,
    pub image_name: PCWSTR,
    pub image_description: PCWSTR,
    pub image_size: u64,
    pub architecture: u32,
    pub product_name: PCWSTR,
    pub edition_id: PCWSTR,
    pub installation_type: PCWSTR,
    pub hal: PCWSTR,
    pub product_type: PCWSTR,
    pub product_suite: PCWSTR,
    pub major_version: u32,
    pub minor_version: u32,
    pub build: u32,
    pub sp_build: u32,
    pub sp_level: u32,
    /// DismImageBootable
    pub bootable: i32,
    pub system_root: PCWSTR,
    pub language: *mut DismLanguageRaw,
    pub language_count: u32,
    pub default_language_index: u32,
    pub customized_info: *mut DismWimCustomizedInfoRaw,
}

#[repr(C, packed(1))]
#[derive(Debug, Clone, Copy)]
pub(super) struct DismWimCustomizedInfoRaw {
    pub size: u32,
    pub directory_count: u32,
    pub file_count: u32,
    pub created_time: SystemTimeRaw,
    pub modified_time: SystemTimeRaw,
}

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

#[repr(i32)]
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DismImageIdentifier {
    Index = 0,
    Name = 1,
    None = 2,
}

pub(super) const DISM_MOUNT_READWRITE: u32 = 0x0000_0000;
pub(super) const DISM_MOUNT_READONLY: u32 = 0x0000_0001;
pub(super) const DISM_MOUNT_OPTIMIZE: u32 = 0x0000_0002;
pub(super) const DISM_MOUNT_CHECK_INTEGRITY: u32 = 0x0000_0004;
pub(super) const DISM_MOUNT_SUPPORT_EA: u32 = 0x0000_0008;

pub(super) const DISM_COMMIT_IMAGE: u32 = 0x0000_0000;
pub(super) const DISM_DISCARD_IMAGE: u32 = 0x0000_0001;
pub(super) const DISM_COMMIT_GENERATE_INTEGRITY: u32 = 0x0001_0000;
pub(super) const DISM_COMMIT_APPEND: u32 = 0x0002_0000;
pub(super) const DISM_COMMIT_SUPPORT_EA: u32 = 0x0004_0000;

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DismPackageIdentifier {
    #[default]
    None = 0,
    Name = 1,
    Path = 2,
}
