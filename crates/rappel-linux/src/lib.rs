mod wayland;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use errors::Error;
pub use wayland::{Event, Platform, PlatformOptions};
