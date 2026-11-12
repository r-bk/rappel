pub mod errors {
    tighterror::include_errors!(errors);
}

pub use errors::Error;

#[cfg(feature = "fontconfig")]
mod fontconfig;
#[cfg(feature = "wayland")]
mod wayland;

#[cfg(feature = "fontconfig")]
pub use fontconfig::FontCharset;
#[cfg(feature = "wayland")]
pub use wayland::WaylandSurfaceHandle;
