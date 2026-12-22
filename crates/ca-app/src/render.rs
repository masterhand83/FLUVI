use std::time::Instant;

use ca_core::traffic::VehicleAction;
use ca_core::{camera::WorldView, cell_index::CellRef};
use ca_gpu::{TrafficDisplay, TrafficScene};
use crossbeam_channel::{Receiver, Sender, TrySendError, bounded};
use eframe::{egui, wgpu};
use egui_wgpu::{CallbackResources, CallbackTrait, ScreenDescriptor};

use crate::timing::TickControl;
use ca_app::desktop_mcp::{Action, Live, Observation, Origin, Simulation};

#[derive(Clone, Copy, Default)]
pub struct Progress {
    pub activity: Option<ca_app::desktop_mcp::VisibleActivity>,
    pub experiment: bool,
    pub clock: ca_core::virtual_time::Clock,
    pub frames: u64,
    pub generation: u64,
    pub population: u32,
    pub fps: f64,
    pub render_fps: f64,
}

pub enum Event {
    Progress(Progress),
}

pub enum ScenarioResult {
    Captured(
        Result<ca_core::scenario_json::Scenario, ca_core::scenario_json::ScenarioError>,
        u64,
    ),
    Loaded(Result<ca_core::scenario_json::Scenario, ca_core::scenario_json::ScenarioError>),
}

/// UI commands are values. The callback owns the CPU model and GPU resources.
#[derive(Clone, Copy)]
pub struct Paint {
    pub vehicle_style: ca_gpu::VehicleStyle,
    pub playing: bool,
    pub rate: f64,
    pub step_ticket: u64,
    pub view: WorldView,
    pub generation_override: Option<f64>,
    pub excluded_street: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Background(ca_core::map_background::MapBackground),
    Reference(Option<serde_json::Value>),
    MetricStreets(Vec<bool>),
    CaptureScenario(String, String),
    LoadScenario(Box<ca_core::scenario_json::Scenario>),
    Scenario(ca_core::disruptions::ScenarioAction),
    Rain(bool, f64),
    Accidents(ca_core::accidents::AccidentSettings),
    Parking(usize, Option<Box<ca_core::parking::ParkingConfig>>),
    Building(ca_core::buildings::BuildingEdit),
    ScenarioTime(ca_core::virtual_time::Clock),
    Profiles(Box<ca_core::virtual_time::VirtualTime>),
    Connection(ca_core::connections::Connection),
    ReplaceConnection(usize, ca_core::connections::Connection),
    DeleteConnection(usize),
    Toggle(CellRef),
    Vehicles(VehicleAction),
    Vertex(ca_app::vertices::VertexEdit),
    Street(ca_core::streets::StreetEdit),
}

impl Edit {
    fn intervention(&self, scene: &TrafficScene) -> Option<(&'static str, serde_json::Value)> {
        use ca_core::streets::StreetEdit;
        use serde_json::json;
        let model = scene.document().model();
        Some(match self {
            Self::Background(_)
            | Self::Reference(_)
            | Self::CaptureScenario(..)
            | Self::MetricStreets(_)
            | Self::Street(StreetEdit::BeginSession(_) | StreetEdit::SaveSession) => return None,
            Self::Rain(active, p) if model.rain() == (*active, *p) => return None,
            Self::Accidents(settings) if model.accidents() == *settings => return None,
            Self::Profiles(time)
                if time.enabled == scene.time().enabled
                    && time.profiles() == scene.time().profiles() =>
            {
                return None;
            }
            Self::Rain(active, p) => ("rain", json!({"active":active,"probability":p})),
            Self::Accidents(settings) => (
                "accidents",
                json!({"enabled":settings.enabled(),"probability":settings.probability(),"durationSeconds":settings.duration_seconds()}),
            ),
            Self::Toggle(cell) => (
                "toggleVehicle",
                json!({"street":cell.street,"lane":cell.lane,"cell":cell.index}),
            ),
            Self::Vehicles(VehicleAction::Clear) => ("clearVehicles", json!(null)),
            Self::Vehicles(VehicleAction::Fill(p)) => ("randomFill", json!({"probability":p})),
            Self::ScenarioTime(clock) => ("resetTime", json!(clock.parts())),
            Self::Profiles(time) => ("profiles", time.to_json()),
            Self::LoadScenario(scenario) => ("loadScenario", scenario.to_json().into()),
            Self::Vertex(v) => (
                "vertex",
                json!({"street":v.street,"vertex":v.vertex,"offset":v.offset}),
            ),
            Self::Building(edit) => {
                use ca_core::buildings::BuildingEdit;
                (
                    "building",
                    match edit {
                        BuildingEdit::Create(b) => json!({"create":b.to_json()}),
                        BuildingEdit::Update(i, b) => json!({"update":i,"building":b.to_json()}),
                        BuildingEdit::Delete(i) => json!({"delete":i}),
                    },
                )
            }
            Self::Scenario(_) => ("disruption", format!("{self:?}").into()),
            Self::Parking(..) => ("parking", format!("{self:?}").into()),
            Self::Street(_) => ("street", format!("{self:?}").into()),
            Self::Connection(_) | Self::ReplaceConnection(..) | Self::DeleteConnection(_) => {
                ("connection", format!("{self:?}").into())
            }
        })
    }
}

pub struct PaintCallback;
pub enum BackgroundCallback {
    Zones,
    Building(usize),
    #[cfg(test)]
    All,
}

impl CallbackTrait for BackgroundCallback {
    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &CallbackResources,
    ) {
        let resources = resources
            .get::<Resources>()
            .expect("traffic resources installed");
        let display = resources
            .watch
            .as_ref()
            .map_or(&resources.display, |w| &w.display);
        match self {
            Self::Zones => display.paint_zones(pass),
            Self::Building(index) => display.paint_building(pass, *index),
            #[cfg(test)]
            Self::All => display.paint_background(pass),
        }
    }
}

/// Only view/control state is coalesced. Cell edits retain FIFO order.
struct MetricExportRequest {
    sender: Sender<ca_app::metric_exports::Snapshot>,
    kind: ca_app::metric_exports::Kind,
}

struct RoadControls {
    appearance: ca_gpu::RoadAppearance,
    pixels: [u32; 2],
    preview: Option<std::sync::Arc<ca_gpu::RoadPreview>>,
}

enum QueuedEdit {
    CancelVisible(uuid::Uuid),
    Local(Edit),
    Agent(Edit),
    Override(Option<f64>),
    Experiment(Box<ca_app::desktop_mcp::ExperimentRequest>),
    Remote(Live),
}

pub struct Commands {
    pub watch: Sender<WatchView>,
    pub live_applied: Receiver<()>,
    pub local_simulation_edit: std::cell::Cell<bool>,
    pub observations: Sender<Observation>,
    roads: Sender<RoadControls>,
    stale_roads: Receiver<RoadControls>,
    metric_exports: Sender<MetricExportRequest>,
    captures: Sender<Sender<ca_app::capture::Snapshot>>,
    heatmap_request: Sender<()>,
    heatmaps: Receiver<std::sync::Arc<ca_core::heatmap::Snapshot>>,
    metrics: Receiver<ca_app::metrics::Packet>,
    scenario_results: Receiver<ScenarioResult>,
    parking_results: Receiver<(usize, Result<(), ca_core::parking::ParkingError>)>,
    parking: Receiver<(usize, usize)>,
    buildings: Sender<Vec<ca_core::map_json::BackgroundZone>>,
    stale_buildings: Receiver<Vec<ca_core::map_json::BackgroundZone>>,
    state: Sender<Paint>,
    stale_state: Receiver<Paint>,
    edits: Sender<QueuedEdit>,
    stale_edits: Receiver<QueuedEdit>,
    replacement: Sender<(TrafficScene, Origin)>,
}

pub struct Requests {
    watch: Receiver<WatchView>,
    live_applied: Sender<()>,
    observations: Receiver<Observation>,
    roads: Receiver<RoadControls>,
    metric_exports: Receiver<MetricExportRequest>,
    captures: Receiver<Sender<ca_app::capture::Snapshot>>,
    heatmap_request: Receiver<()>,
    heatmaps: Sender<std::sync::Arc<ca_core::heatmap::Snapshot>>,
    metrics: Sender<ca_app::metrics::Packet>,
    scenario_results: Sender<ScenarioResult>,
    parking_results: Sender<(usize, Result<(), ca_core::parking::ParkingError>)>,
    parking: Sender<(usize, usize)>,
    buildings: Receiver<Vec<ca_core::map_json::BackgroundZone>>,
    state: Receiver<Paint>,
    edits: Receiver<QueuedEdit>,
    replacement: Receiver<(TrafficScene, Origin)>,
}

pub fn command_channel() -> (Commands, Requests) {
    let (watch_tx, watch) = bounded(1);
    let (applied, live_applied) = bounded(1);
    let (observations_tx, observations) = bounded(1);
    let (roads_tx, roads) = bounded(1);
    let (metric_exports_tx, metric_exports) = bounded(1);
    let (captures_tx, captures) = bounded(1);
    let (heatmap_request_tx, heatmap_request) = bounded(1);
    let (heatmap_tx, heatmaps) = bounded(1);
    let (metrics_tx, metrics) = bounded(128);
    let (scenario_results_tx, scenario_results) = bounded(32);
    let (parking_results_tx, parking_results) = bounded(32);
    let (parking_tx, parking) = bounded(1024);
    let (building_tx, buildings) = bounded(1);
    let (state_tx, state) = bounded(1);
    let (edits_tx, edits) = bounded(32);
    let (replacement_tx, replacement) = bounded(1);
    (
        Commands {
            watch: watch_tx,
            live_applied,
            local_simulation_edit: Default::default(),
            observations: observations_tx,
            roads: roads_tx,
            stale_roads: roads.clone(),
            metric_exports: metric_exports_tx,
            captures: captures_tx,
            heatmap_request: heatmap_request_tx,
            heatmaps,
            metrics,
            scenario_results,
            parking_results,
            parking,
            buildings: building_tx,
            stale_buildings: buildings.clone(),
            state: state_tx,
            stale_state: state.clone(),
            edits: edits_tx,
            stale_edits: edits.clone(),
            replacement: replacement_tx,
        },
        Requests {
            watch,
            live_applied: applied,
            observations,
            roads,
            metric_exports,
            captures,
            heatmap_request,
            heatmaps: heatmap_tx,
            metrics: metrics_tx,
            scenario_results: scenario_results_tx,
            parking_results: parking_results_tx,
            parking: parking_tx,
            buildings,
            state,
            edits,
            replacement,
        },
    )
}

pub struct PresentationControls<'a> {
    pub commands: &'a Commands,
    pub map: &'a mut ca_app::map::MapInteraction,
    pub shift: [f32; 2],
    pub reference: &'a mut ca_app::reference_images::Editor,
    pub roads: &'a mut ca_gpu::RoadAppearance,
    pub heat: &'a mut bool,
}
impl PresentationControls<'_> {
    pub fn apply(self, change: &ca_app::desktop_mcp::Presentation) -> bool {
        use ca_app::desktop_mcp::Presentation;
        match change {
            Presentation::Background(background) => {
                self.commands.edit(Edit::Background(*background))
            }
            Presentation::Reference(image) => {
                if self.reference.pending().is_some()
                    || !self.commands.edit(Edit::Reference(image.clone()))
                {
                    return false;
                }
                self.reference.cancel_gesture();
                true
            }
            Presentation::Camera { center, width } => self
                .map
                .set_view(std::array::from_fn(|i| center[i] + self.shift[i]), *width),
            Presentation::Roads(appearance) => {
                *self.roads = *appearance;
                true
            }
            Presentation::Vehicles(heat) => {
                *self.heat = *heat;
                true
            }
        }
    }
}

