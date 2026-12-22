use super::*;
use crate::desktop_mcp::exports::{Failure, IO_ERROR};
use std::io::Write;

pub(crate) struct Bundle {
    pub(super) progress: Progress,
    pub(super) runs: Vec<Finished>,
    pub(super) batch_request: Option<Arc<BatchStart>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Manifest<'a> {
    bundle_version: u32,
    complete: bool,
    reconstruction_limits: Vec<&'static str>,
    missing_dependencies: Vec<String>,
    batch_request: Option<&'a BatchStart>,
    progress: &'a Progress,
    records: Vec<Record<'a>>,
}

impl Bundle {
    pub(super) fn single(job: &Arc<Job>) -> Outcome {
        if job.status == Status::Running {
            return Outcome::Busy;
        }
        Outcome::Bundle(Box::new(Self {
            progress: job.progress(),
            runs: vec![job.finished(0)],
            batch_request: None,
        }))
    }

    pub(crate) fn write(&self, out: &mut dyn Write) -> Result<(), Failure> {
        let mut limits = Vec::new();
        if self
            .runs
            .iter()
            .any(|run| matches!(run.job.request, Input::Continue(_)))
        {
            limits.push("Live continuation: initial observations omit random generator state and prior history. This is not a checkpoint.");
        }
        if self
            .runs
            .iter()
            .any(|run| !run.job.interventions.is_empty())
        {
            limits.push("Interventions changed the run. A seeded restart does not replay them.");
        }
        // All runs in a batch use the same frozen configuration.
        if self.runs.iter().any(|run| {
            run.job.map_json.len() > crate::desktop_mcp::IMPORT_LIMIT
                || run.job.scenario_json.len() > crate::desktop_mcp::IMPORT_LIMIT
        }) {
            limits.push("A map or scenario exceeds the 16 MiB MCP import limit.");
        }
        let missing_dependencies = missing_artwork(&self.runs[0].job.map_json)?;
        let manifest = Manifest {
            bundle_version: 1,
            complete: self.progress.complete
                && limits.is_empty()
                && missing_dependencies.is_empty(),
            missing_dependencies,
            batch_request: self.batch_request.as_deref(),
            reconstruction_limits: limits,
            progress: &self.progress,
            records: self.runs.iter().map(Finished::full_record).collect(),
        };
        serde_json::to_writer(out, &manifest).map_err(|_| IO_ERROR)
    }
}

// Never follow URLs or file paths from imported projects.
fn missing_artwork(json: &str) -> Result<Vec<String>, Failure> {
    use crate::building_images::DecodedImage;
    let map = MapDocument::parse_seeded(json, 0)
        .map_err(|_| ("invalid_map", "Cannot read the recorded map."))?;
    let mut missing = Vec::new();
    if let Some(reference) = map.reference_image_json()
        && reference["dataUrl"]
            .as_str()
            .is_none_or(|data| crate::reference_images::codec::from_data(data).is_err())
    {
        missing.push("imagenReferencia".into());
    }
    for (index, building) in map.buildings().iter().enumerate() {
        if building.missing_image()
            || building
                .image_data()
                .is_some_and(|data| DecodedImage::from_data(data).is_err())
            || building
                .image_asset()
                .is_some_and(|path| ca_core::buildings::artwork::bytes(path).is_none())
        {
            missing.push(format!("edificios[{index}]"));
        }
    }
    Ok(missing)
}
