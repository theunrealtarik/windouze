use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use api::{reg::RegistryValue, types::ImageIndex, wim::WimCompression};
use strum::{EnumCount, IntoEnumIterator};

#[derive(Debug)]
pub struct Build {
    pub plan: BuildPlan,
    pub workspace: Workspace,
    pub stages: StageTable,
}

impl Build {
    pub fn new(plan: BuildPlan, workspace: Workspace) -> Self {
        Self {
            plan,
            workspace,
            stages: StageTable::default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct BuildPlan {
    pub source_iso: PathBuf,
    pub output_iso: PathBuf,
    pub image: ImageSelection,
    pub compression: WimCompression,
    pub operations: Vec<Operation>,
}

#[derive(Debug, Clone)]
pub struct ImageSelection {
    pub index: ImageIndex,
    pub expected_name: String,
}

#[derive(Debug, Clone)]
pub struct Workspace {
    root: PathBuf,
}

impl Workspace {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn extracted(&self) -> PathBuf {
        self.root.join("extracted")
    }

    pub fn scratch(&self) -> PathBuf {
        self.root.join("scratch")
    }

    pub fn exported_wim(&self) -> PathBuf {
        self.root.join("export.wim")
    }

    pub fn mount(&self) -> PathBuf {
        self.root.join("mount")
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    strum_macros::Display,
    strum_macros::EnumCount,
    strum_macros::EnumIter,
)]
#[strum(serialize_all = "snake_case")]
pub enum Stage {
    Workspace,
    Extraction,
    ImageValidation,
    ImageExport,
    ImageMount,
    Manipulation,
    ImageCommit,
    IsoAssembly,
    IsoPacking,
}

#[derive(Debug, Clone, Default, strum_macros::Display)]
#[strum(serialize_all = "snake_case")]
pub enum StageState {
    #[default]
    Pending,
    Running {
        started: Instant,
    },
    Completed {
        elapsed: Duration,
    },
    Failed {
        message: String,
    },
    Skipped {
        reason: &'static str,
    },
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct StageTable([StageState; Stage::COUNT]);

impl Default for StageTable {
    fn default() -> Self {
        Self(std::array::from_fn(|_| StageState::Pending))
    }
}

impl StageTable {
    pub fn get(&self, stage: Stage) -> &StageState {
        &self.0[stage as usize]
    }

    pub fn set(&mut self, stage: Stage, state: StageState) {
        self.0[stage as usize] = state;
    }

    pub fn iter(&self) -> impl Iterator<Item = (Stage, &StageState)> {
        Stage::iter().zip(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TweakId(pub &'static str);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tweak {
    pub id: TweakId,
    pub meta: TweakMeta,
    pub targets: Targets,
    pub requires: Vec<TweakId>,
    pub conflicts: Vec<TweakId>,
    pub operations: Vec<Operation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TweakMeta {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Targets {
    pub offline: bool,
    pub live: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    Registry(RegOp),
    Appx(AppxOp),
    Service(ServiceOp),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegOp {
    SetValue {
        key: RegKey,
        name: String,
        data: RegData,
    },
    DeleteValue {
        key: RegKey,
        name: String,
    },
    CreateKey {
        key: RegKey,
    },
    DeleteKey {
        key: RegKey,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegKey {
    pub hive: Hive,
    pub path: String,
}

// Logical hives: each backend maps them to a loaded offline hive file or a live root key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hive {
    Software,
    System,
    DefaultUser,
}

pub type RegData = RegistryValue;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppxOp {
    /// `name` is the package name without version (e.g. "Microsoft.BingNews"); versions differ per ISO build.
    Deprovision {
        name: String,
    },
    Remove {
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceOp {
    pub service: String,
    pub startup: StartupType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupType {
    Automatic,
    AutomaticDelayed,
    Manual,
    Disabled,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_table_order_matches_discriminants() {
        for (position, stage) in Stage::iter().enumerate() {
            assert_eq!(stage as usize, position);
        }

        let mut table = StageTable::default();
        table.set(Stage::IsoPacking, StageState::Cancelled);
        assert!(matches!(
            table.get(Stage::IsoPacking),
            StageState::Cancelled
        ));
        assert_eq!(
            table.iter().last().map(|(stage, _)| stage),
            Some(Stage::IsoPacking)
        );
    }
}
