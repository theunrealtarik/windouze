use std::ffi::OsString;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output};

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;

const POWERSHELL_IMAGE_LIST_SCRIPT: &str = include_str!("../assets/scripts/List-Images.ps1");

/// A 1-based WIM image index. Zero cannot be constructed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageIndex(NonZeroU32);

impl ImageIndex {
    pub fn new(index: u32) -> Option<Self> {
        NonZeroU32::new(index).map(Self)
    }

    pub const fn get(self) -> u32 {
        self.0.get()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Architecture {
    #[serde(rename = "x86")]
    X86,
    #[serde(rename = "ARM")]
    Arm,
    #[serde(rename = "IA64")]
    Ia64,
    #[serde(rename = "x64")]
    X64,
    #[serde(rename = "ARM64")]
    Arm64,
}

impl<'de> Deserialize<'de> for Architecture {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        match value.to_ascii_lowercase().as_str() {
            "0" | "x86" => Ok(Self::X86),
            "5" | "arm" => Ok(Self::Arm),
            "6" | "ia64" => Ok(Self::Ia64),
            "9" | "x64" | "amd64" => Ok(Self::X64),
            "12" | "arm64" => Ok(Self::Arm64),
            _ => Err(D::Error::custom(format!(
                "unsupported Windows image architecture: {value}"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageMetadata {
    #[serde(alias = "ImageIndex")]
    pub index: ImageIndex,
    #[serde(alias = "ImageName")]
    pub name: String,
    #[serde(alias = "ImageDescription")]
    pub description: String,
    #[serde(alias = "Architecture")]
    pub architecture: Architecture,
    #[serde(alias = "Version")]
    pub version: String,
}

#[derive(Debug, Error)]
pub enum DismError {
    #[error("Destination WIM already exists: {0}")]
    DestinationExists(PathBuf),
    #[error("Failed to start {program}: {source}")]
    ProcessStart {
        program: &'static str,
        #[source]
        source: std::io::Error,
    },
    #[error("{program} exited with status {status}. stdout: {stdout}; stderr: {stderr}{log_note}")]
    CommandFailed {
        program: &'static str,
        status: ExitStatus,
        stdout: String,
        stderr: String,
        log_note: &'static str,
    },
    #[error("Failed to parse Get-WindowsImage JSON: {0}")]
    InvalidImageJson(#[from] serde_json::Error),
}

/// Lists image indexes from a WIM or ESD using PowerShell's `Get-WindowsImage`.
pub fn list_image_indexes(image_path: impl AsRef<Path>) -> Result<Vec<ImageMetadata>, DismError> {
    let output = run(
        "powershell.exe",
        Command::new("powershell.exe")
            .env("WINDOUZE_IMAGE_PATH", image_path.as_ref())
            .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
            .arg(POWERSHELL_IMAGE_LIST_SCRIPT),
        "",
    )?;
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// Exports one source image index to a new WIM using `dism.exe`.
///
/// Existing destination files are not overwritten. DISM's standard log is left
/// intact at `%WINDIR%\Logs\DISM\dism.log`.
pub fn export_image(
    source_image: impl AsRef<Path>,
    index: ImageIndex,
    destination_wim: impl AsRef<Path>,
) -> Result<(), DismError> {
    let destination_wim = destination_wim.as_ref();
    if destination_wim.exists() {
        return Err(DismError::DestinationExists(destination_wim.to_path_buf()));
    }

    run(
        "dism.exe",
        Command::new("dism.exe")
            .arg("/Export-Image")
            .arg(path_argument("/SourceImageFile:", source_image.as_ref()))
            .arg(format!("/SourceIndex:{}", index.get()))
            .arg(path_argument("/DestinationImageFile:", destination_wim))
            .args(["/Compress:max", "/CheckIntegrity"]),
        " DISM logs are preserved at %WINDIR%\\Logs\\DISM\\dism.log.",
    )?;
    Ok(())
}

fn path_argument(option: &str, path: &Path) -> OsString {
    let mut argument = OsString::from(option);
    argument.push(path.as_os_str());
    argument
}

fn run(
    program: &'static str,
    command: &mut Command,
    log_note: &'static str,
) -> Result<Output, DismError> {
    let output = command
        .output()
        .map_err(|source| DismError::ProcessStart { program, source })?;

    if output.status.success() {
        Ok(output)
    } else {
        Err(DismError::CommandFailed {
            program,
            status: output.status,
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            log_note,
        })
    }
}
