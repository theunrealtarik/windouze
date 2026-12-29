use std::{error::Error, fs, io};

use api::reg::{OfflineHive, RegistryAccess, RegistryPrivilege, RegistryRoot, RegistryValue};

const REGISTRY_DIRECTORY: &str = r"Y:\Code\windouze\.lab\registry";
const SOFTWARE_HIVE: &str = r"Y:\Code\windouze\.lab\registry\SOFTWARE.reg";
const CURRENT_VERSION_KEY: &str = r"Microsoft\Windows NT\CurrentVersion";
const VALUE_NAME: &str = "WindouzeDemo";
const VALUE: &str = "Modified by the Windouze offline registry demo";

fn main() {
    if let Err(error) = run() {
        eprintln!("Error mutating registry: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let _backup_privilege = RegistryPrivilege::Backup.enable()?;
    let _restore_privilege = RegistryPrivilege::Restore.enable()?;

    let mut source = fs::File::open(SOFTWARE_HIVE)?;
    let mut copy = tempfile::Builder::new()
        .prefix("SOFTWARE.mutated-")
        .suffix(".hive")
        .tempfile_in(REGISTRY_DIRECTORY)?;
    io::copy(&mut source, copy.as_file_mut())?;
    copy.as_file_mut().sync_all()?;
    let (_, mutated_hive) = copy.keep()?;

    let mount_name = format!("WINDOUZE_SOFTWARE_WRITE_{}", std::process::id());
    let mut hive = OfflineHive::load(RegistryRoot::LocalMachine, &mount_name, &mutated_hive)?;
    {
        let current_version = hive.open(CURRENT_VERSION_KEY, RegistryAccess::READ_WRITE)?;
        let expected = RegistryValue::String(VALUE.to_owned());
        current_version.set_value(VALUE_NAME, &expected)?;
        let actual: RegistryValue = current_version.get_value(VALUE_NAME)?;
        if actual != expected {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("registry value verification failed: {actual:?}"),
            )
            .into());
        }
    }

    hive.unload()?;
    println!(r"Set HKLM\{mount_name}\{CURRENT_VERSION_KEY}\{VALUE_NAME} = {VALUE:?}");
    println!("Mutated hive: {}", mutated_hive.display());
    Ok(())
}
