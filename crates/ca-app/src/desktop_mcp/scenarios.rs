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

pub(super) async fn library() -> Option<ScenarioLibrary> {
    tokio::task::spawn_blocking(|| ScenarioLibrary::open(&scenario_library::data_path()?).ok())
        .await
        .ok()
        .flatten()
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
}

pub(super) struct Target(pub String, pub Option<u64>);

pub enum ScenarioEdit {
    Capture(String, String),
    Load(Scenario),
}

pub struct ScenarioReply(oneshot::Sender<Outcome>);

impl ScenarioReply {
    pub fn captured(self, result: Result<Scenario, ScenarioError>) {
        let _ = self
            .0
            .send(result.map(Outcome::Captured).unwrap_or_else(invalid));
    }

    pub fn loaded(self, result: Result<(), ScenarioError>) {
        let _ = self
            .0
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
        let Command::Scenario(Target(id, revision), edit) = self.command else {
            return None;
        };
        let allowed = match edit {
            ScenarioEdit::Capture(..) => self.client.map_read_granted(),
            ScenarioEdit::Load(_) => self.client.execution_granted(),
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
            return Some((edit, ScenarioReply(self.reply)));
        };
        let _ = self.reply.send(outcome);
        None
    }
}
