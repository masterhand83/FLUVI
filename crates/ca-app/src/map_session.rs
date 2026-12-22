//! One replacement boundary for New and Open. Parse before resetting live state.
use ca_core::map_json::{MapDocument, MapError};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ResetPhase {
    Pause,
    Tools,
    Features,
}

type ResetStep<S> = (ResetPhase, fn(&mut S));
type StreetListener = fn(crate::streets::StreetEvent, &MapDocument);

pub struct MapSession<S> {
    id: uuid::Uuid,
    revision: u64,
    view_revision: u64,
    target_revision: u64,
    document: MapDocument,
    resets: Vec<ResetStep<S>>,
    street_listeners: Vec<StreetListener>,
    scenario_resets: Vec<fn(&mut S)>,
}

impl<S> MapSession<S> {
    /// Freeze the source revision for an isolated desktop batch without UI hooks.
    pub(crate) fn batch_snapshot(&self, rain_active: bool) -> MapSession<()> {
        let mut document = self.document.clone();
        let probability = document.model().rain().1;
        document
            .model_mut()
            .set_rain(rain_active, probability)
            .expect("validated rain");
        MapSession {
            id: self.id,
            revision: self.snapshot_revision(),
            ..MapSession::new(document)
        }
    }

    pub fn set_map_background(&mut self, background: ca_core::map_background::MapBackground) {
        self.document.set_map_background(background);
        self.revision = self.revision.wrapping_add(1);
    }

    /// Pan and zoom must not invalidate retained geometry or parking forms.
    pub fn presentation_changed(&mut self) {
        self.view_revision = self.view_revision.wrapping_add(1);
    }

    pub(crate) fn snapshot_revision(&self) -> u64 {
        self.revision.wrapping_add(self.view_revision)
    }
    pub fn set_reference_image(
        &mut self,
        image: Option<serde_json::Value>,
    ) -> Result<(), MapError> {
        self.document.set_reference_image(image)?;
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }
    pub fn configure_parking(
        &mut self,
        building: usize,
        config: Option<ca_core::parking::ParkingConfig>,
    ) -> Result<(), ca_core::parking::ParkingError> {
        self.document.configure_parking(building, config)?;
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }

    pub fn edit_buildings(
        &mut self,
        edit: ca_core::buildings::BuildingEdit,
    ) -> Result<Option<usize>, ca_core::buildings::BuildingError> {
        let deleted = matches!(edit, ca_core::buildings::BuildingEdit::Delete(_));
        let result = self.document.edit_buildings(edit)?;
        self.revision = self.revision.wrapping_add(1);
        if deleted {
            self.target_revision = self.revision;
        }
        Ok(result)
    }
    pub fn new(document: MapDocument) -> Self {
        Self {
            id: uuid::Uuid::new_v4(),
            revision: 0,
            view_revision: 0,
            target_revision: 0,
            document,
            resets: Vec::new(),
            street_listeners: Vec::new(),
            scenario_resets: Vec::new(),
        }
    }

    /// Steps in the same phase run in registration order.
    pub fn register_reset(&mut self, phase: ResetPhase, reset: fn(&mut S)) {
        self.resets.push((phase, reset));
        self.resets.sort_by_key(|(phase, _)| *phase);
    }

    pub fn document(&self) -> &MapDocument {
        &self.document
    }

    pub(crate) fn live_traffic(&mut self) -> &mut ca_core::traffic::TrafficModel {
        self.document.model_mut()
    }

    pub fn id(&self) -> uuid::Uuid {
        self.id
    }

