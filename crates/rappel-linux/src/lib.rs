mod keyboard;
mod portal;
mod wayland;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use errors::Error;
pub use portal::Shortcut;
pub use wayland::{Event, Platform, PlatformOptions, Waker};
