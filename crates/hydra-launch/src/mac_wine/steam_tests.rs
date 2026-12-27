pub(super) use super::super::runtime::tests::Folder;
use super::*;

pub(super) fn client(folder: &Folder) -> Client {
    client_of(folder, "ana")
}

fn client_of(folder: &Folder, user: &str) -> Client {
    let client = Client {
        folder: folder.0.join("steam-client"),
        managed: true,
    };
    let home = client.home();
    for path in ["Steam/logs", "Common Files/Steam"] {
        std::fs::create_dir_all(home.join(X86).join(path)).unwrap();
    }
    // as Wine makes them; a wrong choice finds a folder to link to
    for user in ["Public", "Default", user] {
        let folder = home.join("drive_c/users").join(user);
        std::fs::create_dir_all(folder.join(LOGIN)).unwrap();
    }
    std::fs::write(home.join(X86).join("Steam/steam.exe"), "").unwrap();
    std::fs::write(client.registry(0), "x").unwrap();
    client
}

fn process(program: PathBuf) -> WineProcess {
    WineProcess {
        pid: 1,
        program,
        cwd: PathBuf::new(),
        system: false,
    }
}

#[test]
fn an_unfinished_installation_does_not_count() {
    let folder = Folder::new();
    let client = client(&folder);
    assert!(client.is_installed());
    std::fs::write(client.unfinished(), "").unwrap();
    assert!(!client.is_installed());
}

#[test]
fn sees_whether_steam_remembers_somebody() {
    let registry = |name: &str| {
        format!(
            "WINE REGISTRY Version 2\n\n[Software\\\\Valve] 1\n\"AutoLoginUser\"=\"no\"\n\n\
             [Software\\\\Valve\\\\Steam] 2\n#time=1\n{name}\"Language\"=\"english\"\n\n\
             [Software\\\\Valve\\\\Steam\\\\Users] 3\n\"AutoLoginUser\"=\"no\"\n"
        )
    };
    assert!(names_a_user(&registry("\"AutoLoginUser\"=\"ana\"\n")));
    assert!(!names_a_user(&registry("\"AutoLoginUser\"=\"\"\n")));
    assert!(!names_a_user(&registry("")));
    let folder = Folder::new();
    assert!(!client(&folder).remembers_a_user());
}

#[test]
fn links_the_client_and_leaves_an_own_steam_alone() {
    let folder = Folder::new();
    let client = client(&folder);
    let game = folder.0.join("game");
    // what an earlier program left empty is no Steam
    std::fs::create_dir_all(game.join(X86).join("Steam")).unwrap();
    client.link_folders(&game).unwrap();
    client.link_folders(&game).unwrap();
    assert!(game.join(X86).join("Steam/steam.exe").is_file());
    let local = game.join("drive_c/users/ana/AppData/Local/Steam");
    assert!(local.read_link().unwrap().starts_with(client.home()));

    let other = folder.0.join("other");
    let own = other.join(X86).join("Steam");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("steam.exe"), "own").unwrap();
    let refused = client.link_folders(&other);
    assert_eq!(refused, Err(SteamProblem::OwnCopy.into()));
    assert_eq!(std::fs::read(own.join("steam.exe")).unwrap(), b"own");
}

/// The disk's order of names is none that a test can choose, so there are
/// users that sort before and after `Default`, and enough of them that the
/// disk has some on either side too.
const USERS: [&str; 12] = [
    "ana", "Ana", "bia", "carla", "davi", "eva", "joao", "maria", "rui", "teo", "vera", "zoe",
];

#[test]
fn the_login_is_linked_for_the_user() {
    for user in USERS {
        let folder = Folder::new();
        let client = client_of(&folder, user);
        assert_eq!(client.windows_user().as_deref(), Some(user));
        let game = folder.0.join("game");
        client.link_folders(&game).unwrap();
        let users = game.join("drive_c/users");
        assert!(users.join(user).join(LOGIN).read_link().is_ok(), "{user}");
        for nobody in ["Default", "Public"] {
            let wrong = users.join(nobody).join(LOGIN);
            assert!(wrong.symlink_metadata().is_err(), "{user}, {nobody}");
        }
    }
}

