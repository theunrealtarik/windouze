use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::addr_of;
use time::PlainDateTime;

use crate::dism::sys::{
    DismAddCapability, DismAddDriver, DismAddPackage, DismApplyUnattend, DismCommitImage,
    DismDisableFeature, DismEnableFeature, DismGetCapabilities, DismGetCapabilityInfo,
    DismGetDriverInfo, DismGetDrivers, DismGetFeatureInfo, DismGetFeatureParent, DismGetFeatures,
    DismGetPackageInfo, DismPackageIdentifier, DismRemoveCapability, DismRemoveDriver,
    DismRemovePackage, DismRestoreImageHealth,
};
use crate::macros::*;

use super::error::*;
use super::runtime::{DISM, ImageCommitFlags};
use super::sys::{DismCloseSession, DismDelete, DismOpenSession};
use crate::{
    dism::sys::{
        DismCapabilityInfoRaw, DismCapabilityRaw, DismDriverPackageRaw, DismDriverRaw,
        DismFeatureInfoRaw, DismFeatureRaw, DismGetPackages, DismPackageInfoRaw, DismPackageRaw,
        SystemTimeRaw,
    },
    types::*,
};
use std::marker::PhantomData;

impl<'runtime> DISMSession<'runtime> {
    pub(super) fn new(
        _runtime: &'runtime DISM,
        image_path: impl AsRef<Path>,
        windows_directory: Option<&Path>,
        system_drive: Option<&Path>,
    ) -> Result<Self> {
        let image_path = image_path.as_ref().widen_path();
        let windows_directory = windows_directory.map(|path| path.widen_path());
        let system_drive = system_drive.map(|path| path.widen_path());

        let mut session = 0u32;
        // SAFETY: Input path buffers outlive the call, and the output pointer refers to a local variable.
        let handle = unsafe {
            DismOpenSession(
                PCWSTR::from_raw(image_path.as_ptr()),
                windows_directory
                    .as_ref()
                    .map_or(PCWSTR::null(), |path| PCWSTR::from_raw(path.as_ptr())),
                system_drive
                    .as_ref()
                    .map_or(PCWSTR::null(), |path| PCWSTR::from_raw(path.as_ptr())),
                &mut session,
            )
        };

        if handle.is_ok() {
            Ok(Self {
                id: session,
                state: DismSessionState::Open,
                _runtime: PhantomData,
            })
        } else {
            Err(DismError::SessionOpenFailed(handle))
        }
    }

    pub fn get_package_info(&self, pkg_identifier: PackageIdentifier) -> Result<PackageInfo> {
        let mut pkg_info_ptr: *mut DismPackageInfoRaw = std::ptr::null_mut();

        // SAFETY: Input identifier buffers outlive the call, and the output pointer is local.
        let handle = unsafe {
            DismGetPackageInfo(
                self.id,
                match pkg_identifier.clone() {
                    PackageIdentifier::NotSpecified => PCWSTR::null(),
                    PackageIdentifier::Name(name) => {
                        PCWSTR::from_raw(HSTRING::from(&name).as_ptr())
                    }
                    PackageIdentifier::Path(path) => PCWSTR::from_raw(path.widen_path().as_ptr()),
                },
                pkg_identifier.into(),
                &mut pkg_info_ptr,
            )
        };
        let _guard = DismAllocation(pkg_info_ptr.cast());

        if handle.is_err() {
            return Err(DismError::GetPackageInfoFailed(handle));
        }

        if pkg_info_ptr.is_null() {
            return Err(DismError::InvalidDismOutput("package info"));
        }

        // SAFETY: DISM returned a non-null allocation containing one initialized package-info entry.
        PackageInfo::try_from(unsafe { pkg_info_ptr.read_unaligned() })
    }

    pub fn get_packages(&self) -> Result<Vec<Package>> {
        let mut package: *mut DismPackageRaw = std::ptr::null_mut();
        let mut count: u32 = 0;

        // SAFETY: Output pointers refer to local variables initialized for the DISM call.
        let handle = unsafe { DismGetPackages(self.id, &mut package, &mut count) };
        let _guard = DismAllocation(package.cast());
        if handle.is_err() {
            return Err(DismError::GetPackagesFailed(handle));
        }
        if count == 0 {
            return Ok(Vec::new());
        }
        if package.is_null() {
            return Err(DismError::InvalidDismOutput("package array"));
        }

        // SAFETY: DISM returned a non-null allocation containing `count` package entries.
        let entries = unsafe { std::slice::from_raw_parts(package, count as usize) };
        let packages = entries
            .iter()
            .map(|e| Package::try_from(*e))
            .collect::<Result<Vec<Package>>>()?;

        Ok(packages)
    }

