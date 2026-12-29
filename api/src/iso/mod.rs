mod error;
#[cfg(windows)]
mod imapi;

pub use error::IsoError;
use std::io::Write;
use std::path::Path;

/// the kind and size of one child in an extracted iso workspace
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IsoEntry {
    pub name: std::ffi::OsString,
    pub kind: EntryKind,
}

/// the filesystem entry type and file size, when applicable
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryKind {
    File { size: u64 },
    Directory,
    Other,
}

/// list the immediate contents of an extracted iso directory
pub fn list(directory: impl AsRef<Path>) -> Result<Vec<IsoEntry>, IsoError> {
    let mut entries = std::fs::read_dir(directory)?
        .map(|entry| {
            let entry = entry?;
            let metadata = std::fs::symlink_metadata(entry.path())?;
            let kind = if metadata.file_type().is_file() {
                EntryKind::File {
                    size: metadata.len(),
                }
            } else if metadata.file_type().is_dir() {
                EntryKind::Directory
            } else {
                EntryKind::Other
            };

            Ok(IsoEntry {
                name: entry.file_name(),
                kind,
            })
        })
        .collect::<Result<Vec<_>, std::io::Error>>()?;
    entries.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(entries)
}

/// extract iso files into an empty destination directory
pub fn extract(iso: impl AsRef<Path>, destination: impl AsRef<Path>) -> Result<(), IsoError> {
    use std::fs::{self, File};

    let destination = destination.as_ref();
    let created_destination = prepare_extraction_directory(destination)?;
    let result = (|| {
        let mut image = File::open(iso.as_ref())?;
        let iso_label = format!("{:?}", iso.as_ref());
        let root = match isomage::udf::parse_udf(&mut image) {
            Ok(root) => root,
            Err(_) => {
                use std::io::{Seek, SeekFrom};

                image.seek(SeekFrom::Start(0))?;
                isomage::detect_and_parse_filesystem(&mut image, &iso_label)?
            }
        };
        let destination = destination
            .to_str()
            .ok_or_else(|| IsoError::NonUtf8ExtractionDestination(destination.to_path_buf()))?;

        // isomage extracts every parsed entry and checks each path against this root
        isomage::extract_node(&mut image, &root, destination)?;
        Ok::<_, IsoError>(())
    })();

    if let Err(operation) = result {
        let cleanup = if created_destination {
            fs::remove_dir_all(destination)
        } else {
            clear_directory(destination)
        };

        if let Err(cleanup) = cleanup {
            return Err(IsoError::CleanupFailed {
                operation: Box::new(operation),
                cleanup,
            });
        }

        return Err(operation);
    }

    Ok(())
}

fn prepare_extraction_directory(destination: &Path) -> Result<bool, IsoError> {
    use std::fs;
    use std::io;

    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;

    match fs::create_dir(destination) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let metadata = fs::symlink_metadata(destination)?;
            if !metadata.is_dir() || metadata.file_type().is_symlink() {
                return Err(IsoError::ExtractionDestinationNotDirectory(
                    destination.to_path_buf(),
                ));
            }

            if fs::read_dir(destination)?.next().transpose()?.is_some() {
                return Err(IsoError::ExtractionDestinationNotEmpty(
                    destination.to_path_buf(),
                ));
            }

            Ok(false)
        }
        Err(error) => Err(error.into()),
    }
}

fn clear_directory(directory: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(directory)? {
        let path = entry?.path();
        let metadata = std::fs::symlink_metadata(&path)?;
        if metadata.is_dir() && !metadata.file_type().is_symlink() {
            std::fs::remove_dir_all(path)?;
        } else {
            std::fs::remove_file(path)?;
        }
    }
    Ok(())
}

/// Write a bootable ISO image to a caller-provided output stream.
///
/// The caller owns output-file creation, temporary-file handling, and persistence.
#[cfg(windows)]
pub fn pack(source: impl AsRef<Path>, output: &mut impl Write) -> Result<(), IsoError> {
    use std::fs;

    let source = fs::canonicalize(source)?;
    if !source.is_dir() {
        return Err(IsoError::SourceNotDirectory(source));
    }

    imapi::write_image(&source, output)?;
    Ok(())
}

/// Packing requires Windows IMAPI2; no bytes are written on other platforms.
#[cfg(not(windows))]
pub fn pack(_source: impl AsRef<Path>, _output: &mut impl Write) -> Result<(), IsoError> {
    Err(IsoError::UnsupportedPlatform)
}
