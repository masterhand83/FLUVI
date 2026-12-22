//! Loopback MCP listener and the application boundary for both map owners.
mod buildings;
mod experiment;
mod exports;
pub use experiment::{
    BatchActivity, DesktopBatches, ExperimentRequest, ExperimentRuns, Origin, RunLabel,
    Status as RunStatus, VisibleActivity, WatchFrame,
};
pub use exports::ExportDirectory;
mod live;
mod metrics;
mod network;
mod presentation;
mod protocol;
mod scenarios;
mod snapshot;

use std::{
    io,
    net::{Ipv4Addr, TcpListener},
    sync::{
        Arc, Mutex, OnceLock, Weak,
        atomic::{AtomicU8, AtomicU64, Ordering},
    },
    thread::JoinHandle,
};

use crate::map_session::MapSession;
use ca_core::map_json::MapDocument;
use crossbeam_channel::{Receiver, bounded};
use tokio::sync::oneshot;

pub use live::{Action, Live};
pub use network::NetworkEdit;
pub use presentation::Presentation;
pub use scenarios::{ScenarioEdit, ScenarioReply};
pub use snapshot::{MapSnapshot, Simulation};

pub const PORT: u16 = 43489;
const DENIED: u8 = 0;
const MAP_READ: u8 = 1;
const REPLACE: u8 = 2;
const CLOSED: u8 = 4;
const NETWORK: u8 = 8;
const EXECUTE: u8 = 16;
const SCENARIO_WRITE: u8 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Listening,
    PortInUse,
    Unavailable,
}

#[derive(Default)]
struct Clients {
    output: Option<Arc<ExportDirectory>>,
    headless: bool,
    initial_access: u8,
    next_id: AtomicU64,
    sessions: Mutex<Vec<Weak<Client>>>,
}

impl Clients {
    fn connect(&self) -> io::Result<Arc<Client>> {
        let mut sessions = self.sessions.lock().expect("MCP clients");
        sessions.retain(|session| session.upgrade().is_some_and(|client| client.is_open()));
        if sessions.len() >= 32 {
            return Err(io::Error::other("Too many MCP sessions"));
        }
        let client = Arc::new(Client {
            output: Mutex::new(self.output.clone()),
            id: self.next_id.fetch_add(1, Ordering::Relaxed) + 1,
            name: OnceLock::new(),
            access: AtomicU8::new(self.initial_access),
        });
        sessions.push(Arc::downgrade(&client));
        Ok(client)
    }
}

/// An authorization belongs to one initialized MCP session. The display name
/// is supplied by the client and is not used to identify or authorize it.
pub struct Client {
    output: Mutex<Option<Arc<ExportDirectory>>>,
    id: u64,
    name: OnceLock<String>,
    access: AtomicU8,
}

impl Client {
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn name(&self) -> &str {
        self.name.get().map_or("", String::as_str)
    }

    pub fn map_read_granted(&self) -> bool {
        self.access.load(Ordering::Acquire) & MAP_READ != 0
    }

    pub fn set_map_read(&self, granted: bool) {
        self.set_permission(MAP_READ, granted);
    }

    pub fn replace_granted(&self) -> bool {
        self.access.load(Ordering::Acquire) & REPLACE != 0
    }

    pub fn set_replace(&self, granted: bool) {
        self.set_permission(REPLACE, granted);
    }

    pub fn network_edit_granted(&self) -> bool {
        self.access.load(Ordering::Acquire) & NETWORK != 0
    }

    pub fn execution_granted(&self) -> bool {
        self.access.load(Ordering::Acquire) & EXECUTE != 0
    }

    pub fn set_execution(&self, granted: bool) {
        self.set_permission(EXECUTE, granted);
    }

    pub fn scenario_write_granted(&self) -> bool {
        self.access.load(Ordering::Acquire) & SCENARIO_WRITE != 0
    }

    pub fn set_scenario_write(&self, granted: bool) {
        self.set_permission(SCENARIO_WRITE, granted);
    }

    pub fn set_network_edit(&self, granted: bool) {
        self.set_permission(NETWORK, granted);
    }

    fn set_permission(&self, bit: u8, granted: bool) {
        let _ = self
            .access
            .try_update(Ordering::AcqRel, Ordering::Acquire, |state| {
                (state != CLOSED).then_some(if granted { state | bit } else { state & !bit })
            });
    }

    fn is_open(&self) -> bool {
        self.access.load(Ordering::Acquire) != CLOSED
    }

