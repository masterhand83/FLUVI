//! Operations on an in-memory working map. Callers cannot bypass its grants.
mod snapshot;

use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Seek},
    path::Path,
};

use ca_core::map_json::MapDocument;
use rmcp::schemars::{self, JsonSchema};
use serde::Serialize;

use crate::{map_files, map_session::MapSession};
pub use snapshot::MapSnapshot;

/// Only the host (for example, the CLI at startup) constructs these grants.
#[derive(Default)]
pub struct ProjectGrants {
    allow_edit: bool,
    imports: BTreeMap<String, File>,
}

impl ProjectGrants {
    pub fn allow_edit(&mut self) {
        self.allow_edit = true;
    }

    pub fn allow_import(&mut self, path: &Path) -> io::Result<()> {
        let path = std::path::absolute(path)?;
        let key = path.to_str().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "Import path must be valid UTF-8.",
            )
        })?;
        if !path.metadata()?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Select a regular file.",
            ));
        }
        // Grant the open, read-only file. A later path change cannot redirect an import.
        let file = File::open(&path)?;
        if !file.metadata()?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Select a regular file.",
            ));
        }
        self.imports.insert(key.to_owned(), file);
        Ok(())
    }

    fn check_edit(&self) -> Result<(), ProjectError> {
        if !self.allow_edit {
            return Err(ProjectError::EditDenied);
        }
        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("The user must grant permission to replace the working map.")]
    EditDenied,
    #[error("The user must grant permission to import this file.")]
    ImportDenied,
    #[error("Cannot read the granted project file.")]
    ReadFailed,
    #[error("The project file exceeds 16 MiB.")]
    FileTooLarge,
    #[error("The project file is not a valid FLUVI map JSON file.")]
    InvalidMap,
}

impl ProjectError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::EditDenied => "edit_denied",
            Self::ImportDenied => "import_denied",
            Self::ReadFailed => "import_read_failed",
            Self::FileTooLarge => "import_too_large",
            Self::InvalidMap => "invalid_map",
        }
    }
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProjectCapabilities<'a> {
    backend: &'static str,
    /// Whether the user permits replacement of the working map.
    allow_edit: bool,
    /// Absolute file paths with a user grant for read-only import.
    import_paths: Vec<&'a str>,
}

pub struct ProjectOperations {
    grants: ProjectGrants,
    session: MapSession<()>,
}

impl ProjectOperations {
    pub fn new(grants: ProjectGrants) -> Self {
        Self {
            grants,
            session: MapSession::new(MapDocument::empty()),
        }
    }

    pub fn capabilities(&self) -> ProjectCapabilities<'_> {
        ProjectCapabilities {
            backend: "headless",
            allow_edit: self.grants.allow_edit,
            import_paths: self.grants.imports.keys().map(String::as_str).collect(),
        }
    }

    pub fn project_new(&mut self) -> Result<u64, ProjectError> {
        self.grants.check_edit()?;
        self.session.replace(true, MapDocument::empty(), &mut ());
        Ok(self.session.revision())
    }

    pub fn project_import(&mut self, path: &str) -> Result<u64, ProjectError> {
        self.grants.check_edit()?;
        let file = self
            .grants
            .imports
            .get_mut(path)
            .ok_or(ProjectError::ImportDenied)?;
        file.rewind().map_err(|_| ProjectError::ReadFailed)?;
        let map = map_files::read_project(file).map_err(|error| match error {
            map_files::ReadError::Io => ProjectError::ReadFailed,
            map_files::ReadError::TooLarge => ProjectError::FileTooLarge,
            map_files::ReadError::InvalidEncoding | map_files::ReadError::InvalidMap(_) => {
                ProjectError::InvalidMap
            }
        })?;
        self.session.replace(true, map, &mut ());
        Ok(self.session.revision())
    }

    pub fn map_snapshot(&self) -> MapSnapshot<'_> {
        MapSnapshot::from_map(self.session.document(), self.session.revision())
    }
}
