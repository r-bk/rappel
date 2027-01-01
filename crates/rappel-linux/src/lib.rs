mod clipboard;
mod cover;
mod delay;
mod desktop;
mod drops;
mod hold;
mod icon;
mod instance;
mod keyboard;
mod notify;
mod opener;
mod placement;
mod pointer;
mod portal;
mod scope;
mod survey;
mod text_input;
mod watch;
mod wayland;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use clipboard::Selection;
pub use desktop::{Antialiasing, ColorScheme, Desktop, Hinting, SubpixelOrder, TitlebarAction};
pub use drops::Dropped;
pub use errors::Error;
pub use icon::Icon;
pub use instance::{Claim, Forwarded, Name, Reply, Request, Requests, claim, forward};
pub use keyboard::key_named;
pub use notify::Notice;
pub use opener::Target;
pub use placement::{Align, Anchor, Placement};
pub use pointer::{Edge, PointerEvent, PointerKind, PointerShape};
pub use portal::Shortcut;
pub use scope::Scopes;
pub use survey::{Monitor, Survey, survey};
pub use text_input::{Caret, InputPurpose, Preedit, TextInput};
pub use watch::Watch;
pub use wayland::{
    AboutEvent, Event, Platform, PlatformOptions, Waker, has_wayland_compositor,
    has_wayland_library,
};