    fn close(&self) {
        self.access.store(CLOSED, Ordering::Release);
    }
}

const IMPORT_LIMIT: usize = 16 * 1024 * 1024;

enum Outcome {
    LimitExceeded(&'static str),
    ResourceExhausted,
    Progress(experiment::Progress),
    Record(experiment::Finished),
    Bundle(Box<experiment::Bundle>),
    MissingJob,
    Captured(ca_core::scenario_json::Scenario, scenarios::Observation),
    Applied,
    Edited,
    Invalid(String),
    Changed,
    Denied,
    Busy,
    Replaced,
    Snapshot(Box<snapshot::Buffer>),
    Image(Box<Frame>, Box<snapshot::Buffer>, ImageJob),
}

struct ImageJob {
    view: protocol::View,
    permit: crate::capture::CapturePermit,
}

pub struct Frame {
    pub snapshot: crate::capture::Snapshot,
    pub view: ca_core::camera::WorldView,
    pub pixels: [u32; 2],
}

enum Command {
    Experiment(experiment::Operation),
    Scenario(scenarios::Operation),
    Presentation(presentation::Edit),
    Live(live::Input),
    Snapshot(Option<ImageJob>),
    Replace(Box<MapDocument>),
    Network(network::Input),
}

pub struct Request {
    client: Arc<Client>,
    command: Command,
    reply: oneshot::Sender<Outcome>,
}

pub struct ParkingReply(oneshot::Sender<Outcome>);

impl ParkingReply {
    pub fn finish(self, result: Result<(), ca_core::parking::ParkingError>) {
        let _ = self.0.send(match result {
            Ok(()) => Outcome::Edited,
            Err(e) => Outcome::Invalid(e.0.into()),
        });
    }
}

impl Request {
    pub fn is_parking(&self) -> bool {
        matches!(&self.command,Command::Network(input) if input.is_parking())
    }

    /// Desktop retains the reply until the simulation checks live occupancy.
    pub fn parking<S>(
        self,
        session: &MapSession<S>,
        enqueue: impl FnOnce(&crate::parking_form::ParkingRequest) -> bool,
    ) -> Option<(crate::parking_form::ParkingRequest, ParkingReply)> {
        let Command::Network(input) = self.command else {
            return None;
        };
        if self.reply.is_closed() {
            return None;
        }
        let outcome = if !self.client.network_edit_granted() {
            Outcome::Denied
        } else {
            match input.parking(session) {
                Ok(change) if enqueue(&change) => return Some((change, ParkingReply(self.reply))),
                Ok(_) => Outcome::Busy,
                Err(error) => error,
            }
        };
        let _ = self.reply.send(outcome);
        None
    }

    /// Validate on the owner thread before enqueueing. Pass other requests through.
    pub fn network<S>(
        self,
        session: &mut MapSession<S>,
        enqueue: impl FnOnce(&NetworkEdit) -> bool,
    ) -> Option<Self> {
        let Command::Network(input) = self.command else {
            return Some(self);
        };
        if !self.reply.is_closed() {
            let outcome = if self.client.network_edit_granted() {
                input.apply(session, enqueue)
            } else {
                Outcome::Denied
            };
            let _ = self.reply.send(outcome);
        }
        None
    }

    /// Recheck the session grant on the owner thread, immediately before use.
    pub fn apply(self, replace: impl FnOnce(MapDocument) -> bool) -> Option<Capture> {
        if self.reply.is_closed() {
            return None;
        }
        let outcome = match self.command {
            Command::Replace(map) if self.client.replace_granted() => {
                if replace(*map) {
                    Outcome::Replaced
                } else {
                    Outcome::Busy
                }
            }
            Command::Snapshot(image) if self.client.map_read_granted() => {
                return Some(Capture {
                    image,
                    client: self.client,
                    reply: self.reply,
                });
            }
            _ => Outcome::Denied,
        };
        let _ = self.reply.send(outcome);
        None
    }
}

pub struct Capture {
    image: Option<ImageJob>,
    client: Arc<Client>,
    reply: oneshot::Sender<Outcome>,
}

impl Capture {
    pub fn prepare<S>(self, session: &MapSession<S>, history_capacity: usize) -> Observation {
        Observation {
            capture: self,
            buffer: Box::new(snapshot::Buffer::new(session, history_capacity)),
        }
    }
}

pub struct Observation {
    capture: Capture,
    buffer: Box<snapshot::Buffer>,
}

impl Observation {
    pub fn with_playback(mut self, playing: bool, rate: f64) -> Self {
        self.buffer.snapshot.playing = playing;
        self.buffer.snapshot.rate = rate;
        self
    }
    pub fn with_viewport(
        mut self,
        view: ca_core::camera::WorldView,
        shift: [f32; 2],
        pixels: [u32; 2],
        style: ca_gpu::VehicleStyle,
        roads: ca_gpu::RoadAppearance,
    ) -> Self {
        self.buffer.snapshot.viewport = Some(snapshot::Viewport {
            origin: std::array::from_fn(|i| view.origin[i] - shift[i]),
            span: view.span,
            pixels,
            vehicle_heat: matches!(style, ca_gpu::VehicleStyle::Heat),
            surface: roads.surface,
            edges: roads.edges,
            dividers: roads.dividers,
            resolution: match roads.resolution {
                ca_gpu::RoadResolution::Performance => "performance",
                ca_gpu::RoadResolution::Balanced => "balanced",
                ca_gpu::RoadResolution::Quality => "quality",
            },
        });
        self
    }

