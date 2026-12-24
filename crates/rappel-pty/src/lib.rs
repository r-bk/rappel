mod env;
mod shell;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use env::{auto_term, program};
pub use errors::Error;
pub use shell::{Output, Shell, Size};
