mod error;
#[cfg(windows)]
mod imapi;

pub use error::IsoError;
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

/// standard windows bios and uefi boot images are included when present
#[cfg(windows)]
pub fn pack(source: impl AsRef<Path>, destination: impl AsRef<Path>) -> Result<(), IsoError> {
    use std::{fs, io::Write};

    let source = fs::canonicalize(source)?;
    if !source.is_dir() {
        return Err(IsoError::SourceNotDirectory(source));
    }

    let requested_destination = destination.as_ref();
    let file_name = requested_destination
        .file_name()
        .ok_or_else(|| IsoError::MissingOutputFilename(requested_destination.to_path_buf()))?;
    let requested_parent = requested_destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let parent = fs::canonicalize(requested_parent)?;
    let destination = parent.join(file_name);

    if destination.starts_with(&source) {
        return Err(IsoError::DestinationInsideSource(destination));
    }
    match fs::symlink_metadata(&destination) {
        Ok(_) => return Err(IsoError::DestinationExists(destination)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }

    let mut output = tempfile::Builder::new()
        .prefix(".windouze-iso-")
        .suffix(".iso")
        .tempfile_in(&parent)?;

    imapi::write_image(&source, output.as_file_mut())?;
    output.as_file_mut().flush()?;
    output.persist_noclobber(&destination).map_err(|error| {
        if error.error.kind() == std::io::ErrorKind::AlreadyExists {
            IsoError::DestinationExists(destination.clone())
        } else {
            IsoError::Io(error.error)
        }
    })?;
    Ok(())
}

#[cfg(not(windows))]
pub fn pack(_source: impl AsRef<Path>, _destination: impl AsRef<Path>) -> Result<(), IsoError> {
    Err(IsoError::UnsupportedPlatform)
}

#[cfg(test)]
mod tests {
    use super::{EntryKind, IsoError, extract, list};
    use std::fs;

    #[test]
    fn list_reports_file_sizes_and_directories() {
        let temp = tempfile::tempdir().expect("temporary directory should be created");
        let directory = temp.path().join("folder");
        let file = temp.path().join("file.bin");
        fs::create_dir(&directory).expect("directory should be created");
        fs::write(&file, b"iso").expect("file should be created");

        let entries = list(temp.path()).expect("directory should be listed");

        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "file.bin");
        assert_eq!(entries[0].kind, EntryKind::File { size: 3 });
        assert_eq!(entries[1].name, "folder");
        assert_eq!(entries[1].kind, EntryKind::Directory);
    }

    #[test]
    fn extract_rejects_non_empty_destination_with_typed_error() {
        let temp = tempfile::tempdir().expect("temporary directory should be created");
        let destination = temp.path().join("output");
        fs::create_dir(&destination).expect("destination should be created");
        fs::write(destination.join("existing.txt"), b"keep").expect("file should be created");

        let result = extract(temp.path().join("missing.iso"), &destination);

        assert!(matches!(
            result,
            Err(IsoError::ExtractionDestinationNotEmpty(path)) if path == destination
        ));
    }
}