    pub fn finish(self, map: &MapDocument, live: Simulation<'_>) {
        self.finish_with_frame(map, live, || None);
    }

    pub fn finish_with_frame(
        mut self,
        map: &MapDocument,
        live: Simulation<'_>,
        frame: impl FnOnce() -> Option<Frame>,
    ) {
        if self.capture.reply.is_closed() {
            return;
        }
        let outcome = if !self.capture.client.map_read_granted() {
            Outcome::Denied
        } else if !self.buffer.fill(map, live) {
            Outcome::Busy
        } else if let Some(job) = self.capture.image {
            match frame() {
                Some(frame) => Outcome::Image(Box::new(frame), self.buffer, job),
                None => Outcome::Busy,
            }
        } else {
            Outcome::Snapshot(self.buffer)
        };
        let _ = self.capture.reply.send(outcome);
    }
}

/// Owns the listener and sessions. Dropping it closes both before returning.
pub struct Listener {
    activity: Receiver<ToolActivity>,
    port: u16,
    status: Status,
    clients: Arc<Clients>,
    requests: Receiver<Request>,
    path: String,
    worker: Option<(oneshot::Sender<()>, JoinHandle<()>)>,
}

pub struct ToolActivity {
    pub tool: String,
    pub outcome: Receiver<RunStatus>,
}

impl Listener {
    pub fn start(port: u16) -> Self {
        Self::bind(port, None, None)
    }

    fn bind(port: u16, headless_access: Option<u8>, output: Option<Arc<ExportDirectory>>) -> Self {
        let headless = headless_access.is_some();
        let (request_tx, requests) = bounded(4);
        let (activity_tx, activity) = bounded(32);
        let mut server = Self {
            activity,
            port,
            status: Status::Unavailable,
            clients: Arc::new(Clients {
                output,
                headless,
                initial_access: headless_access.unwrap_or(DENIED),
                ..Default::default()
            }),
            path: if headless {
                format!("/{}/mcp", uuid::Uuid::new_v4())
            } else {
                "/mcp".into()
            },
            requests,
            worker: None,
        };
        let startup = (|| {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
            server.port = listener.local_addr()?.port();
            listener.set_nonblocking(true)?;
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            let socket = {
                let _guard = runtime.enter();
                tokio::net::TcpListener::from_std(listener)?
            };
            let router = protocol::router(
                server.port,
                &server.path,
                server.clients.clone(),
                request_tx,
                activity_tx,
            );
            let (stop, stopped) = oneshot::channel();
            let worker = std::thread::Builder::new()
                .name("fluvi-mcp".into())
                .spawn(move || {
                    runtime.block_on(async {
                        tokio::select! {
                            _ = stopped => {}
                            result = axum::serve(socket, router).into_future() => {
                                if let Err(error) = result {
                                    tracing::warn!(%error, "FLUVI MCP listener stopped");
                                }
                            }
                        }
                    });
                    // Close streams and sessions without making the desktop
                    // wait for blocking file operations during listener shutdown.
                    runtime.shutdown_background();
                })?;
            server.worker = Some((stop, worker));
            Ok::<_, io::Error>(())
        })();
        server.status = match startup {
            Ok(()) => Status::Listening,
            Err(error) if error.kind() == io::ErrorKind::AddrInUse => Status::PortInUse,
            Err(error) => {
                tracing::warn!(%error, port, "Could not start FLUVI MCP");
                Status::Unavailable
            }
        };
        server
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}{}", self.port, self.path)
    }

