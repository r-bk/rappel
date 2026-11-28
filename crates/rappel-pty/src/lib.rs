mod env;
mod shell;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use env::auto_term;
pub use errors::Error;
pub use shell::{Output, Shell, Size};
