use std::{io, path::PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum WimError {
    #[error("{call} failed: {source}")]
    Api {
        call: &'static str,
        #[source]
        source: io::Error,
    },
    #[error("invalid image index {index}; source WIM contains {image_count} images")]
    InvalidImageIndex { index: u32, image_count: u32 },
    #[error("WIMGAPI returned boot image index {index} for a WIM containing {image_count} images")]
    InvalidBootImageIndex { index: u32, image_count: u32 },
    #[error("destination WIM already exists at {path}: {source}")]
    DestinationExists {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("failed to clean up destination WIM after {operation}: {cleanup}")]
    CleanupFailed {
        #[source]
        operation: Box<WimError>,
        cleanup: io::Error,
    },
    #[error("WIM image count or structure size exceeds the API limit: {0}")]
    CountOutOfRange(#[from] std::num::TryFromIntError),
    #[error("Deserialization failed: {0}")]
    DeError(#[from] quick_xml::de::DeError),
}

impl WimError {
    pub(super) fn last(call: &'static str) -> Self {
        Self::Api {
            call,
            source: io::Error::last_os_error(),
        }
    }
}
