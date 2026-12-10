use std::{
    error::Error,
    ffi::OsStr,
    fmt,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

use lib::{
    dism::runtime::{DISM, ImageMountFlags, ImageUnmountAction, MountedImage},
    iso,
    types::ImageIndex,
    wim::{AccessFlags, ExportFlags, Wim, WimCompression},
};
use time::OffsetDateTime;

const TESTING_WINDOWS_ISO: &str = "Y:\\Code\\windouze\\.lab\\iso\\Windows.iso";
const TESTING_WORKPLACE_PATH: &str = "Y:\\Code\\windouze\\.lab\\workplace";

const TESTING_IMAGE_INDEX: u32 = 6;
const TESTING_IMAGE_TITLE: &str = "Windows 11 Pro";
const DEMO_MARKER_CONTENT: &str = "Windouze ISO processing demo test marker.\nThis confirms the selected Windows image was edited.\n";
const POST_INSTALL_MARKER_PATH: &str = r"C:\Windows\WindouzeDemo\README.txt";

fn main() -> Result<(), Box<dyn Error>> {
    // stage 1: create a collision-safe workspace
    let workspace = stage("stage 1 (create workspace)", create_workspace())?;
    println!("Workspace: {}", workspace.root.display());

    // stage 2: extract the source iso
    stage(
        "stage 2 (extract iso)",
        iso::extract(TESTING_WINDOWS_ISO, &workspace.extracted),
    )?;

    // stage 3: validate the selected wim image
    let source_wim = stage(
        "stage 3 (find and validate wim)",
        validate_image(&workspace),
    )?;

    // stage 4: export the selected image with lzx compression
    let selected_index = stage(
        "stage 4 (export selected image)",
        export_selected_image(&source_wim, &workspace),
    )?;
    drop(source_wim);

    // stage 5: inspect and mark the selected image through dism
    let dism = stage("stage 5 (mount and service)", DISM::new())?;
    let mut mounted_image = stage(
        "stage 5 (mount and service)",
        service_selected_image(&dism, &workspace, selected_index),
    )?;

    // stage 6: commit changes and unmount the image
    stage(
        "stage 6 (commit and unmount)",
        commit_and_unmount(&dism, &mut mounted_image, &workspace.mount),
    )?;

    // stage 7: assemble the patched iso tree
    stage(
        "stage 7 (assemble patched iso tree)",
        assemble_patched_tree(&workspace),
    )?;

    // stage 8: pack the patched iso
    stage("stage 8 (pack iso)", pack_patched_iso(&workspace))?;
    println!("Patched ISO: {}", workspace.result_iso.display());
    println!("In a VM, check {POST_INSTALL_MARKER_PATH} for the Windouze test marker.");

    Ok(())
}

struct Workspace {
    root: PathBuf,
    extracted: PathBuf,
    wim_directory: PathBuf,
    selected_wim: PathBuf,
    mount: PathBuf,
    patched: PathBuf,
    result_iso: PathBuf,
}

fn create_workspace() -> io::Result<Workspace> {
    let workplace = Path::new(TESTING_WORKPLACE_PATH);
    fs::create_dir_all(workplace)?;

    let iso_stem = Path::new(TESTING_WINDOWS_ISO)
        .file_stem()
        .and_then(OsStr::to_str)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "iso filename is invalid"))?;
    let root = workplace.join(format!("{iso_stem}_{}", workspace_timestamp()));
    fs::create_dir(&root).map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("workspace already exists: {}", root.display()),
            )
        } else {
            error
        }
    })?;

    let extracted = root.join("extracted");
    let wim_directory = root.join("wims").join("install.wim");
    let source_wim = source_wim_path(&extracted);
    let selected_wim =
        wim_directory.join(source_wim.file_name().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "WIM filename is invalid")
        })?);
    let mount = wim_directory.join("mount");
    let patched = root.join("patched");
    let result = root.join("result");
    let result_iso = result.join("Windows.patched.iso");

    let setup: io::Result<()> = (|| {
        fs::create_dir(&extracted)?;
        fs::create_dir_all(&mount)?;
        fs::create_dir(&patched)?;
        fs::create_dir(&result)?;
        Ok(())
    })();

    if let Err(error) = setup {
        return Err(io::Error::new(
            error.kind(),
            format!("partial workspace preserved at {}: {error}", root.display()),
        ));
    }

    Ok(Workspace {
        root,
        extracted,
        wim_directory,
        selected_wim,
        mount,
        patched,
        result_iso,
    })
}

