use std::process::ExitCode;

use rappel_harness::{errors::kind::*, reference};
use wayland_client::Connection;

const USAGE: &str = "usage: reference [--animate]";

fn main() -> ExitCode {
    let filter = tracing_subscriber::EnvFilter::try_from_env("RAPPEL_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let animate = match args.as_slice() {
        [] => false,
        [flag] if flag == "--animate" => true,
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let result = Connection::connect_to_env()
        .map_err(|error| {
            tracing::warn!(%error, "cannot connect to the compositor");
            NO_COMPOSITOR.into()
        })
        .and_then(|connection| {
            if animate {
                reference::animate(&connection)
            } else {
                reference::run(&connection)
            }
        });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("reference: {error}");
            ExitCode::FAILURE
        }
    }
}
