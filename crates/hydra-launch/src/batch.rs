//! Launching a `.bat`/`.cmd` file: it runs through the shell,
//! `%ComSpec% /d /s /c "<line>"`, with every argument in double quotes and
//! inner quotes doubled, passed verbatim, so cmd still expands `%VAR%` in
//! them and leaves `^` and `&` inside the quotes alone. (Rust's own
//! batch-file spawning quotes only where needed, keeps `%VAR%` from
//! expanding and refuses some arguments.)

/// Whether the command ends in `.bat` or `.cmd` (any case).
pub fn is_windows_batch_file(command: &str) -> bool {
    let lower = command.to_ascii_lowercase();
    lower.ends_with(".bat") || lower.ends_with(".cmd")
}

/// The command line: every part in double quotes, inner quotes doubled.
pub fn build_windows_batch_command(command: &str, args: &[String]) -> String {
    std::iter::once(command)
        .chain(args.iter().map(String::as_str))
        .map(|value| format!("\"{}\"", value.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `%ComSpec%` (else `cmd.exe`) with `/d /s /c "<line>"`, verbatim.
#[cfg(windows)]
pub fn shell_command(line: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let shell = std::env::var_os("ComSpec")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "cmd.exe".into());
    let mut command = hydra_core::process::command(shell);
    command.raw_arg("/d /s /c").raw_arg(format!("\"{line}\""));
    command
}
