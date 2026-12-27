use super::super::tests::{Folder, client};
use super::*;

const APP: &str = "4242";
const USER: &str = "77";
const SAVES: &str = "drive_c/users/ana/Saved Games/Game";

struct Bench {
    folder: Folder,
    client: Client,
}

impl Bench {
    fn new() -> Bench {
        let folder = Folder::new();
        let client = client(&folder);
        Bench { folder, client }
    }

    /// A game's prefix with these saves.
    fn prefix(&self, name: &str, saves: &[&str]) -> PathBuf {
        let prefix = self.folder.0.join(name);
        std::fs::create_dir_all(prefix.join(SAVES)).unwrap();
        for save in saves {
            std::fs::write(prefix.join(SAVES).join(save), name).unwrap();
        }
        prefix
    }

    fn place(&self) -> PathBuf {
        self.client
            .steam_folder()
            .join("userdata")
            .join(USER)
            .join(APP)
    }

    /// As before every start of Steam.
    fn start(&self, prefix: &Path) {
        let folder = Path::new("/nowhere");
        arrange(&self.client, prefix, Some(Game { app: APP, folder })).unwrap();
        let running = format!("{}\n", prefix.display());
        std::fs::write(self.client.folder.join("running"), running).unwrap();
    }

    /// Steam syncs: its record lists what the prefix has.
    fn sync(&self, files: &[(&str, &str)]) {
        std::fs::create_dir_all(self.place()).unwrap();
        std::fs::write(self.place().join(RECORD), record(files)).unwrap();
    }

    /// Steam quit by itself.
    fn finish(&self, prefix: &Path) {
        finished(&self.client, prefix);
    }

    /// The names in the record that Steam finds.
    fn handed(&self) -> Option<Vec<String>> {
        let files = read(&self.place().join(RECORD))?;
        Some(files.into_iter().map(|file| file.name).collect())
    }

    fn aside(&self) -> usize {
        let aside = self.client.folder.join("cloud/aside");
        std::fs::read_dir(aside).map_or(0, |list| list.count())
    }
}

fn record(files: &[(&str, &str)]) -> String {
    let files: String = files
        .iter()
        .map(|(root, name)| {
            format!(
                "\t\"{name}\"\n\t{{\n\t\t\"root\"\t\t\"{root}\"\n\t\t\"size\"\t\t\"9\"\n\t\t\"persiststate\"\t\t\"0\"\n\t}}\n"
            )
        })
        .collect();
    format!("\"{APP}\"\n{{\n\t\"ChangeNumber\"\t\t\"5\"\n{files}}}\n")
}

const ONE: (&str, &str) = ("9", "Game/1.sav");
const TWO: (&str, &str) = ("9", "Game/2.sav");

#[test]
fn reads_a_record() {
    let files = entries(&record(&[ONE, ("0", "a \\\\ b")])).unwrap();
    assert_eq!(files[0].name, "Game/1.sav");
    assert!(!files[0].in_remote && files[0].present);
    assert_eq!(files[1].name, "a \\ b");
    assert!(files[1].in_remote);
    let deleted = record(&[ONE]).replace("persiststate\"\t\t\"0", "persiststate\"\t\t\"2");
    assert!(!entries(&deleted).unwrap()[0].present);
    assert_eq!(entries(&record(&[])), Some(Vec::new()));
    for broken in [
        "",
        "nothing",
        "\"1\"\n{",
        "\"1\"\n{\n\"a\"\n{\n\"b\"\n{\n}\n}\n}",
        "\"1\" { \"a",
    ] {
        assert_eq!(entries(broken), None, "{broken}");
    }
}

#[test]
fn a_first_start_has_no_record() {
    let bench = Bench::new();
    let first = bench.prefix("first", &[]);
    bench.start(&first);
    assert_eq!(bench.handed(), None);
    // what Steam writes then is this prefix's
    std::fs::write(first.join(SAVES).join("1.sav"), "").unwrap();
    bench.sync(&[ONE]);
    bench.start(&first);
    assert_eq!(bench.handed(), Some(vec![ONE.1.into()]));
    assert_eq!(bench.aside(), 0);
}

