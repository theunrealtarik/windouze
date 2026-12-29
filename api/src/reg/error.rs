use std::io;

/// Errors returned by the Windows Registry API wrapper.
#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    #[error("{call} failed with Windows error {code}: {source}")]
    Api {
        call: &'static str,
        code: u32,
        #[source]
        source: io::Error,
    },
    #[error("{context} contains an embedded NUL character")]
    InvalidName { context: &'static str },
    #[error("the offline hive mount name must be a non-empty single key name")]
    InvalidHiveMountName,
    #[error(
        "{privilege_name} is not assigned to this process token; run elevated with an account granted this privilege"
    )]
    PrivilegeNotAssigned { privilege_name: &'static str },
    #[error("RegLoadKeyW and RegUnLoadKeyW require HKEY_LOCAL_MACHINE or HKEY_USERS")]
    InvalidHiveRoot,
    #[error("invalid data for registry type {type_code}: {reason}")]
    InvalidValueData {
        type_code: u32,
        reason: &'static str,
    },
    #[error("registry value has type {actual:?}, expected {expected}")]
    UnexpectedValueType {
        expected: &'static str,
        actual: crate::reg::RegistryValueType,
    },
    #[error(
        "registry value {name:?} (type {type_code}, {data_length} data bytes) could not be decoded: {source}"
    )]
    ValueDecode {
        name: String,
        type_code: u32,
        data_length: usize,
        #[source]
        source: Box<RegistryError>,
    },
    #[error("registry value data exceeds the Windows API size limit")]
    ValueTooLarge,
    #[error("registry enumeration exceeded the Windows API index limit")]
    TooManyEntries,
    #[error("Windows returned a null registry key handle after a successful call")]
    NullHandle,
    #[error("registry string contains invalid UTF-16: {0}")]
    InvalidUtf16(#[from] std::string::FromUtf16Error),
}

impl From<std::convert::Infallible> for RegistryError {
    fn from(error: std::convert::Infallible) -> Self {
        match error {}
    }
}

impl RegistryError {
    pub(crate) fn from_status(call: &'static str, code: u32) -> Self {
        Self::Api {
            call,
            code,
            source: io::Error::from_raw_os_error(code as i32),
        }
    }

    pub(crate) fn is_not_found(&self) -> bool {
        matches!(self, Self::Api { code: 2 | 3, .. })
    }
}
