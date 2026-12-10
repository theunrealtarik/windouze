/// unaligned read of a (likely packed) struct field, without making a reference
#[macro_export]
macro_rules! read_field {
    ($raw:expr, $field:ident) => {
        // safety: `$raw` must point to valid, initialized memory for this field
        unsafe { ::core::ptr::addr_of!($raw.$field).read_unaligned() }
    };
}

/// read_field + `.to_string()?`
#[macro_export]
macro_rules! read_string {
    ($raw:expr, $field:ident) => {
        unsafe {
            ::core::ptr::addr_of!($raw.$field)
                .read_unaligned()
                .to_string()?
        }
    };
}

/// read_field + `.try_into()?`
#[macro_export]
macro_rules! read_try_into {
    ($raw:expr, $field:ident) => {
        read_field!($raw, $field).try_into()?
    };
}

#[macro_export]
macro_rules! read_raw_field {
    ($raw:ident, $field:ident) => {{
        // safety: the caller must pass a valid, initialized raw dism struct
        unsafe { std::ptr::addr_of!($raw.$field).read_unaligned() }
    }};
}

pub use read_field;
pub use read_raw_field;
pub use read_string;
pub use read_try_into;
