//! Scenario library and native exchange. Disk access is run by a bounded worker.
use crate::shell::Shell;
use ca_core::scenario_json::Scenario;
use crossbeam_channel::{Receiver, bounded};
use eframe::egui;
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

const MAX_BYTES: u64 = 16 * 1024 * 1024;
static REFRESH: AtomicBool = AtomicBool::new(false);

pub(crate) enum Change {
    Store(Scenario),
    Create(Scenario),
    Update(Scenario),
    Delete(String),
}

#[derive(Clone)]
pub struct ScenarioLibrary {
    path: PathBuf,
    entries: Vec<Scenario>,
}

fn read(path: &Path) -> io::Result<String> {
    let mut text = String::new();
    std::fs::File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("scenario file too large"));
    }
    Ok(text)
}

impl ScenarioLibrary {
    pub fn open(path: &Path) -> io::Result<Self> {
        let values: Vec<serde_json::Value> = match read(path) {
            Ok(text) => serde_json::from_str(&text)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error),
        };
        let entries = values
            .into_iter()
            .map(|v| Scenario::from_value(v).map_err(io::Error::other))
            .collect::<io::Result<Vec<_>>>()?;
        Ok(Self {
            path: path.to_owned(),
            entries,
        })
    }
    pub fn entries(&self) -> &[Scenario] {
        &self.entries
    }
    pub(crate) fn get(&self, id: &str) -> Option<&Scenario> {
        self.entries.iter().find(|entry| entry.id() == id)
    }
    fn replace(&mut self, entries: Vec<Scenario>) -> io::Result<()> {
        let bytes =
            serde_json::to_vec_pretty(&entries.iter().map(Scenario::to_value).collect::<Vec<_>>())?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(io::Error::other("scenario library too large"));
        }
        let temporary = self
            .path
            .with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        let mut file = std::fs::File::create_new(&temporary)?;
        let written = io::Write::write_all(&mut file, &bytes);
        drop(file);
        if let Err(error) = written.and_then(|()| std::fs::rename(&temporary, &self.path)) {
            let _ = std::fs::remove_file(temporary);
            return Err(error);
        }
        self.entries = entries;
        Ok(())
    }
    // The desktop and isolated processes share the same file. Lock a stable
    // sibling because replacing the library changes its file identity.
    pub(crate) fn change(
        path: &Path,
        change: Change,
        permitted: impl Fn() -> bool,
    ) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let lock = std::fs::File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.try_lock().map_err(io::Error::from)?;
        let mut library = Self::open(path)?;
        if !permitted() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let id = match &change {
            Change::Store(s) | Change::Create(s) | Change::Update(s) => s.id(),
            Change::Delete(id) => id,
        };
        let exists = library.get(id).is_some();
        let mut entries = std::mem::take(&mut library.entries);
        match change {
            Change::Create(_) if exists => return Err(io::ErrorKind::AlreadyExists.into()),
            Change::Update(_) | Change::Delete(_) if !exists => {
                return Err(io::ErrorKind::NotFound.into());
            }
            _ => {}
        }
        entries.retain(|entry| entry.id() != id);
        if let Change::Store(s) | Change::Create(s) | Change::Update(s) = change {
            entries.push(s);
        }
        library.replace(entries)?;
        Ok(library)
    }
    pub(crate) fn remote_change(change: Change, permitted: impl Fn() -> bool) -> io::Result<()> {
        let path = data_path().ok_or_else(|| io::Error::other("no app data directory"))?;
        Self::change(&path, change, permitted)?;
        REFRESH.store(true, Ordering::Release);
        Ok(())
    }
    pub fn save(&mut self, scenario: Scenario) -> io::Result<()> {
        *self = Self::change(&self.path, Change::Store(scenario), || true)?;
        Ok(())
    }
    pub fn delete(&mut self, id: &str) -> io::Result<()> {
        *self = Self::change(&self.path, Change::Delete(id.to_owned()), || true)?;
        Ok(())
    }
}

pub fn data_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/Application Support"));
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")));
    base.map(|base| base.join("fluvi/scenarios.json"))
}

pub enum LibraryAction {
    Retry,
    Save(String),
    Load(Scenario),
    Import,
    Export(Scenario),
    Delete(String),
}

pub enum LibraryResult {
    Stored(ScenarioLibrary),
    Imported(Scenario),
    Exported,
    Cancelled,
    Failed(&'static str),
}

#[derive(Default)]
pub struct ScenarioExchange {
    pub open: bool,
    pub scenario_pending: bool,
    library: Option<ScenarioLibrary>,
    started: bool,
    name: String,
    job: Option<Receiver<LibraryResult>>,
}

impl ScenarioExchange {
    pub fn busy(&self) -> bool {
        self.job.is_some() || self.scenario_pending
    }

    pub fn open_library(&mut self) {
        // Another FLUVI process can change the library while the shelf is closed.
        self.started = false;
        self.open = true;
    }

