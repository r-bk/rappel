mod capture;
pub mod reference;
mod session;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use capture::Frame;
pub use errors::Error;
pub use session::{App, Client, Session, SessionOptions, Window};
