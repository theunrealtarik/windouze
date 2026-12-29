use std::path::Path;

use windows::Win32::System::Registry::{RegLoadKeyW, RegUnLoadKeyW};

use crate::reg::{
    RegistryAccess, RegistryError, RegistryKey, RegistryRoot,
    key::{create_raw, open_raw, pcwstr, wide},
};

/// A loaded offline registry hive.
///
/// Loading under HKLM or HKU requires the Windows backup and restore privileges.
pub struct OfflineHive {
    root: RegistryRoot,
    mount_name: String,
    loaded: bool,
}

impl std::fmt::Debug for OfflineHive {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OfflineHive")
            .field("root", &self.root)
            .field("mount_name", &self.mount_name)
            .field("loaded", &self.loaded)
            .finish()
    }
}

impl OfflineHive {
    /// Load a native hive file under a key of the selected predefined root.
    ///
    /// The caller needs the Windows `SeBackupPrivilege` and `SeRestorePrivilege`.
    /// The hive file is not a `.reg` export.
    pub fn load(
        root: RegistryRoot,
        mount_name: &str,
        hive_file: impl AsRef<Path>,
    ) -> Result<Self, RegistryError> {
        if !matches!(root, RegistryRoot::LocalMachine | RegistryRoot::Users) {
            return Err(RegistryError::InvalidHiveRoot);
        }
        if mount_name.is_empty()
            || mount_name
                .chars()
                .any(|character| matches!(character, '\\' | '/' | '\0'))
            || mount_name == "."
            || mount_name == ".."
        {
            return Err(RegistryError::InvalidHiveMountName);
        }

        let mount = wide(mount_name, "offline hive mount name")?;
        let file_path = hive_file.as_ref();
        let file_path = file_path.as_os_str().encode_wide().collect::<Vec<_>>();
        if file_path.contains(&0) {
            return Err(RegistryError::InvalidName {
                context: "offline hive file path",
            });
        }
        let file_path = file_path
            .into_iter()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>();

        let mount = pcwstr(&mount);
        let file_path = pcwstr(&file_path);
        // SAFETY: the predefined root is valid and both UTF-16 strings are
        // NUL-terminated and remain alive for the duration of this call.
        let status = unsafe { RegLoadKeyW(root.raw(), mount, file_path) };
        if status.0 != 0 {
            return Err(RegistryError::from_status("RegLoadKeyW", status.0));
        }

        Ok(Self {
            root,
            mount_name: mount_name.to_owned(),
            loaded: true,
        })
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// Open a path below the mounted hive. The key cannot outlive this hive.
    pub fn open(
        &self,
        path: &str,
        access: RegistryAccess,
    ) -> Result<RegistryKey<'_>, RegistryError> {
        let full_path = join_path(&self.mount_name, path);
        open_raw(self.root.raw(), &full_path, access)
    }

    /// Create a path below the mounted hive. The key cannot outlive this hive.
    pub fn create(
        &self,
        path: &str,
        access: RegistryAccess,
    ) -> Result<RegistryKey<'_>, RegistryError> {
        let full_path = join_path(&self.mount_name, path);
        create_raw(self.root.raw(), &full_path, access)
    }

    /// Explicitly close or unload the hive. On failure it remains loaded so the caller can retry.
    pub fn unload(&mut self) -> Result<(), RegistryError> {
        if !self.loaded {
            return Ok(());
        }

        let mount = wide(&self.mount_name, "offline hive mount name")?;
        let mount = pcwstr(&mount);
        // SAFETY: the predefined root is valid and mount is NUL-terminated.
        let status = unsafe { RegUnLoadKeyW(self.root.raw(), mount) };
        if status.0 != 0 {
            return Err(RegistryError::from_status("RegUnLoadKeyW", status.0));
        }

        self.loaded = false;
        Ok(())
    }
}

impl Drop for OfflineHive {
    fn drop(&mut self) {
        if let Err(error) = self.unload() {
            eprintln!("Failed to unload offline registry hive: {error}");
        }
    }
}

fn join_path(mount_name: &str, path: &str) -> String {
    if path.is_empty() {
        mount_name.to_owned()
    } else {
        format!("{mount_name}\\{path}")
    }
}

#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_mount_and_relative_paths() {
        assert_eq!(join_path("WINDOUZE_SOFTWARE", ""), "WINDOUZE_SOFTWARE");
        assert_eq!(
            join_path("WINDOUZE_SOFTWARE", "Microsoft\\Windows"),
            "WINDOUZE_SOFTWARE\\Microsoft\\Windows"
        );
    }

    #[test]
    fn rejects_non_single_key_mount_names_before_loading() {
        for name in ["", "nested\\key", "nested/key", ".", ".."] {
            assert!(matches!(
                OfflineHive::load(RegistryRoot::LocalMachine, name, "unused.hiv"),
                Err(RegistryError::InvalidHiveMountName)
            ));
        }
    }
}