    fn worker(
        &mut self,
        ctx: &egui::Context,
        work: impl FnOnce() -> LibraryResult + Send + 'static,
    ) {
        let (tx, rx) = bounded(1);
        let repaint = ctx.clone();
        match std::thread::Builder::new()
            .name("fluvi-scenario-file".into())
            .spawn(move || {
                let _ = tx.try_send(work());
                repaint.request_repaint();
            }) {
            Ok(_) => self.job = Some(rx),
            Err(_) => {
                let (tx, rx) = bounded(1);
                let _ = tx.try_send(LibraryResult::Failed("scenarios.fileError"));
                self.job = Some(rx);
            }
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) -> Option<LibraryResult> {
        if !self.busy() && (!self.started || REFRESH.swap(false, Ordering::AcqRel)) {
            self.started = true;
            self.worker(ctx, || {
                data_path()
                    .ok_or_else(|| io::Error::other("no app data directory"))
                    .and_then(|path| ScenarioLibrary::open(&path))
                    .map(LibraryResult::Stored)
                    .unwrap_or(LibraryResult::Failed("scenarios.fileError"))
            });
        }
        let result = match self.job.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(crossbeam_channel::TryRecvError::Empty) => return None,
            Err(_) => LibraryResult::Failed("scenarios.fileError"),
        };
        self.job = None;
        if let LibraryResult::Stored(library) = result {
            self.library = Some(library);
            None
        } else {
            Some(result)
        }
    }

    pub fn store(&mut self, scenario: Scenario, ctx: &egui::Context) {
        let Some(mut library) = self.library.clone() else {
            return;
        };
        self.worker(ctx, move || match library.save(scenario) {
            Ok(()) => LibraryResult::Stored(library),
            Err(_) => LibraryResult::Failed("scenarios.fileError"),
        });
    }

    pub fn file_action(&mut self, action: LibraryAction, ctx: &egui::Context, shell: &Shell) {
        let title = shell.tr("scenarios.library", &[]);
        match action {
            LibraryAction::Retry => {
                self.started = false;
                ctx.request_repaint();
            }
            LibraryAction::Import => self.worker(ctx, move || {
                let Some(path) = rfd::FileDialog::new()
                    .set_title(title)
                    .add_filter("JSON", &["json"])
                    .pick_file()
                else {
                    return LibraryResult::Cancelled;
                };
                read(&path)
                    .ok()
                    .and_then(|text| Scenario::parse(&text).ok())
                    .map(LibraryResult::Imported)
                    .unwrap_or(LibraryResult::Failed("scenarios.invalidFile"))
            }),
            LibraryAction::Export(scenario) => self.worker(ctx, move || {
                let Some(path) = rfd::FileDialog::new()
                    .set_title(title)
                    .add_filter("JSON", &["json"])
                    .set_file_name("scenario.json")
                    .save_file()
                else {
                    return LibraryResult::Cancelled;
                };
                match std::fs::write(path, scenario.to_json()) {
                    Ok(()) => LibraryResult::Exported,
                    Err(_) => LibraryResult::Failed("scenarios.fileError"),
                }
            }),
            LibraryAction::Delete(id) => {
                let Some(mut library) = self.library.clone() else {
                    return;
                };
                self.worker(ctx, move || match library.delete(&id) {
                    Ok(()) => LibraryResult::Stored(library),
                    Err(_) => LibraryResult::Failed("scenarios.fileError"),
                });
            }
            _ => {}
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        shell: &Shell,
        enabled: bool,
    ) -> Option<LibraryAction> {
        let mut action = None;
        let ready = enabled && !self.busy() && self.library.is_some();
        let retry = enabled && !self.busy() && self.library.is_none();
        egui::Window::new(shell.tr("scenarios.library", &[]))
            .open(&mut self.open)
            .show(ctx, |ui| {
                if retry {
                    ui.label(shell.tr("scenarios.fileError", &[]));
                    if ui.button(shell.tr("scenarios.retry", &[])).clicked() {
                        action = Some(LibraryAction::Retry);
                    }
                }
                ui.add_enabled_ui(ready, |ui| {
                    ui.label(shell.tr("scenarios.name", &[]));
                    ui.text_edit_singleline(&mut self.name);
                    if ui
                        .add_enabled(
                            !self.name.trim().is_empty(),
                            egui::Button::new(shell.tr("scenarios.save", &[])),
                        )
                        .clicked()
                    {
                        action = Some(LibraryAction::Save(self.name.trim().to_owned()));
                    }
                    if ui.button(shell.tr("scenarios.import", &[])).clicked() {
                        action = Some(LibraryAction::Import);
                    }
                    egui::ScrollArea::vertical()
                        .max_height(350.)
                        .show(ui, |ui| {
                            if let Some(library) = &self.library {
                                for entry in library.entries() {
                                    ui.push_id(entry.id(), |ui| {
                                        ui.label(entry.name());
                                        ui.horizontal(|ui| {
                                            if ui.button(shell.tr("scenarios.load", &[])).clicked()
                                            {
                                                action = Some(LibraryAction::Load(entry.clone()));
                                            }
                                            if ui
                                                .button(shell.tr("scenarios.export", &[]))
                                                .clicked()
                                            {
                                                action = Some(LibraryAction::Export(entry.clone()));
                                            }
                                            if ui
                                                .button(shell.tr("scenarios.delete", &[]))
                                                .clicked()
                                            {
                                                action = Some(LibraryAction::Delete(
                                                    entry.id().to_owned(),
                                                ));
                                            }
                                        });
                                    });
                                }
                            }
                        });
                });
            });
        action
    }
}
