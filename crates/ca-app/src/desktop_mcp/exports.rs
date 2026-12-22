//! The client supplies a leaf name. Only the operator can open a directory.
use super::{Client, experiment};
use cap_std::fs::{Dir, OpenOptions};
use rmcp::schemars::{self, JsonSchema};
use same_file::Handle;
use serde::{Deserialize, Serialize};
use std::{
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

pub struct ExportDirectory {
    path: PathBuf,
    dir: Dir,
    identity: Handle,
}

impl ExportDirectory {
    pub fn open(path: PathBuf) -> io::Result<Arc<Self>> {
        let path = path.canonicalize()?;
        let dir = Dir::open_ambient_dir(&path, cap_std::ambient_authority())?;
        let identity = Handle::from_file(dir.try_clone()?.into_std_file())?;
        Ok(Arc::new(Self {
            path,
            dir,
            identity,
        }))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn check_path(&self) -> Result<(), Failure> {
        if Handle::from_path(&self.path).is_ok_and(|current| current == self.identity) {
            Ok(())
        } else {
            Err(CHANGED)
        }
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
    pub path: String,
}

pub(super) struct Export {
    _permit: tokio::sync::SemaphorePermit<'static>,
    directory: Arc<ExportDirectory>,
    name: String,
    pub format: Format,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Format {
    Csv,
    Json,
    Zip,
}

pub(super) type Failure = (&'static str, &'static str);
const CHANGED: Failure = (
    "destination_changed",
    "The output location changed. Check the folder and approve it again.",
);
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
        Ok((
            experiment::Page::first(self.job_id, self.run_index),
            Export::new(client, self.file_name, &[Format::Json])?,
        ))
    }
}

impl Export {
    pub fn new(client: &Client, name: String, formats: &[Format]) -> Result<Self, Failure> {
        let directory = client.export_directory().ok_or(DENIED)?;
        let format = match name.rsplit_once('.').map(|(_, ext)| ext) {
            Some("csv") => Format::Csv,
            Some("json") => Format::Json,
            Some("zip") => Format::Zip,
            _ => return Err(("invalid_destination", "Use a supported file extension.")),
        };
        if !formats.contains(&format)
            || name.starts_with('.')
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        {
            return Err((
                "invalid_destination",
                "Use a supported extension and only letters, digits, dots, dashes or underscores. Omit directory names.",
            ));
        }
        Ok(Self {
            _permit: EXPORT_SLOTS
                .try_acquire()
                .map_err(|_| ("busy", "Wait for another export to finish."))?,
            directory,
            name,
            format,
        })
    }
}

// Bound the number of terminal jobs held by file workers, even if a
// client submits many calls without waiting for their responses.
static EXPORT_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

impl Export {
    pub fn write(self, client: &Client, run: experiment::Finished) -> Result<Created, Failure> {
        self.publish(client, |out| {
            serde_json::to_writer(out, &run.full_record()).map_err(|_| IO_ERROR)
        })
    }

    pub fn publish(
        self,
        client: &Client,
        write: impl FnOnce(&mut dyn Write) -> Result<(), Failure>,
    ) -> Result<Created, Failure> {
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
        self.directory.check_path()?;
        let file = dir
            .open_with(&temporary, OpenOptions::new().write(true).create_new(true))
            .map_err(|_| IO_ERROR)?;
        let result = (|| {
            let mut out = BufWriter::new(file);
            write(&mut out)?;
            out.flush().map_err(|_| IO_ERROR)?;
            let file = out.into_inner().map_err(|_| IO_ERROR)?;
            let written = Handle::from_file(file.into_std()).map_err(|_| IO_ERROR)?;
            self.directory.check_path()?;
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
            if !Handle::from_path(&path).is_ok_and(|published| published == written) {
                return Err(CHANGED);
            }
            Ok(Created { path })
        })();
        if let Err(error) = dir.remove_file(temporary) {
            tracing::warn!(%error, "Could not remove temporary export");
        }
        result
    }
}
