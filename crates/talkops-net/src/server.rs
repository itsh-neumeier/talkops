//! Socket server and the periodic work: repair of the kernel state, endpoint
//! refresh and the check of the Internet path.

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{Mutex, Notify};
use uuid::Uuid;

use crate::host::{HANDSHAKE_STALE, Host, Outcome, Runner, resolve};
use crate::proto::{Connection, MAX_MESSAGE, Request, Response, State, Status};
use crate::stun;

const RECONCILE_INTERVAL: Duration = Duration::from_secs(10);
const CHECK_INTERVAL: Duration = Duration::from_secs(60);
/// A handshake can be slightly older than the WireGuard interval.
const HANDSHAKE_CURRENT: u64 = HANDSHAKE_STALE + 45;

#[derive(Clone)]
struct Check {
    at: Instant,
    /// Last good answer; a later error keeps it.
    address: Option<Ipv4Addr>,
    error: Option<String>,
}

struct Inner<R> {
    host: Host<R>,
    /// `None` until TalkOps sends the first list. The service must not
    /// remove anything before that.
    wanted: Option<Vec<Connection>>,
    outcome: Outcome,
    checks: HashMap<Uuid, Check>,
}

pub struct Service<R> {
    inner: Mutex<Inner<R>>,
    check_now: Notify,
}

impl<R: Runner + 'static> Service<R> {
    pub fn new(runner: R) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Inner {
                host: Host::new(runner),
                wanted: None,
                outcome: Outcome::default(),
                checks: HashMap::new(),
            }),
            check_now: Notify::new(),
        })
    }

    async fn apply(&self, connections: Vec<Connection>) {
        let mut inner = self.inner.lock().await;
        let old = inner.wanted.take().unwrap_or_default();
        let changed = old != connections;
        inner
            .checks
            .retain(|id, _| connections.iter().any(|c| c.id == *id && old.contains(c)));
        inner.wanted = Some(connections);
        inner.reconcile().await;
        drop(inner);
        if changed {
            self.check_now.notify_one();
        }
    }

    pub async fn handle(&self, request: Request) -> Response {
        let mut error = None;
        match request {
            Request::Apply { connections } => self.apply(connections).await,
            Request::Status => {}
            Request::Check { id } => match self.connection(id).await {
                Some(c) => self.check(&c).await,
                None => error = Some("the VPN connection is not active".to_owned()),
            },
        }
        let mut response = self.status().await;
        response.error = error.or(response.error);
        response
    }

    async fn connection(&self, id: Uuid) -> Option<Connection> {
        let inner = self.inner.lock().await;
        inner.wanted.iter().flatten().find(|c| c.id == id).cloned()
    }

    async fn status(&self) -> Response {
        let inner = self.inner.lock().await;
        let mut connections = Vec::new();
        for c in inner.wanted.iter().flatten() {
            let counters = inner.host.counters(c).await;
            let check = inner.checks.get(&c.id);
            let failed = inner.outcome.connections.get(&c.id);
            let current = counters
                .handshake_age_secs
                .is_some_and(|age| age < HANDSHAKE_CURRENT);
            let state = match check {
                // An endpoint name error does not stop a working tunnel.
                _ if inner.outcome.error.is_some() || (failed.is_some() && !current) => {
                    State::Error
                }
                _ if !current => State::NoHandshake,
                None => State::Handshake,
                Some(check) if check.error.is_some() => State::NoInternet,
                Some(_) => State::Ready,
            };
            connections.push(Status {
                id: c.id,
                state,
                endpoint: counters.endpoint,
                handshake_age_secs: counters.handshake_age_secs,
                rx_bytes: counters.rx_bytes,
                tx_bytes: counters.tx_bytes,
                public_address: check.and_then(|c| c.address),
                check_age_secs: check.map(|c| c.at.elapsed().as_secs()),
                error: failed
                    .cloned()
                    .or_else(|| check.and_then(|c| c.error.clone())),
            });
        }
        Response {
            error: inner.outcome.error.clone(),
            configured: inner.wanted.is_some(),
            connections,
        }
    }

    /// Does not hold the lock during the network query.
    async fn check(&self, c: &Connection) {
        let Some(server) = &c.stun_server else {
            return;
        };
        let result = match resolve(server, true).await {
            Ok(addr) => stun::public_address(c.local_address, addr).await,
            Err(error) => Err(error),
        };
        let mut inner = self.inner.lock().await;
        // The list can have changed during the query.
        if !inner.wanted.iter().flatten().any(|o| o == c) {
            return;
        }
        let old = inner.checks.get(&c.id).and_then(|c| c.address);
        if let Ok(address) = &result
            && old != Some(*address)
        {
            tracing::info!(connection = %c.id, %address, "public address of the customer line");
        }
        inner.checks.insert(
            c.id,
            Check {
                at: Instant::now(),
                address: result.as_ref().ok().copied().or(old),
                error: result.err(),
            },
        );
    }

    async fn check_all(self: &Arc<Self>) {
        let list = self.inner.lock().await.wanted.clone().unwrap_or_default();
        let mut tasks = tokio::task::JoinSet::new();
        for c in list {
            let service = self.clone();
            tasks.spawn(async move { service.check(&c).await });
        }
        tasks.join_all().await;
    }

    /// Starts the periodic work.
    pub fn spawn(self: &Arc<Self>) {
        let service = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(RECONCILE_INTERVAL).await;
                let mut inner = service.inner.lock().await;
                if inner.wanted.is_some() {
                    inner.reconcile().await;
                }
            }
        });
        let service = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    () = tokio::time::sleep(CHECK_INTERVAL) => {}
                    () = service.check_now.notified() => {}
                }
                service.check_all().await;
            }
        });
    }
}

