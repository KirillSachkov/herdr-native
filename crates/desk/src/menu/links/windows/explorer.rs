//! Shared with the hosted WSL probe, which also checks the Shell selection.
use std::process::Command;

pub(super) fn selection(path: &str) -> Command {
    let mut command = Command::new("explorer.exe");
    command.arg(format!("/select,{path}"));
    command
}

/// Explorer can return 1 when it hands the selection to the existing shell.
/// Only this command uses that convention.
pub(super) fn dispatched(code: Option<i32>) -> bool {
    matches!(code, Some(0 | 1))
}
