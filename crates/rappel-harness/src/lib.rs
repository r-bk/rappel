mod capture;
mod input;
mod kwin;
mod labwc;
mod measure;
pub mod reference;
mod session;
mod status;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use capture::{Area, Frame};
pub use errors::Error;
pub use labwc::Toplevel;
pub use measure::{
    Report, Runs, Subject, Summary, Then, Typed, Workload, first_change, measure, monotonic,
    run_to_end, summary,
};
pub use session::{
    App, Client, Desktop, Recording, Session, SessionOptions, Setting, TransientUnit, Window,
};
pub use status::{StatusItem, Watcher};
