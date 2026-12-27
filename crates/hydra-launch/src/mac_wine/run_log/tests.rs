use std::io::Read;
use std::process::{Command, Stdio};

use super::super::pe::tests::importing;
use super::super::runtime::tests::Folder;
use super::super::{Program, Settings};
use super::redact::tests::{assert_clean, made_up};
use super::*;

/// Every file of the folder as one text, with its names.
fn everything(folder: &Path) -> String {
    let mut text = String::new();
    for entry in std::fs::read_dir(folder).unwrap().flatten() {
        text += &entry.file_name().to_string_lossy();
        if entry.path().is_dir() {
            text += &everything(&entry.path());
        } else {
            text += &String::from_utf8_lossy(&std::fs::read(entry.path()).unwrap());
        }
        text.push('\n');
    }
    text
}

fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn unzipped(path: &Path) -> BTreeMap<String, String> {
    let mut zip = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
    (0..zip.len())
        .map(|index| {
            let mut file = zip.by_index(index).unwrap();
            let name = file.name().unwrap().into_owned();
            let mut text = String::new();
            file.read_to_string(&mut text).unwrap();
            (name, text)
        })
        .collect()
}

fn begin(root: &Path, game: &Path, prefix: &Path) -> Run {
    let program = Program {
        key: "custom:test",
        executable: game,
        prefix,
        launch_options: None,
        settings: Settings::default(),
    };
    Run::begin_in(root, &program, Redactor::new(&made_up())).unwrap()
}

#[test]
fn a_run_from_start_to_export_holds_nothing_personal() {
    let folder = Folder::new();
    let (root, home) = (folder.0.join("runs"), folder.0.join("Users/zelda.quimby"));
    std::fs::create_dir_all(&home).unwrap();
    let game = home.join("game.exe");
    std::fs::write(&game, importing(&["d3d11.dll"], &[])).unwrap();
    let run = begin(&root, &game, &home.join("prefix"));
    let (told, failures) = std::sync::mpsc::channel();
    let told = Mutex::new(told);
    // the other tests' runs end in this process too
    let own = root.clone();
    on_failure(move |failure| {
        if failure.folder.starts_with(&own) {
            told.lock().unwrap().send(failure).unwrap();
        }
    });

    run.decide("Renderers", "metal", "for /Users/zelda.quimby/game.exe");
    let arguments = ["game.exe", "-AUTH_PASSWORD=exchange-code-made-up", "-dx11"];
    let environment = [
        (
            "WINEPREFIX",
            home.join("prefix").to_string_lossy().into_owned(),
        ),
        ("MY_TOKEN", "hunter2hunter2".into()),
    ];
    run.command(
        &arguments.map(String::from),
        &environment.map(|(name, value)| (name.to_string(), value)),
    );
    let (out, err) = run.pipe().unwrap();
    let script = "echo '0024:err:a: exchange-code-made-up at 192.168.7.23 of Princess Zed'; \
        echo 'I am Princess Zed'; echo 'wine: Unhandled exception 0xc0000005 for zelda@example.org' >&2; exit 5";
    let mut command = Command::new("/bin/sh");
    command.args(["-c", script]).stdin(Stdio::null());
    command.stdout(out).stderr(err);
    let mut child = command.spawn().unwrap();
    drop(command);
    let pid = child.id();
    let now = now_ms();
    std::fs::write(
        run.raw().join(format!("frames-{pid}.jsonl")),
        format!(
            "{}\n{}\n",
            json!({"type": "start", "t": now, "pid": pid, "program": "zelda.quimby.exe",
                "renderer": "dxmt", "hist_ms": [10, 20]}),
            json!({"type": "second", "t": now, "layer": 1, "frames": 60, "ms": 16.6, "ms_max": 17,
                "hist": [0, 60, 0], "account": "zq_plays"}),
        ),
    )
    .unwrap();
    let exits = exits_in(&root, &super::super::resolved(&home.join("prefix")));
    std::fs::create_dir_all(&exits).unwrap();
    std::fs::write(
        exits.join(format!("exit-{pid}.json")),
        json!({"v": 1, "t": now + 1.0, "pid": pid, "program": "game.exe", "code": 3221225477_u32, "how": "exception"})
            .to_string(),
    )
    .unwrap();
    std::fs::create_dir(run.raw().join("renderer")).unwrap();
    std::fs::write(run.raw().join("renderer/d3d9.log"), "user zelda.quimby\n").unwrap();

    run.follow(pid, counters::Game::default());
    run.exited(child.wait().ok().into());
    let failure = failures.recv_timeout(Duration::from_secs(30)).unwrap();
    assert_eq!(failure.reason, Reason::Crashed);
    assert_eq!(failure.key, "custom:test");
    assert!(!run.raw().exists());

    let kept = everything(&root);
    assert_clean(&kept);
    let summary = std::fs::read(failure.folder.join(SUMMARY_FILE)).unwrap();
    let summary: Value = serde_json::from_slice(&summary).unwrap();
    assert_eq!(summary["status"], "failed");
    assert_eq!(summary["exit"]["hex"], "0xC0000005");
    assert_eq!(summary["game"]["draws_with"], "Direct3D 11");
    assert_eq!(summary["performance"]["picture"]["fps_average"], 60.2);
    assert_eq!(summary["decisions"][0]["choice"], "metal");
    assert_eq!(summary["environment"]["MY_TOKEN"], "[REDACTED]");
    assert!(summary["problems"].as_array().unwrap().len() >= 2);
    let numbers = std::fs::read_to_string(failure.folder.join(PERFORMANCE_FILE)).unwrap();
    assert!(numbers.contains("\"type\":\"system\"") && numbers.contains("\"type\":\"frames\""));
    assert!(failure.folder.join("renderer-d3d9.log").exists());
    assert!(failure.folder.join(OWN_FILE).exists());

    for entry in std::fs::read_dir(&failure.folder).unwrap().flatten() {
        assert_eq!(mode(&entry.path()), 0o600, "{:?}", entry.path());
    }
    for folder in [&root, &root.join(RAW_FOLDER), &failure.folder] {
        assert_eq!(mode(folder), 0o700, "{folder:?}");
    }

    // Hydra's own log isn't as clean
    let hydra = folder.0.join("hydra");
    std::fs::create_dir(&hydra).unwrap();
    std::fs::write(
        hydra.join("info.txt"),
        "started for zq_plays on Zeldas-Moonbook\n",
    )
    .unwrap();
    let target = folder.0.join("export.zip");
    export_from(&root, Some(&hydra), &target, &Redactor::new(&made_up())).unwrap();
    assert_eq!(mode(&target), 0o600);
    let files = unzipped(&target);
    assert!(files.contains_key("README.txt") && files.contains_key("hydra/info.txt"));
    assert_eq!(files.len(), 7, "{:?}", files.keys());
    assert!(!files.keys().any(|name| name.ends_with(OWN_FILE)));
    for (name, text) in &files {
        assert_clean(name);
        assert_clean(text);
    }
    assert!(!folder.0.join("export.zip.part").exists());
}

