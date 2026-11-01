use rappel_harness::errors::kind::*;
use rappel_harness::{Error, reference};
use wayland_client::Connection;

fn main() -> Result<(), Error> {
    let filter = tracing_subscriber::EnvFilter::try_from_env("RAPPEL_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    let connection = Connection::connect_to_env().map_err(|error| {
        tracing::warn!(%error, "cannot connect to the compositor");
        Error::from(NO_COMPOSITOR)
    })?;
    reference::run(&connection)
}
