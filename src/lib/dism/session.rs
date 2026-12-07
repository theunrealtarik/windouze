use std::path::{Path, PathBuf};
use std::ptr::addr_of;
use time::PlainDateTime;

use crate::dism::sys::{DismGetPackageInfo, DismPackageIdentifier};
use crate::macros::*;

use super::error::*;
use super::sys::{DismCloseSession, DismOpenSession};
use crate::{
    dism::sys::{DismGetPackages, DismPackageInfoRaw, DismPackageRaw, SystemTimeRaw},
    types::*,
};

type Result<T> = std::result::Result<T, DismError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DismSessionState {
    Open,
    Closed,
}

#[derive(Debug, getset::Getters)]
pub struct DISMSession {
    id: u32,
    state: DismSessionState,
}

impl DISMSession {
    pub fn new(
        image_path: impl AsRef<Path>,
        windows_directory: Option<&Path>,
        system_drive: Option<&Path>,
    ) -> Result<Self> {
        let image_path = image_path.as_ref();

        let mut session = 0u32;
        let handle = unsafe {
            DismOpenSession(
                PCWSTR::from_raw(image_path.widen_path().as_ptr()),
                windows_directory.map_or(PCWSTR::null(), |p| p.to_pcwstr()),
                system_drive.map_or(PCWSTR::null(), |p| p.to_pcwstr()),
                &mut session,
            )
        };

        if handle.is_ok() {
            Ok(Self {
                id: session,
                state: DismSessionState::Open,
            })
        } else {
            Err(DismError::SessionOpenFailed(handle))
        }
    }

    pub fn get_package_info(&self, pkg_identifier: PackageIdentifier) -> Result<PackageInfo> {
        let mut pkg_info_ptr: *mut DismPackageInfoRaw = std::ptr::null_mut();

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

        if handle.is_err() {
            return Err(DismError::GetPackageInfoFailed(handle));
        }

        if pkg_info_ptr.is_null() && !pkg_info_ptr.is_aligned() {
            return Err(DismError::GetPackageInfoFailed(handle));
        }

        Ok(PackageInfo::try_from(unsafe { *pkg_info_ptr })?)
    }

    pub fn get_packages(&self) -> Result<Vec<Package>> {
        let mut package: *mut DismPackageRaw = std::ptr::null_mut();
        let mut count: u32 = 0;

        let handle = unsafe { DismGetPackages(self.id, &mut package, &mut count) };
        if handle.is_err() {
            return Err(DismError::GetPackagesFailed(handle));
        }

        let entries = unsafe { std::slice::from_raw_parts(package, count as usize) };
        let packages = entries
            .iter()
            .map(|e| {
                let e = e.clone();
                Ok(Package::try_from(e)?)
            })
            .collect::<Result<Vec<Package>>>()?;

        Ok(packages)
    }
}

impl Drop for DISMSession {
    fn drop(&mut self) {
        unsafe {
            let _ = DismCloseSession(self.id);
        }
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

#[derive(Debug, Clone, getset::Getters)]
pub struct CustomProperty {
    pub name: String,
    pub value: String,
    pub path: PathBuf,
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
        let custom_properties = if raw.custom_property.is_null() && raw.custom_property_count == 0 {
            Vec::new()
        } else {
            unsafe {
                std::slice::from_raw_parts(raw.custom_property, raw.custom_property_count as usize)
            }
            .iter()
            .map(|e| {
                Ok(CustomProperty {
                    name: unsafe { addr_of!(e.name).read_unaligned().to_string()? },
                    value: unsafe { addr_of!(e.value).read_unaligned().to_string()? },
                    path: unsafe { addr_of!(e.path).read_unaligned().to_string()? }.into(),
                })
            })
            .collect::<Result<Vec<CustomProperty>>>()?
        };

        let features = if raw.feature.is_null() && raw.feature_count == 0 {
            Vec::new()
        } else {
            unsafe { std::slice::from_raw_parts(raw.feature, raw.feature_count as usize) }
                .iter()
                .map(|e| FeatureState::from(e.state))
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
