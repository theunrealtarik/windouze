use lib::dism::runtime::DISM;
use lib::dism::runtime::DismLogLevel::ErrorsWarningsAndInfo;
use lib::dism::session::{DISMSession, PackageIdentifier};
use lib::wim::{MountFlags, Wim, WimAccess};

static TESTING_WINDOWS_IMAGE: &str = "Y:\\Code\\windouze\\.iso\\extracted\\sources\\install.wim";
static TESTING_MOUNT_PATH: &str = "Y:\\Code\\windouze\\.iso\\mount";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let temp_mount_dir = tempfile::tempdir_in(TESTING_MOUNT_PATH)?;

    let dism = DISM::initialize(ErrorsWarningsAndInfo, None, None);

    let wim = Wim::open(TESTING_WINDOWS_IMAGE, WimAccess::MOUNT | WimAccess::READ)?;
    let img = wim.mount_image(1, temp_mount_dir.as_ref(), MountFlags::READ_ONLY)?;

    let dism_session = DISMSession::new(temp_mount_dir.as_ref(), None, None)?;
    println!("Session: {:#?}", dism_session);

    for package in dism_session.get_packages()? {
        println!(
            "{:#?}",
            dism_session.get_package_info(PackageIdentifier::Name(package.name().to_owned()))
        );
    }

    Ok(())
}

#[cfg(test)]
#[path = "./test/mod.rs"]
mod tests;