impl<R: Runner> Inner<R> {
    async fn reconcile(&mut self) {
        let wanted = self.wanted.clone().unwrap_or_default();
        let outcome = self.host.reconcile(&wanted).await;
        if outcome.error != self.outcome.error {
            match &outcome.error {
                Some(error) => tracing::error!(%error, "host configuration failed"),
                None => tracing::info!("host configuration recovered"),
            }
        }
        for (id, error) in &outcome.connections {
            if self.outcome.connections.get(id) != Some(error) {
                tracing::warn!(connection = %id, %error, "VPN connection has an error");
            }
        }
        self.outcome = outcome;
    }
}

/// Creates the socket. Only the owner and the group can connect.
pub fn bind(path: &Path) -> anyhow::Result<UnixListener> {
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        anyhow::ensure!(
            meta.file_type().is_socket(),
            "{} exists and is not a socket",
            path.display()
        );
        std::fs::remove_file(path).with_context(|| format!("cannot remove {}", path.display()))?;
    }
    let listener =
        UnixListener::bind(path).with_context(|| format!("cannot create {}", path.display()))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o660))?;
    Ok(listener)
}

pub async fn serve<R: Runner + 'static>(listener: UnixListener, service: Arc<Service<R>>) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let service = service.clone();
                tokio::spawn(async move {
                    if let Err(error) = answer(stream, &service).await {
                        tracing::warn!(%error, "request failed");
                    }
                });
            }
            Err(error) => {
                tracing::warn!(%error, "cannot accept a connection");
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
    }
}

async fn answer<R: Runner + 'static>(
    mut stream: UnixStream,
    service: &Service<R>,
) -> anyhow::Result<()> {
    let mut line = String::new();
    let (read, mut write) = stream.split();
    let mut reader = BufReader::new(read.take(MAX_MESSAGE as u64));
    tokio::time::timeout(Duration::from_secs(5), reader.read_line(&mut line))
        .await
        .context("no request in time")??;
    let response = match serde_json::from_str::<Request>(&line) {
        Ok(request) => service.handle(request).await,
        // The parser message can repeat a value, so it is not used.
        Err(_) => Response {
            error: Some("invalid request".into()),
            configured: false,
            connections: vec![],
        },
    };
    write.write_all(&serde_json::to_vec(&response)?).await?;
    write.shutdown().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client;
    use crate::proto::HostPort;
    use crate::proto::tests::connection;

    /// A host without interfaces where each command succeeds.
    struct Empty;

    impl Runner for Empty {
        async fn run(&self, p: &str, args: &[&str], _: Option<&str>) -> Result<String, String> {
            let json = p == "ip" && args.contains(&"-j");
            Ok(if json { "[]" } else { "" }.into())
        }
    }

    #[tokio::test]
    async fn answers_requests_on_the_socket() {
        let dir = std::env::temp_dir().join(format!("talkops-net-{}", Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("net.sock");
        assert!(matches!(
            client::call(&path, &Request::Status).await,
            Err(client::ClientError::Unavailable)
        ));
        // A socket of an earlier run is replaced.
        drop(bind(&path).unwrap());
        let listener = bind(&path).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o660);
        tokio::spawn(serve(listener, Service::new(Empty)));

        let before = client::call(&path, &Request::Status).await.unwrap();
        assert!(!before.configured);
        let mut c = connection(1, "10.77.0.2");
        c.endpoint = HostPort::parse("203.0.113.1:51820").unwrap();
        let id = c.id;
        let apply = Request::Apply {
            connections: vec![c],
        };
        let after = client::call(&path, &apply).await.unwrap();
        assert!(after.configured && after.error.is_none());
        assert_eq!(after.connections[0].id, id);
        assert_eq!(after.connections[0].state, State::NoHandshake);
        let unknown = Request::Check { id: Uuid::new_v4() };
        let answer = client::call(&path, &unknown).await.unwrap();
        assert!(answer.error.is_some());

        let mut raw = UnixStream::connect(&path).await.unwrap();
        raw.write_all(b"{\"op\":\"exec\"}\n").await.unwrap();
        let mut text = String::new();
        raw.read_to_string(&mut text).await.unwrap();
        assert!(text.contains("invalid request"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
