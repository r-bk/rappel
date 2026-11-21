mod config;
mod path;
mod reader;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use config::{Config, Place, Problem};
pub use errors::Error;
pub use path::path;
pub use reader::{Group, Node, Value};
