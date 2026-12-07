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
}

#[derive(Debug, thiserror::Error)]
pub enum SystemTimeConversionError {
    #[error("a SYSTEMTIME field was outside its valid range")]
    FieldOutOfRange,
    #[error(transparent)]
    InvalidDateOrTime(#[from] time::error::ComponentRange),
}
