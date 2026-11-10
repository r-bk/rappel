mod clipboard;
mod keyboard;
mod pointer;
mod portal;
mod wayland;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use clipboard::Selection;
pub use errors::Error;
pub use pointer::{Edge, PointerEvent, PointerKind, PointerShape};
pub use portal::Shortcut;
pub use wayland::{Event, Platform, PlatformOptions, Waker};