    pub fn get_features(&self, pkg_identifier: PackageIdentifier) -> Result<Vec<Feature>> {
        let mut features = std::ptr::null_mut();
        let mut count = 0;
        // SAFETY: Input strings outlive the call, and output pointers refer to local variables.
        let handle = unsafe {
            DismGetFeatures(
                self.id,
                match pkg_identifier.clone() {
                    PackageIdentifier::NotSpecified => PCWSTR::null(),
                    PackageIdentifier::Name(name) => PCWSTR::from_raw(HSTRING::from(name).as_ptr()),
                    PackageIdentifier::Path(path) => PCWSTR::from_raw(path.widen_path().as_ptr()),
                },
                pkg_identifier.into(),
                &mut features,
                &mut count,
            )
        };
        let _guard = DismAllocation(features.cast());

        if handle.is_err() {
            return Err(DismError::GetFeaturesFailed(handle));
        }
        if count == 0 {
            return Ok(Vec::new());
        }
        if features.is_null() {
            return Err(DismError::InvalidDismOutput("feature array"));
        }

        // SAFETY: DISM returned a non-null allocation containing `count` feature entries.
        unsafe { std::slice::from_raw_parts(features, count as usize) }
            .iter()
            .map(|raw| {
                // SAFETY: Each element is initialized DISM-owned memory; packed fields are copied unaligned.
                Feature::try_from(unsafe { std::ptr::read_unaligned(raw) })
            })
            .collect()
    }

    pub fn get_feature_info(
        &self,
        feature_name: &str,
        pkg_identifier: PackageIdentifier,
    ) -> Result<FeatureInfo> {
        let feature_name = HSTRING::from(feature_name);
        let mut feature_info = std::ptr::null_mut();
        // SAFETY: The input strings outlive the call, and the output pointer refers to a local variable.
        let handle = unsafe {
            DismGetFeatureInfo(
                self.id,
                PCWSTR::from_raw(feature_name.as_ptr()),
                match pkg_identifier.clone() {
                    PackageIdentifier::NotSpecified => PCWSTR::null(),
                    PackageIdentifier::Name(name) => PCWSTR::from_raw(HSTRING::from(name).as_ptr()),
                    PackageIdentifier::Path(path) => PCWSTR::from_raw(path.widen_path().as_ptr()),
                },
                pkg_identifier.into(),
                &mut feature_info,
            )
        };
        let _guard = DismAllocation(feature_info.cast());

        if handle.is_err() {
            return Err(DismError::GetFeatureInfoFailed(handle));
        }
        if feature_info.is_null() {
            return Err(DismError::InvalidDismOutput("feature info"));
        }

        // SAFETY: DISM returned a non-null allocation containing one initialized feature-info entry.
        FeatureInfo::try_from(unsafe { feature_info.read_unaligned() })
    }

    pub fn get_feature_parent(
        &self,
        feature_name: &str,
        pkg_identifier: PackageIdentifier,
    ) -> Result<Vec<Feature>> {
        let feature_name = HSTRING::from(feature_name);
        let mut features = std::ptr::null_mut();
        let mut count = 0;
        // SAFETY: The input strings outlive the call, and output pointers refer to local variables.
        let handle = unsafe {
            DismGetFeatureParent(
                self.id,
                PCWSTR::from_raw(feature_name.as_ptr()),
                match pkg_identifier.clone() {
                    PackageIdentifier::NotSpecified => PCWSTR::null(),
                    PackageIdentifier::Name(name) => PCWSTR::from_raw(HSTRING::from(name).as_ptr()),
                    PackageIdentifier::Path(path) => PCWSTR::from_raw(path.widen_path().as_ptr()),
                },
                pkg_identifier.into(),
                &mut features,
                &mut count,
            )
        };
        let _guard = DismAllocation(features.cast());

        if handle.is_err() {
            return Err(DismError::GetFeatureParentFailed(handle));
        }
        if count == 0 {
            return Ok(Vec::new());
        }
        if features.is_null() {
            return Err(DismError::InvalidDismOutput("feature parent array"));
        }

        // SAFETY: DISM returned a non-null allocation containing `count` feature entries.
        unsafe { std::slice::from_raw_parts(features, count as usize) }
            .iter()
            .map(|raw| {
                // SAFETY: Each element is initialized DISM-owned memory; packed fields are copied unaligned.
                Feature::try_from(unsafe { std::ptr::read_unaligned(raw) })
            })
            .collect()
    }

    pub fn disable_feature(
        &self,
        feature_name: &str,
        package_name: Option<&str>,
        remove_payload: bool,
    ) -> Result<()> {
        let feature_name = HSTRING::from(feature_name);
        let package_name = package_name.map(HSTRING::from);
        // SAFETY: Input strings remain alive for the call; optional values are null or valid pointers.
        let handle = unsafe {
            DismDisableFeature(
                self.id,
                PCWSTR::from_raw(feature_name.as_ptr()),
                package_name
                    .as_ref()
                    .map_or(PCWSTR::null(), |name| PCWSTR::from_raw(name.as_ptr())),
                BOOL::from(remove_payload),
                HANDLE(std::ptr::null_mut()),
                None,
                std::ptr::null_mut(),
            )
        };
        if handle.is_err() {
            return Err(DismError::DisableFeatureFailed(handle));
        }
        Ok(())
    }