    pub fn status(&self) -> Status {
        if self
            .worker
            .as_ref()
            .is_some_and(|(_, worker)| worker.is_finished())
        {
            Status::Unavailable
        } else {
            self.status
        }
    }

    pub fn clients(&self) -> Option<Vec<Arc<Client>>> {
        let sessions = self.clients.sessions.try_lock().ok()?;
        Some(
            sessions
                .iter()
                .filter_map(Weak::upgrade)
                .filter(|client| client.is_open() && client.name.get().is_some())
                .collect(),
        )
    }

    pub fn next_request(&self) -> Option<Request> {
        self.requests.try_recv().ok()
    }

    pub fn recent(&self) -> impl Iterator<Item = ToolActivity> + '_ {
        self.activity.try_iter()
    }
}

/// An independent process owns one paused map. Only the printed URL grants access.
pub fn run_headless(
    execute: bool,
    writes: bool,
    output: Option<std::path::PathBuf>,
) -> io::Result<()> {
    use std::io::Write;
    let access = MAP_READ
        | REPLACE
        | NETWORK
        | if execute { EXECUTE } else { 0 }
        | if writes { SCENARIO_WRITE } else { 0 };
    let listener = Listener::bind(
        0,
        Some(access),
        output.map(ExportDirectory::open).transpose()?,
    );
    if listener.status() != Status::Listening || listener.port == PORT {
        return Err(io::Error::other("Cannot start headless MCP"));
    }
    let (stop, stopped) = bounded(1);
    std::thread::Builder::new()
        .name("fluvi-stdin".into())
        .spawn(move || {
            let _ = io::copy(&mut io::stdin(), &mut io::sink());
            let _ = stop.send(());
        })?;
    let mut session = MapSession::new(MapDocument::empty());
    let mut metrics = ca_core::metrics::Metrics::new(&[]);
    let mut start_revision = 0;
    let mut playback = live::Playback::default();
    let mut jobs = experiment::Jobs::default();
    println!("{}", listener.url());
    io::stdout().flush()?;
    loop {
        let mut wait = playback.advance(&mut session, &mut metrics);
        if jobs.advance() {
            wait = std::time::Duration::ZERO;
        }
        let request = crossbeam_channel::select! {
            recv(stopped) -> _ => return Ok(()),
            recv(listener.requests) -> request => request.map_err(io::Error::other)?,
            default(wait) => continue,
        };
        if let Command::Experiment(operation) = request.command {
            let outcome = jobs.handle(operation, &session);
            let _ = request.reply.send(outcome);
            continue;
        }
        if request.is_scenario() {
            if let Some((edit, reply)) = request.scenario(&session, false) {
                match edit {
                    ScenarioEdit::Capture(name, id) => reply.captured(
                        session.document().capture_scenario(&name, &id),
                        metrics.history().len() as u64,
                    ),
                    ScenarioEdit::Load(scenario) => {
                        let result = session.load_scenario(&scenario);
                        if result.is_ok() {
                            playback.edits += 1;
                        }
                        reply.loaded(result);
                    }
                }
            }
            continue;
        }
        if request.is_live() {
            if let Some(live) = request.live(&session, playback.playing, false) {
                playback.apply(live, &mut session, &mut metrics);
            }
            continue;
        }
        if request.is_parking() {
            if let Some(((index, config), reply)) = request.parking(&session, |_| true) {
                reply.finish(session.configure_parking(index, config));
            }
            continue;
        }
        let Some(request) = request.presentation(&mut session, |_| true) else {
            continue;
        };
        let Some(request) = request.network(&mut session, |_| true) else {
            continue;
        };
        if let Some(capture) = request.apply(|map| {
            metrics = ca_core::metrics::Metrics::new(map.model().streets());
            session.replace(true, map, &mut ());
            start_revision = session.revision();
            playback = live::Playback::default();
            true
        }) {
            let history = metrics.history();
            capture
                .prepare(&session, history.len())
                .with_playback(playback.playing, playback.rate)
                .finish(
                    session.document(),
                    Simulation {
                        edit_revision: session
                            .revision()
                            .wrapping_sub(start_revision)
                            .wrapping_add(playback.edits),
                        tick: history.len() as u64,
                        history,
                        generation_override: session.document().model().generation_override(),
                    },
                );
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        if let Some((stop, worker)) = self.worker.take() {
            let _ = stop.send(());
            let _ = worker.join();
        }
    }
}
