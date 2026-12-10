use super::sys::*;

bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct WimAttributes: u32 {
        const NORMAL = WIM_ATTRIBUTE_NORMAL;
        const RESOURCE_ONLY = WIM_ATTRIBUTE_RESOURCE_ONLY;
        const METADATA_ONLY = WIM_ATTRIBUTE_METADATA_ONLY;
        const VERIFY_DATA = WIM_ATTRIBUTE_VERIFY_DATA;
        const RP_FIX = WIM_ATTRIBUTE_RP_FIX;
        const SPANNED = WIM_ATTRIBUTE_SPANNED;
        const READ_ONLY = WIM_ATTRIBUTE_READONLY;
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct AccessFlags: u32 {
        const GENERIC_READ = WIM_GENERIC_READ;
        const GENERIC_WRITE = WIM_GENERIC_WRITE;
        const GENERIC_MOUNT = WIM_GENERIC_MOUNT;
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct WimFlags: u32 {
        const VERIFY = WIM_FLAG_VERIFY;
        const NO_DIRACL = WIM_FLAG_NO_DIRACL;
        const NO_FILEACL = WIM_FLAG_NO_FILEACL;
        const NO_RP_FIX = WIM_FLAG_NO_RP_FIX;
        const MOUNT_READONLY = WIM_FLAG_MOUNT_READONLY;
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ExportFlags: u32 {
        const ALLOW_DUPLICATES = WIM_EXPORT_ALLOW_DUPLICATES;
        const ONLY_RESOURCES = WIM_EXPORT_ONLY_RESOURCES;
        const ONLY_METADATA = WIM_EXPORT_ONLY_METADATA;
        const VERIFY_SOURCE = WIM_EXPORT_VERIFY_SOURCE;
        const VERIFY_DESTINATION= WIM_EXPORT_VERIFY_DESTINATION;
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct DeleteMountFlags: u32 {
        const ALL = 0x0000_0001;
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct CommitFlags: u32 {
        const APPEND = WIM_COMMIT_FLAG_APPEND;
        const VERIFY = WIM_FLAG_VERIFY;
        const NO_DIRECTORY_ACL = WIM_FLAG_NO_DIRACL;
        const NO_FILE_ACL = WIM_FLAG_NO_FILEACL;
        const NO_REPARSE_POINT_FIX = WIM_FLAG_NO_RP_FIX;
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct MountFlags: u32 {
        const VERIFY = WIM_FLAG_VERIFY;
        const NO_DIRACL = WIM_FLAG_NO_DIRACL;
        const NO_FILEACL = WIM_FLAG_NO_FILEACL;
        const NO_RP_FIX = WIM_FLAG_NO_RP_FIX;
        const READONLY = WIM_FLAG_MOUNT_READONLY;
    }

}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum CreationDisposition {
    CreateNew = WIM_CREATE_NEW,
    CreateAlways = WIM_CREATE_ALWAYS,
    OpenExisting = WIM_OPEN_EXISTING,
}