    pub fn enable_feature(
        &self,
        feature_name: &str,
        pkg_identifier: PackageIdentifier,
        limit_access: bool,
        source_paths: &[PathBuf],
        enable_all: bool,
    ) -> Result<()> {
        let feature_name = HSTRING::from(feature_name);
        let source_path_strings = source_paths
            .iter()
            .map(|path| path.widen_path())
            .collect::<Vec<_>>();
        let source_path_pointers = source_path_strings
            .iter()
            .map(|path| PCWSTR::from_raw(path.as_ptr()))
            .collect::<Vec<_>>();
        let source_path_count = u32::try_from(source_path_pointers.len())?;
        // SAFETY: Input strings and the source-path array remain alive for the call.
        let handle = unsafe {
            DismEnableFeature(
                self.id,
                PCWSTR::from_raw(feature_name.as_ptr()),
                match pkg_identifier.clone() {
                    PackageIdentifier::NotSpecified => PCWSTR::null(),
                    PackageIdentifier::Name(name) => PCWSTR::from_raw(HSTRING::from(name).as_ptr()),
                    PackageIdentifier::Path(path) => PCWSTR::from_raw(path.widen_path().as_ptr()),
                },
                pkg_identifier.into(),
                BOOL::from(limit_access),
                if source_path_pointers.is_empty() {
                    std::ptr::null()
                } else {
                    source_path_pointers.as_ptr()
                },
                source_path_count,
                BOOL::from(enable_all),
                HANDLE(std::ptr::null_mut()),
                None,
                std::ptr::null_mut(),
            )
        };
        if handle.is_err() {
            return Err(DismError::EnableFeatureFailed(handle));
        }
        Ok(())
    }

    pub fn get_capabilities(&self) -> Result<Vec<Capability>> {
        let mut capabilities = std::ptr::null_mut();
        let mut count = 0;
        // SAFETY: Output pointers refer to local variables initialized for the DISM call.
        let handle = unsafe { DismGetCapabilities(self.id, &mut capabilities, &mut count) };
        let _guard = DismAllocation(capabilities.cast());

        if handle.is_err() {
            return Err(DismError::GetCapabilitiesFailed(handle));
        }
        if count == 0 {
            return Ok(Vec::new());
        }
        if capabilities.is_null() {
            return Err(DismError::InvalidDismOutput("capability array"));
        }

        // SAFETY: DISM returned a non-null allocation containing `count` capability entries.
        unsafe { std::slice::from_raw_parts(capabilities, count as usize) }
            .iter()
            .map(|raw| {
                // SAFETY: Each element is initialized DISM-owned memory.
                Capability::try_from(unsafe { std::ptr::read_unaligned(raw) })
            })
            .collect()
    }

    pub fn get_capability_info(&self, name: &str) -> Result<CapabilityInfo> {
        let name = HSTRING::from(name);
        let mut info = std::ptr::null_mut();
        // SAFETY: The input string outlives the call, and the output pointer refers to a local variable.
        let handle =
            unsafe { DismGetCapabilityInfo(self.id, PCWSTR::from_raw(name.as_ptr()), &mut info) };
        let _guard = DismAllocation(info.cast());

        if handle.is_err() {
            return Err(DismError::GetCapabilityInfoFailed(handle));
        }
        if info.is_null() {
            return Err(DismError::InvalidDismOutput("capability info"));
        }

        // SAFETY: DISM returned a non-null allocation containing one initialized capability-info entry.
        CapabilityInfo::try_from(unsafe { info.read_unaligned() })
    }

    pub fn remove_capability(&self, name: &str) -> Result<()> {
        let name = HSTRING::from(name);
        // SAFETY: The input string outlives the call; no optional pointers are supplied.
        let handle = unsafe {
            DismRemoveCapability(
                self.id,
                PCWSTR::from_raw(name.as_ptr()),
                HANDLE(std::ptr::null_mut()),
                None,
                std::ptr::null_mut(),
            )
        };
        if handle.is_err() {
            return Err(DismError::RemoveCapabilityFailed(handle));
        }
        Ok(())
    }

    pub fn add_capability(
        &self,
        name: &str,
        limit_access: bool,
        source_paths: &[PathBuf],
    ) -> Result<()> {
        let name = HSTRING::from(name);
        let source_path_strings = source_paths
            .iter()
            .map(|path| path.widen_path())
            .collect::<Vec<_>>();
        let source_path_pointers = source_path_strings
            .iter()
            .map(|path| PCWSTR::from_raw(path.as_ptr()))
            .collect::<Vec<_>>();
        let source_path_count = u32::try_from(source_path_pointers.len())?;
        // SAFETY: Input strings and the source-path array remain alive for the call.
        let handle = unsafe {
            DismAddCapability(
                self.id,
                PCWSTR::from_raw(name.as_ptr()),
                BOOL::from(limit_access),
                if source_path_pointers.is_empty() {
                    std::ptr::null()
                } else {
                    source_path_pointers.as_ptr()
                },
                source_path_count,
                HANDLE(std::ptr::null_mut()),
                None,
                std::ptr::null_mut(),
            )
        };
        if handle.is_err() {
            return Err(DismError::AddCapabilityFailed(handle));
        }
        Ok(())
    }

