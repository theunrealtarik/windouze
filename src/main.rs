use lib::dism::runtime::DISM;
use lib::dism::runtime::DismLogLevel::ErrorsWarningsAndInfo;

use lib::wim::{MountFlags, Wim, WimAccess};

static TESTING_INSTALL_IMAGE: &str = "Y:\\Code\\windouze\\.iso\\extracted\\sources\\install.wim";
static TESTING_MOUNT_PATH: &str = "Y:\\Code\\windouze\\.iso\\mount";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mount_path = tempfile::tempdir_in(TESTING_MOUNT_PATH)?;

    let dism_runtime = DISM::initialize(ErrorsWarningsAndInfo, None, None)?;
    let install_wim = Wim::open(&TESTING_INSTALL_IMAGE, WimAccess::MOUNT | WimAccess::READ)?;
    let img = install_wim.mount_image(6, mount_path, MountFlags::READ_ONLY)?;

    let session = dism_runtime.start_session(img.mount_path(), None, None)?;

    println!("{:#?}", session);

    Ok(())
}

#[cfg(test)]
#[path = "./test/mod.rs"]
mod tests;