impl Commands {
    pub fn roads(
        &self,
        appearance: ca_gpu::RoadAppearance,
        pixels: [u32; 2],
        preview: Option<std::sync::Arc<ca_gpu::RoadPreview>>,
    ) {
        if let Err(TrySendError::Full(value)) = self.roads.try_send(RoadControls {
            appearance,
            pixels,
            preview,
        }) {
            let _ = self.stale_roads.try_recv();
            let _ = self.roads.try_send(value);
        }
    }
    pub fn export_metrics(
        &self,
        sender: Sender<ca_app::metric_exports::Snapshot>,
        kind: ca_app::metric_exports::Kind,
    ) -> bool {
        self.metric_exports
            .try_send(MetricExportRequest { sender, kind })
            .is_ok()
    }
    pub fn capture(&self, snapshot: Sender<ca_app::capture::Snapshot>) -> bool {
        self.captures.try_send(snapshot).is_ok()
    }

    pub fn request_heatmap(&self) {
        let _ = self.heatmap_request.try_send(());
    }

    pub fn heatmap_updates(
        &self,
    ) -> impl Iterator<Item = std::sync::Arc<ca_core::heatmap::Snapshot>> + '_ {
        self.heatmaps.try_iter()
    }

    pub fn metric_updates(&self) -> impl Iterator<Item = ca_app::metrics::Packet> + '_ {
        self.metrics.try_iter()
    }
    pub fn scenario_results(&self) -> impl Iterator<Item = ScenarioResult> + '_ {
        self.scenario_results.try_iter()
    }
    pub fn parking_results(
        &self,
    ) -> impl Iterator<Item = (usize, Result<(), ca_core::parking::ParkingError>)> + '_ {
        self.parking_results.try_iter()
    }
    pub fn parking_updates(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.parking.try_iter()
    }
    pub fn buildings(&self, zones: Vec<ca_core::map_json::BackgroundZone>) {
        if let Err(TrySendError::Full(zones)) = self.buildings.try_send(zones) {
            let _ = self.stale_buildings.try_recv();
            let _ = self.buildings.try_send(zones);
        }
    }
    #[cfg(test)]
    pub fn replace(&self, scene: TrafficScene) -> bool {
        self.replace_from(scene, Origin::Human)
    }

    pub fn replace_from(&self, scene: TrafficScene, origin: Origin) -> bool {
        if self.replacement.try_send((scene, origin)).is_err() {
            return false;
        }
        // The UI is the sole producer. Only edits queued before this call are stale.
        self.stale_edits.try_iter().for_each(drop);
        self.stale_buildings.try_iter().for_each(drop);
        self.heatmaps.try_iter().for_each(drop);
        true
    }
    /// Returns false if the edit queue is full/closed. The caller must report it.
    pub fn send(&self, state: Paint, edit: Option<CellRef>) -> bool {
        if let Err(TrySendError::Full(state)) = self.state.try_send(state) {
            // Single state producer; the consumer can only empty this slot.
            let _ = self.stale_state.try_recv();
            let _ = self.state.try_send(state);
        }
        edit.is_none_or(|cell| self.edit(Edit::Toggle(cell)))
    }

    pub fn edit(&self, edit: Edit) -> bool {
        let simulation = matches!(
            edit,
            Edit::Toggle(_)
                | Edit::Vehicles(_)
                | Edit::Scenario(_)
                | Edit::Rain(..)
                | Edit::ScenarioTime(_)
                | Edit::Accidents(_)
                | Edit::LoadScenario(_)
        );
        let sent = self.edits.try_send(QueuedEdit::Local(edit)).is_ok();
        if sent && simulation {
            self.local_simulation_edit.set(true);
        }
        sent
    }

    pub fn live(&self, live: Live) -> bool {
        self.edits.try_send(QueuedEdit::Remote(live)).is_ok()
    }

    pub fn experiment(&self, request: ca_app::desktop_mcp::ExperimentRequest) {
        let _ = self
            .edits
            .try_send(QueuedEdit::Experiment(Box::new(request)));
    }

    pub fn cancel_visible(&self, id: uuid::Uuid) -> bool {
        self.edits.try_send(QueuedEdit::CancelVisible(id)).is_ok()
    }

    pub fn agent_edit(&self, edit: Edit) -> bool {
        self.edits.try_send(QueuedEdit::Agent(edit)).is_ok()
    }

    pub fn network_edit(&self, edit: &ca_app::desktop_mcp::NetworkEdit) -> bool {
        use ca_app::desktop_mcp::NetworkEdit;
        self.agent_edit(match edit {
            NetworkEdit::Building(change) => Edit::Building(change.clone()),
            NetworkEdit::Street(change) => Edit::Street(change.clone()),
            NetworkEdit::Add(link) => Edit::Connection(link.clone()),
            NetworkEdit::Replace(i, link) => Edit::ReplaceConnection(*i, link.clone()),
            NetworkEdit::Delete(i) => Edit::DeleteConnection(*i),
            NetworkEdit::Profiles(time) => Edit::Profiles(time.clone()),
            // Generation overrides are published with transport state.
            NetworkEdit::Override(value) => {
                return self.edits.try_send(QueuedEdit::Override(*value)).is_ok();
            }
        })
    }
}

pub struct Resources {
    watch: Option<WatchDisplay>,
    experiments: ca_app::desktop_mcp::ExperimentRuns,
    edit_revision: u64,
    road_preview: Option<std::sync::Arc<ca_gpu::RoadPreview>>,
    road_error: Option<&'static str>,
    road_appearance: ca_gpu::RoadAppearance,
    road_pixels: [u32; 2],
    metric_delivery: ca_app::metrics::Delivery,
    scene: TrafficScene,
    display: TrafficDisplay,
    events: Sender<Event>,
    requests: Requests,
    request: Paint,
    ticks: TickControl,
    last_tick: Instant,
    progress: Progress,
    format: wgpu::TextureFormat,
    frame_window: Instant,
    window_frames: u64,
}

impl Resources {
    pub fn new(
        scene: TrafficScene,
        display: TrafficDisplay,
        events: Sender<Event>,
        requests: Requests,
        format: wgpu::TextureFormat,
    ) -> Self {
        let population = scene.population();
        let span = scene.extent().map(|v| v as f32);
        Self {
            edit_revision: 0,
            watch: None,
            experiments: Default::default(),
            road_preview: None,
            road_error: None,
            road_appearance: Default::default(),
            road_pixels: [1100, 850],
            metric_delivery: Default::default(),
            scene,
            format,
            frame_window: Instant::now(),
            window_frames: 0,
            display,
            events,
            requests,
            request: Paint {
                playing: true,
                rate: 10.0,
                step_ticket: 0,
                generation_override: None,
                excluded_street: None,
                vehicle_style: Default::default(),
                view: WorldView {
                    origin: [0.0; 2],
                    span,
                },
            },
            ticks: TickControl::default(),
            last_tick: Instant::now(),
            progress: Progress {
                population,
                ..Default::default()
            },
        }
    }

    fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let previous = self.request;
        if let Ok(request) = self.requests.state.try_recv() {
            if self.request.generation_override != request.generation_override {
                self.edit_revision += 1;
            }
            self.request = request;
        }
        let mut request = self.request;
        if let Ok(roads) = self.requests.roads.try_recv() {
            self.road_appearance = roads.appearance;
            self.road_pixels = roads.pixels;
            self.road_preview = roads.preview;
        }
        if let Ok((scene, origin)) = self.requests.replacement.try_recv() {
            self.experiments.replaced(self.scene.document(), origin);
            while self.requests.captures.try_recv().is_ok() {}
            while self.requests.metric_exports.try_recv().is_ok() {}
            self.display = TrafficDisplay::new(device, &scene, self.format);
            self.scene = scene;
            self.edit_revision = 0;
            self.metric_delivery.reset();
            self.ticks = TickControl::default();
            self.last_tick = Instant::now();
            self.progress = Progress {
                frames: self.progress.frames,
                population: self.scene.population(),
                ..Default::default()
            };
        }
        self.scene
            .set_generation_override(request.generation_override)
            .expect("UI probability is in 0..=1");
        let mut override_changed = previous.generation_override != request.generation_override;
        if self.experiments.running() {
            self.experiments.playback(
                Origin::Human,
                (previous.playing, previous.rate),
                (request.playing, request.rate),
            );
        }
        let mut edited = false;
        let mut buildings_edited = false;
        let mut reset_time = false;
        let mut scenario_edited = false;
        let mut live = None;
        let mut result = Ok(());
        let mut manual = None;
        // The UI submits at most one MCP request, after local edits. Keep
        // its reply until the requested ticks and display update are complete.
        while live.is_none()
            && let Ok(item) = self.requests.edits.try_recv()
        {
            let origin = if matches!(item, QueuedEdit::Local(_)) {
                Origin::Human
            } else {
                Origin::Agent
            };
            let edit = match item {
                QueuedEdit::CancelVisible(id) => {
                    if self.experiments.cancel_visible(id, self.scene.document()) {
                        request.playing = false;
                        self.ticks.reset(request.step_ticket, false);
                        reset_time = true;
                        self.edit_revision += 1;
                    }
                    break;
                }
                QueuedEdit::Experiment(command) => {
                    let fresh = command.fresh();
                    if let Some(playing) = self.experiments.handle(*command, &mut self.scene) {
                        request.playing = playing;
                        self.edit_revision += 1;
                        if fresh {
                            self.metric_delivery.reset();
                            self.progress.generation = 0;
                        }
                        self.ticks.reset(request.step_ticket, playing);
                        reset_time = true;
                    }
                    break;
                }
                QueuedEdit::Override(value) => {
                    if override_changed
                        && value == request.generation_override
                        && self.experiments.running()
                    {
                        self.experiments.intervene(
                            Origin::Agent,
                            "generationOverride",
                            serde_json::json!(value),
                        );
                        override_changed = false;
                    }
                    continue;
                }
                QueuedEdit::Agent(edit) => edit,
                QueuedEdit::Local(edit) => edit,
                QueuedEdit::Remote(command) => {
                    let action = command.action;
                    live = Some(command);
                    result = action.validate(self.scene.document().model());
                    if result.is_err() {
                        break;
                    }
                    match action {
                        Action::Playing(value) => {
                            self.experiments.playback(
                                origin,
                                (request.playing, request.rate),
                                (value, request.rate),
                            );
                            request.playing = value;
                            break;
                        }
                        Action::Speed(rate) => {
                            self.experiments.playback(
                                origin,
                                (request.playing, request.rate),
                                (request.playing, rate),
                            );
                            request.rate = rate;
                            break;
                        }
                        Action::Step(n) => {
                            result = self.experiments.check_step(n);
                            manual = Some(if result.is_ok() { n } else { 0 });
                            break;
                        }
                        Action::Rain(active, p) => Edit::Rain(active, p),
                        Action::Scenario(action) => Edit::Scenario(action),
                        Action::Insert(cell) => Edit::Toggle(cell),
                        Action::Vehicles(action) => Edit::Vehicles(action),
                        Action::Time(clock) => Edit::ScenarioTime(clock),
                    }
                }
            };
            let mut accepted = !matches!(edit, Edit::CaptureScenario(..));
            let intervention = self
                .experiments
                .running()
                .then(|| edit.intervention(&self.scene))
                .flatten();
            edited |= match edit {
                Edit::MetricStreets(included) => {
                    self.scene.set_metric_streets(included);
                    false
                }
                Edit::CaptureScenario(name, id) => {
                    let result = self.scene.capture_scenario(&name, &id);
                    let _ = self
                        .requests
                        .scenario_results
                        .try_send(ScenarioResult::Captured(result, self.progress.generation));
                    false
                }
                Edit::LoadScenario(scenario) => {
                    let result = self.scene.load_scenario(&scenario).map(|()| *scenario);
                    let changed = result.is_ok();
                    accepted = changed;
                    let _ = self
                        .requests
                        .scenario_results
                        .try_send(ScenarioResult::Loaded(result));
                    scenario_edited |= changed;
                    changed
                }
                Edit::Rain(active, probability) => {
                    self.scene
                        .set_rain(active, probability)
                        .expect("validated rain probability");
                    false
                }
                Edit::Accidents(settings) => {
                    self.scene.set_accidents(settings);
                    false
                }
                Edit::Scenario(action) => {
                    let count = self
                        .scene
                        .disrupt(action)
                        .expect("validated scenario action");
                    if live.is_some() {
                        result = Action::check_count(action, count);
                    }
                    accepted = count > 0
                        || matches!(
                            action,
                            ca_core::disruptions::ScenarioAction::MassFlood
                                | ca_core::disruptions::ScenarioAction::RandomPotholes
                        );
                    scenario_edited |= count > 0
                        || matches!(
                            action,
                            ca_core::disruptions::ScenarioAction::MassFlood
                                | ca_core::disruptions::ScenarioAction::RandomPotholes
                        );
                    scenario_edited
                }
                Edit::Parking(building, config) => {
                    let result = self.scene.configure_parking(building, config.map(|c| *c));
                    accepted = result.is_ok();
                    // At most one UI parking request can be in flight.
                    let _ = self.requests.parking_results.try_send((building, result));
                    false
                }
                Edit::Reference(image) => {
                    self.scene.set_reference_image(image);
                    false
                }
                Edit::Background(background) => {
                    self.scene.set_map_background(background);
                    false
                }
                Edit::Building(edit) => {
                    self.scene.edit_buildings(edit);
                    buildings_edited = true;
                    false
                }
                Edit::Profiles(time) => {
                    self.scene.set_profiles(*time);
                    false
                }
                Edit::ScenarioTime(clock) => {
                    self.scene.reset_scenario_time(clock);
                    self.metric_delivery.reset();
                    self.progress.generation = 0;
                    self.ticks.reset(request.step_ticket, request.playing);
                    reset_time = true;
                    true
                }
                Edit::ReplaceConnection(index, connection) => {
                    self.scene
                        .replace_connection(index, connection)
                        .expect("validated ordered replacement");
                    false
                }
                Edit::DeleteConnection(index) => {
                    assert!(
                        self.scene.delete_connection(index),
                        "validated ordered deletion"
                    );
                    false
                }
                Edit::Connection(connection) => {
                    self.scene
                        .add_connection(connection)
                        .expect("validated ordered connection edit");
                    false
                }
                Edit::Toggle(cell) => {
                    accepted = self.scene.toggle_vehicle(cell, !request.playing);
                    accepted
                }
                Edit::Vehicles(action) => {
                    self.scene
                        .edit_vehicles(action, !request.playing)
                        .expect("UI probability is in 0..=1");
                    true
                }
                Edit::Vertex(edit) => {
                    accepted = self
                        .scene
                        .set_vertex_offset(edit.street, edit.vertex, edit.offset);
                    if accepted {
                        self.experiments.vertex_changed(&self.scene, edit.street);
                        self.display.upload_street(queue, &self.scene, edit.street);
                    }
                    false
                }
                Edit::Street(edit) => {
                    let deleted = match edit {
                        ca_core::streets::StreetEdit::Delete(index) => Some(index),
                        _ => None,
                    };
                    accepted = self.scene.edit_streets(edit);
                    if accepted {
                        self.experiments.reconcile(self.scene.document(), deleted);
                        self.display = TrafficDisplay::new(device, &self.scene, self.format);
                    }
                    true
                }
            };
            self.edit_revision += u64::from(accepted && live.is_none());
            if accepted
                && result.is_ok()
                && let Some((kind, details)) = intervention
            {
                self.experiments.intervene(origin, kind, details);
            }
        }
        if override_changed && self.progress.experiment && self.experiments.running() {
            self.experiments.intervene(
                Origin::Human,
                "generationOverride",
                serde_json::json!(request.generation_override),
            );
        }
        self.request = request;
        if let Ok(zones) = self.requests.buildings.try_recv() {
            self.display
                .set_buildings(device, queue, &zones, self.scene.shift());
        } else if buildings_edited {
            self.display.set_buildings(
                device,
                queue,
                &self.scene.building_zones(),
                self.scene.shift(),
            );
        }
        let published = (!request.playing || scenario_edited) && self.scene.publish_edits();
        self.display.set_view(queue, request.view);
        self.display.set_road_preview(self.road_preview.clone());
        let road_result = self.display.update_roads(
            device,
            queue,
            &self.scene,
            self.road_appearance,
            request.view,
            self.road_pixels,
        );
        if let Err(error) = road_result
            && self.road_error != Some(error)
        {
            tracing::warn!(%error, "road display update rejected");
        }
        self.road_error = road_result.err();
        // Complete Export freezes the last completed tick, not the next batch.
        // Standalone metric exports retain their existing post-tick boundary.
        let export_after_tick = match self.requests.metric_exports.try_recv() {
            Ok(export) if matches!(export.kind, ca_app::metric_exports::Kind::Complete) => {
                self.export_metrics(export, device, queue);
                None
            }
            Ok(export) => Some(export),
            Err(_) => None,
        };
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_tick);
        self.last_tick = now;
        let steps = if let Some(n) = manual {
            self.ticks.reset(request.step_ticket, false);
            n
        } else if reset_time {
            0
        } else {
            self.ticks
                .advance(elapsed, request.rate, request.playing, request.step_ticket)
        };
        {
            puffin::profile_scope!("traffic full ticks");
            for _ in 0..steps {
                self.scene.tick();
                // Count only after all CPU phases finish.
                self.progress.generation += 1;
                self.ticks.completed(1);
                if self.experiments.running() {
                    self.experiments.sample(self.scene.document());
                    if !self.experiments.running() {
                        request.playing = false;
                        self.request.playing = false;
                        break;
                    }
                }
            }
        }
        if steps > 0 || published || reset_time || scenario_edited || (edited && !request.playing) {
            self.display.upload(queue, &self.scene);
            self.progress.population = self.scene.population();
        }
        self.progress.fps = self.ticks.fps();
        if let Some(command) = live {
            if manual.is_none() && result.is_ok() {
                self.edit_revision += 1;
                let _ = self.requests.live_applied.try_send(());
            }
            command.finish(result);
        }
        self.progress.experiment = self.experiments.running();
        self.progress.activity = self.experiments.activity();
        self.prepare_watch(device, queue);
        self.progress.clock = self.scene.time().clock;
        self.progress.frames += 1;
        self.window_frames += 1;
        let frame_elapsed = now.duration_since(self.frame_window).as_secs_f64();
        if frame_elapsed >= 1.0 {
            self.progress.render_fps = self.window_frames as f64 / frame_elapsed;
            self.window_frames = 0;
            self.frame_window = now;
        }
        let _ = self.events.try_send(Event::Progress(self.progress));
        if let Ok(capture) = self.requests.observations.try_recv() {
            capture
                .with_playback(request.playing, request.rate)
                .with_viewport(
                    request.view,
                    self.scene.shift(),
                    self.road_pixels,
                    request.vehicle_style,
                    self.road_appearance,
                )
                .finish_with_frame(
                    self.scene.document(),
                    Simulation {
                        edit_revision: self.edit_revision,
                        tick: self.progress.generation,
                        generation_override: request.generation_override,
                        history: self.scene.metrics().history(),
                    },
                    || {
                        Some(ca_app::desktop_mcp::Frame {
                            snapshot: self.capture_snapshot(device, queue),
                            view: request.view,
                            pixels: self.road_pixels,
                        })
                    },
                );
        }
        if let Ok(sender) = self.requests.captures.try_recv() {
            // The worker owns all capture allocations and GPU waits. Clone only on
            // a user request; never change the simulation or the display uniform.
            let _ = sender.try_send(self.capture_snapshot(device, queue));
        }
        if let Some(export) = export_after_tick {
            self.export_metrics(export, device, queue);
        }
        self.metric_delivery
            .publish(self.scene.metrics(), &self.requests.metrics);
        // Transfer a reusable snapshot only on request. A slow UI skips a sample.
        if self.requests.heatmap_request.try_recv().is_ok()
            && self.requests.heatmaps.is_empty()
            && let Some(snapshot) = self.scene.heatmap_snapshot()
        {
            let _ = self.requests.heatmaps.try_send(snapshot);
        }
        // Bounded, non-blocking display telemetry; retry on the next frame.
        // Rotate the first item so even large maps cannot starve later buildings.
        let count = self.scene.parking_occupancies().count();
        if count > 0 {
            let first = self.progress.frames as usize % count;
            for update in self
                .scene
                .parking_occupancies()
                .skip(first)
                .chain(self.scene.parking_occupancies().take(first))
            {
                if self.requests.parking.try_send(update).is_err() {
                    break;
                }
            }
        }
    }
}

impl Resources {
    fn capture_snapshot(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> ca_app::capture::Snapshot {
        ca_app::capture::Snapshot {
            document: self.scene.document().clone(),
            shift: self.scene.shift(),
            renderer: self.map_renderer(device, queue),
        }
    }

    fn map_renderer(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> ca_app::capture::MapRenderer {
        ca_app::capture::MapRenderer {
            road_appearance: self.road_appearance,
            style: self.request.vehicle_style,
            device: device.clone(),
            queue: queue.clone(),
        }
    }

    fn export_metrics(
        &self,
        export: MetricExportRequest,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) {
        // Only explicit exports clone these buffers. All rendering stays on the worker.
        let _ = export.sender.try_send(ca_app::metric_exports::Snapshot {
            document: self.scene.document().clone(),
            history: self.scene.metrics().history().to_vec(),
            included: self
                .scene
                .metrics()
                .included()
                .iter()
                .filter(|&&v| v)
                .count(),
            map_renderer: matches!(export.kind, ca_app::metric_exports::Kind::Complete)
                .then(|| self.map_renderer(device, queue)),
        });
    }
}

pub struct WatchView {
    pub frame: Option<ca_app::desktop_mcp::WatchFrame>,
    pub camera: WorldView,
    pub pixels: [u32; 2],
}

struct WatchDisplay {
    scene: std::sync::Arc<TrafficScene>,
    display: TrafficDisplay,
}

impl Resources {
    fn prepare_watch(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let Ok(view) = self.requests.watch.try_recv() else {
            self.watch = None;
            return;
        };
        if let Some(frame) = view.frame {
            if self
                .watch
                .as_ref()
                .is_none_or(|w| !std::sync::Arc::ptr_eq(&w.scene, &frame.scene))
            {
                let scene = frame.scene.clone();
                let display = TrafficDisplay::new(device, &scene, self.format);
                self.watch = Some(WatchDisplay { scene, display });
            }
            self.watch
                .as_ref()
                .unwrap()
                .display
                .upload_cells(queue, &frame.cells);
        }
        if let Some(w) = &mut self.watch {
            let camera = view.camera;
            w.display.set_view(queue, camera);
            let _ = w.display.update_roads(
                device,
                queue,
                &w.scene,
                self.road_appearance,
                camera,
                view.pixels,
            );
        }
    }
}

impl CallbackTrait for PaintCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        resources
            .get_mut::<Resources>()
            .expect("traffic resources were installed at startup")
            .prepare(device, queue);
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &CallbackResources,
    ) {
        let resources = resources
            .get::<Resources>()
            .expect("traffic resources were installed at startup");
        if let Some(w) = &resources.watch {
            w.display
                .paint_styled(pass, None, resources.request.vehicle_style);
            return;
        }
        resources.display.paint_styled(
            pass,
            resources.request.excluded_street,
            resources.request.vehicle_style,
        );
    }
}