    pub fn get_drivers(&self, all_drivers: bool) -> Result<Vec<DriverPackage>> {
        let mut driver_packages = std::ptr::null_mut();
        let mut count = 0;
        // SAFETY: Output pointers refer to local variables initialized for the DISM call.
        let handle = unsafe {
            DismGetDrivers(
                self.id,
                BOOL::from(all_drivers),
                &mut driver_packages,
                &mut count,
            )
        };
        let _guard = DismAllocation(driver_packages.cast());

        if handle.is_err() {
            return Err(DismError::GetDriversFailed(handle));
        }
        if count == 0 {
            return Ok(Vec::new());
        }
        if driver_packages.is_null() {
            return Err(DismError::InvalidDismOutput("driver package array"));
        }

        // SAFETY: DISM returned a non-null allocation containing `count` driver package entries.
        unsafe { std::slice::from_raw_parts(driver_packages, count as usize) }
            .iter()
            .map(|raw| {
                // SAFETY: Each element is initialized DISM-owned memory.
                DriverPackage::try_from(unsafe { std::ptr::read_unaligned(raw) })
            })
            .collect()
    }

    pub fn get_driver_info(&self, driver_path: impl AsRef<Path>) -> Result<DriverInfo> {
        let driver_path = driver_path.as_ref().widen_path();
        let mut drivers = std::ptr::null_mut();
        let mut count = 0;
        let mut driver_package = std::ptr::null_mut();
        // SAFETY: The input path outlives the call, and output pointers refer to local variables.
        let handle = unsafe {
            DismGetDriverInfo(
                self.id,
                PCWSTR::from_raw(driver_path.as_ptr()),
                &mut drivers,
                &mut count,
                &mut driver_package,
            )
        };
        let _drivers_guard = DismAllocation(drivers.cast());
        let _package_guard = DismAllocation(driver_package.cast());

        if handle.is_err() {
            return Err(DismError::GetDriverInfoFailed(handle));
        }
        if count > 0 && drivers.is_null() {
            return Err(DismError::InvalidDismOutput("driver info array"));
        }

        let driver_entries = if count == 0 {
            Vec::new()
        } else {
            // SAFETY: DISM returned a non-null allocation containing `count` driver entries.
            unsafe { std::slice::from_raw_parts(drivers, count as usize) }
                .iter()
                .map(|raw| {
                    // SAFETY: Each element is initialized DISM-owned memory.
                    Driver::try_from(unsafe { std::ptr::read_unaligned(raw) })
                })
                .collect::<Result<Vec<_>>>()?
        };

        let driver_package = if driver_package.is_null() {
            None
        } else {
            // SAFETY: DISM returned a non-null allocation containing one driver package entry.
            Some(DriverPackage::try_from(unsafe {
                driver_package.read_unaligned()
            })?)
        };

        Ok(DriverInfo {
            drivers: driver_entries,
            package: driver_package,
        })
    }

    pub fn remove_driver(&self, driver_path: &str) -> Result<()> {
        let driver_path = HSTRING::from(driver_path);
        // SAFETY: The input string outlives the call.
        let handle = unsafe { DismRemoveDriver(self.id, PCWSTR::from_raw(driver_path.as_ptr())) };
        if handle.is_err() {
            return Err(DismError::RemoveDriverFailed(handle));
        }
        Ok(())
    }

    pub fn add_driver(&self, driver_path: impl AsRef<Path>, force_unsigned: bool) -> Result<()> {
        let driver_path = driver_path.as_ref().widen_path();
        // SAFETY: The input path buffer outlives the call.
        let handle = unsafe {
            DismAddDriver(
                self.id,
                PCWSTR::from_raw(driver_path.as_ptr()),
                BOOL::from(force_unsigned),
            )
        };
        if handle.is_err() {
            return Err(DismError::AddDriverFailed(handle));
        }
        Ok(())
    }

    pub fn remove_package(&self, pkg_identifier: PackageIdentifier) -> Result<()> {
        let (package_identifier, package_name, package_path) = match pkg_identifier {
            PackageIdentifier::NotSpecified => {
                return Err(DismError::PackageIdentifierRequired);
            }
            PackageIdentifier::Name(name) => {
                (DismPackageIdentifier::Name, Some(HSTRING::from(name)), None)
            }
            PackageIdentifier::Path(path) => {
                (DismPackageIdentifier::Path, None, Some(path.widen_path()))
            }
        };
        let identifier = match (&package_name, &package_path) {
            (Some(name), _) => PCWSTR::from_raw(name.as_ptr()),
            (_, Some(path)) => PCWSTR::from_raw(path.as_ptr()),
            _ => return Err(DismError::PackageIdentifierRequired),
        };
        // SAFETY: The identifier buffer remains alive for the call.
        let handle = unsafe {
            DismRemovePackage(
                self.id,
                identifier,
                package_identifier,
                HANDLE(std::ptr::null_mut()),
                None,
                std::ptr::null_mut(),
            )
        };
        if handle.is_err() {
            return Err(DismError::RemovePackageFailed(handle));
        }
        Ok(())
    }

