use clap::ValueEnum;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum IntegratedShell {
    Bash,
    Zsh,
}

pub fn script(shell: IntegratedShell) -> &'static str {
    match shell {
        IntegratedShell::Bash => include_str!("shell/rappel.bash"),
        IntegratedShell::Zsh => include_str!("shell/rappel.zsh"),
    }
}
