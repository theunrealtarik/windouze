use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};

use isomage::TreeNode;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum IsoError {
    #[error("Failed to open ISO image '{path}': {source}")]
    Open {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("Failed to parse ISO image '{path}': {message}")]
    Parse { path: PathBuf, message: String },
    #[error("Entry not found: {0}")]
    NotFound(String),
    #[error("Entry '{0}' exists in the index but not in the filesystem tree")]
    IndexInconsistency(String),
    #[error("Failed to extract '{path}': {message}")]
    Extract { path: String, message: String },
}

#[derive(
    strum_macros::Display,
    strum_macros::EnumString,
    Debug,
    Hash,
    PartialEq,
    Eq,
    Clone,
    PartialOrd,
    Ord,
    strum_macros::EnumIs,
)]
pub enum EntryKind {
    File,
    Directory,
}

#[derive(Debug, Hash, PartialEq, Eq, Clone, PartialOrd, Ord)]
pub struct IsoEntry {
    path: String,
    kind: EntryKind,
    size: u64,
}

impl IsoEntry {
    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn kind(&self) -> &EntryKind {
        &self.kind
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn is_dir(&self) -> bool {
        self.kind.is_directory()
    }
}

#[derive(Debug)]
pub struct IsoImage {
    file: File,
    root: TreeNode,
    index: HashMap<String, IsoEntry>,
}

impl IsoImage {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, IsoError> {
        let image = path.as_ref();
        let mut file = File::open(image).map_err(|source| IsoError::Open {
            path: image.to_path_buf(),
            source,
        })?;

        let root = isomage::udf::parse_udf(&mut file).map_err(|err| IsoError::Parse {
            path: image.to_path_buf(),
            message: err.to_string(),
        })?;

        let mut entries = HashMap::new();
        Self::index_tree(&root, "", &mut entries);

        Ok(Self {
            file,
            root,
            index: entries,
        })
    }

    pub fn entries(&self) -> impl Iterator<Item = &IsoEntry> {
        self.index.values()
    }

    pub fn get(&self, path: &str) -> Option<&IsoEntry> {
        self.index.get(&Self::lookup_key(path))
    }

    pub fn extract(&mut self, path: &str, dest_dir: impl AsRef<Path>) -> Result<(), IsoError> {
        let entry = self
            .index
            .get(&Self::lookup_key(path))
            .ok_or_else(|| IsoError::NotFound(path.to_string()))?;

        let node = Self::node_at(&self.root, &entry.path)
            .ok_or_else(|| IsoError::IndexInconsistency(entry.path.clone()))?;

        Self::extract_node(&mut self.file, node, &entry.path, dest_dir.as_ref())
    }

    pub fn extract_all(&mut self, dest: impl AsRef<Path>) -> Result<(), IsoError> {
        Self::extract_node(&mut self.file, &self.root, "/", dest.as_ref())
    }

    fn extract_node(
        file: &mut File,
        node: &TreeNode,
        path: &str,
        dest: &Path,
    ) -> Result<(), IsoError> {
        let extraction_error = |message: String| IsoError::Extract {
            path: path.to_string(),
            message,
        };

        let dest = dest
            .to_str()
            .ok_or_else(|| extraction_error("destination is not valid UTF-8".into()))?;

        isomage::extract_node(file, node, dest).map_err(|err| extraction_error(err.to_string()))
    }

    fn lookup_key(path: &str) -> String {
        path.replace('\\', "/").trim_matches('/').to_lowercase()
    }

    fn index_tree(node: &TreeNode, parent: &str, entries: &mut HashMap<String, IsoEntry>) {
        for child in &node.children {
            let path = if parent.is_empty() {
                child.name.clone()
            } else {
                format!("{parent}/{}", child.name)
            };

            if child.is_directory {
                Self::index_tree(child, &path, entries);
            }

            let kind = if child.is_directory {
                EntryKind::Directory
            } else {
                EntryKind::File
            };

            entries.insert(
                Self::lookup_key(&path),
                IsoEntry {
                    path,
                    kind,
                    size: child.size,
                },
            );
        }
    }

    fn node_at<'a>(root: &'a TreeNode, path: &str) -> Option<&'a TreeNode> {
        path.split('/').try_fold(root, |node, name| {
            node.children.iter().find(|child| child.name == name)
        })
    }
}
