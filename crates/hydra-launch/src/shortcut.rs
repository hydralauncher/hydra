//! On Windows a shortcut (`.lnk`) launches its target, with the shortcut's
//! arguments in front of the launch options and the shortcut's working
//! folder.

/// What a shortcut launches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shortcut {
    pub target: String,
    /// The shortcut's arguments, split like launch options.
    pub arguments: Vec<String>,
    /// The shortcut's working folder, when it has one.
    pub working_directory: Option<String>,
}

/// On Windows, whether the path ends in `.lnk` (any case, as Windows treats
/// the extension).
pub fn is_shortcut(path: &str) -> bool {
    cfg!(windows)
        && path
            .get(path.len().saturating_sub(4)..)
            .is_some_and(|ext| ext.eq_ignore_ascii_case(".lnk"))
}

/// The shortcut's fields as WScript.Shell reads them: (TargetPath,
/// Arguments, WorkingDirectory). Blocking (a PowerShell run): call it from
/// a worker.
#[cfg(windows)]
fn read_link(path: &str) -> Option<(String, String, String)> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // The path goes in through the environment, the fields come back as
    // UTF-8 JSON (the console code page would mangle non-ASCII paths).
    let script = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; \
        $s = (New-Object -ComObject WScript.Shell).CreateShortcut($env:HYDRA_LNK); \
        @{ t = $s.TargetPath; a = $s.Arguments; w = $s.WorkingDirectory } | ConvertTo-Json -Compress";
    let output = hydra_core::process::command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("HYDRA_LNK", path)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let fields: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let field = |name: &str| {
        fields
            .get(name)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    Some((field("t"), field("a"), field("w")))
}

#[cfg(not(windows))]
fn read_link(_: &str) -> Option<(String, String, String)> {
    None
}

/// The shortcut behind `path`, or None when it isn't one or can't be read
/// (then the launch finds no executable).
pub fn read(path: &str) -> Option<Shortcut> {
    if !is_shortcut(path) {
        return None;
    }
    let (target, arguments, working_directory) = read_link(path)?;
    Some(from_fields(target, &arguments, working_directory))
}

fn from_fields(target: String, arguments: &str, working_directory: String) -> Shortcut {
    Shortcut {
        target,
        arguments: crate::args::parse_launch_options(Some(arguments)),
        working_directory: (!working_directory.is_empty()).then_some(working_directory),
    }
}
