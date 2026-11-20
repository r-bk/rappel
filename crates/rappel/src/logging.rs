use tracing_subscriber::{EnvFilter, Registry, fmt, prelude::*, reload};

use crate::settings::LOG_LEVEL;

const VARIABLE: &str = "RAPPEL_LOG";

pub struct Logging {
    reload: Option<reload::Handle<EnvFilter, Registry>>,
}

impl Logging {
    pub fn start() -> Logging {
        let follows_config = std::env::var_os(VARIABLE).is_none();
        let filter =
            EnvFilter::try_from_env(VARIABLE).unwrap_or_else(|_| EnvFilter::new(LOG_LEVEL));
        let (filter, handle) = reload::Layer::new(filter);
        tracing_subscriber::registry()
            .with(filter)
            .with(fmt::layer().with_writer(std::io::stderr))
            .init();
        Logging {
            reload: follows_config.then_some(handle),
        }
    }

    pub fn set_level(&self, level: &str) {
        let Some(handle) = &self.reload else {
            return;
        };
        if let Err(error) = handle.reload(EnvFilter::new(level)) {
            tracing::warn!(%error, "rappel cannot change its log level");
        }
    }
}
