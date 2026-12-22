//! Loopback MCP listener and the application boundary for desktop observations.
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

use ca_core::map_json::MapDocument;
use crossbeam_channel::{Receiver, bounded};
use tokio::sync::oneshot;

pub use snapshot::MapSnapshot;

pub const PORT: u16 = 43489;
const DENIED: u8 = 0;
const GRANTED: u8 = 1;
const CLOSED: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Listening,
    PortInUse,
    Unavailable,
}

#[derive(Default)]
struct Clients {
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
            access: AtomicU8::new(DENIED),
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
        self.access.load(Ordering::Acquire) == GRANTED
    }

    pub fn set_map_read(&self, granted: bool) {
        let _ = self
            .access
            .try_update(Ordering::AcqRel, Ordering::Acquire, |state| {
                (state != CLOSED).then_some(if granted { GRANTED } else { DENIED })
            });
    }

    fn is_open(&self) -> bool {
        self.access.load(Ordering::Acquire) != CLOSED
    }

    fn close(&self) {
        self.access.store(CLOSED, Ordering::Release);
    }

    /// Shared operation boundary, including for callers that bypass MCP.
    pub fn map_snapshot(
        &self,
        document: &MapDocument,
        revision: u64,
    ) -> Result<MapSnapshot, AccessDenied> {
        if !self.map_read_granted() {
            return Err(AccessDenied);
        }
        Ok(MapSnapshot::new(document, revision))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AccessDenied;

struct SnapshotRequest {
    client: Arc<Client>,
    reply: oneshot::Sender<Result<MapSnapshot, AccessDenied>>,
}

/// Owns the listener and sessions. Dropping it closes both before returning.
pub struct Listener {
    port: u16,
    status: Status,
    clients: Arc<Clients>,
    requests: Receiver<SnapshotRequest>,
    worker: Option<(oneshot::Sender<()>, JoinHandle<()>)>,
}

impl Listener {
    pub fn start(port: u16) -> Self {
        let (request_tx, requests) = bounded(4);
        let mut server = Self {
            port,
            status: Status::Unavailable,
            clients: Arc::default(),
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
            let router = protocol::router(server.port, server.clients.clone(), request_tx);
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
        format!("http://127.0.0.1:{}/mcp", self.port)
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

    /// Call from the map owner after accepted desktop edits. No request means
    /// no snapshot work. Copy only the requested map configuration here.
    /// The MCP worker serializes the result.
    pub fn observe(&self, document: &MapDocument, revision: u64) {
        let Ok(request) = self.requests.try_recv() else {
            return;
        };
        if request.reply.is_closed() {
            return;
        }
        let result = request.client.map_snapshot(document, revision);
        let _ = request.reply.send(result);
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
