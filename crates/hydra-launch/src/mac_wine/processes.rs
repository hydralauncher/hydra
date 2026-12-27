//! Wine processes as macOS shows them: the prefix each one runs in and the
//! Windows program it is.
//!
//! A Wine process rewrites its arguments to the Windows command line and
//! keeps its environment, so both come from `KERN_PROCARGS2`. The server is
//! told by its working folder, which Wine names after the prefix folder's
//! device and inode. Everything here only reads.

use std::path::{Component, Path, PathBuf};

use crate::processes::ProcessInfo;

/// A Wine process of a prefix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WineProcess {
    pub pid: u32,
    /// The program as a macOS path; a name alone when it can't be placed.
    pub program: PathBuf,
    pub cwd: PathBuf,
    /// One of Wine's own programs (`C:\windows\...`).
    pub system: bool,
}

/// The arguments and the environment of a process of this user.
fn arguments_and_environment(pid: u32) -> Option<(Vec<String>, Vec<String>)> {
    let mut name = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid as libc::c_int];
    let mut size: libc::size_t = 0;
    // SAFETY: sysctl with a valid name; the first call only asks for the size,
    // the second writes at most `size` bytes into the buffer.
    let bytes = unsafe {
        if libc::sysctl(
            name.as_mut_ptr(),
            3,
            std::ptr::null_mut(),
            &mut size,
            std::ptr::null_mut(),
            0,
        ) != 0
        {
            return None;
        }
        let mut bytes = vec![0_u8; size];
        if libc::sysctl(
            name.as_mut_ptr(),
            3,
            bytes.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        ) != 0
        {
            return None;
        }
        bytes.truncate(size);
        bytes
    };
    parse_arguments(&bytes)
}

/// The count, the executable's path, padding, the arguments, then the
/// environment. Wine pads the arguments it rewrote with zeros.
fn parse_arguments(bytes: &[u8]) -> Option<(Vec<String>, Vec<String>)> {
    let count = i32::from_ne_bytes(bytes.get(..4)?.try_into().ok()?);
    let count = usize::try_from(count).ok()?;
    let mut strings = bytes[4..]
        .split(|byte| *byte == 0)
        .map(|s| String::from_utf8_lossy(s).into_owned());
    strings.next()?;
    let mut strings = strings.skip_while(String::is_empty);
    let arguments: Vec<String> = strings.by_ref().take(count).collect();
    let environment = strings.filter(|s| !s.is_empty()).collect();
    Some((arguments, environment))
}

/// Whether the executable is Wine's loader (every Windows program runs in
/// it), told by its name: `wine`, `wine64`, `wine-preloader`.
fn is_loader(exe: &str) -> bool {
    exe.rsplit('/')
        .next()
        .is_some_and(|name| name.starts_with("wine") && name != "wineserver")
}

/// Fills in the prefix and the Windows program of a Wine process.
pub(crate) fn inspect(info: &mut ProcessInfo) {
    if !info.exe.as_deref().is_some_and(is_loader) {
        return;
    }
    let Some((arguments, environment)) = arguments_and_environment(info.pid) else {
        return;
    };
    // Wine leaves the argument count as it was, so without padding the count
    // can reach into the environment
    let prefix = environment
        .iter()
        .chain(arguments.iter().skip(1))
        .find_map(|entry| entry.strip_prefix("WINEPREFIX="))
        .filter(|prefix| !prefix.is_empty());
    let Some(prefix) = prefix else { return };
    let prefix = canonical(Path::new(prefix));
    let cwd = PathBuf::from(info.cwd.as_deref().unwrap_or_default());
    info.pe_executable_path = program_argument(&arguments)
        .map(|program| program_path(&prefix, &cwd, program))
        .map(|program| program.to_string_lossy().into_owned());
    info.wine_prefix_path = Some(prefix.to_string_lossy().into_owned());
}

