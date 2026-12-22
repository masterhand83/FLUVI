//! Loopback MCP listener and the application boundary for both map owners.
mod protocol;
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

pub use snapshot::{MapSnapshot, Simulation};

pub const PORT: u16 = 43489;
const DENIED: u8 = 0;
const MAP_READ: u8 = 1;
const REPLACE: u8 = 2;
const CLOSED: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Listening,
    PortInUse,
    Unavailable,
}

#[derive(Default)]
struct Clients {
    headless: bool,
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
            id: self.next_id.fetch_add(1, Ordering::Relaxed) + 1,
            name: OnceLock::new(),
            access: AtomicU8::new(if self.headless {
                MAP_READ | REPLACE
            } else {
                DENIED
            }),
        });
        sessions.push(Arc::downgrade(&client));
        Ok(client)
    }
}

/// An authorization belongs to one initialized MCP session. The display name
/// is supplied by the client and is not used to identify or authorize it.
pub struct Client {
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

enum Outcome {
    Denied,
    Busy,
    Replaced,
    Snapshot(Box<snapshot::Buffer>),
}

pub struct Request {
    client: Arc<Client>,
    candidate: Option<Box<MapDocument>>,
    reply: oneshot::Sender<Outcome>,
}

impl Request {
    /// Recheck the session grant on the owner thread, immediately before use.
    pub fn apply(self, replace: impl FnOnce(MapDocument) -> bool) -> Option<Capture> {
        if self.reply.is_closed() {
            return None;
        }
        let outcome = match self.candidate {
            Some(map) if self.client.replace_granted() => {
                if replace(*map) {
                    Outcome::Replaced
                } else {
                    Outcome::Busy
                }
            }
            None if self.client.map_read_granted() => {
                return Some(Capture {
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
    pub fn finish(mut self, map: &MapDocument, live: Simulation<'_>) {
        if self.capture.reply.is_closed() {
            return;
        }
        let outcome = if !self.capture.client.map_read_granted() {
            Outcome::Denied
        } else if self.buffer.fill(map, live) {
            Outcome::Snapshot(self.buffer)
        } else {
            Outcome::Busy
        };
        let _ = self.capture.reply.send(outcome);
    }
}

/// Owns the listener and sessions. Dropping it closes both before returning.
pub struct Listener {
    port: u16,
    status: Status,
    clients: Arc<Clients>,
    requests: Receiver<Request>,
    path: String,
    worker: Option<(oneshot::Sender<()>, JoinHandle<()>)>,
}

impl Listener {
    pub fn start(port: u16) -> Self {
        Self::bind(port, false)
    }

    fn bind(port: u16, headless: bool) -> Self {
        let (request_tx, requests) = bounded(4);
        let mut server = Self {
            port,
            status: Status::Unavailable,
            clients: Arc::new(Clients {
                headless,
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
                    // Dropping the runtime also closes active HTTP streams and sessions.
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
}

/// An independent process owns one paused map. Only the printed URL grants access.
pub fn run_headless() -> io::Result<()> {
    use std::io::Write;
    let listener = Listener::bind(0, true);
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
    println!("{}", listener.url());
    io::stdout().flush()?;
    loop {
        crossbeam_channel::select! {
            recv(stopped) -> _ => return Ok(()),
            recv(listener.requests) -> request => {
                let request = request.map_err(io::Error::other)?;
                if let Some(capture) = request.apply(|map| session.replace(true,map,&mut ())) {
                    capture.prepare(&session, 0).finish(session.document(), Simulation::default());
                }
            }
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
