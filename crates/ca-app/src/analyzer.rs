//! File analyzer and headless report images. No simulation state is accessed.
mod dialog;
mod plots;
mod session;
use crate::job_progress::{Progress, Stage};
use crate::shell::{Language, Translator};
use ca_analysis::{Format, Report};
pub use dialog::AnalyzerDialog;
pub use session::Session;

pub(crate) fn plot_archive(
    files: impl IntoIterator<Item = (&'static str, Vec<u8>)>,
    mut completed: impl FnMut(usize),
) -> Result<Vec<u8>, String> {
    use std::io::{Cursor, Write};
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (index, (name, bytes)) in files.into_iter().enumerate() {
        archive
            .start_file(name, zip::write::SimpleFileOptions::default())
            .map_err(|e| e.to_string())?;
        archive.write_all(&bytes).map_err(|e| e.to_string())?;
        completed(index + 1);
    }
    Ok(archive.finish().map_err(|e| e.to_string())?.into_inner())
}

pub(crate) fn report_archive(
    report: &Report,
    completed: impl FnMut(usize),
) -> Result<Vec<u8>, String> {
    let plots = plots::render_reporting(report, &Translator::new(Language::Spanish), completed)?;
    plot_archive(plots.into_iter().map(|p| (p.file_name, p.png)), |_| {})
}

pub struct Plot {
    pub file_name: &'static str,
    pub key: &'static str,
    pub svg: String,
    pub png: Vec<u8>,
    pub image: egui::ColorImage,
}

pub struct Analysis {
    pub report: Report,
    pub plots: Vec<Plot>,
    pub language: Language,
}

/// Complete Export can call this directly on its worker without opening a dialog.
pub fn analyze_with_images(
    content: &str,
    format: Format,
    language: Language,
) -> Result<Analysis, String> {
    analyze_with_progress(content, format, language, &Progress::default())
}

fn analyze_with_progress(
    content: &str,
    format: Format,
    language: Language,
    progress: &Progress,
) -> Result<Analysis, String> {
    progress.set(10, Stage::Analyzing);
    let report = ca_analysis::analyze(content, format).map_err(|e| e.to_string())?;
    progress.set(30, Stage::Images);
    let plots = plots::render_reporting(&report, &Translator::new(language), |done| {
        progress.set(30 + done as u8 * 20, Stage::Images);
    })?;
    progress.set(100, Stage::Ready);
    Ok(Analysis {
        report,
        plots,
        language,
    })
}
