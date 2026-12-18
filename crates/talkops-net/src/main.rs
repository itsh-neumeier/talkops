//! `talkops-net` binary. The only TalkOps program with `NET_ADMIN`.

#[cfg(not(unix))]
fn main() {
    eprintln!("talkops-net needs Linux");
    std::process::exit(1);
}

#[cfg(unix)]
#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() -> anyhow::Result<()> {
    unix::main().await
}

#[cfg(unix)]
mod unix {
    use std::path::{Path, PathBuf};

    use clap::{Parser, Subcommand};
    use talkops_net::host::{Host, System};
    use talkops_net::proto::{DEFAULT_SOCKET, Request};
    use talkops_net::{client, server};
    use tokio::signal::unix::{SignalKind, signal};
    use tracing_subscriber::EnvFilter;

    #[derive(Debug, Parser)]
    #[command(name = "talkops-net", version, about = "TalkOps host network service")]
    struct Cli {
        /// Local socket for TalkOps.
        #[arg(long, global = true, env = "TALKOPS_NET_SOCKET", default_value = DEFAULT_SOCKET)]
        socket: PathBuf,
        /// `pretty` or `json`.
        #[arg(
            long,
            global = true,
            env = "TALKOPS_LOG_FORMAT",
            default_value = "json"
        )]
        log_format: String,
        #[command(subcommand)]
        command: Option<Command>,
    }

    #[derive(Debug, Subcommand)]
    enum Command {
        /// Run the service (default).
        Serve,
        /// Remove all managed interfaces, rules, routes and firewall entries.
        /// Stop the service first.
        Cleanup,
        /// Check that the service answers (container healthcheck).
        Healthcheck,
    }

    pub async fn main() -> anyhow::Result<()> {
        let cli = Cli::parse();
        let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
        let log = tracing_subscriber::fmt().with_env_filter(filter);
        if cli.log_format == "json" {
            log.json().flatten_event(true).init();
        } else {
            log.init();
        }
        match cli.command.unwrap_or(Command::Serve) {
            Command::Serve => serve(&cli.socket).await,
            Command::Cleanup => {
                let outcome = Host::new(System).reconcile(&[]).await;
                if let Some(error) = outcome.error {
                    anyhow::bail!(error);
                }
                println!("managed network resources removed");
                Ok(())
            }
            Command::Healthcheck => {
                client::call(&cli.socket, &Request::Status).await?;
                Ok(())
            }
        }
    }

    async fn serve(socket: &Path) -> anyhow::Result<()> {
        let listener = server::bind(socket)?;
        let service = server::Service::new(System);
        service.spawn();
        tracing::info!(
            version = env!("CARGO_PKG_VERSION"),
            socket = %socket.display(),
            "network service started"
        );
        let mut term = signal(SignalKind::terminate())?;
        let mut int = signal(SignalKind::interrupt())?;
        tokio::select! {
            () = server::serve(listener, service) => {}
            _ = term.recv() => {}
            _ = int.recv() => {}
        }
        // Tunnels and guards stay active, so an update does not end calls.
        tracing::info!("network service stopped; tunnels and guards stay active");
        Ok(())
    }
}
