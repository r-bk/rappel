mod capture;
mod measure;
pub mod reference;
mod session;
mod status;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use capture::{Area, Frame};
pub use errors::Error;
pub use measure::{
    Report, Runs, Subject, Summary, Then, Typed, Workload, first_change, measure, monotonic,
    run_to_end, summary,
};
pub use session::{
    App, Client, Recording, Session, SessionOptions, Setting, TransientUnit, Window,
};
pub use status::{StatusItem, Watcher};
