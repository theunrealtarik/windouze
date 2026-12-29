use std::error::Error;

use api::reg::{OfflineHive, RegistryAccess, RegistryPrivilege, RegistryRoot};

const SOFTWARE_HIVE: &str = r"Y:\Code\windouze\.lab\registry\SOFTWARE.reg";
const MOUNT_NAME: &str = "WINDOUZE_SOFTWARE_READ";
const CURRENT_VERSION_KEY: &str = r"Microsoft\Windows NT\CurrentVersion";

fn main() {
    if let Err(error) = run() {
        eprintln!("Error inspecting registry: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let _backup_privilege = RegistryPrivilege::Backup.enable()?;
    let _restore_privilege = RegistryPrivilege::Restore.enable()?;
    let mount_name = format!("{MOUNT_NAME}_{}", std::process::id());
    let mut hive = OfflineHive::load(RegistryRoot::LocalMachine, &mount_name, SOFTWARE_HIVE)?;
    {
        let current_version = hive.open(CURRENT_VERSION_KEY, RegistryAccess::READ)?;

        println!(r"HKLM\{mount_name}\{CURRENT_VERSION_KEY}");
        for (name, value) in current_version.values()? {
            println!("  {name} = {value:?}");
        }
    }

    hive.unload()?;
    Ok(())
}