#[test]
fn a_new_prefix_does_not_get_the_record_of_another() {
    let bench = Bench::new();
    let first = bench.prefix("first", &["1.sav", "2.sav"]);
    bench.start(&first);
    bench.sync(&[ONE, TWO]);
    // empty, and with some files that something else put there
    for (name, saves) in [("empty", &[][..]), ("some", &["1.sav"][..])] {
        let other = bench.prefix(name, saves);
        bench.start(&other);
        assert_eq!(bench.handed(), None, "{name}");
    }
    // Steam's own window, too
    bench.start(&first);
    assert_eq!(bench.handed().unwrap().len(), 2);
    let home = bench.client.home();
    std::fs::create_dir_all(home.join("drive_c/users/ana")).unwrap();
    arrange(&bench.client, &home, None).unwrap();
    assert_eq!(bench.handed(), None);
    // which leaves the first one's as it was
    std::fs::write(
        bench.client.folder.join("running"),
        home.display().to_string(),
    )
    .unwrap();
    bench.start(&first);
    assert_eq!(bench.handed().unwrap().len(), 2);
    assert_eq!(bench.aside(), 0);
}

#[test]
fn a_reset_or_copied_prefix_is_a_new_one() {
    let bench = Bench::new();
    let first = bench.prefix("first", &["1.sav", "2.sav"]);
    bench.start(&first);
    bench.sync(&[ONE, TWO]);
    std::fs::remove_dir_all(&first).unwrap();
    // even with some of the files
    bench.prefix("first", &["1.sav"]);
    bench.start(&first);
    assert_eq!(bench.handed(), None);

    bench.sync(&[ONE]);
    let copy = bench.prefix("copy", &["1.sav"]);
    let file = Path::new("drive_c/users/ana").join(IDENTITY);
    std::fs::create_dir_all(copy.join(&file).parent().unwrap()).unwrap();
    std::fs::copy(first.join(&file), copy.join(&file)).unwrap();
    bench.start(&copy);
    assert_eq!(bench.handed(), None);
    // moved: the same one
    let moved = bench.folder.0.join("moved");
    std::fs::rename(&first, &moved).unwrap();
    bench.start(&moved);
    assert_eq!(bench.handed(), Some(vec![ONE.1.into()]));
}

#[test]
fn a_save_that_the_user_deleted_reaches_the_cloud() {
    let bench = Bench::new();
    let first = bench.prefix("first", &["1.sav", "2.sav"]);
    bench.start(&first);
    bench.sync(&[ONE, TWO]);
    bench.finish(&first);
    std::fs::remove_file(first.join(SAVES).join("2.sav")).unwrap();
    bench.start(&first);
    assert_eq!(bench.handed().unwrap().len(), 2);
    bench.finish(&first);
    // but never all of them
    std::fs::remove_file(first.join(SAVES).join("1.sav")).unwrap();
    bench.start(&first);
    assert_eq!((bench.handed(), bench.aside()), (None, 1));
}

#[test]
fn a_record_of_an_unknown_prefix_is_set_aside() {
    let bench = Bench::new();
    let first = bench.prefix("first", &["1.sav"]);
    // from before there were owners
    bench.sync(&[ONE]);
    bench.start(&first);
    assert_eq!((bench.handed(), bench.aside()), (None, 1));
    // something else ran Steam in another prefix since
    bench.sync(&[ONE]);
    std::fs::write(bench.client.folder.join("running"), "/other\n").unwrap();
    bench.start(&first);
    assert_eq!((bench.handed(), bench.aside()), (None, 2));
    // one that can't be read
    std::fs::write(bench.place().join(RECORD), "?").unwrap();
    bench.start(&first);
    assert!(!is_there(&bench.place().join(RECORD)));
    assert_eq!(bench.aside(), 3);
}

