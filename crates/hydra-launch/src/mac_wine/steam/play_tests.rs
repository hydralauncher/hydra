use super::super::super::runtime::tests::Folder;
use super::*;

fn manifest(app: &str, name: &str, state: &str, build: &str) -> String {
    format!(
        "\"AppState\"\n{{\n\t\"appid\"\t\t\"{app}\"\n\t\"StateFlags\"\t\t\"{state}\"\n\
         \t\"installdir\"\t\t\"{name}\"\n\t\"buildid\"\t\t\"{build}\"\n}}\n"
    )
}

fn write(path: PathBuf, text: &str) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    path.canonicalize().unwrap()
}

fn client(folder: &Folder) -> Client {
    let client = Client {
        folder: folder.0.canonicalize().unwrap().join("steam-client"),
        managed: true,
    };
    std::fs::create_dir_all(client.steam_folder()).unwrap();
    client
}

/// A game in a folder of its own, as steamcmd leaves it.
fn alone(folder: &Folder, app: &str) -> PathBuf {
    let game = folder.0.join("a game");
    let redistributables = manifest("228980", "Steamworks Shared", "4", "1");
    let place = game.join("steamapps");
    write(place.join("appmanifest_228980.acf"), &redistributables);
    let text = manifest(app, "Real Name", "4", "7");
    write(place.join(format!("appmanifest_{app}.acf")), &text);
    write(game.join("bin/game.exe"), "")
}

#[test]
fn finds_what_steam_installed() {
    let folder = Folder::new();
    let client = client(&folder);
    let steam = client.steam_folder();
    let find = |program: &Path| find_in(program, Some(&steam));

    let program = alone(&folder, "12");
    let found = find(&program).unwrap();
    assert_eq!(
        (&*found.app, &*found.name, found.in_library),
        ("12", "Real Name", false)
    );
    assert_eq!(found.folder, program.ancestors().nth(2).unwrap());

    // in the library of Hydra's Steam, and in another one
    for (library, ours) in [
        (steam.clone(), true),
        (folder.0.join("disk/Library"), false),
    ] {
        let apps = library.join("steamapps");
        let game = write(apps.join("common/Some Game/x/game.exe"), "");
        assert_eq!(find(&game), None, "nothing says what it is");
        // an update waits: Steam does it in its own library
        let text = manifest("34", "some game", "6", "1");
        write(apps.join("appmanifest_34.acf"), &text);
        assert_eq!(find(&game).is_some(), ours);
        let text = manifest("34", "some game", "4", "1");
        write(apps.join("appmanifest_34.acf"), &text);
        let found = find(&game).unwrap();
        assert_eq!((&*found.app, found.in_library), ("34", ours));
    }

    // no game of Steam's, or one that can't be told
    let other = write(folder.0.join("other/game.exe"), "");
    assert_eq!(find(&other), None);
    for (app, name) in [("../1", "a"), ("1", "../a"), ("1", ""), ("", "a")] {
        let folder = Folder::new();
        let place = folder.0.join("g/steamapps/appmanifest_1.acf");
        write(place, &manifest(app, name, "4", "1"));
        let game = write(folder.0.join("g/game.exe"), "");
        assert_eq!(find(&game), None, "{app} {name}");
    }
}

#[test]
fn a_game_is_in_the_library_only_while_it_runs() {
    let folder = Folder::new();
    let client = client(&folder);
    let game = find_in(&alone(&folder, "12"), None).unwrap();
    let apps = client.steam_folder().join("steamapps");
    let (link, copy) = (
        apps.join("common/Real Name"),
        apps.join("appmanifest_12.acf"),
    );
    let note = client.folder.join("playing");
    let enter = || Library::enter(&client, &game, Path::new("/p"));

    let library = enter().unwrap();
    assert_eq!(std::fs::read_link(&link).unwrap(), game.folder);
    let text = std::fs::read_to_string(&note).unwrap();
    let place = game.folder.display();
    assert_eq!(text, format!("/p\n12\nReal Name\n{place}\n"));
    assert_eq!(enter().err(), Some(SteamProblem::Busy.into()));
    // Steam updated the game
    std::fs::write(&copy, manifest("12", "Real Name", "4", "8")).unwrap();
    drop(library);
    let left = |path: &Path| path.symlink_metadata().is_ok();
    assert!(!left(&link) && !left(&copy) && !left(&note));
    assert!(game.folder.join("bin/game.exe").is_file());
    let kept = std::fs::read_to_string(&game.manifest).unwrap();
    assert_eq!(field(&kept, "buildid").as_deref(), Some("8"));

    // half an update stays out of the game's folder
    let library = enter().unwrap();
    std::fs::write(&copy, manifest("12", "Real Name", "1026", "9")).unwrap();
    drop(library);
    let kept = std::fs::read_to_string(&game.manifest).unwrap();
    assert_eq!(field(&kept, "buildid").as_deref(), Some("8"));

    // a crash: the next start takes out what was left
    drop(enter().unwrap().guest.take());
    assert!(left(&link) && left(&copy) && left(&note));
    drop(enter().unwrap());
    assert!(!left(&link) && !left(&copy) && !left(&note));

    // what isn't Hydra's stays
    std::fs::create_dir(&link).unwrap();
    assert!(matches!(enter(), Err(Failure::Broken(_))));
    assert!(link.is_dir());
    std::fs::write(&note, &text).unwrap();
    tidy(&apps, &client.folder);
    assert!(link.is_dir() && !left(&note));
}

