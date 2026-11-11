mod capture;
mod measure;
pub mod reference;
mod session;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use capture::{Area, Frame};
pub use errors::Error;
pub use measure::{
    Report, Runs, Subject, Summary, Typed, Workload, first_change, measure, monotonic, run_to_end,
    summary,
};
pub use session::{App, Client, Recording, Session, SessionOptions, Setting, Window};
