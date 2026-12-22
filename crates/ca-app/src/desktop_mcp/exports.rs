//! The client supplies a leaf name. Only the operator can open a directory.
use super::{Client, experiment};
use cap_std::fs::{Dir, OpenOptions};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

pub struct ExportDirectory {
    path: PathBuf,
    dir: Dir,
}

impl ExportDirectory {
    pub fn open(path: PathBuf) -> io::Result<Arc<Self>> {
        let path = path.canonicalize()?;
        let dir = Dir::open_ambient_dir(&path, cap_std::ambient_authority())?;
        Ok(Arc::new(Self { path, dir }))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Client {
    pub fn set_export_directory(&self, directory: Option<Arc<ExportDirectory>>) {
        *self.output.lock().expect("export grant") = directory;
    }

    pub fn export_directory(&self) -> Option<Arc<ExportDirectory>> {
        self.output.lock().expect("export grant").clone()
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Request {
    job_id: String,
    run_index: Option<usize>,
    /// A new .json file in the approved directory. No path components.
    file_name: String,
}

#[derive(Serialize, JsonSchema)]
pub(super) struct Created {
    path: String,
}

pub(super) struct Export {
    _permit: tokio::sync::SemaphorePermit<'static>,
    directory: Arc<ExportDirectory>,
    name: String,
}

pub(super) type Failure = (&'static str, &'static str);
const DENIED: Failure = (
    "access_denied",
    "Approve an export folder for this client or start headless with --export-dir DIR.",
);
pub(super) const IO_ERROR: Failure = (
    "export_failed",
    "Check free space, write access and hard link support in the approved folder.",
);

impl Request {
    pub fn prepare(self, client: &Client) -> Result<(experiment::Page, Export), Failure> {
        let directory = client.export_directory().ok_or(DENIED)?;
        let name = self.file_name;
        if !name.ends_with(".json")
            || name.starts_with('.')
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        {
            return Err((
                "invalid_destination",
                "Use a .json file name with letters, digits, dots, dashes or underscores. Omit directory names.",
            ));
        }
        Ok((
            experiment::Page {
                job_id: self.job_id,
                run_index: self.run_index,
                offset: None,
            },
            Export {
                _permit: EXPORT_SLOTS
                    .try_acquire()
                    .map_err(|_| ("busy", "Wait for another export to finish."))?,
                directory,
                name,
            },
        ))
    }
}

// Bound the number of terminal jobs held by file workers, even if a
// client submits many calls without waiting for their responses.
static EXPORT_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

impl Export {
    pub fn write(self, client: &Client, run: experiment::Finished) -> Result<Created, Failure> {
        let path = self
            .directory
            .path
            .join(&self.name)
            .into_os_string()
            .into_string()
            .map_err(|_| IO_ERROR)?;
        let dir = &self.directory.dir;
        let temporary = format!(".{}.tmp", uuid::Uuid::new_v4());
        let authorized = || {
            client.map_read_granted()
                && client.execution_granted()
                && client
                    .export_directory()
                    .is_some_and(|grant| Arc::ptr_eq(&grant, &self.directory))
        };
        if !authorized() {
            return Err(DENIED);
        }
        let file = dir
            .open_with(&temporary, OpenOptions::new().write(true).create_new(true))
            .map_err(|_| IO_ERROR)?;
        let result = (|| {
            let mut out = BufWriter::new(file);
            serde_json::to_writer(&mut out, &run.record(usize::MAX)).map_err(|_| IO_ERROR)?;
            out.flush().map_err(|_| IO_ERROR)?;
            drop(out);
            if !authorized() {
                return Err(DENIED);
            }
            // Publish a complete inode in one operation, without following
            // or replacing any entry at the requested name.
            dir.hard_link(&temporary, dir, &self.name).map_err(|e| {
                if e.kind() == io::ErrorKind::AlreadyExists {
                    (
                        "destination_exists",
                        "Destination exists. Choose a new fileName.",
                    )
                } else {
                    IO_ERROR
                }
            })?;
            Ok(Created { path })
        })();
        if let Err(error) = dir.remove_file(temporary) {
            tracing::warn!(%error, "Could not remove temporary export");
        }
        result
    }
}
