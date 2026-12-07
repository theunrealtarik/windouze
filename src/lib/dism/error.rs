use std::io;

use crate::types::HRESULT;

#[derive(Debug, thiserror::Error)]
pub enum DismError {
    #[error("failed to initialize DISM: {0}")]
    InitializeFailed(io::Error),
    #[error("failed to get mounted image info: {0}")]
    GetMountedImageInfoFailed(HRESULT),
    #[error("failed to convert DISM UTF-16 string")]
    InvalidUtf16(#[from] std::string::FromUtf16Error),
    #[error("failed to mount image: {0}")]
    MountImageFailed(HRESULT),
    #[error("failed to unmount image: {0}")]
    UnmountImageFailed(HRESULT),
    #[error("image has already been unmounted")]
    ImageAlreadyUnmounted,
    #[error("Failed to open DISM session: {0}")]
    SessionOpenFailed(HRESULT),
    #[error("Failed to close DISM session: {0}")]
    SessionCloseFailed(HRESULT),
    #[error("Failed to get DISM packages: {0}")]
    GetPackagesFailed(HRESULT),
    #[error("I/O error: {0}")]
    IoError(#[from] io::Error),

    // system time conversion errors
    #[error(transparent)]
    SystemTime(#[from] SystemTimeConversionError),

    #[error("failed to get package info: {0}")]
    GetPackageInfoFailed(HRESULT),
    #[error("failed to get features: {0}")]
    GetFeaturesFailed(HRESULT),
    #[error("failed to get feature info: {0}")]
    GetFeatureInfoFailed(HRESULT),
    #[error("failed to get feature parents: {0}")]
    GetFeatureParentFailed(HRESULT),
    #[error("failed to disable feature: {0}")]
    DisableFeatureFailed(HRESULT),
    #[error("failed to enable feature: {0}")]
    EnableFeatureFailed(HRESULT),
    #[error("DISM returned invalid output for {0}")]
    InvalidDismOutput(&'static str),
    #[error("source path count exceeds the DISM API limit: {0}")]
    SourcePathCountOutOfRange(#[from] std::num::TryFromIntError),
    #[error("failed to get capabilities: {0}")]
    GetCapabilitiesFailed(HRESULT),
    #[error("failed to get capability info: {0}")]
    GetCapabilityInfoFailed(HRESULT),
    #[error("failed to remove capability: {0}")]
    RemoveCapabilityFailed(HRESULT),
    #[error("failed to add capability: {0}")]
    AddCapabilityFailed(HRESULT),
    #[error("failed to get drivers: {0}")]
    GetDriversFailed(HRESULT),
    #[error("failed to get driver info: {0}")]
    GetDriverInfoFailed(HRESULT),
    #[error("failed to remove driver: {0}")]
    RemoveDriverFailed(HRESULT),
    #[error("failed to add driver: {0}")]
    AddDriverFailed(HRESULT),
    #[error("a package name or path is required")]
    PackageIdentifierRequired,
    #[error("failed to remove package: {0}")]
    RemovePackageFailed(HRESULT),
    #[error("failed to add package: {0}")]
    AddPackageFailed(HRESULT),
    #[error("failed to apply answer file: {0}")]
    ApplyUnattendFailed(HRESULT),
    #[error("failed to commit image: {0}")]
    CommitImageFailed(HRESULT),
    #[error("failed to get image info: {0}")]
    GetImageInfoFailed(HRESULT),
    #[error("failed to restore image health: {0}")]
    RestoreImageHealthFailed(HRESULT),
}

#[derive(Debug, thiserror::Error)]
pub enum SystemTimeConversionError {
    #[error("a SYSTEMTIME field was outside its valid range")]
    FieldOutOfRange,
    #[error(transparent)]
    InvalidDateOrTime(#[from] time::error::ComponentRange),
}
