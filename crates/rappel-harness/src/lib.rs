mod capture;
pub mod reference;
mod session;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use capture::{Area, Frame};
pub use errors::Error;
pub use session::{App, Client, Recording, Session, SessionOptions, Window};
