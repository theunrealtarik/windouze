use std::{error::Error, fmt, fs, io, path::Path};

use api::{
    dism::runtime::{DISM, ImageMountFlags, ImageUnmountAction, MountedImage},
    iso,
};

const WINDOWS_ISO: &str = "Y:\\Code\\windouze\\.lab\\iso\\Windows.iso";
const WORKPLACE: &str = "Y:\\Code\\windouze\\.lab\\extract_regs";
const REGISTRY_OUTPUT: &str = "Y:\\Code\\windouze\\.lab\\registry";
const IMAGE_INDEX: u32 = 6;
const REGISTRY_HIVES: [&str; 6] = [
    "DEFAULT",
    "SAM",
    "SECURITY",
    "SOFTWARE",
    "SYSTEM",
    "COMPONENTS",
];

fn run() -> Result<(), Box<dyn Error>> {
    let root = Path::new(WORKPLACE).join(format!("run_{}", std::process::id()));
    let extracted = root.join("extracted");
    let mount = root.join("mount");
    fs::create_dir_all(&extracted)?;
    fs::create_dir_all(&mount)?;

    stage("1/4 Extract source ISO", || {
        iso::extract(WINDOWS_ISO, &extracted)
    })?;

    let install_wim = extracted.join("sources").join("install.wim");
    validate_file(&install_wim)?;

    let dism = stage("2/4 Initialize DISM", DISM::new)?;
    let mut mounted = stage("3/4 Mount install.wim", || {
        mount_image(&dism, &install_wim, &mount)
    })?;

    stage("4/4 Copy registry hives", || copy_registry_hives(&mounted))?;

    mounted.unmount(ImageUnmountAction::Discard)?;
    println!("Registry hives: {}", Path::new(REGISTRY_OUTPUT).display());
    Ok(())
}

fn mount_image<'dism>(
    dism: &'dism DISM,
    install_wim: &Path,
    mount: &Path,
) -> Result<MountedImage<'dism>, Box<dyn Error>> {
    Ok(dism.mount_image(
        install_wim,
        mount,
        api::types::ImageIndex::new(IMAGE_INDEX),
        ImageMountFlags::READ_ONLY,
    )?)
}

fn validate_file(path: &Path) -> io::Result<()> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(()),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("expected a regular install.wim at {}", path.display()),
        )),
        Err(error) => Err(io::Error::new(
            error.kind(),
            format!("install.wim not found at {}: {error}", path.display()),
        )),
    }
}

fn copy_registry_hives(mounted: &MountedImage<'_>) -> io::Result<()> {
    let config = mounted
        .mount_path()
        .join("Windows")
        .join("System32")
        .join("config");
    let output = Path::new(REGISTRY_OUTPUT);
    fs::create_dir_all(output)?;

    let mut copied = 0;
    for hive_name in REGISTRY_HIVES {
        let source = config.join(hive_name);
        match fs::metadata(&source) {
            Ok(metadata) if metadata.is_file() => {
                let destination = output.join(format!("{hive_name}.reg"));
                fs::copy(&source, &destination)?;
                copied += 1;
            }
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("expected a regular registry hive at {}", source.display()),
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }

    if copied == 0 {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("no registry hives found at {}", config.display()),
        ));
    }

    println!("  Copied {copied} registry hives");
    Ok(())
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
        eprintln!("Error running extract_regs: {error}");
        std::process::exit(1);
    }
}
