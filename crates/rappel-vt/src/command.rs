use crate::osc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RowMarks {
    pub(crate) prompt: Option<u16>,
    pub(crate) output: Option<u16>,
    pub(crate) failed: bool,
}

impl RowMarks {
    pub(crate) fn is_empty(&self) -> bool {
        *self == RowMarks::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandOutcome {
    Succeeded,
    Failed,
    Ended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandEnd {
    pub outcome: CommandOutcome,
    pub code: Option<i32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommandState {
    pub started: u64,
    pub end: Option<CommandEnd>,
}

impl CommandState {
    pub fn running(&self) -> bool {
        self.started > 0 && self.end.is_none()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) alternate: bool,
    pub(crate) line: u64,
}

pub(crate) const UNKNOWN: CommandEnd = CommandEnd {
    outcome: CommandOutcome::Ended,
    code: None,
};

const INTERRUPTED: i32 = 130;

pub(crate) fn end(args: Option<&[u8]>) -> CommandEnd {
    let args = args.unwrap_or_default();
    let first = args.split(|&byte| byte == b';').next().unwrap_or_default();
    let code = osc::number(first).and_then(|code| i32::try_from(code).ok());
    let err = args
        .split(|&byte| byte == b';')
        .filter_map(|option| option.strip_prefix(b"err="))
        .next_back();
    let outcome = match (err, code) {
        (Some([]), _) | (None, Some(0)) => CommandOutcome::Succeeded,
        (Some(_), _) => CommandOutcome::Failed,
        (None, Some(INTERRUPTED) | None) => CommandOutcome::Ended,
        (None, Some(_)) => CommandOutcome::Failed,
    };
    CommandEnd { outcome, code }
}

#[cfg(test)]
mod tests {
    use super::{CommandEnd, CommandOutcome, end};

    fn ended(args: &str) -> CommandEnd {
        end(Some(args.as_bytes()))
    }

    // Exercises the status that OSC 133 D carries: the exit code, and the
    // err option, which takes precedence over it, with 130 neither success
    // nor failure.
    // Simulates the marks that bash, fish and other shells send after a
    // command, with and without options.
    #[test]
    fn the_status_follows_the_code_and_err() {
        let outcome = |args: &str| ended(args).outcome;
        // A code alone: 0 succeeds, 130 only ends, any other fails.
        assert_eq!(outcome("0"), CommandOutcome::Succeeded);
        assert_eq!(outcome("1"), CommandOutcome::Failed);
        assert_eq!(outcome("130"), CommandOutcome::Ended);
        // err takes precedence: empty succeeds, any other value fails.
        assert_eq!(outcome("1;err="), CommandOutcome::Succeeded);
        assert_eq!(outcome("0;err=CANCEL"), CommandOutcome::Failed);
        assert_eq!(outcome("err=x"), CommandOutcome::Failed);
        // No code, or one that is not a number, gives no status.
        assert_eq!(end(None), super::UNKNOWN);
        assert_eq!(outcome(""), CommandOutcome::Ended);
        assert_eq!(outcome("x"), CommandOutcome::Ended);
        // Other options are ignored, and the code stays when it is a number.
        assert_eq!(
            ended("2;aid=7;k=s"),
            CommandEnd {
                outcome: CommandOutcome::Failed,
                code: Some(2)
            }
        );
        assert_eq!(ended("99999999999").code, None);
    }
}
