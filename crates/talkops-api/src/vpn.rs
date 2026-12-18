//! Sends the WireGuard connections to the network service (ADR 0056). The
//! service stores nothing, so TalkOps repeats the complete list.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;
use talkops_core::crypto::SecretBox;
use talkops_net::client::{self, ClientError};
use talkops_net::proto::{Request, Response};
use tokio::sync::Notify;

/// Also the longest delay after a restart of the network service.
const INTERVAL: Duration = Duration::from_secs(30);

#[derive(Clone)]
pub struct VpnService {
    socket: Arc<PathBuf>,
    changed: Arc<Notify>,
}

impl Default for VpnService {
    fn default() -> Self {
        Self::new(Path::new(talkops_net::proto::DEFAULT_SOCKET))
    }
}

impl VpnService {
    pub fn new(socket: &Path) -> Self {
        Self {
            socket: Arc::new(socket.to_owned()),
            changed: Arc::new(Notify::new()),
        }
    }

    /// Sends the list soon. Call this after each change.
    pub fn notify(&self) {
        self.changed.notify_one();
    }

    pub async fn call(&self, request: &Request) -> Result<Response, ClientError> {
        client::call(&self.socket, request).await
    }

    /// Sends the current list once. A database or key error sends nothing,
    /// because the service removes connections that are not in the list.
    pub async fn sync(&self, db: &PgPool, secrets: &SecretBox) -> Result<(), String> {
        let connections = talkops_core::vpn::active(db, secrets)
            .await
            .map_err(|e| format!("cannot read the VPN connections: {e}"))?;
        let empty = connections.is_empty();
        match self.call(&Request::Apply { connections }).await {
            Ok(Response { error: Some(e), .. }) => Err(e),
            Ok(_) => Ok(()),
            // Most installations have no network service and need none.
            Err(ClientError::Unavailable) if empty => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn spawn(&self, db: PgPool, secrets: SecretBox) {
        let service = self.clone();
        tokio::spawn(async move {
            let mut last = Ok(());
            loop {
                let result = service.sync(&db, &secrets).await;
                if result != last {
                    match &result {
                        Ok(()) => tracing::info!("VPN connections are active again"),
                        Err(error) => tracing::warn!(%error, "cannot apply the VPN connections"),
                    }
                    last = result;
                }
                tokio::select! {
                    () = tokio::time::sleep(INTERVAL) => {}
                    () = service.changed.notified() => {}
                }
            }
        });
    }
}