    pub fn add_package(
        &self,
        package_path: impl AsRef<Path>,
        ignore_check: bool,
        prevent_pending: bool,
    ) -> Result<()> {
        let package_path = package_path.as_ref().widen_path();
        // SAFETY: The input path buffer outlives the call.
        let handle = unsafe {
            DismAddPackage(
                self.id,
                PCWSTR::from_raw(package_path.as_ptr()),
                BOOL::from(ignore_check),
                BOOL::from(prevent_pending),
                HANDLE(std::ptr::null_mut()),
                None,
                std::ptr::null_mut(),
            )
        };
        if handle.is_err() {
            return Err(DismError::AddPackageFailed(handle));
        }
        Ok(())
    }

    pub fn apply_unattend(
        &self,
        unattend_file: impl AsRef<Path>,
        single_session: bool,
    ) -> Result<()> {
        let unattend_file = unattend_file.as_ref().widen_path();
        // SAFETY: The answer-file path buffer outlives the call.
        let handle = unsafe {
            DismApplyUnattend(
                self.id,
                PCWSTR::from_raw(unattend_file.as_ptr()),
                BOOL::from(single_session),
            )
        };
        if handle.is_err() {
            return Err(DismError::ApplyUnattendFailed(handle));
        }
        Ok(())
    }

    pub fn commit_image(&self, flags: ImageCommitFlags) -> Result<()> {
        // SAFETY: No optional pointers are supplied; the session ID is owned by this open session.
        let handle = unsafe {
            DismCommitImage(
                self.id,
                flags.bits(),
                HANDLE(std::ptr::null_mut()),
                None,
                std::ptr::null_mut(),
            )
        };
        if handle.is_err() {
            return Err(DismError::CommitImageFailed(handle));
        }
        Ok(())
    }

    pub fn restore_image_health(&self, source_paths: &[PathBuf], limit_access: bool) -> Result<()> {
        let source_path_strings = source_paths
            .iter()
            .map(|path| path.widen_path())
            .collect::<Vec<_>>();
        let source_path_pointers = source_path_strings
            .iter()
            .map(|path| PCWSTR::from_raw(path.as_ptr()))
            .collect::<Vec<_>>();
        let source_path_count = u32::try_from(source_path_pointers.len())?;
        // SAFETY: The source-path buffers and pointer array remain alive for the call.
        let handle = unsafe {
            DismRestoreImageHealth(
                self.id,
                if source_path_pointers.is_empty() {
                    std::ptr::null()
                } else {
                    source_path_pointers.as_ptr()
                },
                source_path_count,
                BOOL::from(limit_access),
                HANDLE(std::ptr::null_mut()),
                None,
                std::ptr::null_mut(),
            )
        };
        if handle.is_err() {
            return Err(DismError::RestoreImageHealthFailed(handle));
        }
        Ok(())
    }
}

impl Drop for DISMSession<'_> {
    fn drop(&mut self) {
        unsafe {
            let _ = DismCloseSession(self.id);
        }
    }
}

#[derive(Debug, getset::Getters)]
pub struct DISMSession<'runtime> {
    id: u32,
    state: DismSessionState,
    // This borrow prevents DISM from being dropped before this session closes.
    _runtime: PhantomData<&'runtime DISM>,
}

#[derive(Debug, Clone, getset::Getters)]
pub struct Feature {
    #[getset(get = "pub")]
    name: String,
    #[getset(get = "pub")]
    state: FeatureState,
}

#[derive(Debug, Clone, getset::Getters)]
pub struct FeatureInfo {
    pub feature_name: String,
    pub feature_state: FeatureState,
    pub display_name: String,
    pub description: String,
    pub restart_required: RestartRequired,
    pub custom_properties: Vec<CustomProperty>,
}

#[derive(Debug, Clone, getset::Getters)]
pub struct Capability {
    #[getset(get = "pub")]
    name: String,
    #[getset(get = "pub")]
    state: FeatureState,
}

#[derive(Debug, Clone, getset::Getters)]
pub struct CapabilityInfo {
    pub name: String,
    pub state: FeatureState,
    pub display_name: String,
    pub description: String,
    pub download_size: u32,
    pub install_size: u32,
}

#[derive(Debug, Clone, getset::Getters)]
pub struct Driver {
    pub manufacturer_name: String,
    pub hardware_description: String,
    pub hardware_id: String,
    pub architecture: u32,
    pub service_name: String,
    pub compatible_ids: String,
    pub exclude_ids: String,
}

