//! Native dialogs and disk access stay off the UI/render thread.
use ca_core::map_json::{MapDocument, MapError};
use crossbeam_channel::{Receiver, bounded};
use std::{fs::File, io::Read};

pub(crate) enum ReadError {
    Io,
    TooLarge,
    InvalidEncoding,
    InvalidMap(MapError),
}

pub(crate) fn read_project(reader: impl Read) -> Result<MapDocument, ReadError> {
    const MAX_BYTES: u64 = 16 * 1024 * 1024;
    let mut bytes = Vec::new();
    reader
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ReadError::Io)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(ReadError::TooLarge);
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| ReadError::InvalidEncoding)?;
    MapDocument::parse(text).map_err(ReadError::InvalidMap)
}

pub enum FileResult {
    Opened(MapDocument),
    Saved,
    Cancelled,
    Failed(&'static str),
}

pub fn start(
    save: Option<String>,
    title: String,
    repaint: egui::Context,
) -> std::io::Result<Receiver<FileResult>> {
    let (tx, rx) = bounded(1);
    std::thread::Builder::new()
        .name("fluvi-map-file".into())
        .spawn(move || {
            let dialog = rfd::FileDialog::new()
                .set_title(title)
                .add_filter("JSON", &["json"]);
            let result = if let Some(text) = save {
                match dialog.set_file_name("map.json").save_file() {
                    None => FileResult::Cancelled,
                    Some(path) => match std::fs::write(path, &text) {
                        Ok(()) => FileResult::Saved,
                        Err(_) => FileResult::Failed("mapFiles.saveError"),
                    },
                }
            } else {
                match dialog.pick_file() {
                    None => FileResult::Cancelled,
                    Some(path) => match File::open(path)
                        .map_err(|_| ReadError::Io)
                        .and_then(read_project)
                    {
                        Ok(map) => FileResult::Opened(map),
                        Err(ReadError::InvalidMap(error)) => {
                            FileResult::Failed(error.translation_key())
                        }
                        Err(_) => FileResult::Failed("mapFiles.invalidFile"),
                    },
                }
            };
            let _ = tx.try_send(result);
            repaint.request_repaint();
        })?;
    Ok(rx)
}