    /// Geometry/configuration revision for retained feature overlays.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn matches_snapshot(&self, id: &str, revision: Option<u64>) -> bool {
        revision.is_none_or(|r| self.snapshot_revision() == r) && self.id.to_string() == id
    }

    pub(crate) fn target_revision(&self) -> u64 {
        self.target_revision
    }

    pub fn set_time(&mut self, time: ca_core::virtual_time::VirtualTime) {
        let old = self.document.time();
        if old.enabled != time.enabled || old.profiles() != time.profiles() {
            self.revision = self.revision.wrapping_add(1);
        }
        self.document.set_time(time);
    }

    pub fn set_generation_override(&mut self, value: Option<f64>) {
        self.document
            .model_mut()
            .set_generation_override(value)
            .expect("validated probability");
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn step(&mut self, metrics: &mut ca_core::metrics::Metrics, ticks: u32) {
        metrics.reconcile(self.document.model().streets(), None);
        for _ in 0..ticks {
            self.document.tick();
            metrics.update(self.document.model().streets(), self.document.time().clock);
        }
    }

    pub(crate) fn load_scenario(
        &mut self,
        scenario: &ca_core::scenario_json::Scenario,
    ) -> Result<(), ca_core::scenario_json::ScenarioError> {
        self.document.load_scenario(scenario)?;
        self.presentation_changed();
        Ok(())
    }

    pub fn set_rain_probability(&mut self, probability: f64) {
        self.document
            .model_mut()
            .set_rain(false, probability)
            .expect("UI probability");
    }

    /// Feature owners register metrics and parking resets here, not map resets.
    pub fn register_scenario_reset(&mut self, reset: fn(&mut S)) {
        self.scenario_resets.push(reset);
    }

    pub fn reset_scenario_time(&mut self, clock: ca_core::virtual_time::Clock, state: &mut S) {
        for reset in &self.scenario_resets {
            reset(state);
        }
        self.document.reset_scenario_time(clock);
    }

    pub fn add_connection(
        &mut self,
        connection: ca_core::connections::Connection,
    ) -> Result<(), ca_core::connections::ConnectionError> {
        self.document.add_connection(connection)?;
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }

    pub fn on_street_event(&mut self, listener: StreetListener) {
        self.street_listeners.push(listener);
    }

    pub fn replace_connection(
        &mut self,
        index: usize,
        connection: ca_core::connections::Connection,
    ) -> Result<(), ca_core::connections::ConnectionError> {
        self.document.replace_connection(index, connection)?;
        self.revision = self.revision.wrapping_add(1);
        self.target_revision = self.revision;
        Ok(())
    }

    pub fn delete_connection(&mut self, index: usize) -> bool {
        let deleted = self.document.delete_connection(index);
        self.revision = self.revision.wrapping_add(u64::from(deleted));
        if deleted {
            self.target_revision = self.revision;
        }
        deleted
    }

    pub fn edit_streets(
        &mut self,
        edit: ca_core::streets::StreetEdit,
    ) -> Result<crate::streets::StreetEvent, ca_core::streets::StreetError> {
        use ca_core::streets::{StreetChange, StreetEdit};
        let structural = !matches!(
            &edit,
            StreetEdit::Update(
                _,
                StreetChange::Generation(_)
                    | StreetChange::LaneGeneration { .. }
                    | StreetChange::LaneChange(_)
                    | StreetChange::Direction { .. }
                    | StreetChange::Type(_)
                    | StreetChange::Name(_)
            )
        );
        let event = self.document.edit_streets(edit)?;
        self.revision = self.revision.wrapping_add(1);
        if structural {
            self.target_revision = self.revision;
        }
        for listener in &self.street_listeners {
            listener(event, &self.document);
        }
        Ok(event)
    }

    pub fn set_vertex_offset(&mut self, street: usize, vertex: usize, offset: f64) -> bool {
        let changed = self.document.set_vertex_offset(street, vertex, offset);
        if changed {
            self.revision = self.revision.wrapping_add(1);
        }
        changed
    }

    pub fn replace(&mut self, accepted: bool, candidate: MapDocument, state: &mut S) -> bool {
        if !accepted {
            return false;
        }
        for (_, reset) in &self.resets {
            reset(state);
        }
        self.document = candidate;
        self.id = uuid::Uuid::new_v4();
        self.view_revision = 0;
        self.target_revision = 0;
        self.revision = self.revision.wrapping_add(1);
        true
    }

    pub fn load(&mut self, text: &str, state: &mut S) -> Result<(), MapError> {
        let candidate = MapDocument::parse(text)?;
        self.replace(true, candidate, state);
        Ok(())
    }
}
