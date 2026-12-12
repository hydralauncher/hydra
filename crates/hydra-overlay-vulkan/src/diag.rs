#[cfg(unix)]
pub(crate) fn note(message: std::fmt::Arguments<'_>) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "[hydra-overlay] {message}");
}

#[cfg(windows)]
pub(crate) fn note(_message: std::fmt::Arguments<'_>) {}