#[derive(Debug, Clone, getset::Getters)]
pub struct DriverPackage {
    pub published_name: String,
    pub original_file_name: String,
    pub in_box: bool,
    pub catalog_file: String,
    pub class_name: String,
    pub class_guid: String,
    pub class_description: String,
    pub boot_critical: bool,
    pub driver_signature: DriverSignature,
    pub provider_name: String,
    pub date: Option<PlainDateTime>,
    pub major_version: u32,
    pub minor_version: u32,
    pub build: u32,
    pub revision: u32,
}

#[derive(Debug, Clone, getset::Getters)]
pub struct DriverInfo {
    pub drivers: Vec<Driver>,
    pub package: Option<DriverPackage>,
}

impl TryFrom<DismDriverRaw> for Driver {
    type Error = DismError;

    fn try_from(raw: DismDriverRaw) -> std::result::Result<Self, Self::Error> {
        Ok(Self {
            manufacturer_name: read_string!(raw, manufacturer_name),
            hardware_description: read_string!(raw, hardware_description),
            hardware_id: read_string!(raw, hardware_id),
            architecture: read_raw_field!(raw, architecture),
            service_name: read_string!(raw, service_name),
            compatible_ids: read_string!(raw, compatible_ids),
            exclude_ids: read_string!(raw, exclude_ids),
        })
    }
}

impl TryFrom<DismDriverPackageRaw> for DriverPackage {
    type Error = DismError;

    fn try_from(raw: DismDriverPackageRaw) -> std::result::Result<Self, Self::Error> {
        Ok(Self {
            published_name: read_string!(raw, published_name),
            original_file_name: read_string!(raw, original_file_name),
            in_box: read_raw_field!(raw, in_box).as_bool(),
            catalog_file: read_string!(raw, catalog_file),
            class_name: read_string!(raw, class_name),
            class_guid: read_string!(raw, class_guid),
            class_description: read_string!(raw, class_description),
            boot_critical: read_raw_field!(raw, boot_critical).as_bool(),
            driver_signature: DriverSignature::from(read_raw_field!(raw, driver_signature)),
            provider_name: read_string!(raw, provider_name),
            date: read_raw_field!(raw, date).try_into()?,
            major_version: read_raw_field!(raw, major_version),
            minor_version: read_raw_field!(raw, minor_version),
            build: read_raw_field!(raw, build),
            revision: read_raw_field!(raw, revision),
        })
    }
}

impl TryFrom<DismCapabilityRaw> for Capability {
    type Error = DismError;

    fn try_from(raw: DismCapabilityRaw) -> std::result::Result<Self, Self::Error> {
        Ok(Self {
            // SAFETY: This string belongs to the DISM allocation guarded by the caller.
            name: unsafe { addr_of!(raw.name).read_unaligned().to_string()? },
            state: FeatureState::from(read_raw_field!(raw, state)),
        })
    }
}

impl TryFrom<DismCapabilityInfoRaw> for CapabilityInfo {
    type Error = DismError;

    fn try_from(raw: DismCapabilityInfoRaw) -> std::result::Result<Self, Self::Error> {
        Ok(Self {
            name: read_string!(raw, name),
            state: FeatureState::from(read_raw_field!(raw, state)),
            display_name: read_string!(raw, display_name),
            description: read_string!(raw, description),
            download_size: read_raw_field!(raw, download_size),
            install_size: read_raw_field!(raw, install_size),
        })
    }
}

impl TryFrom<DismFeatureRaw> for Feature {
    type Error = DismError;

    fn try_from(raw: DismFeatureRaw) -> std::result::Result<Self, Self::Error> {
        Ok(Self {
            // SAFETY: These strings are owned by the DISM allocation guarded by the caller.
            name: unsafe { addr_of!(raw.feature_name).read_unaligned().to_string()? },
            // SAFETY: The state field is initialized in the DISM-owned feature entry.
            state: FeatureState::from(unsafe { addr_of!(raw.state).read_unaligned() }),
        })
    }
}

impl TryFrom<DismFeatureInfoRaw> for FeatureInfo {
    type Error = DismError;

    fn try_from(raw: DismFeatureInfoRaw) -> std::result::Result<Self, Self::Error> {
        let custom_property = read_raw_field!(raw, custom_property);
        let custom_property_count = read_raw_field!(raw, custom_property_count);
        let custom_properties = if custom_property_count == 0 {
            Vec::new()
        } else if custom_property.is_null() {
            return Err(DismError::InvalidDismOutput("feature custom properties"));
        } else {
            // SAFETY: DISM returned this custom-property array as part of the owned feature-info allocation.
            unsafe { std::slice::from_raw_parts(custom_property, custom_property_count as usize) }
                .iter()
                .map(|property| {
                    Ok(CustomProperty {
                        // SAFETY: DISM-owned property strings remain valid until the allocation guard is dropped.
                        name: unsafe { addr_of!(property.name).read_unaligned().to_string()? },
                        // SAFETY: DISM-owned property strings remain valid until the allocation guard is dropped.
                        value: unsafe { addr_of!(property.value).read_unaligned().to_string()? },
                        // SAFETY: DISM-owned property strings remain valid until the allocation guard is dropped.
                        path: unsafe { addr_of!(property.path).read_unaligned().to_string()? }
                            .into(),
                    })
                })
                .collect::<Result<Vec<_>>>()?
        };

        Ok(Self {
            feature_name: read_string!(raw, feature_name),
            feature_state: FeatureState::from(read_raw_field!(raw, feature_state)),
            display_name: read_string!(raw, display_name),
            description: read_string!(raw, description),
            restart_required: RestartRequired::from(read_raw_field!(raw, restart_required)),
            custom_properties,
        })
    }
}

