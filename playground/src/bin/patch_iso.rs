use std::{
    error::Error,
    ffi::OsStr,
    fmt,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

use api::{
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
const POST_INSTALL_MARKER_PATH: &str = r"C:\\Windows\\WindouzeDemo\\README.txt";

pub struct Workplace {
    root: PathBuf,
    extracted: PathBuf,
    wim_directory: PathBuf,
    selected_wim: PathBuf,
    mount: PathBuf,
    patched: PathBuf,
    result_iso: PathBuf,
}

fn run() -> Result<(), Box<dyn Error>> {
    let workplace = stage("1/8 Create workspace", Workplace::create)?;
    println!("  Workspace: {}", workplace.root.display());

    stage("2/8 Extract source ISO", || {
        iso::extract(TESTING_WINDOWS_ISO, &workplace.extracted)
    })?;

    let source_wim = stage("3/8 Validate selected WIM", || workplace.validate_image())?;
    let selected_index = stage("4/8 Export selected image", || {
        workplace.export_selected_image(&source_wim)
    })?;
    drop(source_wim);

    let dism = stage("5/8 Initialize DISM", DISM::new)?;
    let mut mounted_image = stage("5/8 Mount and service image", || {
        workplace.service_selected_image(&dism, selected_index)
    })?;

    stage("6/8 Commit changes and unmount", || {
        workplace.commit_and_unmount(&dism, &mut mounted_image)
    })?;
    stage("7/8 Assemble patched ISO tree", || {
        workplace.assemble_patched_tree()
    })?;
    stage("8/8 Create patched ISO", || workplace.pack_patched_iso())?;

    println!("Patched ISO: {}", workplace.result_iso.display());
    println!("In a VM, check {POST_INSTALL_MARKER_PATH} for the demo marker.");
    Ok(())
}

impl Workplace {
    fn create() -> io::Result<Self> {
        let workplace = Path::new(TESTING_WORKPLACE_PATH);
        fs::create_dir_all(workplace)?;

        let iso_stem = Path::new(TESTING_WINDOWS_ISO)
            .file_stem()
            .and_then(OsStr::to_str)
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "ISO filename is invalid")
            })?;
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
        let selected_wim = wim_directory.join(source_wim.file_name().ok_or_else(|| {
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

        Ok(Self {
            root,
            extracted,
            wim_directory,
            selected_wim,
            mount,
            patched,
            result_iso,
        })
    }

    fn validate_image(&self) -> Result<Wim, Box<dyn Error>> {
        let source_wim = source_wim_path(&self.extracted);
        match fs::symlink_metadata(&source_wim) {
            Ok(metadata) if metadata.file_type().is_file() => {}
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "expected a regular install.wim file at {}",
                        source_wim.display(),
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

        let wim = Wim::open_file(&source_wim, &self.wim_directory, AccessFlags::GENERIC_READ)?;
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

        println!(
            "  Validated image {TESTING_IMAGE_INDEX}: {}",
            TESTING_IMAGE_TITLE
        );
        Ok(wim)
    }

    fn export_selected_image(&self, source_wim: &Wim) -> Result<ImageIndex, Box<dyn Error>> {
        let result = source_wim.export_image(
            ImageIndex::new(TESTING_IMAGE_INDEX),
            &self.selected_wim,
            &self.wim_directory,
            WimCompression::Lzx,
            ExportFlags::empty(),
        )?;
        let destination_index = ImageIndex::new(result.destination_index().get());
        println!(
            "  Exported image to {} as image {}",
            self.selected_wim.display(),
            destination_index.get(),
        );
        Ok(destination_index)
    }

    fn mount_selected_image<'dism>(
        &self,
        dism: &'dism DISM,
        selected_index: ImageIndex,
    ) -> Result<MountedImage<'dism>, Box<dyn Error>> {
        match dism.mount_image(
            &self.selected_wim,
            &self.mount,
            selected_index,
            ImageMountFlags::READ_WRITE,
        ) {
            Ok(mounted_image) => Ok(mounted_image),
            Err(mount_error) => {
                let state = match dism.get_mounted_images() {
                    Ok(images)
                        if images
                            .iter()
                            .any(|image| image.mount_path.as_path() == self.mount.as_path()) =>
                    {
                        "DISM still reports this mount as active"
                    }
                    Ok(_) => "DISM reports no active mount",
                    Err(state_error) => {
                        return Err(io::Error::other(format!(
                            "mount failed at {}; mount state could not be checked: {mount_error}; {state_error}",
                            self.mount.display()
                        ))
                        .into());
                    }
                };
                Err(io::Error::other(format!(
                    "mount failed at {}: {mount_error}; {state}",
                    self.mount.display()
                ))
                .into())
            }
        }
    }

    fn service_selected_image<'dism>(
        &self,
        dism: &'dism DISM,
        selected_index: ImageIndex,
    ) -> Result<MountedImage<'dism>, Box<dyn Error>> {
        let mounted_image = self.mount_selected_image(dism, selected_index)?;
        let session = mounted_image.start_session(None, None)?;
        let packages = session.get_packages()?;
        println!("  DISM reports {} packages", packages.len());

        let marker_path = write_and_verify_marker(&self.mount)?;
        println!("  Verified marker: {}", marker_path.display());

        drop(session);
        Ok(mounted_image)
    }

    fn commit_and_unmount(
        &self,
        dism: &DISM,
        mounted_image: &mut MountedImage<'_>,
    ) -> Result<(), Box<dyn Error>> {
        if let Err(unmount_error) = mounted_image.unmount(ImageUnmountAction::Commit) {
            let state = match dism.get_mounted_images() {
                Ok(images)
                    if images
                        .iter()
                        .any(|image| image.mount_path.as_path() == self.mount.as_path()) =>
                {
                    "DISM still reports this mount as active"
                }
                Ok(_) => "DISM no longer reports this mount as active",
                Err(state_error) => {
                    return Err(io::Error::other(format!(
                        "commit/unmount failed for {}; mount state could not be checked: {unmount_error}; {state_error}",
                        self.mount.display()
                    ))
                    .into());
                }
            };
            return Err(io::Error::other(format!(
                "commit/unmount failed for {}: {unmount_error}; {state}",
                self.mount.display()
            ))
            .into());
        }
        Ok(())
    }

    fn assemble_patched_tree(&self) -> io::Result<()> {
        let mut found_sources = false;
        for entry in fs::read_dir(&self.extracted)? {
            let entry = entry?;
            let source = entry.path();
            let destination = self.patched.join(entry.file_name());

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
                "extracted ISO has no sources directory",
            ));
        }

        copy_file_noclobber(
            &self.selected_wim,
            &self.patched.join("sources").join("install.wim"),
        )
    }

    fn pack_patched_iso(&self) -> Result<(), Box<dyn Error>> {
        ensure_absent(&self.result_iso)?;
        let parent = self
            .result_iso
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let mut output = tempfile::Builder::new()
            .prefix(".windouze-iso-")
            .suffix(".iso")
            .tempfile_in(parent)?;

        iso::pack(&self.patched, output.as_file_mut())?;
        output.as_file_mut().flush()?;
        output
            .persist_noclobber(&self.result_iso)
            .map_err(|error| {
                if error.error.kind() == io::ErrorKind::AlreadyExists {
                    io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        format!(
                            "destination ISO already exists: {}",
                            self.result_iso.display()
                        ),
                    )
                } else {
                    error.error
                }
            })?;
        Ok(())
    }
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

fn stage<T, E>(
    label: &'static str,
    operation: impl FnOnce() -> Result<T, E>,
) -> Result<T, StageError>
where
    E: Into<Box<dyn Error>>,
{
    println!("[{label}]");
    match operation() {
        Ok(value) => {
            println!("  Done");
            Ok(value)
        }
        Err(source) => {
            eprintln!("  Failed");
            Err(StageError {
                label,
                source: source.into(),
            })
        }
    }
}

#[derive(Debug)]
struct StageError {
    label: &'static str,
    source: Box<dyn Error>,
}

impl fmt::Display for StageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} failed: {}", self.label, self.source)
    }
}

impl Error for StageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.source.as_ref())
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Error running patch_iso: {error}");
        std::process::exit(1);
    }
}