/// A prefix as Hydra left it when it took `Default` for the user, after a
/// start in which Steam asked to sign in.
fn linked_wrongly(client: &Client, prefix: &Path) -> PathBuf {
    let users = prefix.join("drive_c/users");
    let (wrong, own) = (
        users.join("Default").join(LOGIN),
        users.join("ana").join(LOGIN),
    );
    std::fs::create_dir_all(wrong.parent().unwrap()).unwrap();
    let shared = client.home().join("drive_c/users/Default").join(LOGIN);
    std::os::unix::fs::symlink(shared, &wrong).unwrap();
    std::fs::create_dir_all(own.join("htmlcache")).unwrap();
    std::fs::write(own.join("local.vdf"), "made by the fault").unwrap();
    own
}

#[test]
fn a_prefix_that_was_linked_wrongly_is_put_right() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new();
    let client = client(&folder);
    let game = folder.0.join("game");
    let own = linked_wrongly(&client, &game);
    client.link_folders(&game).unwrap();
    client.link_folders(&game).unwrap();
    let shared = client.home().join("drive_c/users/ana").join(LOGIN);
    assert_eq!(own.read_link().unwrap(), shared);
    let wrong = game.join("drive_c/users/Default").join(LOGIN);
    assert!(wrong.symlink_metadata().is_err());
    let aside = own.with_file_name(format!("{ASIDE}1"));
    let kept = std::fs::read_to_string(aside.join("local.vdf")).unwrap();
    assert_eq!(kept, "made by the fault");
    let mode = std::fs::metadata(&aside).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    // the client's own folders are as they were
    assert!(
        client
            .home()
            .join("drive_c/users/Default")
            .join(LOGIN)
            .is_dir()
    );

    // without the fault's link, the folder is the user's own
    let other = folder.0.join("other");
    let own = linked_wrongly(&client, &other);
    std::fs::remove_file(other.join("drive_c/users/Default").join(LOGIN)).unwrap();
    let refused = client.link_folders(&other);
    assert_eq!(refused, Err(SteamProblem::OwnCopy.into()));
    assert!(own.join("local.vdf").is_file());
}

#[test]
fn removing_the_client_takes_wrong_links_and_their_login_too() {
    let folder = Folder::new();
    let client = client(&folder);
    let game = folder.0.join("game");
    let own = linked_wrongly(&client, &game);
    client.remember_linked(&game).unwrap();
    remove(&client, None).unwrap();
    let wrong = game.join("drive_c/users/Default").join(LOGIN);
    assert!(wrong.symlink_metadata().is_err());
    let left = std::fs::read_dir(own.parent().unwrap()).unwrap();
    assert_eq!(left.count(), 0);
}

#[test]
fn only_the_user_can_read_the_login() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new();
    let client = client(&folder);
    let open = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(&client.folder, open).unwrap();
    client.keep_private().unwrap();
    let mode = std::fs::metadata(&client.folder).unwrap().permissions();
    assert_eq!(mode.mode() & 0o777, 0o700);
}

#[test]
fn removes_the_client_and_its_links_only() {
    let folder = Folder::new();
    let client = client(&folder);
    // as Wine links a prefix to the whole disk
    let disk = folder.0.join("disk");
    std::fs::create_dir_all(&disk).unwrap();
    std::fs::write(disk.join("file"), "mine").unwrap();
    std::os::unix::fs::symlink(&disk, client.home().join("z:")).unwrap();
    let (linked, own) = (folder.0.join("linked"), folder.0.join("own"));
    let program = own.join(X86).join("Steam/steam.exe");
    std::fs::create_dir_all(program.parent().unwrap()).unwrap();
    std::fs::write(&program, "own").unwrap();
    for prefix in [&linked, &linked, &own] {
        client.remember_linked(prefix).unwrap();
    }
    assert_eq!(client.linked(), [linked.clone(), own.clone()]);
    client.link_folders(&linked).unwrap();
    std::fs::write(linked.join(LINK_STAMP), "x").unwrap();
    std::fs::write(linked.join("drive_c/save"), "mine").unwrap();

    remove(&client, None).unwrap();
    assert!(!client.folder.exists());
    for file in client.shared_folders().into_iter().flatten() {
        assert!(linked.join(&file).symlink_metadata().is_err(), "{file}");
    }
    let steam = linked.join(X86).join("Steam");
    assert!(steam.symlink_metadata().is_err());
    assert!(!linked.join(LINK_STAMP).exists());
    for (file, text) in [
        (linked.join("drive_c/save"), "mine"),
        (disk.join("file"), "mine"),
        (program, "own"),
    ] {
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }
    // nothing is left to remove
    remove(&client, None).unwrap();
}

