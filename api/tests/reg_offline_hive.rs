use std::path::PathBuf;

use api::reg::{OfflineHive, RegistryAccess, RegistryPrivilege, RegistryRoot};

/// This opt-in integration test mounts only the disposable hive named in the
/// environment and does not import the exported `.reg` reference files.
#[test]
#[ignore = "requires an externally prepared disposable hive and Windows registry privileges"]
fn mounts_enumerates_and_unloads_disposable_hive() -> Result<(), Box<dyn std::error::Error>> {
    let hive_file = std::env::var_os("WINDOUZE_REGISTRY_TEST_HIVE")
        .map(PathBuf::from)
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "set WINDOUZE_REGISTRY_TEST_HIVE to a disposable native hive file",
            )
        })?;
    let mount_name = format!("WINDOUZE_REG_TEST_{}", std::process::id());
    let _backup_privilege = RegistryPrivilege::Backup.enable()?;
    let _restore_privilege = RegistryPrivilege::Restore.enable()?;
    let mut hive = OfflineHive::load(RegistryRoot::LocalMachine, &mount_name, hive_file)?;
    {
        let root = hive.open("", RegistryAccess::READ)?;
        let _ = root.subkeys()?;
    }
    hive.unload()?;

    assert!(!hive.is_loaded());
    Ok(())
}