/// The program among the arguments. Until Wine has become the program, it is
/// the one after the loader.
fn program_argument(arguments: &[String]) -> Option<&String> {
    let first = arguments.first()?;
    arguments
        .get(1)
        .filter(|_| first.starts_with('/') && is_loader(first))
        .or(Some(first))
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// A Windows (or macOS) path of a program as a macOS path, by the prefix's
/// drives. A program may be named without its `.exe`.
fn program_path(prefix: &Path, cwd: &Path, program: &str) -> PathBuf {
    let plain = program
        .strip_prefix(r"\\?\")
        .or_else(|| program.strip_prefix(r"\??\"))
        .unwrap_or(program);
    let path = if let Some(unix) = plain.strip_prefix(r"unix\") {
        PathBuf::from(unix.replace('\\', "/"))
    } else if plain.starts_with('/') {
        PathBuf::from(plain)
    } else if let [letter, b':', ..] = plain.as_bytes()
        && letter.is_ascii_alphabetic()
    {
        let drive = format!("{}:", char::from(letter.to_ascii_lowercase()));
        prefix
            .join("dosdevices")
            .join(drive)
            .join(plain[2..].replace('\\', "/").trim_start_matches('/'))
    } else {
        cwd.join(plain.replace('\\', "/"))
    };
    if path.exists() {
        return canonical(&path);
    }
    let mut with_extension = path.clone().into_os_string();
    with_extension.push(".exe");
    let with_extension = PathBuf::from(with_extension);
    if with_extension.exists() {
        canonical(&with_extension)
    } else {
        path
    }
}

/// The Windows processes running in the prefix.
pub fn in_prefix(list: &[ProcessInfo], prefix: &Path) -> Vec<WineProcess> {
    let prefix = canonical(prefix);
    let windows = canonical(&prefix.join("drive_c/windows"));
    list.iter()
        .filter(|p| {
            p.wine_prefix_path
                .as_deref()
                .is_some_and(|other| Path::new(other) == prefix)
        })
        .map(|p| {
            let program = PathBuf::from(p.pe_executable_path.as_deref().unwrap_or(&p.name));
            WineProcess {
                pid: p.pid,
                system: starts_with_ignoring_case(&program, &windows),
                program,
                cwd: PathBuf::from(p.cwd.as_deref().unwrap_or_default()),
            }
        })
        .collect()
}

/// The prefix's server: its pid and its binary.
pub fn server_of(list: &[ProcessInfo], prefix: &Path) -> Option<(u32, PathBuf)> {
    use std::os::unix::fs::MetadataExt;
    let metadata = std::fs::metadata(prefix).ok()?;
    // Wine: server-<device>-<inode>, both in hexadecimal
    let folder = format!("server-{:x}-{:x}", metadata.dev(), metadata.ino());
    list.iter()
        .find(|p| {
            let named = |path: &Option<String>, wanted: &str| {
                path.as_deref()
                    .and_then(|path| path.rsplit('/').next())
                    .is_some_and(|name| name == wanted)
            };
            named(&p.exe, "wineserver") && named(&p.cwd, &folder)
        })
        .map(|p| (p.pid, PathBuf::from(p.exe.as_deref().unwrap_or_default())))
}

pub(crate) fn starts_with_ignoring_case(path: &Path, folder: &Path) -> bool {
    let mut path = path.components();
    folder.components().all(|wanted| {
        path.next().is_some_and(|found| {
            found == wanted
                || matches!((found, wanted), (Component::Normal(a), Component::Normal(b))
                    if a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase())
        })
    })
}

fn is_redistributable(program: &Path) -> bool {
    program
        .components()
        .any(|part| part.as_os_str().eq_ignore_ascii_case("_CommonRedist"))
}

pub(crate) fn same_path(a: &Path, b: &Path) -> bool {
    a.components().count() == b.components().count() && starts_with_ignoring_case(a, b)
}

/// The processes of `list` that run the game: its program or one of the
/// `tracked` ones, or any other program started from the game's own folder
/// (a launcher's game). `folder` is None when the folder isn't the game's.
/// What Steam installs along with a game lies in that folder too, but nobody
/// plays it.
pub fn of_game<'a>(
    list: &'a [WineProcess],
    programs: &[PathBuf],
    folder: Option<&Path>,
    ignored: &[PathBuf],
) -> Vec<&'a WineProcess> {
    let programs: Vec<PathBuf> = programs.iter().map(|p| canonical(p)).collect();
    let ignored: Vec<PathBuf> = ignored.iter().map(|p| canonical(p)).collect();
    let folder = folder.map(canonical);
    list.iter()
        .filter(|process| {
            if programs.iter().any(|p| same_path(&process.program, p)) {
                return true;
            }
            !process.system
                && !is_redistributable(&process.program)
                && !ignored.iter().any(|p| same_path(&process.program, p))
                && folder.as_deref().is_some_and(|folder| {
                    starts_with_ignoring_case(&process.program, folder)
                        || starts_with_ignoring_case(&process.cwd, folder)
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(count: i32, strings: &[&str]) -> Vec<u8> {
        let mut bytes = count.to_ne_bytes().to_vec();
        bytes.extend(strings.join("\0").into_bytes());
        bytes.push(0);
        bytes
    }

    #[test]
    fn reads_arguments_and_the_environment_after_wines_padding() {
        let bytes = block(
            3,
            &[
                "/r/wine",
                "",
                "",
                r"C:\a b\g.exe",
                "-x",
                "",
                "",
                "",
                "HOME=/h",
                "WINEPREFIX=/p é",
            ],
        );
        let (arguments, environment) = parse_arguments(&bytes).unwrap();
        assert_eq!(arguments[..2], [r"C:\a b\g.exe", "-x"]);
        assert_eq!(environment, ["HOME=/h", "WINEPREFIX=/p é"]);
        assert_eq!(parse_arguments(&[1, 0]), None);
        assert_eq!(parse_arguments(&(-1_i32).to_ne_bytes()), None);
    }

    #[test]
    fn reads_its_own_process() {
        let (arguments, environment) = arguments_and_environment(std::process::id()).unwrap();
        assert_eq!(arguments.first(), std::env::args().next().as_ref());
        assert!(environment.iter().any(|entry| entry.starts_with("PATH=")));
    }

    #[test]
    fn tells_the_loader() {
        assert!(is_loader("/x/wine.app/Contents/MacOS/wine"));
        assert!(is_loader("/x/wine64-preloader"));
        assert!(!is_loader("/x/bin/wineserver"));
        assert!(!is_loader("/x/game"));
    }

    #[test]
    fn finds_the_program_before_and_after_wine_became_it() {
        let program = |arguments: &[&str]| {
            let arguments: Vec<String> = arguments.iter().map(|a| a.to_string()).collect();
            program_argument(&arguments).cloned()
        };
        assert_eq!(
            program(&["/r/bin/wine", "/g/a.exe", "-x"]).as_deref(),
            Some("/g/a.exe")
        );
        assert_eq!(program(&["/g/a.exe", "-x"]).as_deref(), Some("/g/a.exe"));
        assert_eq!(program(&["/r/bin/wine"]).as_deref(), Some("/r/bin/wine"));
        assert_eq!(program(&[]), None);
    }

    #[test]
    fn maps_windows_programs_through_the_drives() {
        let root = std::env::temp_dir().join(format!("hydra mac é {}", uuid::Uuid::new_v4()));
        let games = root.join("drive_c/Games");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::create_dir_all(root.join("dosdevices")).unwrap();
        std::os::unix::fs::symlink("../drive_c", root.join("dosdevices/c:")).unwrap();
        std::os::unix::fs::symlink("/", root.join("dosdevices/z:")).unwrap();
        std::fs::write(games.join("Jogo.exe"), "").unwrap();
        let wanted = games.join("Jogo.exe").canonicalize().unwrap();
        let find = |program: &str| program_path(&root, &games, program);
        assert_eq!(find(r"C:\Games\Jogo.exe"), wanted);
        assert_eq!(find(r"\\?\C:\Games\Jogo.exe"), wanted);
        assert_eq!(find("Jogo"), wanted);
        assert_eq!(find("Jogo.exe"), wanted);
        assert_eq!(find(&wanted.to_string_lossy()), wanted);
        let z = format!("Z:{}", wanted.to_string_lossy().replace('/', "\\"));
        assert_eq!(find(&z), wanted);
        assert_eq!(find("gone.exe"), games.join("gone.exe"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    fn process(pid: u32, program: &str, cwd: &str, system: bool) -> WineProcess {
        WineProcess {
            pid,
            program: program.into(),
            cwd: cwd.into(),
            system,
        }
    }

    #[test]
    fn finds_the_processes_of_a_game() {
        let list = [
            process(1, "/p/drive_c/G/Game.exe", "/", false),
            process(2, "/p/drive_c/G/bin/Real.exe", "/", false),
            process(3, "-dx11", "/p/drive_c/G/bin", false),
            process(
                4,
                "/p/drive_c/windows/system32/services.exe",
                "/p/drive_c/G",
                true,
            ),
            process(5, "/p/drive_c/Other/Launcher.exe", "/", false),
            process(6, "/p/drive_c/G/Setup.exe", "/p/drive_c/G", false),
            process(7, "/p/drive_c/G2/Game.exe", "/p/drive_c/G2", false),
            process(8, "/p/drive_c/G/_CommonRedist/vc.exe", "/", false),
        ];
        let pids = |programs: &[&str], folder: Option<&str>| -> Vec<u32> {
            let programs: Vec<PathBuf> = programs.iter().map(PathBuf::from).collect();
            of_game(
                &list,
                &programs,
                folder.map(Path::new),
                &["/p/drive_c/G/Setup.exe".into()],
            )
            .iter()
            .map(|p| p.pid)
            .collect()
        };
        assert_eq!(pids(&["/p/drive_c/g/GAME.EXE"], None), [1]);
        assert_eq!(
            pids(&["/p/drive_c/G/Game.exe"], Some("/p/drive_c/G")),
            [1, 2, 3]
        );
        assert_eq!(
            pids(
                &["/p/drive_c/G/Game.exe", "/p/drive_c/Other/Launcher.exe"],
                None
            ),
            [1, 5]
        );
    }

    #[test]
    fn tells_the_server_by_the_prefix_inode() {
        use std::os::unix::fs::MetadataExt;
        let prefix = std::env::temp_dir().join(format!("hydra-server-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&prefix).unwrap();
        let metadata = std::fs::metadata(&prefix).unwrap();
        let server = |pid, folder: String| ProcessInfo {
            pid,
            exe: Some("/r/bin/wineserver".into()),
            cwd: Some(format!("/private/tmp/.wine-501/{folder}")),
            ..ProcessInfo::default()
        };
        let mine = format!("server-{:x}-{:x}", metadata.dev(), metadata.ino());
        let other = format!("server-{:x}-{:x}", metadata.dev(), metadata.ino() + 1);
        let list = [server(1, other), server(2, mine)];
        assert_eq!(
            server_of(&list, &prefix),
            Some((2, PathBuf::from("/r/bin/wineserver")))
        );
        assert_eq!(server_of(&list[..1], &prefix), None);
        std::fs::remove_dir(&prefix).unwrap();
    }
}
