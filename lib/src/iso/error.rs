use std::{io, path::PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum IsoError {
    #[error("ISO packing is only supported on Windows")]
    UnsupportedPlatform,
    #[error("ISO parser or extraction failed: {0}")]
    Isomage(#[from] isomage::Error),
    #[error("IMAPI2 operation {operation} failed with HRESULT {hresult:#010X}: {message}")]
    Imapi {
        operation: &'static str,
        hresult: i32,
        message: String,
    },
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("ISO extraction destination is not a directory: {0}")]
    ExtractionDestinationNotDirectory(PathBuf),
    #[error("ISO extraction destination is not empty: {0}")]
    ExtractionDestinationNotEmpty(PathBuf),
    #[error("missing ISO output filename in destination: {0}")]
    MissingOutputFilename(PathBuf),
    #[error("boot image stream accepted {written} of {expected} bytes from {path}")]
    BootImageShortWrite {
        path: PathBuf,
        expected: usize,
        written: usize,
    },
    #[error("failed to allocate the IMAPI2 boot options array")]
    BootOptionsAllocationFailed,
    #[error("destination ISO already exists: {0}")]
    DestinationExists(PathBuf),
    #[error("destination is inside the source directory: {0}")]
    DestinationInsideSource(PathBuf),
    #[error("source is not a directory: {0}")]
    SourceNotDirectory(PathBuf),
    #[error("ISO extraction destination is not valid UTF-8: {0}")]
    NonUtf8ExtractionDestination(PathBuf),
    #[error("failed to clean up extraction output after {operation}: {cleanup}")]
    CleanupFailed {
        #[source]
        operation: Box<IsoError>,
        cleanup: io::Error,
    },
}