#[test]
fn saves_in_steams_own_folder_stay_with_their_record() {
    let bench = Bench::new();
    let (first, second) = (bench.prefix("first", &[]), bench.prefix("second", &[]));
    let save = bench.place().join("remote/a.sav");
    bench.start(&first);
    bench.sync(&[("0", "a.sav")]);
    std::fs::create_dir_all(bench.place().join("remote")).unwrap();
    std::fs::write(&save, "first").unwrap();
    bench.start(&second);
    assert!(bench.handed().is_some() && save.exists());
    // without the files the record goes
    std::fs::remove_file(&save).unwrap();
    bench.start(&second);
    assert_eq!((bench.handed(), bench.aside()), (None, 1));

    // a game with files in both places: they leave and come back together
    let third = bench.prefix("third", &["1.sav"]);
    bench.start(&third);
    bench.sync(&[("0", "a.sav"), ONE]);
    std::fs::create_dir_all(bench.place().join("remote")).unwrap();
    std::fs::write(&save, "third").unwrap();
    bench.start(&second);
    assert!(bench.handed().is_none() && !save.exists());
    bench.start(&third);
    assert_eq!(bench.handed().unwrap().len(), 2);
    assert_eq!(std::fs::read_to_string(&save).unwrap(), "third");
}

#[test]
fn another_game_of_the_prefix_keeps_its_record() {
    let bench = Bench::new();
    let first = bench.prefix("first", &["1.sav"]);
    bench.start(&first);
    bench.sync(&[ONE]);
    let folder = Path::new("/nowhere");
    arrange(&bench.client, &first, Some(Game { app: "5", folder })).unwrap();
    assert_eq!(bench.handed(), None);
    bench.start(&first);
    assert_eq!(bench.handed(), Some(vec![ONE.1.into()]));
}

#[test]
fn a_record_that_can_not_move_stops_the_start() {
    let bench = Bench::new();
    let first = bench.prefix("first", &["1.sav"]);
    bench.sync(&[ONE]);
    std::fs::write(bench.client.folder.join("cloud"), "in the way").unwrap();
    assert!(arrange(&bench.client, &first, None).is_err());
}

#[test]
fn after_a_killed_run_a_missing_save_is_not_a_deleted_one() {
    let bench = Bench::new();
    let first = bench.prefix("first", &["1.sav", "2.sav"]);
    bench.start(&first);
    bench.sync(&[ONE, TWO]);
    // everything is here: Steam uploads what the run left
    bench.start(&first);
    assert_eq!(bench.handed().unwrap().len(), 2);
    // cut off while it downloaded the second one
    std::fs::remove_file(first.join(SAVES).join("2.sav")).unwrap();
    bench.start(&first);
    assert_eq!((bench.handed(), bench.aside()), (None, 1));
    // a run of another prefix in between, and its end, change nothing
    bench.sync(&[ONE, TWO]);
    let second = bench.prefix("second", &[]);
    bench.start(&second);
    bench.finish(&second);
    bench.start(&first);
    assert_eq!((bench.handed(), bench.aside()), (None, 2));
}

#[test]
fn a_cut_off_start_without_a_game_counts_for_what_it_left() {
    let bench = Bench::new();
    let first = bench.prefix("first", &["1.sav"]);
    for (ends, left) in [(true, Some(2)), (false, None)] {
        bench.start(&first);
        bench.finish(&first);
        arrange(&bench.client, &first, None).unwrap();
        bench.sync(&[ONE, TWO]);
        if ends {
            bench.finish(&first);
        }
        bench.start(&first);
        assert_eq!(bench.handed().map(|files| files.len()), left);
        bench.finish(&first);
        let _ = std::fs::remove_file(bench.place().join(RECORD));
    }
}
