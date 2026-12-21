//! The bundled 7-Zip (`binaries/7z.exe`, `7zzs`, `7zz`). Extraction runs
//! from the output folder with progress, yes to every prompt and no
//! wildcards, trying each password.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

static BINARY: OnceLock<PathBuf> = OnceLock::new();

fn binary_name() -> &'static str {
    if cfg!(windows) {
        "7z.exe"
    } else if cfg!(target_os = "macos") {
        "7zz"
    } else {
        "7zzs"
    }
}

/// Where the 7-Zip binary is: next to the executable when packaged, else
/// the repository's `binaries/`.
pub fn binary() -> PathBuf {
    BINARY
        .get_or_init(|| {
            let beside = std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(|d| d.join(binary_name())));
            beside
                .filter(|p| p.exists())
                .unwrap_or_else(|| dev_root().join("binaries").join(binary_name()))
        })
        .clone()
}

/// Whether 7-Zip failed because of the password.
fn password_error(output: &str) -> bool {
    let text = output.to_lowercase();
    text.contains("wrong password")
        || text.contains("can not open encrypted archive")
        || text.contains("data error in encrypted file")
}

fn failure_message(file: &Path, code: Option<i32>, stderr: &str) -> String {
    const LIMIT: usize = 400;
    let reason = stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" | ");
    let reason: String = reason.chars().take(LIMIT).collect();
    let code = code.map_or_else(|| "killed".to_string(), |c| c.to_string());
    if reason.is_empty() {
        format!(
            "Failed to extract file: {} (7-Zip exit code {code})",
            file.display()
        )
    } else {
        format!(
            "Failed to extract file: {} (7-Zip exit code {code}): {reason}",
            file.display()
        )
    }
}

/// Ok(true) when 7-Zip finished, Err after every password failed.
/// `on_progress` gets the percentage (0..100).
pub fn extract(
    file: &Path,
    output: &Path,
    passwords: &[String],
    on_progress: &dyn Fn(f64),
) -> Result<bool, String> {
    std::fs::create_dir_all(output).map_err(|e| e.to_string())?;
    let attempts: Vec<String> = if passwords.is_empty() {
        vec![String::new()]
    } else {
        passwords.to_vec()
    };
    for (index, password) in attempts.iter().enumerate() {
        log::info!(
            "Trying password \"{}\" on {}",
            if password.is_empty() {
                "(empty)"
            } else {
                password
            },
            file.display()
        );
        let mut command = Command::new(binary());
        // x <archive> -o. -y -bsp1 -bb3 -spd [-p<password>]
        command
            .arg("x")
            .arg(file)
            .arg("-o.")
            .arg("-y")
            .arg("-bsp1")
            .arg("-bb3")
            .arg("-spd");
        // 7-Zip asks for a password on stdin otherwise; an empty -p never prompts.
        command.arg(format!("-p{password}"));
        command
            .current_dir(output)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("Failed to start 7-Zip: {e}"))?;
        let mut stdout = child.stdout.take().expect("stdout");
        let mut stderr = child.stderr.take().expect("stderr");
        let errors = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = stderr.read_to_string(&mut text);
            text
        });
        // -bsp1 progress: "  42% 13 - path" separated by backspaces / CRs.
        let mut buffer = [0u8; 4096];
        let mut pending = String::new();
        let mut files = 0usize;
        loop {
            let read = stdout.read(&mut buffer).unwrap_or(0);
            if read == 0 {
                break;
            }
            pending.push_str(&String::from_utf8_lossy(&buffer[..read]));
            let mut parts: Vec<String> = pending
                .split(['\r', '\n', '\u{8}'])
                .map(str::to_string)
                .collect();
            pending = parts.pop().unwrap_or_default();
            for part in parts {
                let line = part.trim();
                let percent = line
                    .split_once('%')
                    .and_then(|(p, _)| p.trim().parse::<f64>().ok());
                if let Some(value) = percent {
                    on_progress(value);
                } else if line.starts_with("- ") {
                    files += 1;
                }
            }
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        let error_text = errors.join().unwrap_or_default();
        if status.success() {
            log::info!("Successfully extracted {} ({files} files)", file.display());
            return Ok(true);
        }
        log::error!(
            "Extraction error for {}: {}",
            file.display(),
            error_text.trim()
        );
        if index < attempts.len() - 1 && password_error(&error_text) {
            log::info!(
                "Failed to extract file: {} with password: \"{password}\". Trying next password...",
                file.display()
            );
            continue;
        }
        log::error!(
            "Failed to extract file: {} after trying all passwords",
            file.display()
        );
        return Err(failure_message(file, status.code(), &error_text));
    }
    Err(format!("Failed to extract file: {}", file.display()))
}

fn command() -> Command {
    let mut command = Command::new(binary());
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Zips everything in `source`: run from `source`, recursive, yes to every
/// prompt, no wildcards.
pub fn create_zip(source: &Path, destination: &Path) -> Result<(), String> {
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let output = command()
        .arg("a")
        .arg(destination)
        .arg(".")
        .arg("-y")
        .arg("-r")
        .arg("-spd")
        .current_dir(source)
        .output()
        .map_err(|e| format!("Failed to start 7-Zip: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "7-Zip could not create {}: {}",
            destination.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// Every entry's path (folders included), as 7-Zip lists them.
pub fn list_files(archive: &Path) -> Result<Vec<String>, String> {
    let output = command()
        .arg("l")
        .arg("-slt")
        .arg("-ba")
        .arg("-spd")
        .arg("-p")
        .arg(archive)
        .output()
        .map_err(|e| format!("Failed to start 7-Zip: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "7-Zip could not list {}: {}",
            archive.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.strip_prefix("Path = "))
        .map(str::to_string)
        .collect())
}

/// How many entries an archive has and their total unpacked size, as 7-Zip
/// lists them.
pub fn list_stats(archive: &Path) -> Result<(usize, u64), String> {
    let output = command()
        .arg("l")
        .arg("-slt")
        .arg("-ba")
        .arg("-spd")
        .arg("-p")
        .arg(archive)
        .output()
        .map_err(|e| format!("Failed to start 7-Zip: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "7-Zip could not list {}: {}",
            archive.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let entries = text
        .lines()
        .filter(|line| line.starts_with("Path = "))
        .count();
    let size = text
        .lines()
        .filter_map(|line| line.strip_prefix("Size = "))
        .filter_map(|n| n.trim().parse::<u64>().ok())
        .fold(0u64, u64::saturating_add);
    Ok((entries, size))
}

/// The repository root in debug builds (the sidecars' dev location);
/// release builds look beside the executable only, and carry no source path.
fn dev_root() -> PathBuf {
    #[cfg(debug_assertions)]
    {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }
    #[cfg(not(debug_assertions))]
    {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
            .unwrap_or_default()
    }
}