#[derive(Debug, Clone, getset::Getters)]
pub struct Package {
    #[getset(get = "pub")]
    name: String,
    #[getset(get = "pub")]
    state: PackageState,
    #[getset(get = "pub")]
    release_type: ReleaseType,
    #[getset(get = "pub")]
    install_time: Option<PlainDateTime>,
}

impl TryFrom<DismPackageRaw> for Package {
    type Error = DismError;

    fn try_from(value: DismPackageRaw) -> std::result::Result<Self, Self::Error> {
        Ok(Self {
            name: unsafe { addr_of!(value.package_name).read_unaligned().to_string()? },
            state: PackageState::from(unsafe { addr_of!(value.package_state).read_unaligned() }),
            release_type: ReleaseType::from(unsafe {
                addr_of!(value.release_type).read_unaligned()
            }),
            install_time: unsafe { addr_of!(value.install_time).read_unaligned() }.try_into()?,
        })
    }
}

#[derive(Debug, Clone, getset::Getters)]
pub struct CustomProperty {
    pub name: String,
    pub value: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, getset::Getters)]
pub struct PackageInfo {
    pub package_name: String,
    pub package_state: PackageState,
    pub release_type: Option<ReleaseType>,
    pub install_time: Option<PlainDateTime>,
    pub applicable: bool,
    pub copyright: String,
    pub company: String,
    pub creation_time: Option<PlainDateTime>,
    pub display_name: String,
    pub description: String,
    pub install_client: String,
    pub install_package_name: String,
    pub last_update_time: Option<PlainDateTime>,
    pub product_name: String,
    pub product_version: String,
    pub restart_required: RestartRequired,
    pub fully_offline: FullyOfflineInstallable,
    pub support_information: String,
    pub custom_properties: Vec<CustomProperty>,
    pub features: Vec<FeatureState>,
}

impl TryFrom<DismPackageInfoRaw> for PackageInfo {
    type Error = DismError;

    fn try_from(raw: DismPackageInfoRaw) -> std::result::Result<Self, Self::Error> {
        let custom_property = read_raw_field!(raw, custom_property);
        let custom_property_count = read_raw_field!(raw, custom_property_count);
        let custom_properties = if custom_property_count == 0 {
            Vec::new()
        } else if custom_property.is_null() {
            return Err(DismError::InvalidDismOutput("package custom properties"));
        } else {
            // SAFETY: The custom-property array belongs to the DISM-owned package-info allocation.
            unsafe { std::slice::from_raw_parts(custom_property, custom_property_count as usize) }
                .iter()
                .map(|e| {
                    Ok(CustomProperty {
                        // SAFETY: DISM-owned property strings remain valid until the root allocation is freed.
                        name: unsafe { addr_of!(e.name).read_unaligned().to_string()? },
                        // SAFETY: DISM-owned property strings remain valid until the root allocation is freed.
                        value: unsafe { addr_of!(e.value).read_unaligned().to_string()? },
                        // SAFETY: DISM-owned property strings remain valid until the root allocation is freed.
                        path: unsafe { addr_of!(e.path).read_unaligned().to_string()? }.into(),
                    })
                })
                .collect::<Result<Vec<CustomProperty>>>()?
        };

        let feature = read_raw_field!(raw, feature);
        let feature_count = read_raw_field!(raw, feature_count);
        let features = if feature_count == 0 {
            Vec::new()
        } else if feature.is_null() {
            return Err(DismError::InvalidDismOutput("package feature array"));
        } else {
            // SAFETY: The feature array belongs to the DISM-owned package-info allocation.
            unsafe { std::slice::from_raw_parts(feature, feature_count as usize) }
                .iter()
                .map(|e| FeatureState::from(read_raw_field!(e, state)))
                .collect::<Vec<FeatureState>>()
        };

        let package_info = PackageInfo {
            package_name: read_string!(raw, package_name),
            package_state: PackageState::from(raw.package_state),
            release_type: ReleaseType::try_from(raw.release_type).ok(),
            install_time: read_try_into!(raw, install_time),
            applicable: raw.applicable.as_bool(),
            copyright: read_string!(raw, copyright),
            company: read_string!(raw, company),
            creation_time: read_try_into!(raw, creation_time),
            display_name: read_string!(raw, display_name),
            description: read_string!(raw, description),
            install_client: read_string!(raw, install_client),
            install_package_name: read_string!(raw, install_package_name),
            last_update_time: read_try_into!(raw, last_update_time),
            product_name: read_string!(raw, product_name),
            product_version: read_string!(raw, product_version),
            restart_required: RestartRequired::from(raw.restart_required),
            fully_offline: FullyOfflineInstallable::from(raw.fully_offline),
            support_information: read_string!(raw, support_information),
            custom_properties,
            features,
        };

        Ok(package_info)
    }
}

