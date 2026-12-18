//! Client for the local socket. One connection carries one request and one
//! response, each as one line of JSON.

use std::path::Path;
use std::time::Duration;

use crate::proto::{Request, Response};

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    /// The service does not run, or the socket is not shared.
    #[error("the network service is not available")]
    Unavailable,
    #[error("the network service did not answer in time")]
    Timeout,
    #[error("invalid answer from the network service")]
    Protocol,
}

/// Longer than a complete reconciliation with slow commands.
const TIMEOUT: Duration = Duration::from_secs(60);

pub async fn call(socket: &Path, request: &Request) -> Result<Response, ClientError> {
    tokio::time::timeout(TIMEOUT, exchange(socket, request))
        .await
        .map_err(|_| ClientError::Timeout)?
}

#[cfg(unix)]
async fn exchange(socket: &Path, request: &Request) -> Result<Response, ClientError> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let mut stream = tokio::net::UnixStream::connect(socket)
        .await
        .map_err(|_| ClientError::Unavailable)?;
    let mut message = serde_json::to_vec(request).map_err(|_| ClientError::Protocol)?;
    message.push(b'\n');
    stream
        .write_all(&message)
        .await
        .map_err(|_| ClientError::Protocol)?;
    let mut answer = Vec::new();
    stream
        .take(crate::proto::MAX_MESSAGE as u64)
        .read_to_end(&mut answer)
        .await
        .map_err(|_| ClientError::Protocol)?;
    serde_json::from_slice(&answer).map_err(|_| ClientError::Protocol)
}

#[cfg(not(unix))]
async fn exchange(_socket: &Path, _request: &Request) -> Result<Response, ClientError> {
    Err(ClientError::Unavailable)
}
