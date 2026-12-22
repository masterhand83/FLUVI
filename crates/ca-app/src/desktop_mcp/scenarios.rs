use super::{Command, MapSession, Outcome, Request, oneshot};
use crate::scenario_library::{self, ScenarioLibrary};
use ca_core::scenario_json::{Scenario, ScenarioError};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Load {
    pub map_session: String,
    pub revision: Option<u64>,
    pub id: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Delete {
    pub id: String,
}

#[derive(Serialize, JsonSchema)]
pub(super) struct Entries {
    pub entries: Vec<Entry>,
}

#[derive(Serialize, JsonSchema)]
pub(super) struct Entry {
    id: String,
    name: String,
}

impl Entries {
    pub fn from_library(library: &ScenarioLibrary) -> Self {
        Self {
            entries: library
                .entries()
                .iter()
                .map(|s| Entry {
                    id: s.id().into(),
                    name: s.name().into(),
                })
                .collect(),
        }
    }
}

pub(super) async fn file_job<T: Send + 'static>(
    work: impl FnOnce() -> std::io::Result<T> + Send + 'static,
) -> std::io::Result<T> {
    static SLOT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let permit = SLOT
        .try_acquire()
        .map_err(|_| std::io::ErrorKind::WouldBlock)?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        work()
    })
    .await
    .map_err(std::io::Error::other)?
}

pub(super) async fn library() -> std::io::Result<ScenarioLibrary> {
    file_job(|| {
        let path = scenario_library::data_path()
            .ok_or_else(|| std::io::Error::other("no app data directory"))?;
        ScenarioLibrary::open(&path)
    })
    .await
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Capture {
    pub map_session: String,
    pub revision: Option<u64>,
    pub name: String,
    pub id: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Export {
    #[serde(flatten)]
    pub capture: Capture,
    pub file_name: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Import {
    pub map_session: String,
    pub revision: Option<u64>,
    /// FLUVI v1 scenario JSON text, up to 16 MiB. Rain probability is a percentage.
    pub scenario_json: String,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct Captured {
    pub scenario_json: String,
    #[serde(flatten)]
    pub observation: Observation,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct Observation {
    map_session: String,
    revision: u64,
    tick: u64,
}

#[derive(Clone, Copy)]
pub(super) enum Destination {
    Json,
    Create,
    Update,
}

pub(super) enum Operation {
    Capture(Capture, Destination),
    Load(Load, Scenario),
    Import(String, Option<u64>, Scenario),
}

pub enum ScenarioEdit {
    Capture(String, String),
    Load(Scenario),
}

pub struct ScenarioReply {
    reply: oneshot::Sender<Outcome>,
    map_session: String,
    revision: u64,
}

impl ScenarioReply {
    pub fn captured(self, result: Result<Scenario, ScenarioError>, tick: u64) {
        let observation = Observation {
            map_session: self.map_session,
            revision: self.revision,
            tick,
        };
        let _ = self.reply.send(
            result
                .map(|s| Outcome::Captured(s, observation))
                .unwrap_or_else(invalid),
        );
    }

    pub fn loaded(self, result: Result<(), ScenarioError>) {
        let _ = self
            .reply
            .send(result.map(|()| Outcome::Applied).unwrap_or_else(invalid));
    }
}

fn invalid(_: ScenarioError) -> Outcome {
    Outcome::Invalid("Check the scenario name, ID, street layout and physical cells.".into())
}

impl Request {
    pub fn is_scenario(&self) -> bool {
        matches!(self.command, Command::Scenario(..))
    }

    pub fn scenario<S>(
        self,
        session: &MapSession<S>,
        busy: bool,
    ) -> Option<(ScenarioEdit, ScenarioReply)> {
        let Command::Scenario(operation) = self.command else {
            return None;
        };
        let (id, revision, allowed, edit) = match operation {
            Operation::Capture(input, destination) => (
                input.map_session,
                input.revision,
                self.client.map_read_granted()
                    && (matches!(destination, Destination::Json)
                        || self.client.scenario_write_granted()),
                ScenarioEdit::Capture(input.name, input.id),
            ),
            Operation::Load(input, scenario) => (
                input.map_session,
                input.revision,
                self.client.execution_granted() && self.client.map_read_granted(),
                ScenarioEdit::Load(scenario),
            ),
            Operation::Import(id, revision, scenario) => (
                id,
                revision,
                self.client.execution_granted(),
                ScenarioEdit::Load(scenario),
            ),
        };
        let outcome = if !allowed {
            Outcome::Denied
        } else if !session.matches_snapshot(&id, revision) {
            Outcome::Changed
        } else if busy || self.reply.is_closed() {
            Outcome::Busy
        } else if let ScenarioEdit::Load(scenario) = &edit
            && let Err(error) = scenario.validate(session.document())
        {
            invalid(error)
        } else {
            return Some((
                edit,
                ScenarioReply {
                    reply: self.reply,
                    map_session: id,
                    revision: session.snapshot_revision(),
                },
            ));
        };
        let _ = self.reply.send(outcome);
        None
    }
}
