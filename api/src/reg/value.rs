use crate::reg::RegistryError;

/// The native type associated with a registry value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegistryValueType {
    None,
    String,
    ExpandString,
    Binary,
    Dword,
    MultiString,
    Qword,
    Other(u32),
}

/// An owned registry value with typed representations for common Windows types.
///
/// Unknown native value types retain their numeric type and original bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryValue {
    None(Vec<u8>),
    String(String),
    ExpandString(String),
    Binary(Vec<u8>),
    Dword(u32),
    MultiString(Vec<String>),
    Qword(u64),
    Other { type_code: u32, data: Vec<u8> },
}

impl RegistryValue {
    pub fn value_type(&self) -> RegistryValueType {
        match self {
            Self::None(_) => RegistryValueType::None,
            Self::String(_) => RegistryValueType::String,
            Self::ExpandString(_) => RegistryValueType::ExpandString,
            Self::Binary(_) => RegistryValueType::Binary,
            Self::Dword(_) => RegistryValueType::Dword,
            Self::MultiString(_) => RegistryValueType::MultiString,
            Self::Qword(_) => RegistryValueType::Qword,
            Self::Other { type_code, .. } => RegistryValueType::Other(*type_code),
        }
    }

    pub(crate) fn to_raw(&self) -> Result<(u32, Vec<u8>), RegistryError> {
        Ok(match self {
            Self::None(data) => (0, data.clone()),
            Self::String(value) => (1, encode_string(value)),
            Self::ExpandString(value) => (2, encode_string(value)),
            Self::Binary(data) => (3, data.clone()),
            Self::Dword(value) => (4, value.to_le_bytes().to_vec()),
            Self::MultiString(values) => {
                if values
                    .iter()
                    .any(|value| value.is_empty() || value.contains('\0'))
                {
                    return Err(RegistryError::InvalidValueData {
                        type_code: 7,
                        reason: "multi-string entries cannot be empty or contain NUL",
                    });
                }

                (7, encode_multi_string(values))
            }
            Self::Qword(value) => (11, value.to_le_bytes().to_vec()),
            Self::Other { type_code, data } => (*type_code, data.clone()),
        })
    }

    pub(crate) fn from_raw(type_code: u32, data: &[u8]) -> Result<Self, RegistryError> {
        match type_code {
            0 => Ok(Self::None(data.to_vec())),
            1 => decode_string(type_code, data).map(Self::String),
            2 => decode_string(type_code, data).map(Self::ExpandString),
            3 => Ok(Self::Binary(data.to_vec())),
            4 => {
                let bytes: [u8; 4] =
                    data.try_into()
                        .map_err(|_| RegistryError::InvalidValueData {
                            type_code,
                            reason: "DWORD values must contain exactly four bytes",
                        })?;
                Ok(Self::Dword(u32::from_le_bytes(bytes)))
            }
            7 => decode_multi_string(type_code, data).map(Self::MultiString),
            11 => {
                let bytes: [u8; 8] =
                    data.try_into()
                        .map_err(|_| RegistryError::InvalidValueData {
                            type_code,
                            reason: "QWORD values must contain exactly eight bytes",
                        })?;
                Ok(Self::Qword(u64::from_le_bytes(bytes)))
            }
            _ => Ok(Self::Other {
                type_code,
                data: data.to_vec(),
            }),
        }
    }
}

impl TryFrom<RegistryValue> for String {
    type Error = RegistryError;

    fn try_from(value: RegistryValue) -> Result<Self, Self::Error> {
        match value {
            RegistryValue::String(value) | RegistryValue::ExpandString(value) => Ok(value),
            value => Err(RegistryError::UnexpectedValueType {
                expected: "string",
                actual: value.value_type(),
            }),
        }
    }
}

impl TryFrom<RegistryValue> for u32 {
    type Error = RegistryError;

    fn try_from(value: RegistryValue) -> Result<Self, Self::Error> {
        match value {
            RegistryValue::Dword(value) => Ok(value),
            value => Err(RegistryError::UnexpectedValueType {
                expected: "DWORD",
                actual: value.value_type(),
            }),
        }
    }
}

impl TryFrom<RegistryValue> for u64 {
    type Error = RegistryError;

    fn try_from(value: RegistryValue) -> Result<Self, Self::Error> {
        match value {
            RegistryValue::Qword(value) => Ok(value),
            value => Err(RegistryError::UnexpectedValueType {
                expected: "QWORD",
                actual: value.value_type(),
            }),
        }
    }
}

impl TryFrom<RegistryValue> for Vec<String> {
    type Error = RegistryError;

    fn try_from(value: RegistryValue) -> Result<Self, Self::Error> {
        match value {
            RegistryValue::MultiString(value) => Ok(value),
            value => Err(RegistryError::UnexpectedValueType {
                expected: "multi-string",
                actual: value.value_type(),
            }),
        }
    }
}

