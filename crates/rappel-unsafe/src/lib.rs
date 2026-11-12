pub mod errors {
    tighterror::include_errors!(errors);
}

pub use errors::Error;

#[cfg(feature = "wayland")]
mod wayland;

#[cfg(feature = "wayland")]
pub use wayland::WaylandSurfaceHandle;
