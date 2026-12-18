//! Host network service for SIP trunks over WireGuard (ADR 0056).
//!
//! TalkOps sends the complete list of VPN connections over a local socket.
//! The service brings the kernel state of the managed resources in line with
//! that list. It accepts no commands and stores nothing on disk.

pub mod client;
pub mod proto;
#[cfg(unix)]
pub mod server;
pub mod stun;

#[cfg(unix)]
pub mod host;
