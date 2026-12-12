//! Big Picture's power menu (suspend, restart, power off).
//!
//! The command each platform runs is a pure function; running it goes
//! through a runner a test replaces. `HYDRA_POWER_DRY_RUN=1` makes the real
//! runner log the command and report success without starting it, so the
//! power menu can be exercised without the machine going down.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// An action of the power menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SystemPowerAction {
    PowerOff,
    Restart,
    Suspend,
}

impl SystemPowerAction {
    /// The three actions, in the power menu's order.
    pub const MENU_ORDER: [SystemPowerAction; 3] = [
        SystemPowerAction::Suspend,
        SystemPowerAction::Restart,
        SystemPowerAction::PowerOff,
    ];

    /// The action's name.
    pub fn as_str(self) -> &'static str {
        match self {
            SystemPowerAction::PowerOff => "power-off",
            SystemPowerAction::Restart => "restart",
            SystemPowerAction::Suspend => "suspend",
        }
    }

    /// Anything else is "Invalid system power action".
    pub fn parse(value: &str) -> Result<Self, PowerError> {
        match value {
            "power-off" => Ok(SystemPowerAction::PowerOff),
            "restart" => Ok(SystemPowerAction::Restart),
            "suspend" => Ok(SystemPowerAction::Suspend),
            _ => Err(PowerError::InvalidAction),
        }
    }
}

/// The platform, as far as the power commands care.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerPlatform {
    Windows,
    Linux,
    Mac,
    Other,
}

impl PowerPlatform {
    pub fn current() -> Self {
        if cfg!(target_os = "windows") {
            PowerPlatform::Windows
        } else if cfg!(target_os = "linux") {
            PowerPlatform::Linux
        } else if cfg!(target_os = "macos") {
            PowerPlatform::Mac
        } else {
            PowerPlatform::Other
        }
    }

    /// The power menu only offers the three actions on these platforms (Exit
    /// Big Picture is always there).
    pub fn can_control_system(self) -> bool {
        self != PowerPlatform::Other
    }
}

/// A power action that failed or was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PowerError {
    InvalidAction,
    UnsupportedPlatform,
    /// Another action has not come back yet.
    AlreadyPending,
    /// The command could not start, or exited with an error.
    Failed(String),
}

impl std::fmt::Display for PowerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PowerError::InvalidAction => f.write_str("Invalid system power action"),
            PowerError::UnsupportedPlatform => {
                f.write_str("System power actions are not supported on this platform")
            }
            PowerError::AlreadyPending => f.write_str("A system power action is already pending"),
            PowerError::Failed(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for PowerError {}

/// A program and its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerCommand {
    pub file: PathBuf,
    pub args: Vec<String>,
}

/// Windows Forms enables the shutdown privilege before calling
/// SetSuspendState. Suspend is explicit, and wake events remain enabled.
const WINDOWS_SUSPEND_SCRIPT: &str = "$ErrorActionPreference = 'Stop'; \
Add-Type -AssemblyName System.Windows.Forms; \
if (-not [System.Windows.Forms.Application]::SetSuspendState([System.Windows.Forms.PowerState]::Suspend, $false, $false)) { throw 'Windows refused to suspend' }";

/// `%SystemRoot%`, or `C:\Windows`.
pub fn windows_directory() -> String {
    std::env::var("SystemRoot")
        .ok()
        .filter(|root| !root.is_empty())
        .unwrap_or_else(|| r"C:\Windows".to_string())
}

/// `root` and `parts` joined with backslashes, for the plain paths used
/// here.
fn win32_join(root: &str, parts: &[&str]) -> PathBuf {
    let mut path = root.trim_end_matches(['\\', '/']).replace('/', "\\");
    for part in parts {
        path.push('\\');
        path.push_str(part);
    }
    PathBuf::from(path)
}

