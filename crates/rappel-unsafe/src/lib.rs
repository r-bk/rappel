pub mod errors {
    tighterror::include_errors!(errors);
}

pub use errors::Error;

#[cfg(feature = "fontconfig")]
mod fontconfig;
#[cfg(feature = "pty")]
mod pty;
#[cfg(feature = "wayland")]
mod wayland;

#[cfg(feature = "fontconfig")]
pub use fontconfig::{FontCharset, pattern_bool};
#[cfg(feature = "pty")]
pub use pty::inherit_stdio_only;
#[cfg(feature = "wayland")]
pub use wayland::WaylandSurfaceHandle;