impl TryFrom<RegistryValue> for Vec<u8> {
    type Error = RegistryError;

    fn try_from(value: RegistryValue) -> Result<Self, Self::Error> {
        match value {
            RegistryValue::Binary(value) => Ok(value),
            value => Err(RegistryError::UnexpectedValueType {
                expected: "binary",
                actual: value.value_type(),
            }),
        }
    }
}

fn encode_string(value: &str) -> Vec<u8> {
    value
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn encode_multi_string(values: &[String]) -> Vec<u8> {
    let mut units = values
        .iter()
        .flat_map(|value| value.encode_utf16().chain(std::iter::once(0)))
        .collect::<Vec<_>>();
    units.push(0);
    if values.is_empty() {
        units.push(0);
    }

    units.into_iter().flat_map(u16::to_le_bytes).collect()
}

fn decode_units(type_code: u32, data: &[u8]) -> Result<Vec<u16>, RegistryError> {
    if data.len() & 1 != 0 {
        return Err(RegistryError::InvalidValueData {
            type_code,
            reason: "UTF-16 registry data must contain an even number of bytes",
        });
    }

    Ok(data
        .chunks(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect())
}

fn decode_string(type_code: u32, data: &[u8]) -> Result<String, RegistryError> {
    let mut units = decode_units(type_code, data)?;
    if units.last() == Some(&0) {
        units.pop();
    }

    String::from_utf16(&units).map_err(RegistryError::from)
}

fn decode_multi_string(type_code: u32, data: &[u8]) -> Result<Vec<String>, RegistryError> {
    let mut units = decode_units(type_code, data)?;
    while units.last() == Some(&0) {
        units.pop();
    }
    if units.is_empty() {
        return Ok(Vec::new());
    }

    let value = String::from_utf16(&units).map_err(RegistryError::from)?;
    let values = value.split('\0').map(str::to_owned).collect::<Vec<_>>();
    if values.iter().any(String::is_empty) {
        return Err(RegistryError::InvalidValueData {
            type_code,
            reason: "multi-string data contains an empty entry",
        });
    }

    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_common_exported_registry_values() {
        let examples = [
            RegistryValue::String(String::from("Default Beep")),
            RegistryValue::ExpandString(String::from("%SystemRoot%\\System32")),
            RegistryValue::MultiString(vec![String::from("RpcSs"), String::from("Power")]),
            RegistryValue::MultiString(Vec::new()),
            RegistryValue::Dword(0x0038_0000),
            RegistryValue::Qword(0x0102_0304_0506_0708),
            RegistryValue::Binary(vec![0x02, 0x00, 0xff]),
            RegistryValue::None(vec![0x00, 0xff]),
        ];

        for expected in examples {
            let (type_code, bytes) = expected.to_raw().unwrap();
            assert_eq!(
                RegistryValue::from_raw(type_code, &bytes).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn preserves_unknown_registry_types_and_bytes() {
        let expected = RegistryValue::Other {
            type_code: 0x1234,
            data: vec![0x00, 0x7f, 0xff],
        };
        let (type_code, data) = expected.to_raw().unwrap();

        assert_eq!(RegistryValue::from_raw(type_code, &data).unwrap(), expected);
    }

    #[test]
    fn rejects_malformed_typed_values() {
        assert!(matches!(
            RegistryValue::from_raw(4, &[1, 2]),
            Err(RegistryError::InvalidValueData { type_code: 4, .. })
        ));
        assert!(matches!(
            RegistryValue::from_raw(1, &[0]),
            Err(RegistryError::InvalidValueData { type_code: 1, .. })
        ));
        assert!(matches!(
            RegistryValue::from_raw(11, &[0; 4]),
            Err(RegistryError::InvalidValueData { type_code: 11, .. })
        ));
    }

    #[test]
    fn converts_registry_values_to_requested_types() {
        let value = RegistryValue::ExpandString(String::from("%SystemRoot%"));
        let value: String = value.try_into().unwrap();
        assert_eq!(value, "%SystemRoot%");

        let value = RegistryValue::Dword(42);
        let value: u32 = value.try_into().unwrap();
        assert_eq!(value, 42);

        let error = String::try_from(RegistryValue::Dword(42)).unwrap_err();
        assert!(matches!(
            error,
            RegistryError::UnexpectedValueType {
                expected: "string",
                actual: RegistryValueType::Dword
            }
        ));
    }

    #[test]
    fn rejects_unrepresentable_multi_string_entries() {
        for values in [vec![String::new()], vec![String::from("first\0second")]] {
            assert!(matches!(
                RegistryValue::MultiString(values).to_raw(),
                Err(RegistryError::InvalidValueData { type_code: 7, .. })
            ));
        }
    }
}