#[test]
fn tells_the_game_from_its_installers() {
    let line = |app: &str, what: &str| {
        format!("[2026-12-27 10:00:00] GameAction [AppID {app}, ActionID 1] : {what}\n")
    };
    let task = |name: &str| line("12", &format!("LaunchApp changed task to {name} with \"\""));
    let see = |log: &str| step(log, "12", Some("4"));
    assert_eq!(see(""), Step::Starts);
    assert_eq!(see(&task("RunningInstallScript")), Step::Prepares);
    assert_eq!(see(&task("SynchronizingCloud")), Step::Prepares);
    assert_eq!(see(&task("CreatingProcess")), Step::Starts);
    assert_eq!(
        step(&task("CreatingProcess"), "12", Some("1026")),
        Step::Updates
    );
    let asks = line(
        "12",
        "LaunchApp waiting for user response to ShowEula \"12_eula_0\"",
    );
    assert_eq!(see(&asks), Step::Asks("ShowEula".into()));
    // the answer, then the installers again
    let after = asks.clone() + &task("RunningInstallScript");
    assert_eq!(see(&after), Step::Prepares);
    assert_eq!(see(&(after + &task("Completed"))), Step::Runs);
    let added = |app: &str| format!("Game process added : AppID {app} \"x\", ProcID 5\n");
    assert_eq!(see(&added("12")), Step::Runs);
    // another game, whose number begins alike
    assert_eq!(see(&added("123")), Step::Starts);
    assert_eq!(
        see(&line("123", "LaunchApp changed task to Completed")),
        Step::Starts
    );
}

const LOGIN: Window = (1, false);
/// Steam's log about its pages says nothing.
const SILENT: Eulas = Eulas {
    asked: 0,
    accepted: 0,
};

/// The last of some seconds that look the same.
fn look(licence: &mut Licence, lines: usize, eulas: Eulas, windows: &[Window], times: u32) -> Next {
    let all = (0..times).map(|_| licence.look(lines, eulas, windows, 300));
    all.last().unwrap()
}

#[test]
fn asks_again_after_a_licence_that_steam_forgot() {
    const LICENCE: Window = (2, true);
    let mut licence = Licence::default();
    let mut look =
        |lines, windows: &[Window], times| self::look(&mut licence, lines, SILENT, windows, times);
    assert_eq!(look(5, &[LOGIN, LICENCE], 100), Next::Wait);
    // minimized: not answered yet
    assert_eq!(look(5, &[LOGIN, (2, false)], 100), Next::Wait);
    assert_eq!(look(5, &[LOGIN], FORGOTTEN - 1), Next::Wait);
    assert_eq!(look(5, &[LOGIN], 1), Next::AskAgain);
    // another licence comes, and that start is lost too
    assert_eq!(look(6, &[LOGIN, (3, true)], 50), Next::Wait);
    let lost = Next::Stop(SteamProblem::Licence);
    assert_eq!(look(6, &[LOGIN], FORGOTTEN), lost);

    // a licence whose window can't be found
    let mut licence = Licence::default();
    assert_eq!(licence.look(5, SILENT, &[LOGIN], 1), Next::Wait);
    assert_eq!(licence.look(5, SILENT, &[LOGIN], 1), lost);
}