/// The command that runs `action` on `platform`.
pub fn system_power_command(
    action: SystemPowerAction,
    platform: PowerPlatform,
    windows_directory: &str,
) -> Result<PowerCommand, PowerError> {
    match platform {
        PowerPlatform::Windows => Ok(match action {
            SystemPowerAction::Suspend => PowerCommand {
                file: win32_join(
                    windows_directory,
                    &["System32", "WindowsPowerShell", "v1.0", "powershell.exe"],
                ),
                args: vec![
                    "-NoProfile".into(),
                    "-NonInteractive".into(),
                    "-Command".into(),
                    WINDOWS_SUSPEND_SCRIPT.into(),
                ],
            },
            // A positive timeout implies /f. Keep applications free to
            // block shutdown.
            SystemPowerAction::PowerOff | SystemPowerAction::Restart => PowerCommand {
                file: win32_join(windows_directory, &["System32", "shutdown.exe"]),
                args: vec![
                    if action == SystemPowerAction::PowerOff {
                        "/s".into()
                    } else {
                        "/r".into()
                    },
                    "/t".into(),
                    "0".into(),
                ],
            },
        }),
        PowerPlatform::Linux => Ok(PowerCommand {
            file: PathBuf::from("systemctl"),
            args: vec![
                match action {
                    SystemPowerAction::PowerOff => "poweroff",
                    SystemPowerAction::Restart => "reboot",
                    SystemPowerAction::Suspend => "suspend",
                }
                .into(),
            ],
        }),
        PowerPlatform::Mac => Ok(PowerCommand {
            file: PathBuf::from("/usr/bin/osascript"),
            args: vec![
                "-e".into(),
                format!(
                    "tell application \"System Events\" to {}",
                    match action {
                        SystemPowerAction::PowerOff => "shut down",
                        SystemPowerAction::Restart => "restart",
                        SystemPowerAction::Suspend => "sleep",
                    }
                ),
            ],
        }),
        PowerPlatform::Other => Err(PowerError::UnsupportedPlatform),
    }
}

/// `HYDRA_POWER_DRY_RUN=1`: see the module documentation.
pub fn dry_run() -> bool {
    std::env::var_os("HYDRA_POWER_DRY_RUN").is_some_and(|v| !v.is_empty() && v != "0")
}

/// Runs the command without a console window, waits for it and fails when
/// it cannot start or exits with an error.
fn run_command(command: &PowerCommand) -> Result<(), String> {
    if crate::test_mode::block("power action") {
        return Err("Big Picture test run: no power action".into());
    }
    if dry_run() {
        log::info!(
            "system power dry run: skipped {} {:?}",
            command.file.display(),
            command.args
        );
        eprintln!(
            "[system-power] dry run: skipped {} {:?}",
            command.file.display(),
            command.args
        );
        return Ok(());
    }

    let mut process = crate::process::command(&command.file);
    process.args(&command.args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        process.creation_flags(CREATE_NO_WINDOW);
    }
    let output = process
        .output()
        .map_err(|error| format!("{}: {error}", command.file.display()))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(format!(
        "Command failed: {} {}\n{}",
        command.file.display(),
        command.args.join(" "),
        stderr.trim()
    ))
}

type Runner = dyn Fn(&PowerCommand) -> Result<(), String> + Send + Sync;

/// Runs the power actions, one at a time. It blocks until the command
/// returns; call it from a worker thread. Only Big Picture's power menu
/// calls it.
pub struct SystemPower {
    pending: AtomicBool,
    platform: PowerPlatform,
    windows_directory: String,
    runner: Box<Runner>,
}

impl Default for SystemPower {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemPower {
    /// Runs the real commands of this platform.
    pub fn new() -> Self {
        Self::with_runner(PowerPlatform::current(), windows_directory(), run_command)
    }

    /// Hands the commands to `runner` instead of running them.
    pub fn with_runner(
        platform: PowerPlatform,
        windows_directory: impl Into<String>,
        runner: impl Fn(&PowerCommand) -> Result<(), String> + Send + Sync + 'static,
    ) -> Self {
        Self {
            pending: AtomicBool::new(false),
            platform,
            windows_directory: windows_directory.into(),
            runner: Box::new(runner),
        }
    }

    pub fn platform(&self) -> PowerPlatform {
        self.platform
    }

    /// Runs the action named `action` ("power-off", "restart", "suspend").
    pub fn execute_named(&self, action: &str) -> Result<(), PowerError> {
        if self.pending.swap(true, Ordering::AcqRel) {
            return Err(PowerError::AlreadyPending);
        }
        let result = SystemPowerAction::parse(action).and_then(|action| self.run(action));
        self.pending.store(false, Ordering::Release);
        if let Err(error) = &result {
            log::error!("Failed to execute system power action {action} {error}");
        }
        result
    }

    /// Runs `action`.
    pub fn execute(&self, action: SystemPowerAction) -> Result<(), PowerError> {
        self.execute_named(action.as_str())
    }

    fn run(&self, action: SystemPowerAction) -> Result<(), PowerError> {
        let command = system_power_command(action, self.platform, &self.windows_directory)?;
        (self.runner)(&command).map_err(PowerError::Failed)
    }
}