#[test]
fn a_slow_preparation_doesnt_hide_an_early_end() {
    let folder = Folder::new();
    let game = folder.0.join("game.exe");
    std::fs::write(&game, importing(&["d3d11.dll"], &[])).unwrap();
    let mut run = begin(&folder.0.join("runs"), &game, &folder.0.join("prefix"));
    active().retain(|(_, other)| !Arc::ptr_eq(&other.0, &run.0));
    let inner = Arc::get_mut(&mut run.0).unwrap();
    inner.started = Instant::now().checked_sub(EARLY * 2).unwrap();
    let mut child = Command::new("/bin/sh")
        .args(["-c", "exit 3"])
        .spawn()
        .unwrap();
    run.follow(child.id(), counters::Game::default());
    run.exited(child.wait().ok().into());
    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        let summary = std::fs::read(run.0.folder.join(SUMMARY_FILE)).unwrap();
        let summary: Value = serde_json::from_slice(&summary).unwrap();
        if summary["status"] != "running" || Instant::now() > deadline {
            break summary["status"].clone();
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(status, "failed");
}

#[test]
fn tells_a_failure_from_a_normal_end() {
    let seconds = Duration::from_secs;
    let missing = Clues {
        missing: vec!["MSVCP140.dll".into()],
        crash: None,
    };
    let crash = Clues {
        missing: vec![],
        crash: Some("wine: Unhandled".into()),
    };
    let end = |time, code, pictured, clues: &Clues| End {
        time: seconds(time),
        code: Some(code),
        pictured,
        clues: clues.clone(),
        ..End::default()
    };
    let none = Clues::default();
    assert_eq!(verdict(&end(600, 0, true, &none)), None);
    assert_eq!(verdict(&end(600, 1, true, &none)), None, "many games do");
    assert_eq!(verdict(&end(20, 0, true, &none)), None);
    assert_eq!(
        verdict(&end(5, 0, false, &none)),
        Some(Reason::EndedEarly(Some(0)))
    );
    assert_eq!(
        verdict(&end(5, 3, true, &none)),
        Some(Reason::EndedEarly(Some(3)))
    );
    assert_eq!(verdict(&end(600, 5, true, &crash)), Some(Reason::Crashed));
    // a game that catches it itself
    assert_eq!(verdict(&end(600, 0, true, &crash)), None);
    let files = Reason::MissingFiles(vec!["MSVCP140.dll".into()]);
    assert_eq!(verdict(&end(2, 53, false, &missing)), Some(files));
    assert_eq!(verdict(&end(900, 0, true, &missing)), None);
    let closed = End {
        closed: true,
        crashed: true,
        ..End::default()
    };
    assert_eq!(verdict(&closed), None);
}

#[test]
fn deletes_old_runs_but_not_one_that_goes_on() {
    let folder = Folder::new();
    let root = folder.0.join("runs");
    let exits = exits_in(&root, Path::new("/other"));
    std::fs::create_dir_all(&exits).unwrap();
    for index in 0..KEPT_RUNS + 5 {
        let run = root.join(format!("20260101T0000{index:02}-custom_a-0000"));
        std::fs::create_dir_all(&run).unwrap();
        std::fs::write(run.join(EVENTS_FILE), "x").unwrap();
        std::fs::write(run.join(SUMMARY_FILE), r#"{"status": "running"}"#).unwrap();
    }
    std::fs::create_dir_all(root.join(RAW_FOLDER).join("left")).unwrap();
    let game = folder.0.join("game.exe");
    std::fs::write(&game, importing(&[], &[])).unwrap();
    let run = begin(&root, &game, &folder.0.join("prefix"));
    assert_eq!(runs_in(&root).len(), KEPT_RUNS);
    assert!(!root.join(RAW_FOLDER).join("left").exists());
    assert!(exits.exists(), "its server may still run");
    assert!(run.raw().exists());
    let oldest = runs_in(&root).pop().unwrap();
    assert!(oldest.to_string_lossy().contains("T000006"), "{oldest:?}");
    let text = std::fs::read_to_string(oldest.join(SUMMARY_FILE)).unwrap();
    assert!(text.contains("not seen to its end"));
    // it goes on: a second start leaves it alone
    let other = begin(&root, &game, &folder.0.join("prefix2"));
    assert!(run.raw().exists() && other.raw().exists());
    for run in [run, other] {
        run.end("ended", None);
    }
}

#[test]
fn half_a_line_at_the_start_of_a_tail_goes() {
    let folder = Folder::new();
    let path = folder.0.join("a.log");
    std::fs::write(&path, "zelda.quimby\nnext\n").unwrap();
    assert_eq!(tail(&path, 12).unwrap(), "next\n");
    assert_eq!(tail(&path, 100).unwrap(), "zelda.quimby\nnext\n");
    assert_eq!(tail(&path, 3).unwrap(), "");
}

#[test]
fn keeps_what_the_tester_says_with_the_last_run() {
    let folder = Folder::new();
    let root = folder.0.join("runs");
    let redactor = Redactor::new(&made_up());
    let rate = |rating, note: &str| rate_in(&root, rating, note, &redactor).unwrap();
    rate(Some(Rating::Problems), "there is no run yet");
    let run = |name: &str, installer: bool| {
        let run = root.join(name);
        std::fs::create_dir_all(&run).unwrap();
        std::fs::write(run.join(EVENTS_FILE), "").unwrap();
        let summary = json!({"installer": installer, "status": "ended"});
        std::fs::write(run.join(SUMMARY_FILE), summary.to_string()).unwrap();
        run
    };
    let runs = [run("1", false), run("2", false), run("3", true)];
    let said = |run: &Path| -> Value {
        let text = std::fs::read(run.join(SUMMARY_FILE)).unwrap();
        serde_json::from_slice::<Value>(&text).unwrap()["tester"].take()
    };
    rate(None, "  ");
    assert_eq!(said(&runs[1]), Value::Null);
    rate(Some(Rating::Problems), " No sound, says Princess Zed ");
    let told = said(&runs[1]);
    assert_eq!(told["result"], "problems");
    let note = told["note"].as_str().unwrap();
    assert!(
        note.starts_with("No sound, says") && !note.contains("Zed"),
        "{note}"
    );
    assert_eq!((said(&runs[0]), said(&runs[2])), (Value::Null, Value::Null));
    // the export has it
    let target = folder.0.join("export.zip");
    export_from(&root, None, &target, &redactor).unwrap();
    assert!(unzipped(&target)["2/summary.json"].contains("No sound"));
}