fn workspace_timestamp() -> String {
    let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
    format!(
        "{:02}{:02}{:02}{:02}{:02}",
        now.day(),
        now.month() as u8,
        now.year().rem_euclid(100),
        now.hour(),
        now.minute()
    )
}

fn source_wim_path(extracted: &Path) -> PathBuf {
    extracted.join("sources").join("install.wim")
}

fn validate_image(workspace: &Workspace) -> Result<Wim, Box<dyn Error>> {
    let source_wim = source_wim_path(&workspace.extracted);
    match fs::symlink_metadata(&source_wim) {
        Ok(metadata) if metadata.file_type().is_file() => {}
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "expected a regular install.wim file at {}",
                    source_wim.display()
                ),
            )
            .into());
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("expected install.wim at {}", source_wim.display()),
            )
            .into());
        }
        Err(error) => return Err(error.into()),
    }

    let wim = Wim::open_file(
        &source_wim,
        &workspace.wim_directory,
        AccessFlags::GENERIC_READ,
    )?;
    let image_count = wim.image_count();
    if TESTING_IMAGE_INDEX == 0 || TESTING_IMAGE_INDEX > image_count {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "install.wim contains {image_count} images; requested image index {TESTING_IMAGE_INDEX}"
            ),
        )
        .into());
    }

    let image = wim.load_image(ImageIndex::new(TESTING_IMAGE_INDEX))?;
    let metadata = image.get_loaded_info()?;
    let actual_title = metadata.name.as_deref();
    if actual_title != Some(TESTING_IMAGE_TITLE) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "image index {TESTING_IMAGE_INDEX} has title {actual_title:?}; expected {TESTING_IMAGE_TITLE:?}"
            ),
        )
        .into());
    }

    println!("Validated image {TESTING_IMAGE_INDEX}: {TESTING_IMAGE_TITLE}");
    Ok(wim)
}

fn export_selected_image(
    source_wim: &Wim,
    workspace: &Workspace,
) -> Result<ImageIndex, Box<dyn Error>> {
    let result = source_wim.export_image(
        ImageIndex::new(TESTING_IMAGE_INDEX),
        &workspace.selected_wim,
        &workspace.wim_directory,
        WimCompression::Lzx,
        ExportFlags::empty(),
    )?;
    let destination_index = ImageIndex::new(result.destination_index().get());
    println!(
        "Exported image {TESTING_IMAGE_INDEX} to {} as image {}",
        workspace.selected_wim.display(),
        destination_index.get()
    );
    Ok(destination_index)
}

fn commit_and_unmount(
    dism: &DISM,
    mounted_image: &mut MountedImage<'_>,
    mount_path: &Path,
) -> Result<(), Box<dyn Error>> {
    if let Err(unmount_error) = mounted_image.unmount(ImageUnmountAction::Commit) {
        let state = match dism.get_mounted_images() {
            Ok(images)
                if images
                    .iter()
                    .any(|image| image.mount_path.as_path() == mount_path) =>
            {
                "DISM still reports this mount as active"
            }
            Ok(_) => "DISM no longer reports this mount as active",
            Err(state_error) => {
                return Err(io::Error::other(format!(
                    "commit/unmount failed for {}; mount state could not be checked: {unmount_error}; {state_error}",
                    mount_path.display()
                ))
                .into());
            }
        };
        return Err(io::Error::other(format!(
            "commit/unmount failed for {}: {unmount_error}; {state}",
            mount_path.display()
        ))
        .into());
    }
    Ok(())
}

fn mount_selected_image<'dism>(
    dism: &'dism DISM,
    workspace: &Workspace,
    selected_index: ImageIndex,
) -> Result<MountedImage<'dism>, Box<dyn Error>> {
    match dism.mount_image(
        &workspace.selected_wim,
        &workspace.mount,
        selected_index,
        ImageMountFlags::READ_WRITE,
    ) {
        Ok(mounted_image) => Ok(mounted_image),
        Err(mount_error) => {
            let state = match dism.get_mounted_images() {
                Ok(images)
                    if images
                        .iter()
                        .any(|image| image.mount_path.as_path() == workspace.mount.as_path()) =>
                {
                    "DISM still reports this mount as active"
                }
                Ok(_) => "DISM reports no active mount",
                Err(state_error) => {
                    return Err(io::Error::other(format!(
                        "mount failed at {}; mount state could not be checked: {mount_error}; {state_error}",
                        workspace.mount.display()
                    ))
                    .into());
                }
            };
            Err(io::Error::other(format!(
                "mount failed at {}: {mount_error}; {state}",
                workspace.mount.display()
            ))
            .into())
        }
    }
}

