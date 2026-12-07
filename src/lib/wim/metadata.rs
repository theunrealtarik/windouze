use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
pub struct WimImageMetadata {
    #[serde(rename = "@INDEX")]
    pub index: Option<u32>,
    #[serde(rename = "DIRCOUNT")]
    pub directory_count: Option<u64>,
    #[serde(rename = "FILECOUNT")]
    pub file_count: Option<u64>,
    #[serde(rename = "TOTALBYTES")]
    pub total_bytes: Option<u64>,
    #[serde(rename = "HARDLINKBYTES")]
    pub hardlink_bytes: Option<u64>,
    #[serde(rename = "CREATIONTIME")]
    pub creation_time: Option<FileTime>,
    #[serde(rename = "LASTMODIFICATIONTIME")]
    pub last_modification_time: Option<FileTime>,
    #[serde(rename = "WIMBOOT")]
    pub wim_boot: Option<u32>,
    #[serde(rename = "WINDOWS")]
    pub windows: Option<WindowsMetadata>,
    #[serde(rename = "NAME")]
    pub name: Option<String>,
    #[serde(rename = "DESCRIPTION")]
    pub description: Option<String>,
    #[serde(rename = "FLAGS")]
    pub flags: Option<String>,
    #[serde(rename = "DISPLAYNAME")]
    pub display_name: Option<String>,
    #[serde(rename = "DISPLAYDESCRIPTION")]
    pub display_description: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct FileTime {
    #[serde(rename = "HIGHPART")]
    pub high_part: Option<String>,
    #[serde(rename = "LOWPART")]
    pub low_part: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct WindowsMetadata {
    #[serde(rename = "ARCH")]
    pub architecture: Option<u32>,
    #[serde(rename = "PRODUCTNAME")]
    pub product_name: Option<String>,
    #[serde(rename = "EDITIONID")]
    pub edition_id: Option<String>,
    #[serde(rename = "INSTALLATIONTYPE")]
    pub installation_type: Option<String>,
    #[serde(rename = "PRODUCTTYPE")]
    pub product_type: Option<String>,
    #[serde(rename = "PRODUCTSUITE")]
    pub product_suite: Option<String>,
    #[serde(rename = "SERVICINGDATA")]
    pub servicing_data: Option<ServicingData>,
    #[serde(rename = "LANGUAGES")]
    pub languages: Option<LanguageMetadata>,
    #[serde(rename = "VERSION")]
    pub version: Option<WindowsVersion>,
    #[serde(rename = "SYSTEMROOT")]
    pub system_root: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ServicingData {
    #[serde(rename = "GDRDUREVISION")]
    pub gdr_du_revision: Option<String>,
    #[serde(rename = "PKEYCONFIGVERSION")]
    pub product_key_config_version: Option<String>,
    #[serde(rename = "IMAGESTATE")]
    pub image_state: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct LanguageMetadata {
    #[serde(rename = "LANGUAGE", default)]
    pub languages: Vec<String>,
    #[serde(rename = "DEFAULT")]
    pub default_language: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct WindowsVersion {
    #[serde(rename = "MAJOR")]
    pub major: Option<u32>,
    #[serde(rename = "MINOR")]
    pub minor: Option<u32>,
    #[serde(rename = "BUILD")]
    pub build: Option<u32>,
    #[serde(rename = "SPBUILD")]
    pub service_pack_build: Option<u32>,
    #[serde(rename = "SPLEVEL")]
    pub service_pack_level: Option<u32>,
    #[serde(rename = "BRANCH")]
    pub branch: Option<String>,
}

impl Into<String> for WindowsVersion {
    fn into(self) -> String {
        let parts = [self.major, self.minor, self.build, self.service_pack_build];
        parts
            .iter()
            .enumerate()
            .map(|(i, p)| {
                format!(
                    "{}{}",
                    p.unwrap_or_else(|| 0),
                    if i == parts.len() - 1 { "" } else { "." },
                )
            })
            .collect::<Vec<_>>()
            .join("")
    }
}
