mod capture;
mod measure;
pub mod reference;
mod session;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use capture::{Area, Frame};
pub use errors::Error;
pub use measure::{first_change, monotonic};
pub use session::{App, Client, Recording, Session, SessionOptions, Window};