fn service_selected_image<'dism>(
    dism: &'dism DISM,
    workspace: &Workspace,
    selected_index: ImageIndex,
) -> Result<MountedImage<'dism>, Box<dyn Error>> {
    let mounted_image = mount_selected_image(dism, workspace, selected_index)?;
    let session = mounted_image.start_session(None, None)?;
    let packages = session.get_packages()?;
    println!("DISM package inventory: {} packages", packages.len());
    for package in packages.iter().take(20) {
        println!("  {} ({:?})", package.name(), package.state());
    }

    let marker_path = write_and_verify_marker(&workspace.mount)?;
    println!("Verified mounted-image marker: {}", marker_path.display());

    // dropping the session closes it before the image is committed
    drop(session);
    Ok(mounted_image)
}

fn write_and_verify_marker(mount_path: &Path) -> io::Result<PathBuf> {
    let marker_directory = mount_path.join("Windows").join("WindouzeDemo");
    fs::create_dir_all(&marker_directory)?;
    let marker_path = marker_directory.join("README.txt");

    let mut marker = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&marker_path)?;
    marker.write_all(DEMO_MARKER_CONTENT.as_bytes())?;
    marker.sync_all()?;
    drop(marker);

    if !fs::metadata(&marker_path)?.is_file()
        || fs::read_to_string(&marker_path)? != DEMO_MARKER_CONTENT
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("marker verification failed: {}", marker_path.display()),
        ));
    }

    Ok(marker_path)
}

fn assemble_patched_tree(workspace: &Workspace) -> io::Result<()> {
    let mut found_sources = false;
    for entry in fs::read_dir(&workspace.extracted)? {
        let entry = entry?;
        let source = entry.path();
        let destination = workspace.patched.join(entry.file_name());

        if entry
            .file_name()
            .eq_ignore_ascii_case(OsStr::new("sources"))
        {
            let metadata = fs::symlink_metadata(&source)?;
            if !metadata.file_type().is_dir() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("expected sources directory at {}", source.display()),
                ));
            }
            ensure_absent(&destination)?;
            fs::create_dir(&destination)?;
            found_sources = true;

            for source_entry in fs::read_dir(&source)? {
                let source_entry = source_entry?;
                if source_entry
                    .file_name()
                    .eq_ignore_ascii_case(OsStr::new("install.wim"))
                {
                    continue;
                }
                move_entry(
                    &source_entry.path(),
                    &destination.join(source_entry.file_name()),
                )?;
            }
        } else {
            move_entry(&source, &destination)?;
        }
    }

    if !found_sources {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "extracted iso has no sources directory",
        ));
    }

    copy_file_noclobber(
        &workspace.selected_wim,
        &workspace.patched.join("sources").join("install.wim"),
    )
}

fn move_entry(source: &Path, destination: &Path) -> io::Result<()> {
    ensure_absent(destination)?;
    fs::rename(source, destination)
}

fn copy_file_noclobber(source: &Path, destination: &Path) -> io::Result<()> {
    let mut source_file = fs::File::open(source)?;
    let mut destination_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)?;
    io::copy(&mut source_file, &mut destination_file)?;
    destination_file.sync_all()
}

fn ensure_absent(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("path already exists: {}", path.display()),
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn pack_patched_iso(workspace: &Workspace) -> Result<(), Box<dyn Error>> {
    ensure_absent(&workspace.result_iso)?;
    iso::pack(&workspace.patched, &workspace.result_iso)?;
    Ok(())
}

fn stage<T, E>(name: &'static str, result: Result<T, E>) -> Result<T, Box<dyn Error>>
where
    E: Into<Box<dyn Error>>,
{
    result.map_err(|source| stage_error(name, source.into()))
}

fn stage_error(name: &'static str, source: Box<dyn Error>) -> Box<dyn Error> {
    Box::new(StageError { name, source })
}

#[derive(Debug)]
struct StageError {
    name: &'static str,
    source: Box<dyn Error>,
}

impl fmt::Display for StageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} failed: {}", self.name, self.source)
    }
}

impl Error for StageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.source.as_ref())
    }
}

#[cfg(test)]
#[path = "./test/mod.rs"]
mod tests;