#[test]
fn reads_the_answer_to_a_licence() {
    let line = |what: &str| format!("[18:04:37] SteamUI: INFO: {what}\n");
    let asked = line("LaunchGameAction: OnGameActionUserRequest: 12 LaunchApp ShowEula")
        + &line("prompt for eula 12_eula_0");
    let see = |log: &str| {
        let Eulas { asked, accepted } = Eulas::of(log, "12");
        (asked, accepted)
    };
    assert_eq!(see(""), (0, 0));
    assert_eq!(see(&asked), (1, 0));
    // the first of two
    let one = asked + &line("accepted eula 12_eula_0") + &line("prompt for eula 12_eula_1");
    assert_eq!(see(&one), (2, 0));
    assert_eq!(see(&(one + &line("eulas complete 12_eula_1"))), (2, 1));
    // other games
    assert_eq!(see(&line("eulas complete 123_eula_0")), (0, 0));
    assert_eq!(see(&line("eulas complete 512_eula_0")), (0, 0));
}

#[test]
fn an_accepted_licence_starts_the_game_once_more() {
    const ASKS: Eulas = Eulas {
        asked: 1,
        accepted: 0,
    };
    const ACCEPTED: Eulas = Eulas {
        asked: 1,
        accepted: 1,
    };
    // the store comes up, while the licence is there or after it
    let store: [Window; 3] = [LOGIN, (2, true), (3, true)];
    let mut licence = Licence::default();
    let mut look = |lines, eulas, windows: &[Window], times| {
        self::look(&mut licence, lines, eulas, windows, times)
    };
    assert_eq!(look(5, ASKS, &store[..2], 100), Next::Wait);
    assert_eq!(look(5, ASKS, &store, 1), Next::Wait);
    assert_eq!(look(5, ACCEPTED, &store, GOES_ON - 1), Next::Wait);
    assert_eq!(look(5, ACCEPTED, &store, 1), Next::AskAgain);
    // only once, whatever is on the screen
    assert_eq!(look(5, ACCEPTED, &[LOGIN], ASKED_WAIT - 1), Next::Wait);
    let failed = Next::Stop(SteamProblem::NotStarted);
    assert_eq!(look(5, ACCEPTED, &store, 1), failed);

    // the next start asks for another one, which is accepted and forgotten
    let mut licence = Licence::default();
    assert_eq!(
        self::look(&mut licence, 5, ACCEPTED, &store, GOES_ON),
        Next::AskAgain
    );
    let mut look = |eulas, times| self::look(&mut licence, 6, eulas, &store, times);
    assert_eq!(look(ACCEPTED, 100), Next::Wait);
    let again = Eulas {
        asked: 2,
        accepted: 2,
    };
    assert_eq!(look(again, GOES_ON), Next::Stop(SteamProblem::Licence));

    // cancelled: the windows go, and nothing was accepted
    let mut licence = Licence::default();
    let mut look = |windows: &[Window], times| self::look(&mut licence, 5, ASKS, windows, times);
    assert_eq!(look(&store[..2], 100), Next::Wait);
    assert_eq!(look(&[LOGIN], FORGOTTEN - 1), Next::Wait);
    assert_eq!(look(&[LOGIN], 1), Next::Stop(SteamProblem::Cancelled));
}

#[test]
fn an_update_may_take_as_long_as_it_wants() {
    let last = |step: Step, seconds: u32| {
        let mut patience = Patience::default();
        let all = (0..seconds).map(|_| patience.next(&step, 0, &mut Eulas::default, &Vec::new));
        all.last().unwrap()
    };
    let slow = Next::Stop(SteamProblem::NotStarted);
    assert_eq!(last(Step::Updates, 100_000), Next::Wait);
    assert_eq!(last(Step::Starts, START_WAIT - 1), Next::Wait);
    assert_eq!(last(Step::Starts, START_WAIT), slow);
    assert_eq!(last(Step::Prepares, PREPARE_WAIT - 1), Next::Wait);
    assert_eq!(last(Step::Prepares, PREPARE_WAIT), slow);
    let other = Step::Asks("ShowInterstitials".into());
    assert_eq!(last(other, LICENCE_WAIT - 1), Next::Wait);
}

#[test]
fn only_the_game_gets_its_renderers() {
    let set = |name: &str, value: &str| (name.to_string(), value.to_string());
    let given = vec![set("WINEDLLPATH_PREPEND", "/r/a:/r/b"), set("X", "1")];
    let game = for_the_game(Path::new("/g/a game"), given.clone());
    let apps = set("WINEDLLPATH_PREPEND_APPS", "/g/a game=/r/a:/r/b");
    assert_eq!(game, [apps, set("X", "1")]);
    // Wine can't read such a name, and the game needs its renderers
    assert_eq!(for_the_game(Path::new("/g/a=b"), given.clone()), given);
    let none = vec![set("WINEDLLPATH_PREPEND", "")];
    assert_eq!(for_the_game(Path::new("/g"), none.clone()), none);
}