#[test]
fn removes_no_client_that_runs_or_was_chosen() {
    let folder = Folder::new();
    let mut client = client(&folder);
    let running = client.lock_file().unwrap();
    FileExt::try_lock_exclusive(&running).unwrap();
    assert_eq!(remove(&client, None), Err(SteamProblem::Busy.into()));
    assert!(client.is_installed());
    drop(running);
    client.managed = false;
    assert!(remove(&client, None).is_err());
    assert!(client.is_installed());
}

#[test]
fn tells_the_client_from_games_in_its_library() {
    let folder = Folder::new();
    let client = client(&folder);
    let steam = client.home().join(X86).join("Steam");
    assert!(client.runs(&process(steam.join("steam.exe"))));
    assert!(client.runs(&process(steam.join("bin/cef/steamwebhelper.exe"))));
    let game = steam.join("steamapps/common/Game/game.exe");
    assert!(!client.runs(&process(game)));
    assert!(!client.runs(&process(folder.0.join("game/steam.exe"))));
    let mut wine = process(client.home().join("drive_c/windows/system32/services.exe"));
    wine.system = true;
    assert!(!client.runs(&wine));
}

/// The lock of `lockf`, which runs the client, is the one looked at.
#[test]
fn one_client_at_a_time() {
    let folder = Folder::new();
    let client = client(&folder);
    assert_eq!(client.holder(), Holder::Nobody);
    let game = folder.0.join("game");
    std::fs::create_dir_all(&game).unwrap();
    std::fs::write(
        client.folder.join("running"),
        format!("{}\n", game.display()),
    )
    .unwrap();
    let hold = |seconds: &str| {
        let mut command = std::process::Command::new("/usr/bin/lockf");
        command.args(["-k", "-t", "0"]);
        command.arg(client.folder.join("lock"));
        command.args(["/bin/sleep", seconds]).spawn().unwrap()
    };
    let mut first = hold("30");
    let deadline = Instant::now() + Duration::from_secs(10);
    while client.holder() == Holder::Nobody && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(client.holder(), Holder::Prefix(game));
    assert_eq!(hold("0").wait().unwrap().code(), Some(75));
    // lockf's own child keeps the lock, as the client does
    let children = std::process::Command::new("/usr/bin/pkill")
        .args(["-P", &first.id().to_string()])
        .status();
    assert!(children.unwrap().success());
    first.wait().unwrap();
    assert_eq!(client.holder(), Holder::Nobody);
}

#[test]
fn runs_only_the_installer_that_was_checked() {
    let refused = check_installer(b"MZ something else");
    assert_eq!(refused, Err(SteamProblem::Changed.into()));
}

/// The same client as the runtime's own script installs:
/// `HYDRA_STEAM_SCRIPT=<tools/wine/steam.sh>`.
#[test]
#[ignore = "needs tools/wine"]
fn agrees_with_the_reference_script() {
    let script = std::env::var_os("HYDRA_STEAM_SCRIPT").expect("HYDRA_STEAM_SCRIPT");
    let script = std::fs::read_to_string(script).unwrap();
    let script = script.replace("'\"$SERVICE\"", SERVICE);
    for text in [
        INSTALLER,
        INSTALLER_SHA256,
        READY_LINE,
        SERVICE,
        SC,
        SERVICE_PROGRAM,
        WAIT_VARIABLE,
    ]
    .iter()
    .chain(&KEYS)
    {
        assert!(script.contains(text), "{text}");
    }
}