impl TryInto<Option<PlainDateTime>> for SystemTimeRaw {
    type Error = SystemTimeConversionError;
    fn try_into(self) -> std::result::Result<Option<time::PlainDateTime>, Self::Error> {
        if self.year == 0
            && self.month == 0
            && self.day == 0
            && self.hour == 0
            && self.minute == 0
            && self.second == 0
            && self.milliseconds == 0
        {
            return Ok(None);
        }

        let date = time::Date::from_calendar_date(
            i32::try_from(self.year).map_err(|_| SystemTimeConversionError::FieldOutOfRange)?,
            time::Month::try_from(
                u8::try_from(self.month).map_err(|_| SystemTimeConversionError::FieldOutOfRange)?,
            )
            .map_err(|_| SystemTimeConversionError::FieldOutOfRange)?,
            u8::try_from(self.day).map_err(|_| SystemTimeConversionError::FieldOutOfRange)?,
        )
        .map_err(|err| SystemTimeConversionError::InvalidDateOrTime(err))?;

        let time = time::Time::from_hms_milli(
            u8::try_from(self.hour).map_err(|_| SystemTimeConversionError::FieldOutOfRange)?,
            u8::try_from(self.minute).map_err(|_| SystemTimeConversionError::FieldOutOfRange)?,
            u8::try_from(self.second).map_err(|_| SystemTimeConversionError::FieldOutOfRange)?,
            u16::try_from(self.milliseconds)
                .map_err(|_| SystemTimeConversionError::FieldOutOfRange)?,
        )
        .map_err(|err| SystemTimeConversionError::InvalidDateOrTime(err))?;

        let datetime = time::PlainDateTime::new(date, time);

        Ok(Some(datetime))
    }
}

struct DismAllocation(*mut c_void);

impl Drop for DismAllocation {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: The pointer came from a DISM API output allocation and is freed exactly once.
            unsafe {
                let _ = DismDelete(self.0);
            }
        }
    }
}

type Result<T> = std::result::Result<T, DismError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DismSessionState {
    Open,
    Closed,
}

#[derive(Debug, Clone)]
pub enum PackageIdentifier {
    NotSpecified,
    Name(String),
    Path(PathBuf),
}

impl Into<DismPackageIdentifier> for PackageIdentifier {
    fn into(self) -> DismPackageIdentifier {
        match self {
            PackageIdentifier::NotSpecified => DismPackageIdentifier::None,
            PackageIdentifier::Name(_) => DismPackageIdentifier::Name,
            PackageIdentifier::Path(_) => DismPackageIdentifier::Path,
        }
    }
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, strum_macros::Display, num_enum::FromPrimitive)]
pub enum PackageState {
    #[default]
    NotPresent = 0,
    UninstallPending = 1,
    Staged = 2,
    Removed = 3,
    Installed = 4,
    InstallPending = 5,
    Superseded = 6,
    PartiallyInstalled = 7,
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, strum_macros::Display, num_enum::FromPrimitive)]
pub enum ReleaseType {
    CriticalUpdate = 0,
    Driver = 1,
    FeaturePack = 2,
    Hotfix = 3,
    SecurityUpdate = 4,
    SoftwareUpdate = 5,
    Update = 6,
    UpdateRollup = 7,
    LanguagePack = 8,
    Foundation = 9,
    ServicePack = 10,
    Product = 11,
    LocalPack = 12,
    #[num_enum(default)]
    Other = 13,
    OnDemandPack = 14,
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, strum_macros::Display, num_enum::FromPrimitive)]
pub enum RestartRequired {
    No = 0,
    #[num_enum(default)]
    Possible = 1,
    Required = 2,
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, strum_macros::Display, num_enum::FromPrimitive)]
pub enum FullyOfflineInstallable {
    Installable = 0,
    NotInstallable = 1,
    #[num_enum(default)]
    InstallableUndetermined = 2,
}

#[repr(i32)]
#[derive(Debug, Clone, num_enum::FromPrimitive)]
pub enum FeatureState {
    #[num_enum(default)]
    NotPresent = 0,
    UninstallPending = 1,
    Staged = 2,
    Removed = 3,
    Installed = 4,
    InstallPending = 5,
    Superseded = 6,
    PartiallyInstalled = 7,
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, num_enum::FromPrimitive)]
pub enum DriverSignature {
    #[default]
    Unknown = 0,
    Unsigned = 1,
    Signed = 2,
}