#[cfg(test)]
#[allow(dead_code)]
#[path = "../tests/support/mcp_client.rs"]
mod mcp_client;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_experiment_records_only_applied_changes_and_limits_steps() {
        use serde_json::json;
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let session =
            ca_app::map_session::MapSession::<()>::new(ca_core::map_json::MapDocument::demo());
        let scene = TrafficScene::from_document(session.document());
        let (active, p) = scene.document().model().rain();
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let display = TrafficDisplay::new(&device, &scene, format);
        let (commands, requests) = command_channel();
        let mut owner = Resources::new(scene, display, bounded(1).0, requests, format);
        let listener = ca_app::desktop_mcp::Listener::start(0);
        let mut client = mcp_client::Client::connect(&listener.url(), "Visible");
        client.tool("backend_capabilities");
        let grant = listener.clients().unwrap().pop().unwrap();
        grant.set_map_read(true);
        grant.set_execution(true);
        let mut call = |name: &str, arguments: serde_json::Value| {
            client.with_owner(
                &listener,
                |c| c.request("tools/call", json!({"name":name,"arguments":arguments})),
                |r| {
                    if r.is_experiment() {
                        commands.experiment(r.experiment(&session, false).unwrap());
                    } else if r.is_live() {
                        assert!(
                            commands.live(r.live(&session, owner.request.playing, false).unwrap())
                        );
                    } else {
                        assert!(
                            commands
                                .observations
                                .try_send(
                                    r.apply(|_| unreachable!()).unwrap().prepare(&session, 16)
                                )
                                .is_ok()
                        );
                    }
                    owner.prepare(&device, &queue);
                },
            )["structuredContent"]
                .clone()
        };
        let map = call("map_snapshot", json!({}));
        let start = call(
            "experiment_start",
            json!({"mapSession":map["mapSession"],"revision":map["revision"],"seed":1,"metricStreets":[0],"ticks":2,"initial":{"clock":[0,0,0,0],"fillProbability":1.0}}),
        );
        let id = json!({"jobId":start["jobId"]});
        assert!(commands.edit(Edit::Rain(active, p)));
        let control = |change: serde_json::Value| json!({"mapSession":map["mapSession"],"revision":map["revision"],"change":change});
        assert_eq!(
            call("simulation_control", control(json!({"type":"pause"})))["status"],
            "applied"
        );
        let step = |ticks: u32| json!({"mapSession":map["mapSession"],"ticks":ticks});
        assert_eq!(call("simulation_step", step(8))["code"], "invalid_input");
        assert_eq!(call("experiment_status", id.clone())["actualTicks"], 0);
        assert!(commands.edit(Edit::Vehicles(VehicleAction::Clear)));
        assert_eq!(call("simulation_step", step(1))["status"], "applied");
        assert_eq!(
            call(
                "simulation_control",
                control(json!({"type":"rain","active":!active,"probability":0.0}))
            )["status"],
            "applied"
        );
        assert_eq!(call("simulation_step", step(1))["status"], "applied");
        let result = call("experiment_result", id);
        assert_eq!(result["actualTicks"], 2);
        assert_eq!(result["interventions"].as_array().unwrap().len(), 3);
        assert_eq!(
            result["interventions"][0],
            json!({"origin":"agent","tick":0,"kind":"playing","details":false})
        );
        assert_eq!(
            result["interventions"][1],
            json!({"origin":"human","tick":0,"kind":"clearVehicles","details":null})
        );
        assert_eq!(
            result["interventions"][2],
            json!({"origin":"agent","tick":1,"kind":"rain","details":{"active":!active,"probability":0.0}})
        );
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir(&dir).unwrap();
        grant.set_export_directory(Some(
            ca_app::desktop_mcp::ExportDirectory::open(dir.clone()).unwrap(),
        ));
        let read = |result: serde_json::Value| -> serde_json::Value {
            serde_json::from_slice(&std::fs::read(result["path"].as_str().unwrap()).unwrap())
                .unwrap()
        };
        let modified = read(call(
            "experiment_bundle",
            json!({"jobId":start["jobId"],"fileName":"modified.json"}),
        ));
        assert_eq!(modified["complete"], false);
        assert_eq!(
            modified["records"][0]["interventions"][1]["origin"],
            "human"
        );
        let next = call(
            "experiment_continue",
            json!({"mapSession":map["mapSession"],"revision":map["revision"],"ticks":1,"metricStreets":[0]}),
        );
        assert_eq!(next["status"], "running", "{next}");
        call("experiment_cancel", json!({"jobId":next["jobId"]}));
        let continued = read(call(
            "experiment_bundle",
            json!({"jobId":next["jobId"],"fileName":"continued.json"}),
        ));
        assert_eq!(continued["complete"], false);
        assert_eq!(continued["records"][0]["startTick"], 2);
        assert!(
            continued["reconstructionLimits"][0]
                .as_str()
                .unwrap()
                .contains("continuation")
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn mcp_png_and_retained_snapshot_share_one_frame() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        use serde_json::json;
        let decode = |result: &serde_json::Value| {
            let block = result["content"]
                .as_array()
                .unwrap()
                .iter()
                .find(|b| b["type"] == "image")
                .unwrap();
            assert_eq!(block["mimeType"], "image/png");
            image::load_from_memory(&STANDARD.decode(block["data"].as_str().unwrap()).unwrap())
                .unwrap()
                .into_rgba8()
        };
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let document = ca_core::map_json::MapDocument::parse(
            r##"{"calles":[
        {"nombre":"Road","tipo":"conexion","tamano":10,"carriles":1,"x":0,"y":0}],
        "edificios":[{"x":10,"y":15,"width":10,"height":10,"color":"#0000ff"}]}"##,
        )
        .unwrap();
        let scene = TrafficScene::from_document(&document);
        let shift = scene.shift();
        let mut map =
            ca_app::map::MapInteraction::new(scene.extent().map(|n| n as f32), &[], vec![]);
        map.prepare_view([400., 160.]);
        let mut session = ca_app::map_session::MapSession::<()>::new(document);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let display = TrafficDisplay::new(&device, &scene, format);
        let (commands, requests) = command_channel();
        let mut resources = Resources::new(scene, display, bounded(2).0, requests, format);
        let listener = ca_app::desktop_mcp::Listener::start(0);
        let mut client = mcp_client::Client::connect(&listener.url(), "Images");
        client.tool("backend_capabilities");
        let grant = listener.clients().unwrap().remove(0);
        grant.set_map_read(true);
        grant.set_network_edit(true);
        let mut reference = ca_app::reference_images::Editor::default();
        let mut roads = ca_gpu::RoadAppearance::default();
        let mut heat = false;
        let png = ca_app::capture::encode_png(&ca_gpu::CapturedImage {
            pixels: [1, 1],
            rgba: vec![255, 0, 0, 255],
        })
        .unwrap();
        for change in [
            json!({"type":"camera","center":[5,2],"width":10}),
            json!({"type":"roads","surface":[30,120,60],"edges":[5,6,7],"dividers":[255,255,255],"resolution":"quality"}),
            json!({"type":"vehicles","heat":true}),
            json!({"type":"background","color":"#000000"}),
            json!({"type":"reference","x":30,"y":10,"width":10,"height":10,"dataUrl":format!("data:image/png;base64,{}",STANDARD.encode(&png))}),
        ] {
            let args = json!({"name":"map_presentation","arguments":{"mapSession":session.id().to_string(),"change":change}});
            let result = client.with_owner(
                &listener,
                |c| c.request("tools/call", args),
                |r| {
                    r.presentation(&mut session, |change| {
                        PresentationControls {
                            commands: &commands,
                            map: &mut map,
                            shift,
                            reference: &mut reference,
                            roads: &mut roads,
                            heat: &mut heat,
                        }
                        .apply(change)
                    });
                },
            );
            assert_eq!(
                result["structuredContent"]["status"], "accepted",
                "{result}"
            );
        }
        let view = map.camera().unwrap().view();
        assert_eq!(
            view,
            WorldView {
                origin: shift,
                span: [10., 4.]
            }
        );
        commands.roads(roads, [400, 160], None);
        assert!(commands.send(
            Paint {
                view,
                playing: false,
                vehicle_style: if heat {
                    ca_gpu::VehicleStyle::Heat
                } else {
                    ca_gpu::VehicleStyle::Classes
                },
                ..resources.request
            },
            None
        ));
        assert!(commands.edit(Edit::Toggle(CellRef {
            street: 0,
            lane: 0,
            index: 4
        })));
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir(&dir).unwrap();
        grant.set_execution(true);
        grant.set_export_directory(Some(
            ca_app::desktop_mcp::ExportDirectory::open(dir.clone()).unwrap(),
        ));
        for (mode, size, offset) in [("viewport", (400, 160), 0), ("wholeMap", (592, 352), 96)] {
            let name = format!("{mode}.png");
            let mut export = || {
                client.with_owner(
                    &listener,
                    |c| {
                        c.request(
                            "tools/call",
                            json!({"name":"map_export","arguments":{"view":mode,"fileName":name}}),
                        )
                    },
                    |r| {
                        let capture = r.apply(|_| unreachable!()).unwrap();
                        assert!(
                            commands
                                .observations
                                .try_send(capture.prepare(&session, 8))
                                .is_ok()
                        );
                        resources.prepare(&device, &queue);
                    },
                )["structuredContent"]
                    .clone()
            };
            let path = dir.canonicalize().unwrap().join(name.clone());
            let created = export();
            assert_eq!(created["path"], json!(path), "{created}");
            assert_eq!(export()["code"], "destination_exists");
            let saved = image::open(path).unwrap().into_rgba8();
            assert_eq!(saved.dimensions(), size);
            assert_eq!(
                saved.get_pixel(80 + offset, 120 + offset).0,
                [0, 0, 255, 255]
            );
            let result = client.with_owner(
                &listener,
                |c| {
                    c.request(
                        "tools/call",
                        json!({"name":"map_capture","arguments":{"view":mode}}),
                    )
                },
                |r| {
                    let capture = r.apply(|_| unreachable!()).unwrap();
                    assert!(
                        commands
                            .observations
                            .try_send(capture.prepare(&session, 8))
                            .is_ok()
                    );
                    resources.prepare(&device, &queue);
                },
            );
            let meta = &result["structuredContent"];
            assert_eq!(meta["tick"], 0, "{meta}");
            let image = decode(&result);
            assert_eq!(image.dimensions(), size);
            assert_eq!(
                image.get_pixel(280 + offset, 120 + offset).0,
                [255, 0, 0, 255]
            );
            assert_eq!(
                image.get_pixel(365 + offset, 120 + offset).0,
                [0, 0, 0, 255]
            );
            assert_eq!(
                image.get_pixel(220 + offset, 20 + offset).0,
                [30, 120, 60, 255]
            );
            assert_eq!(
                image.get_pixel(80 + offset, 120 + offset).0,
                [0, 0, 255, 255]
            );
            assert_eq!(
                image.get_pixel(180 + offset, 20 + offset).0,
                [102, 220, 40, 255]
            );
            assert_eq!(resources.request.view, view);
            if mode == "wholeMap" {
                assert!(commands.send(
                    Paint {
                        step_ticket: 1,
                        ..resources.request
                    },
                    None
                ));
                resources.prepare(&device, &queue);
                assert_eq!(resources.progress.generation, 1);
                let args = json!({"name":"map_snapshot","arguments":{"observationId":meta["observationId"]}});
                let saved = client.request("tools/call", args.clone());
                let data = &saved["structuredContent"];
                assert_eq!(data["viewport"]["span"], json!([10.0, 4.0]));
                assert_eq!(data["viewport"]["origin"], json!([0.0, 0.0]));
                for field in [
                    "observationId",
                    "mapSession",
                    "revision",
                    "editRevision",
                    "tick",
                ] {
                    assert_eq!(data[field], meta[field]);
                }
                assert_eq!(data["vehicles"][0]["cell"], 4);
                grant.set_map_read(false);
                assert_eq!(
                    client.request("tools/call", args)["structuredContent"]["code"],
                    "access_denied"
                );
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
        grant.set_map_read(true);
        let mut empty = ca_core::map_json::MapDocument::empty();
        empty.set_map_background(ca_core::map_background::MapBackground::Custom([0; 3]));
        assert!(commands.replace(TrafficScene::from_document(&empty)));
        session.replace(true, empty, &mut ());
        let blank = client.with_owner(
            &listener,
            |c| c.tool("map_capture"),
            |request| {
                let capture = request.apply(|_| unreachable!()).unwrap();
                assert!(
                    commands
                        .observations
                        .try_send(capture.prepare(&session, 8))
                        .is_ok()
                );
                resources.prepare(&device, &queue);
            },
        );
        assert_eq!(
            blank["structuredContent"]["view"], "wholeMap",
            "{}",
            blank["structuredContent"]
        );
        let image = decode(&blank);
        assert_eq!(image.get_pixel(0, 0).0, [0, 0, 0, 255]);
    }

    #[test]
    fn road_appearance_reaches_native_and_export_snapshots_without_advancing_traffic() {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let document = ca_core::map_json::MapDocument::parse(
            r#"{"calles":[
            {"nombre":"Road","tipo":"conexion","tamano":10,"carriles":2,"x":0,"y":0,"probabilidadSaltoDeCarril":0}]}"#,
        )
        .unwrap();
        let scene = TrafficScene::from_document(&document);
        let shift = scene.shift();
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let display = TrafficDisplay::new(&device, &scene, format);
        let (commands, requests) = command_channel();
        let (events, _) = bounded(2);
        let mut resources = Resources::new(scene, display, events, requests, format);
        let view = WorldView {
            origin: shift.map(|v| v - 1.),
            span: [12., 4.],
        };
        for playing in [false, true] {
            let appearance = ca_gpu::RoadAppearance {
                surface: [190, 30, 40],
                edges: [30, 190, 40],
                dividers: [30, 40, 190],
                resolution: ca_gpu::RoadResolution::Quality,
            };
            commands.roads(appearance, [1200, 400], None);
            assert!(commands.send(
                Paint {
                    playing,
                    view,
                    ..resources.request
                },
                None
            ));
            let (tx, rx) = bounded(1);
            assert!(commands.capture(tx));
            let (export_tx, export_rx) = bounded(1);
            assert!(commands.export_metrics(export_tx, ca_app::metric_exports::Kind::Complete));
            resources.prepare(&device, &queue);
            let snapshot = rx.try_recv().unwrap();
            assert_eq!(snapshot.renderer.road_appearance, appearance);
            assert_eq!(snapshot.document.to_json(), document.to_json());
            let export = export_rx.try_recv().unwrap();
            assert_eq!(export.map_renderer.unwrap().road_appearance, appearance);
            assert_eq!(resources.request.playing, playing);
            assert_eq!(resources.progress.generation, 0);
            let image = ca_app::capture::capture_viewport(snapshot, view, [1200, 400]).unwrap();
            assert_eq!(&image.rgba[(150 * 1200 + 550) * 4..][..3], &[190, 30, 40]);
            assert_eq!(&image.rgba[(100 * 1200 + 550) * 4..][..3], &[30, 190, 40]);
            assert_eq!(&image.rgba[(200 * 1200 + 550) * 4..][..3], &[30, 40, 190]);
        }
    }

    #[test]
    fn complete_export_snapshot_keeps_the_full_map_after_later_ticks() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        use ca_app::capture::{capture_whole_map, encode_png};
        use ca_app::metric_exports::Kind;

        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="magenta"/></svg>"#;
        let reference = STANDARD.encode(svg);
        let document = ca_core::map_json::MapDocument::parse(&format!(
            r##"{{
                "calles":[
                    {{"nombre":"Near","tipo":"conexion","tamano":10,"carriles":1,"x":0,"y":0}},
                    {{"nombre":"Far","tipo":"conexion","tamano":10,"carriles":1,"x":150,"y":0}}
                ],
                "imagenReferencia":{{
                    "dataUrl":"data:image/svg+xml;base64,{reference}",
                    "x":100,"y":0,"width":10,"height":10,"visible":true,"opacity":1
                }},
                "configuracionTiempo":{{"horaActual":0,"minutoActual":0,"segundoActual":0}}
            }}"##,
        ))
        .unwrap();
        let scene = TrafficScene::from_document(&document);
        let shift = scene.shift();
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let display = TrafficDisplay::new(&device, &scene, format);
        let (commands, requests) = command_channel();
        let (events, _) = bounded(2);
        let mut resources = Resources::new(scene, display, events, requests, format);
        let view = WorldView {
            origin: shift,
            span: [4., 2.],
        };
        assert!(commands.edit(Edit::Background(
            ca_core::map_background::MapBackground::Custom([57, 165, 124])
        )));
        assert!(commands.send(
            Paint {
                playing: false,
                step_ticket: 1,
                view,
                ..resources.request
            },
            None
        ));
        let (capture_tx, capture_rx) = bounded(1);
        assert!(commands.capture(capture_tx));
        resources.prepare(&device, &queue);
        let (tx, rx) = bounded(1);
        assert!(commands.export_metrics(tx, Kind::Complete));
        assert!(commands.send(
            Paint {
                playing: false,
                step_ticket: 2,
                ..resources.request
            },
            None
        ));
        resources.prepare(&device, &queue);
        let snapshot = rx.try_recv().unwrap();
        assert_eq!(snapshot.history.len(), 1);
        let image = snapshot.capture_map_png().unwrap();
        let pixels = image::load_from_memory(&image).unwrap().into_rgba8();
        assert!(
            pixels.pixels().any(|p| p.0 == [255, 0, 255, 255]),
            "the reference image outside the viewer must appear in the export"
        );
        assert!(
            pixels.width() > 1500,
            "the far street must fit in the export"
        );
        assert_eq!(pixels.get_pixel(0, 0).0, [26, 74, 56, 255]);
        let standalone = capture_whole_map(capture_rx.try_recv().unwrap()).unwrap();
        assert_eq!(encode_png(&standalone).unwrap(), image);
        let json = snapshot.document.to_json();
        assert!(commands.send(
            Paint {
                playing: false,
                step_ticket: 3,
                view: WorldView {
                    origin: [0.; 2],
                    span: [100.; 2]
                },
                ..resources.request
            },
            None
        ));
        resources.prepare(&device, &queue);
        assert_eq!(resources.scene.metrics().history().len(), 3);
        assert_eq!(snapshot.history.len(), 1);
        assert_eq!(snapshot.document.to_json(), json);
        assert_eq!(snapshot.capture_map_png().unwrap(), image);
    }

    #[test]
    fn capture_snapshot_keeps_frames_and_edits_running_with_a_slow_worker() {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let mut document = ca_core::map_json::MapDocument::demo();
        document.model_mut().clear_vehicles();
        let scene = TrafficScene::from_document(&document);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let display = TrafficDisplay::new(&device, &scene, format);
        let (commands, requests) = command_channel();
        let (events, _) = bounded(2);
        let mut resources = Resources::new(scene, display, events, requests, format);
        let view = WorldView {
            origin: [3., 4.],
            span: [20., 10.],
        };
        let paint = Paint {
            view,
            playing: false,
            ..resources.request
        };
        assert!(commands.send(paint, None));
        let cell = CellRef {
            street: 0,
            lane: 0,
            index: 2,
        };
        assert!(commands.edit(Edit::Toggle(cell)));
        let (tx, rx) = bounded(1);
        assert!(commands.capture(tx.clone()));
        resources.prepare(&device, &queue);
        // Leave the first snapshot unread: a second send must not wait for space.
        assert!(commands.capture(tx));
        assert!(commands.edit(Edit::Toggle(CellRef { index: 3, ..cell })));
        resources.prepare(&device, &queue);
        assert_eq!(resources.progress.frames, 2);
        assert_eq!(resources.progress.generation, 0);
        assert_eq!(resources.progress.population, 2);
        assert_eq!(resources.request.view, view);
        let snapshot = rx.try_recv().unwrap();
        assert_eq!(
            TrafficScene::from_document(&snapshot.document).population(),
            1
        );
        // A closed worker also cannot block the next frame.
        let (tx, rx) = bounded(1);
        drop(rx);
        assert!(commands.capture(tx));
        resources.prepare(&device, &queue);
        assert_eq!(resources.progress.frames, 3);
        assert_eq!(resources.progress.population, 2);
    }

    #[test]
    fn parking_counter_uses_render_owned_occupancy_and_scenario_reset() {
        use ca_core::{
            buildings::Building,
            map_json::MapDocument,
            parking::{ParkingConfig, ParkingPair},
            virtual_time::Clock,
        };
        let mut document = MapDocument::demo();
        document.model_mut().clear_vehicles();
        let building = document
            .add_building(Building::rectangle([0.; 2], [10.; 2]))
            .unwrap();
        let entrance = CellRef {
            street: 0,
            lane: 0,
            index: 1,
        };
        let mut parking = ParkingConfig::new(
            2,
            vec![ParkingPair {
                entrance,
                exit: CellRef {
                    index: 5,
                    ..entrance
                },
            }],
        );
        parking.entry_probabilities = [1.; 24];
        parking.exit_probabilities = [0.; 24];
        document.configure_parking(building, Some(parking)).unwrap();
        document.model_mut().toggle_vehicle(entrance);
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let scene = TrafficScene::from_document(&document);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let display = TrafficDisplay::new(&device, &scene, format);
        let (commands, requests) = command_channel();
        let (events, _) = bounded(2);
        let mut resources = Resources::new(scene, display, events, requests, format);
        assert!(commands.send(
            Paint {
                playing: false,
                rate: 10.,
                step_ticket: 1,
                generation_override: Some(0.),
                excluded_street: None,
                vehicle_style: Default::default(),
                view: WorldView {
                    origin: [0.; 2],
                    span: [20.; 2]
                },
            },
            None
        ));
        resources.prepare(&device, &queue);
        assert_eq!(
            commands.parking_updates().collect::<Vec<_>>(),
            vec![(building, 1)]
        );
        assert!(commands.edit(Edit::Toggle(entrance)));
        assert!(commands.send(
            Paint {
                playing: false,
                rate: 10.,
                step_ticket: 2,
                generation_override: Some(0.),
                excluded_street: None,
                vehicle_style: Default::default(),
                view: WorldView {
                    origin: [0.; 2],
                    span: [20.; 2]
                },
            },
            None
        ));
        resources.prepare(&device, &queue);
        assert_eq!(
            commands.parking_updates().collect::<Vec<_>>(),
            vec![(building, 2)]
        );
        let mut changed = document.model().parking(building).unwrap().config.clone();
        changed.capacity = 6;
        assert!(commands.edit(Edit::Parking(building, Some(Box::new(changed)))));
        resources.prepare(&device, &queue);
        assert_eq!(
            commands.parking_results().collect::<Vec<_>>(),
            vec![(building, Ok(()))]
        );
        assert_eq!(
            resources.scene.parking_occupancies().collect::<Vec<_>>(),
            vec![(building, 2)]
        );
        // The editor still sees zero parked cars. Only the simulation can reject this edit.
        let listener = ca_app::desktop_mcp::Listener::start(0);
        let mut client = mcp_client::Client::connect(&listener.url(), "Parking");
        client.tool("backend_capabilities");
        listener.clients().unwrap()[0].set_network_edit(true);
        let session = ca_app::map_session::MapSession::<()>::new(document);
        let result =
            client.with_owner(
                &listener,
                |client| {
                    client.request("tools/call", serde_json::json!({
                "name":"network_edit","arguments":{
                    "mapSession":session.id().to_string(),"revision":session.revision(),
                    "change":{"type":"configureParking","index":building,"config":{
                        "capacity":1,"pairs":[{
                            "entrance":{"street":0,"lane":0,"cell":1},
                            "exit":{"street":0,"lane":0,"cell":5}
                        }],"entryProbabilities":vec![1.;24],"exitProbabilities":vec![0.;24]
                    }}
                }
            }))
                },
                |request| {
                    let (_, reply) = request
                        .parking(&session, |(i, c)| {
                            commands.edit(Edit::Parking(*i, c.clone().map(Box::new)))
                        })
                        .expect("valid against editor state");
                    resources.prepare(&device, &queue);
                    let (target, result) = commands.parking_results().next().unwrap();
                    assert_eq!(target, building);
                    reply.finish(result);
                },
            );
        assert_eq!(result["structuredContent"]["code"], "invalid_input");
        assert_eq!(
            result["structuredContent"]["message"],
            "parking.validation.capacityBelowOccupancy"
        );
        assert_eq!(
            resources
                .scene
                .document()
                .model()
                .parking(building)
                .unwrap()
                .config
                .capacity,
            6
        );
        commands.parking_updates().for_each(drop);
        assert!(commands.edit(Edit::ScenarioTime(Clock::default())));
        resources.prepare(&device, &queue);
        assert_eq!(
            commands.parking_updates().collect::<Vec<_>>(),
            vec![(building, 0)]
        );
        assert!(
            commands.edit(Edit::Building(ca_core::buildings::BuildingEdit::Delete(
                building
            )))
        );
        resources.prepare(&device, &queue);
        assert!(commands.parking_updates().next().is_none());
    }

    #[test]
    fn scenario_time_command_preserves_map_blockers_and_pause_without_a_tick() {
        use ca_core::{map_json::MapDocument, virtual_time::Clock};
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let document = MapDocument::demo();
        let scene = TrafficScene::from_document(&document);
        let geometry = scene.geometry();
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let display = TrafficDisplay::new(&device, &scene, format);
        let (commands, requests) = command_channel();
        let (events, results) = bounded(2);
        let mut resources = Resources::new(scene, display, events, requests, format);
        let state = Paint {
            playing: false,
            rate: 10.0,
            step_ticket: 1,
            generation_override: Some(1.0),
            excluded_street: None,
            vehicle_style: Default::default(),
            view: WorldView {
                origin: [0.0; 2],
                span: [20.0; 2],
            },
        };
        assert!(commands.send(state, None));
        resources.prepare(&device, &queue);
        let Event::Progress(first) = results.try_recv().unwrap();
        assert_eq!(first.generation, 1);
        assert_eq!(first.clock.parts(), [1, 7, 0, 2]);
        let points: Vec<_> = commands.metric_updates().collect();
        assert!(
            matches!(points.as_slice(), [ca_app::metrics::Packet::Point(point)] if point.elapsed_seconds == 2)
        );
        let clock = Clock::new(6, 23, 59, 58).unwrap();
        assert!(commands.edit(Edit::ScenarioTime(clock)));
        resources.prepare(&device, &queue);
        let Event::Progress(reset) = results.try_recv().unwrap();
        assert_eq!(reset.generation, 0);
        assert_eq!(reset.population, 0);
        assert_eq!(reset.clock, clock);
        assert!(matches!(
            commands.metric_updates().collect::<Vec<_>>().as_slice(),
            [ca_app::metrics::Packet::Reset]
        ));
        assert_eq!(resources.scene.geometry(), geometry);
        for street in 0..3 {
            assert_eq!(
                resources.scene.cells()[street * 64 + 18],
                7,
                "blocker stays"
            );
        }
        resources.prepare(&device, &queue);
        let Event::Progress(still_paused) = results.try_recv().unwrap();
        assert_eq!(
            still_paused.generation, 0,
            "an old manual ticket must not replay"
        );
        assert_eq!(still_paused.clock, clock);
        assert_eq!(
            commands.metric_updates().count(),
            0,
            "painting while paused must not measure traffic"
        );
        assert!(commands.edit(Edit::MetricStreets(vec![false; 3])));
        assert!(commands.send(
            Paint {
                step_ticket: 2,
                ..state
            },
            None
        ));
        resources.prepare(&device, &queue);
        let Event::Progress(next) = results.try_recv().unwrap();
        assert_eq!(next.generation, 1);
        assert_eq!(next.clock.parts(), [0, 0, 0, 0]);
        assert!(
            matches!(commands.metric_updates().collect::<Vec<_>>().as_slice(), [ca_app::metrics::Packet::Point(point)]
            if point.elapsed_seconds == 2 && point.population == 0 && point.net_change == 0.)
        );
    }

    #[test]
    fn replacing_a_session_discards_old_edits_and_resets_the_render_owned_simulation() {
        use ca_core::map_json::MapDocument;
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let scene = TrafficScene::demo();
        let display = TrafficDisplay::new(&device, &scene, format);
        let (commands, requests) = command_channel();
        let (events, results) = bounded(2);
        let mut resources = CallbackResources::default();
        resources.insert(Resources::new(scene, display, events, requests, format));
        let state = Paint {
            playing: false,
            rate: 10.0,
            step_ticket: 0,
            generation_override: None,
            excluded_street: None,
            vehicle_style: Default::default(),
            view: WorldView {
                origin: [0.0; 2],
                span: [36.0, 14.0],
            },
        };
        let screen = ScreenDescriptor {
            size_in_pixels: [360, 140],
            pixels_per_point: 1.0,
        };
        let mut prepare = |commands: &Commands, state| {
            assert!(commands.send(state, None));
            let mut encoder = device.create_command_encoder(&Default::default());
            PaintCallback.prepare(&device, &queue, &screen, &mut encoder, &mut resources);
            match results.try_recv().unwrap() {
                Event::Progress(progress) => progress,
            }
        };
        assert_eq!(prepare(&commands, state).population, 18);
        assert!(commands.edit(Edit::Vehicles(VehicleAction::Fill(1.0))));
        assert!(commands.replace(TrafficScene::from_document(&MapDocument::empty())));
        let empty = prepare(&commands, state);
        assert_eq!(empty.population, 0);
        assert_eq!(empty.generation, 0);
        let document =
            MapDocument::parse(include_str!("../../ca-core/tests/fixtures/map-v1.json")).unwrap();
        assert!(commands.replace(TrafficScene::from_document(&document)));
        assert!(commands.edit(Edit::Toggle(CellRef {
            street: 0,
            lane: 0,
            index: 1
        })));
        let loaded = prepare(&commands, state);
        assert_eq!(
            loaded.population, 1,
            "only the edit accepted after replacement must survive"
        );
        assert_eq!(loaded.generation, 0);
        let listener = ca_app::desktop_mcp::Listener::start(0);
        let mut client = mcp_client::Client::connect(&listener.url(), "Render");
        client.tool("backend_capabilities");
        listener.clients().unwrap()[0].set_map_read(true);
        let mut session = ca_app::map_session::MapSession::<()>::new(document);
        let observe = |prepare: &mut dyn FnMut(&Commands, Paint) -> Progress,
                       client: &mut mcp_client::Client,
                       session: &ca_app::map_session::MapSession<()>,
                       paint| {
            client.with_owner(
                &listener,
                |c| c.tool("map_snapshot"),
                |r| {
                    if let Some(capture) = r.apply(|_| unreachable!()) {
                        assert!(
                            commands
                                .observations
                                .try_send(capture.prepare(session, 8))
                                .is_ok()
                        );
                        prepare(&commands, paint);
                    }
                },
            )["structuredContent"]
                .clone()
        };
        let first = observe(&mut prepare, &mut client, &session, state);
        assert_eq!(first["vehicles"][0]["cell"], 1);
        listener.clients().unwrap()[0].set_network_edit(true);
        let result=client.with_owner(&listener,|c|c.request("tools/call",serde_json::json!({
            "name":"network_edit","arguments":{"mapSession":first["mapSession"],"revision":first["revision"],
                "change":{"type":"addConnection","link":{"type":"linear","mapping":{
                    "sourceStreet":0,"sourceLane":0,"sourceCell":1,
                    "destinationStreet":1,"destinationLane":1,"destinationCell":5
                }}}
            }
        })),|request|{
            request.network(&mut session,|edit|commands.network_edit(edit));
        });
        assert_eq!(result["structuredContent"]["status"], "accepted");
        let linked = observe(&mut prepare, &mut client, &session, state);
        assert_ne!(linked["editRevision"], first["editRevision"]);
        let step = Paint {
            step_ticket: 1,
            ..state
        };
        let ticked = observe(&mut prepare, &mut client, &session, step);
        assert_eq!(ticked["tick"], 1);
        assert_eq!(ticked["editRevision"], linked["editRevision"]);
        assert!(
            ticked["vehicles"]
                .as_array()
                .unwrap()
                .iter()
                .any(|car| car["street"] == 1 && car["lane"] == 1 && car["cell"] == 4)
        );
        let changed = observe(
            &mut prepare,
            &mut client,
            &session,
            Paint {
                generation_override: Some(0.8),
                ..step
            },
        );
        assert_eq!(changed["tick"], 1);
        assert_ne!(changed["editRevision"], ticked["editRevision"]);
        assert_eq!(changed["generationOverride"], 0.8);
        let grant = listener.clients().unwrap()[0].clone();
        let arguments = serde_json::json!({"mapSession":changed["mapSession"],"revision":changed["revision"],"ticks":3});
        let call = |c: &mut mcp_client::Client| {
            c.request(
                "tools/call",
                serde_json::json!({"name":"simulation_step","arguments":arguments}),
            )
        };
        assert_eq!(
            call(&mut client)["structuredContent"]["code"],
            "access_denied"
        );
        grant.set_execution(true);
        let stepped = client.with_owner(&listener, call, |request| {
            let command = request.live(&session, false, false).unwrap();
            assert!(commands.live(command));
            prepare(&commands, step);
        });
        assert_eq!(stepped["structuredContent"]["status"], "applied");
        let after = observe(&mut prepare, &mut client, &session, step);
        assert_eq!(after["tick"], 4);
        assert_eq!(after["playing"], false);
        assert_eq!(after["rate"], 10.0);
        // A local pan changes the observation but keeps cell targets valid.
        session.presentation_changed();
        let stale = client.with_owner(&listener, call, |request| {
            request.live(&session, false, false);
        });
        assert_eq!(stale["structuredContent"]["code"], "state_changed");
        let target = serde_json::json!({
            "name":"simulation_control","arguments":{
                "mapSession":changed["mapSession"],"targetRevision":changed["targetRevision"],
                "change":{"type":"disrupt","street":1,"lane":0,"cell":2,"kind":"cone"}
            }
        });
        let targeted = client.with_owner(
            &listener,
            |c| c.request("tools/call", target),
            |request| {
                let command = request.live(&session, false, false).unwrap();
                assert!(commands.live(command));
                prepare(&commands, step);
            },
        );
        assert_eq!(targeted["structuredContent"]["status"], "applied");
        let observed = observe(&mut prepare, &mut client, &session, step);
        assert_eq!(observed["tick"], 4);
        assert_eq!(
            observed["disruptions"],
            serde_json::json!([{"street":1,"lane":0,"cell":2,"kind":"cone"}])
        );
        client.disconnect();
    }

    #[test]
    fn view_updates_coalesce_but_clicks_remain_ordered_and_queue_full_is_reported() {
        let (commands, requests) = command_channel();
        let state = Paint {
            playing: false,
            rate: 10.0,
            step_ticket: 0,
            generation_override: None,
            excluded_street: None,
            vehicle_style: Default::default(),
            view: WorldView {
                origin: [0.0; 2],
                span: [36.0, 14.0],
            },
        };
        for index in 0..32 {
            assert!(commands.send(
                Paint {
                    step_ticket: index as u64,
                    ..state
                },
                Some(CellRef {
                    street: 0,
                    lane: 1,
                    index
                })
            ));
        }
        assert_eq!(requests.state.try_recv().unwrap().step_ticket, 31);
        assert!(!commands.send(
            state,
            Some(CellRef {
                street: 0,
                lane: 1,
                index: 99
            })
        ));
        for index in 0..32 {
            let QueuedEdit::Local(edit) = requests.edits.try_recv().unwrap() else {
                panic!()
            };
            assert_eq!(
                edit,
                Edit::Toggle(CellRef {
                    street: 0,
                    lane: 1,
                    index
                })
            );
        }
        assert!(requests.edits.try_recv().is_err());
    }

    #[test]
    fn saved_connection_uses_ordered_edits_and_transfers_on_the_next_tick() {
        use ca_app::connection_draft::ConnectionDraft;
        use ca_core::map_json::MapDocument;
        let document = MapDocument::parse(
            r#"{"calles":[
            {"nombre":"A","tipo":"conexion","tamano":4,"x":25,"y":25},
            {"nombre":"B","tipo":"conexion","tamano":4,"x":75,"y":75}
        ]}"#,
        )
        .unwrap();
        let mut draft = ConnectionDraft::default();
        draft.start();
        draft.pick(0, &document);
        draft.pick(1, &document);
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let scene = TrafficScene::from_document(&document);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let display = TrafficDisplay::new(&device, &scene, format);
        let (commands, requests) = command_channel();
        let (events, results) = bounded(2);
        let mut resources = Resources::new(scene, display, events, requests, format);
        let state = Paint {
            playing: false,
            rate: 10.0,
            step_ticket: 0,
            generation_override: None,
            excluded_street: None,
            vehicle_style: Default::default(),
            view: WorldView {
                origin: [0.0; 2],
                span: [25.0; 2],
            },
        };
        assert!(commands.send(state, None));
        assert!(commands.edit(Edit::Toggle(CellRef {
            street: 0,
            lane: 0,
            index: 3
        })));
        assert!(commands.edit(Edit::Connection(draft.candidate(&document).unwrap())));
        resources.prepare(&device, &queue);
        let Event::Progress(paused) = results.try_recv().unwrap();
        assert_eq!(paused.generation, 0);
        assert_eq!(
            resources
                .scene
                .cells()
                .iter()
                .map(|v| v & 255)
                .collect::<Vec<_>>(),
            [0, 0, 0, 1, 0, 0, 0, 0]
        );
        assert_eq!(resources.scene.connection_arrows().len(), 1);
        assert!(commands.send(
            Paint {
                step_ticket: 1,
                ..state
            },
            None
        ));
        resources.prepare(&device, &queue);
        let Event::Progress(ticked) = results.try_recv().unwrap();
        assert_eq!(ticked.generation, 1);
        assert_eq!(ticked.population, 1);
        assert_eq!(
            resources
                .scene
                .cells()
                .iter()
                .map(|v| v & 255)
                .collect::<Vec<_>>(),
            [0, 0, 0, 0, 0, 1, 0, 0]
        );
        // Replacement/deletion use the same ordered queue, without resetting traffic.
        let replacement = ca_core::connections::Connection::Lineal(ca_core::connections::Mapping {
            source_street: 0,
            source_lane: 0,
            source_cell: 3,
            destination_street: 1,
            destination_lane: 0,
            destination_cell: 2,
        });
        assert!(commands.edit(Edit::ReplaceConnection(0, replacement)));
        resources.prepare(&device, &queue);
        let Event::Progress(replaced) = results.try_recv().unwrap();
        assert_eq!(replaced.generation, 1);
        assert_eq!(
            resources
                .scene
                .cells()
                .iter()
                .map(|v| v & 255)
                .collect::<Vec<_>>(),
            [0, 0, 0, 0, 0, 1, 0, 0]
        );
        assert!(commands.edit(Edit::DeleteConnection(0)));
        resources.prepare(&device, &queue);
        let Event::Progress(deleted) = results.try_recv().unwrap();
        assert_eq!(deleted.generation, 1);
        assert_eq!(deleted.population, 1);
        assert_eq!(
            resources
                .scene
                .cells()
                .iter()
                .map(|v| v & 255)
                .collect::<Vec<_>>(),
            [0, 0, 0, 0, 0, 1, 0, 0]
        );
        assert!(resources.scene.connection_arrows().is_empty());
    }

    #[test]
    fn independent_probabilities_keep_their_chances_and_transfer_to_at_most_one_target() {
        use ca_app::connection_draft::{ConnectionDraft, DraftKind};
        use ca_core::map_json::MapDocument;
        let document = MapDocument::parse(
            r#"{"calles":[
            {"nombre":"A","tipo":"conexion","tamano":4,"x":25,"y":25},
            {"nombre":"B","tipo":"conexion","tamano":4,"x":75,"y":75}
        ]}"#,
        )
        .unwrap();
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        // Seed 42 starts with a roll of about 0.741565. A 25% trial fails;
        // an 80% first trial succeeds, even when a later row also has 80%.
        let cases: &[(&[&str], bool, [u32; 8])] = &[
            (&["25"], false, [0, 0, 1, 0, 0, 0, 0, 0]),
            (&["80", "80"], false, [0, 0, 0, 0, 0, 1, 0, 0]),
            (&["0", "0"], false, [0, 0, 1, 0, 0, 0, 0, 0]),
            (&["0", "100"], false, [0, 0, 0, 0, 0, 0, 0, 1]),
            (&["100", "100"], false, [0, 0, 0, 0, 0, 1, 0, 0]),
            (&["100", "100"], true, [0, 1, 0, 0, 0, 1, 0, 0]),
        ];
        for &(percentages, occupied, expected) in cases {
            let mut draft = ConnectionDraft::default();
            draft.start();
            draft.pick(0, &document);
            draft.pick(1, &document);
            draft.set_kind(DraftKind::Probabilistica, &document);
            draft.rows_mut()[0].mapping.source_cell = 1;
            draft.rows_mut()[0].probability = percentages[0].into();
            if percentages.len() == 2 {
                draft.add_destination(&document);
                draft.rows_mut()[1].mapping.destination_cell = 2;
                draft.rows_mut()[1].probability = percentages[1].into();
            }
            let scene = TrafficScene::from_document(&document);
            let format = wgpu::TextureFormat::Rgba8Unorm;
            let display = TrafficDisplay::new(&device, &scene, format);
            let (commands, requests) = command_channel();
            let (events, results) = bounded(2);
            let mut resources = Resources::new(scene, display, events, requests, format);
            assert!(commands.edit(Edit::Toggle(CellRef {
                street: 0,
                lane: 0,
                index: 1
            })));
            if occupied {
                assert!(commands.edit(Edit::Toggle(CellRef {
                    street: 1,
                    lane: 0,
                    index: 0
                })));
            }
            assert!(commands.edit(Edit::Connection(draft.candidate(&document).unwrap())));
            assert!(commands.send(
                Paint {
                    playing: false,
                    rate: 10.0,
                    step_ticket: 1,
                    generation_override: None,
                    excluded_street: None,
                    vehicle_style: Default::default(),
                    view: WorldView {
                        origin: [0.0; 2],
                        span: [25.0; 2]
                    },
                },
                None
            ));
            resources.prepare(&device, &queue);
            let Event::Progress(progress) = results.try_recv().unwrap();
            assert_eq!(progress.generation, 1);
            assert_eq!(progress.population, if occupied { 2 } else { 1 });
            assert_eq!(
                resources
                    .scene
                    .cells()
                    .iter()
                    .map(|v| v & 255)
                    .collect::<Vec<_>>(),
                expected,
                "{percentages:?}, occupied={occupied}"
            );
        }
    }

    #[test]
    fn transport_actions_share_fifo_order_with_cell_edits() {
        use ca_core::traffic::VehicleAction;
        let (commands, requests) = command_channel();
        let actions = [
            Edit::Vehicles(VehicleAction::Fill(0.5)),
            Edit::Vehicles(VehicleAction::Clear),
            Edit::Toggle(CellRef {
                street: 0,
                lane: 0,
                index: 2,
            }),
        ];
        for action in actions.clone() {
            assert!(commands.edit(action));
        }
        for action in actions {
            let QueuedEdit::Local(edit) = requests.edits.try_recv().unwrap() else {
                panic!()
            };
            assert_eq!(edit, action);
        }
        assert!(requests.edits.try_recv().is_err());
    }

    #[test]
    fn topology_edits_preserve_tick_count_and_apply_cell_edits_in_physical_order() {
        use ca_core::{
            map_json::MapDocument,
            streets::{StreetDraft, StreetEdit},
        };
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let scene = TrafficScene::from_document(&MapDocument::empty());
        let display = TrafficDisplay::new(&device, &scene, format);
        let (commands, requests) = command_channel();
        let (events, results) = bounded(2);
        let mut resources = Resources::new(scene, display, events, requests, format);
        let state = Paint {
            playing: false,
            rate: 10.0,
            step_ticket: 1,
            generation_override: None,
            excluded_street: None,
            vehicle_style: Default::default(),
            view: WorldView {
                origin: [0.0; 2],
                span: [36.0, 14.0],
            },
        };
        assert!(commands.send(state, None));
        resources.prepare(&device, &queue);
        let Event::Progress(first) = results.try_recv().unwrap();
        assert_eq!(first.generation, 1);
        let draft = StreetDraft::between([0.0, 0.0], [5.0, 0.0]).unwrap();
        assert!(commands.edit(Edit::Street(StreetEdit::Draw(draft))));
        assert!(commands.edit(Edit::Street(StreetEdit::Draw(draft))));
        assert!(commands.edit(Edit::Toggle(CellRef {
            street: 1,
            lane: 0,
            index: 1
        })));
        assert!(commands.edit(Edit::Street(StreetEdit::Delete(0))));
        resources.prepare(&device, &queue);
        let Event::Progress(edited) = results.try_recv().unwrap();
        assert_eq!(
            edited.generation, 1,
            "topology must not restart simulation time"
        );
        assert_eq!(edited.population, 1);
        assert_eq!(
            resources
                .scene
                .cells()
                .iter()
                .map(|v| v & 255)
                .collect::<Vec<_>>(),
            [0, 1, 0, 0, 0]
        );
        assert!(commands.send(
            Paint {
                step_ticket: 2,
                ..state
            },
            None
        ));
        resources.prepare(&device, &queue);
        let Event::Progress(resumed) = results.try_recv().unwrap();
        assert_eq!(resumed.generation, 2);
        assert_eq!(resumed.population, 1);
        assert_eq!(
            resources
                .scene
                .cells()
                .iter()
                .map(|v| v & 255)
                .collect::<Vec<_>>(),
            [0, 0, 1, 0, 0]
        );
    }

    #[test]
    fn zones_stay_below_traffic_and_paused_creation_preview_in_real_egui_gpu_callback() {
        use ca_app::map::MapInteraction;
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let adapter = match pollster::block_on(instance.request_adapter(&Default::default())) {
            Ok(adapter) => adapter,
            Err(error) => {
                eprintln!("SKIP placement GPU test: no adapter: {error}");
                return;
            }
        };
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        for pixels_per_point in [1.0, 1.5, 2.0] {
            let zones = ca_core::map_json::MapDocument::parse(r##"{"calles":[],"backgroundAreas":[
                {"x":10,"y":10,"width":160,"height":50,"color":"#00ff00","alpha":1,"label":"Zone","showLabel":false},
                {"vertices":[{"x":50,"y":40},{"x":80,"y":40},{"x":80,"y":45},{"x":55,"y":45},{"x":55,"y":60},{"x":50,"y":60}],
                 "color":"#0000ff","alpha":1,"showLabel":false}
            ]}"##).unwrap();
            let mut data: serde_json::Value =
                serde_json::from_str(&ca_core::map_json::MapDocument::demo().to_json()).unwrap();
            data["backgroundAreas"] = serde_json::from_str::<serde_json::Value>(&zones.to_json())
                .unwrap()["backgroundAreas"]
                .clone();
            let document = ca_core::map_json::MapDocument::parse(&data.to_string()).unwrap();
            let scene = TrafficScene::from_document(&document);
            let background = ca_app::background::Background::new(zones.zones(), [0.0; 2]);
            let mut map = MapInteraction::new(
                scene.extent().map(|v| v as f32),
                &scene.geometry(),
                scene.street_names(),
            );
            let display = TrafficDisplay::new(&device, &scene, wgpu::TextureFormat::Rgba8Unorm);
            let (commands, requests) = command_channel();
            let (events, _) = bounded(2);
            let mut renderer = egui_wgpu::Renderer::new(
                &device,
                wgpu::TextureFormat::Rgba8Unorm,
                egui_wgpu::RendererOptions::PREDICTABLE,
            );
            renderer.callback_resources.insert(Resources::new(
                scene,
                display,
                events,
                requests,
                wgpu::TextureFormat::Rgba8Unorm,
            ));
            let ctx = egui::Context::default();
            let pos = egui::pos2(490.0, 320.0);
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let mut output = None;
            for events in [
                vec![],
                vec![egui::Event::PointerMoved(pos), button(true)],
                vec![button(false)],
            ] {
                let mut input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                };
                input
                    .viewports
                    .get_mut(&egui::ViewportId::ROOT)
                    .unwrap()
                    .native_pixels_per_point = Some(pixels_per_point);
                let frame = ctx.run(input, |ctx| {
                    egui::TopBottomPanel::top("toolbar")
                        .exact_height(60.0)
                        .frame(egui::Frame::NONE)
                        .show(ctx, |_| {});
                    egui::SidePanel::left("sidebar")
                        .exact_width(280.0)
                        .frame(egui::Frame::NONE)
                        .show(ctx, |_| {});
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            let frame = map.show(ui, false);
                            assert!(commands.send(
                                Paint {
                                    playing: false,
                                    rate: 10.0,
                                    step_ticket: 0,
                                    view: frame.view,
                                    generation_override: None,
                                    excluded_street: None,
                                    vehicle_style: Default::default(),
                                },
                                frame.clicked
                            ));
                            ui.painter()
                                .rect_filled(frame.rect, 0.0, egui::Color32::BLACK);
                            ui.painter().add(egui_wgpu::Callback::new_paint_callback(
                                frame.rect,
                                BackgroundCallback::All,
                            ));
                            background.paint(ui.painter(), frame.view, frame.rect);
                            ui.painter().add(egui_wgpu::Callback::new_paint_callback(
                                frame.rect,
                                PaintCallback,
                            ));
                            frame.paint_preview(ui.painter());
                        });
                });
                for (id, delta) in &frame.textures_delta.set {
                    renderer.update_texture(&device, &queue, *id, delta);
                }
                output = Some(frame);
            }
            let output = output.unwrap();
            let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
            let screen = ScreenDescriptor {
                size_in_pixels: [
                    (1000.0 * pixels_per_point) as u32,
                    (600.0 * pixels_per_point) as u32,
                ],
                pixels_per_point,
            };
            let mut encoder = device.create_command_encoder(&Default::default());
            let callbacks = renderer.update_buffers(&device, &queue, &mut encoder, &jobs, &screen);
            let size = wgpu::Extent3d {
                width: screen.size_in_pixels[0],
                height: screen.size_in_pixels[1],
                depth_or_array_layers: 1,
            };
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("placement integration test"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            {
                let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                renderer.render(&mut pass.forget_lifetime(), &jobs, &screen);
            }
            let row_bytes = (size.width * 4).div_ceil(256) * 256;
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("placement pixel readback"),
                size: u64::from(row_bytes * size.height),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            encoder.copy_texture_to_buffer(
                texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(row_bytes),
                        rows_per_image: None,
                    },
                },
                size,
            );
            queue.submit(callbacks.into_iter().chain([encoder.finish()]));
            let (tx, rx) = std::sync::mpsc::channel();
            buffer.map_async(wgpu::MapMode::Read, .., move |result| {
                tx.send(result).unwrap()
            });
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            rx.recv().unwrap().unwrap();
            let bytes = buffer.slice(..).get_mapped_range();
            let pixel = |x: f32, y: f32| {
                let index = (y * pixels_per_point) as usize * row_bytes as usize
                    + (x * pixels_per_point) as usize * 4;
                &bytes[index..index + 4]
            };
            // Include the highlight and shadow on the yellow body in the bounds.
            let is_yellow = |colour: &[u8]| {
                colour[0] > 150 && colour[1] > 140 && colour[0].saturating_sub(colour[2]) > 100
            };
            // Known empty cell center, not a position computed from the picking code.
            let center = pixel(490.0, 320.0);
            assert_eq!(
                &pixel(490.0, 360.0)[..3],
                &[0, 0, 255],
                "polygon under the map"
            );
            assert_eq!(
                &pixel(540.0, 380.0)[..3],
                &[0, 255, 0],
                "concave notch exposes rectangular zone"
            );
            assert!(
                is_yellow(center),
                "cursor center must contain the seeded yellow vehicle at scale {pixels_per_point}: {center:?}"
            );
            // Measure the whole rendered vehicle, not only a pixel beneath the
            // cursor: an off-center rectangle could still cover that pixel.
            let mut bounds = [u32::MAX, u32::MAX, 0, 0];
            for y in (300.0 * pixels_per_point) as u32..(340.0 * pixels_per_point) as u32 {
                for x in (470.0 * pixels_per_point) as u32..(510.0 * pixels_per_point) as u32 {
                    let index = (y * row_bytes + x * 4) as usize;
                    let colour = &bytes[index..index + 3];
                    if is_yellow(colour) {
                        bounds[0] = bounds[0].min(x);
                        bounds[1] = bounds[1].min(y);
                        bounds[2] = bounds[2].max(x);
                        bounds[3] = bounds[3].max(y);
                    }
                }
            }
            assert_ne!(bounds[0], u32::MAX, "created vehicle must be rendered");
            for (axis, expected) in [(0, 490.0), (1, 320.0)] {
                // Include both boundary pixels' areas, not only their centers.
                let midpoint = (bounds[axis] + bounds[axis + 2] + 1) as f32 * 0.5;
                assert!(
                    (midpoint - expected * pixels_per_point).abs() <= 0.5,
                    "vehicle midpoint must match cursor within half a physical pixel at scale {pixels_per_point}: {bounds:?}"
                );
            }
            let outline = pixel(480.5, 320.0);
            assert!(
                outline[..3].iter().all(|&v| v > 180),
                "preview outline must be visible over GPU map at scale {pixels_per_point}: {outline:?}"
            );
        }
    }
    #[test]
    fn parking_queue_full_is_non_blocking_and_keeps_accepted_edits_in_order() {
        let (commands, requests) = command_channel();
        for building in 0..32 {
            assert!(commands.edit(Edit::Parking(building, None)));
        }
        assert!(!commands.edit(Edit::Parking(32, None)));
        for building in 0..32 {
            let QueuedEdit::Local(edit) = requests.edits.try_recv().unwrap() else {
                panic!()
            };
            assert_eq!(edit, Edit::Parking(building, None));
        }
    }
    #[test]
    fn disruption_commands_follow_session_cancel_and_publish_without_a_tick() {
        use ca_core::{
            disruptions::{Disruption, ScenarioAction},
            map_json::MapDocument,
            streets::StreetEdit,
        };
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let document =
            MapDocument::parse(r#"{"calles":[{"nombre":"A","tipo":"conexion","tamano":10}]}"#)
                .unwrap();
        let scene = TrafficScene::from_document(&document);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let display = TrafficDisplay::new(&device, &scene, format);
        let (commands, requests) = command_channel();
        let (events, _) = bounded(2);
        let mut resources = Resources::new(scene, display, events, requests, format);
        let state = Paint {
            playing: false,
            rate: 10.,
            step_ticket: 0,
            generation_override: None,
            excluded_street: None,
            vehicle_style: Default::default(),
            view: WorldView {
                origin: [0.; 2],
                span: [20.; 2],
            },
        };
        assert!(commands.send(state, None));
        assert!(commands.edit(Edit::Toggle(CellRef {
            street: 0,
            lane: 0,
            index: 0
        })));
        assert!(commands.edit(Edit::Street(StreetEdit::BeginSession(0))));
        assert!(commands.edit(Edit::Street(StreetEdit::CancelSession)));
        assert!(commands.edit(Edit::Scenario(ScenarioAction::Paint(
            CellRef {
                street: 0,
                lane: 0,
                index: 1
            },
            Disruption::Tree,
        ))));
        assert!(commands.edit(Edit::Scenario(ScenarioAction::InstantFlood(20))));
        resources.prepare(&device, &queue);
        assert_eq!(
            resources
                .scene
                .cells()
                .iter()
                .filter(|&&v| v & 255 == 7)
                .count(),
            3
        );
        assert_eq!(resources.progress.population, 1);
        assert_eq!(resources.progress.generation, 0);
        // Immediate publication also applies while running, before the next tick.
        assert!(commands.send(
            Paint {
                playing: true,
                rate: 0.1,
                ..state
            },
            None
        ));
        assert!(commands.edit(Edit::Scenario(ScenarioAction::Clear)));
        resources.prepare(&device, &queue);
        assert_eq!(
            resources
                .scene
                .cells()
                .iter()
                .filter(|&&v| v & 255 == 7)
                .count(),
            0
        );
        assert_eq!(resources.progress.population, 1);
        assert_eq!(resources.progress.generation, 0);
    }

    #[test]
    fn accident_commands_apply_while_paused_and_manual_steps_own_expiry() {
        use ca_core::{accidents::AccidentSettings, map_json::MapDocument};
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let document =
            MapDocument::parse(r#"{"calles":[{"nombre":"A","tipo":"conexion","tamano":5}]}"#)
                .unwrap();
        let scene = TrafficScene::from_document(&document);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let display = TrafficDisplay::new(&device, &scene, format);
        let (commands, requests) = command_channel();
        let (events, _) = bounded(2);
        let mut resources = Resources::new(scene, display, events, requests, format);
        let mut state = Paint {
            playing: false,
            rate: 0.1,
            step_ticket: 0,
            generation_override: None,
            excluded_street: None,
            vehicle_style: Default::default(),
            view: WorldView {
                origin: [0.; 2],
                span: [20.; 2],
            },
        };
        assert!(commands.send(state, None));
        assert!(commands.edit(Edit::Accidents(
            AccidentSettings::new(true, 1.0, 4).unwrap()
        )));
        assert!(commands.edit(Edit::Toggle(CellRef {
            street: 0,
            lane: 0,
            index: 0
        })));
        resources.prepare(&device, &queue);
        assert_eq!(resources.scene.cells()[0] & 255, 1);
        assert_eq!(resources.progress.generation, 0);
        state.step_ticket = 1;
        assert!(commands.send(state, None));
        resources.prepare(&device, &queue);
        assert_eq!(resources.scene.cells()[1], 7 | (1 << 8)); // Standard lane block.
        assert_eq!(resources.progress.population, 0);
        for _ in 0..3 {
            resources.prepare(&device, &queue);
            assert_eq!(resources.scene.cells()[1] & 255, 7);
            assert_eq!(resources.progress.generation, 1);
        }
        assert!(commands.send(
            Paint {
                playing: true,
                ..state
            },
            None
        ));
        assert!(commands.edit(Edit::Accidents(
            AccidentSettings::new(false, 0.25, 2).unwrap()
        )));
        assert!(commands.edit(Edit::CaptureScenario("Accident".into(), "a".into())));
        resources.prepare(&device, &queue);
        let ScenarioResult::Captured(Ok(saved), _) = commands.scenario_results().next().unwrap()
        else {
            panic!("capture failed")
        };
        assert_eq!(
            saved.accidents(),
            AccidentSettings::new(false, 0.25, 2).unwrap()
        );
        state.step_ticket = 2;
        assert!(commands.send(state, None));
        resources.prepare(&device, &queue);
        assert_eq!(resources.scene.cells()[1] & 255, 7);
        state.step_ticket = 3;
        assert!(commands.send(state, None));
        resources.prepare(&device, &queue);
        assert_eq!(resources.scene.cells()[1] & 255, 0);
        assert_eq!(resources.progress.generation, 3);
    }

    #[test]
    fn scenario_exchange_queue_captures_live_marks_and_loads_without_a_tick() {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let document = ca_core::map_json::MapDocument::parse(include_str!(
            "../../ca-core/tests/fixtures/map-v1.json"
        ))
        .unwrap();
        let scene = TrafficScene::from_document(&document);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let display = TrafficDisplay::new(&device, &scene, format);
        let (commands, requests) = command_channel();
        let (events, _) = bounded(2);
        let mut resources = Resources::new(scene, display, events, requests, format);
        assert!(commands.send(
            Paint {
                playing: false,
                rate: 10.,
                step_ticket: 0,
                generation_override: None,
                excluded_street: None,
                vehicle_style: Default::default(),
                view: WorldView {
                    origin: [0.; 2],
                    span: [20.; 2]
                }
            },
            None
        ));
        let scenario = ca_core::scenario_json::Scenario::parse(include_str!(
            "../../ca-core/tests/fixtures/scenario-v1.json"
        ))
        .unwrap();
        assert!(commands.edit(Edit::Rain(true, 1.)));
        assert!(commands.edit(Edit::LoadScenario(Box::new(scenario))));
        assert!(commands.edit(Edit::CaptureScenario("Live".into(), "live".into())));
        resources.prepare(&device, &queue);
        let results: Vec<_> = commands.scenario_results().collect();
        let ScenarioResult::Loaded(Ok(loaded)) = &results[0] else {
            panic!("load failed")
        };
        let ScenarioResult::Captured(Ok(saved), 0) = &results[1] else {
            panic!("capture failed")
        };
        let mut controls = ca_app::scenarios::ScenarioControls::default();
        controls.loaded(loaded);
        assert_eq!(controls.active_name.as_deref(), Some("Storm"));
        assert!(!controls.rain_active);
        assert_eq!(controls.rain_probability, 0.37);
        assert_eq!(
            saved.to_value()["celdasBloqueadas"]
                .as_array()
                .unwrap()
                .len(),
            6
        );
        assert_eq!(resources.scene.cells()[8] & 255, 7);
        assert_eq!(resources.progress.generation, 0);
    }
}
