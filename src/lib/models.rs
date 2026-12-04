#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TweakID(String);

impl TweakID {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The user's customization intent and the operations associated with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tweak {
    pub id: TweakID,
    pub meta: TweakMeta,
    pub requires: Vec<TweakID>,
    pub conflicts: Vec<TweakID>,
    pub operations: Vec<Operation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TweakMeta {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    Registry(RegOp),
    Appx(AppxOp),
    Service(ServiceOp),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegOp {
    pub action: RegAction,
    pub key: String,
    pub value: Option<String>,
    pub data: Option<RegData>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegAction {
    SetValue,
    DeleteValue,
    CreateKey,
    DeleteKey,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegData {
    String(String),
    ExpandString(String),
    Dword(u32),
    Qword(u64),
    Binary(Vec<u8>),
    MultiString(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppxOp {
    pub action: AppxAction,
    pub package: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppxAction {
    Remove,
    Deprovision,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceOp {
    pub action: ServiceAction,
    pub service_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceAction {
    Enable,
    Disable,
    SetStartupType(ServiceStartupType),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceStartupType {
    Automatic,
    AutomaticDelayed,
    Manual,
    Disabled,
}
