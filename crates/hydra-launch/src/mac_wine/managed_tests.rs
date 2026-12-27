//! The download against a server on this Mac: nothing leaves it.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::net::{TcpListener, TcpStream};
use std::process::Command;

use super::super::runtime::tests::Folder;
use super::*;

/// One file of the feed and how it is served.
#[derive(Clone, Default)]
struct Served {
    body: Vec<u8>,
    /// The connection is closed after this many bytes, this many times.
    cut_after: Option<(usize, usize)>,
    ignores_ranges: bool,
}

#[derive(Default)]
struct Feed {
    files: Mutex<HashMap<String, Served>>,
    /// Path and first byte asked for.
    requests: Mutex<Vec<(String, usize)>>,
}

struct Server {
    feed: Arc<Feed>,
    address: String,
}

impl Server {
    fn start() -> Server {
        let feed = Arc::new(Feed::default());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let serving = feed.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let feed = serving.clone();
                std::thread::spawn(move || {
                    let _ = answer(stream, &feed);
                });
            }
        });
        Server { feed, address }
    }

    fn put(&self, name: &str, body: Vec<u8>) {
        let served = Served {
            body,
            ..Default::default()
        };
        guard(&self.feed.files).insert(name.to_string(), served);
    }

    fn change(&self, name: &str, change: impl FnOnce(&mut Served)) {
        change(guard(&self.feed.files).get_mut(name).unwrap());
    }

    fn archive_requests(&self) -> Vec<usize> {
        guard(&self.feed.requests)
            .iter()
            .filter(|(path, _)| path.ends_with(".zst"))
            .map(|(_, from)| *from)
            .collect()
    }
}

fn answer(mut stream: TcpStream, feed: &Feed) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let name = line.split(' ').nth(1).unwrap_or("/")[1..].to_string();
    let mut range = None;
    loop {
        let mut header = String::new();
        reader.read_line(&mut header)?;
        if header.trim().is_empty() {
            break;
        }
        let header = header.to_lowercase();
        if let Some(from) = header.strip_prefix("range: bytes=") {
            range = from.trim().trim_end_matches('-').parse::<usize>().ok();
        }
    }
    guard(&feed.requests).push((name.clone(), range.unwrap_or(0)));
    let (served, cut) = {
        let mut files = guard(&feed.files);
        let Some(served) = files.get_mut(&name) else {
            return stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        };
        let cut = served.cut_after.filter(|(_, times)| *times > 0);
        if let Some((_, times)) = served.cut_after.as_mut() {
            *times = times.saturating_sub(1);
        }
        (served.clone(), cut)
    };
    let from = range.filter(|_| !served.ignores_ranges);
    let body = &served.body[from.unwrap_or(0).min(served.body.len())..];
    let status = match from {
        Some(from) => format!(
            "206 Partial Content\r\nContent-Range: bytes {from}-{}/{}",
            served.body.len() - 1,
            served.body.len()
        ),
        None => "200 OK".to_string(),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(&body[..cut.map_or(body.len(), |(after, _)| after.min(body.len()))])
}

/// A runtime whose Wine is a script that ends with `exit`, signed ad hoc.
fn build(folder: &Path, version: &str, exit: i32) -> PathBuf {
    let root = folder.join(format!("build-{version}"));
    super::super::runtime::tests::fake(&root, &format!("built={version}\nsigning=adhoc\n"));
    let wine = root.join("bin/wine");
    std::fs::write(&wine, format!("#!/bin/sh\nexit {exit}\n")).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&wine, std::fs::Permissions::from_mode(0o755)).unwrap();
    let app = root.join("lib/wine/aarch64-unix/wine.app/Contents");
    std::fs::create_dir_all(app.join("MacOS")).unwrap();
    std::fs::copy("/usr/bin/true", app.join("MacOS/wine")).unwrap();
    std::fs::write(
        app.join("Info.plist"),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>gg.hydralauncher.test</string>
<key>CFBundleExecutable</key><string>wine</string></dict></plist>"#,
    )
    .unwrap();
    let signed = Command::new("/usr/bin/codesign")
        .args(["--force", "--sign", "-"])
        .arg(app.parent().unwrap())
        .output()
        .unwrap();
    assert!(signed.status.success());
    // something that doesn't compress, so that a cut comes in the middle
    let mut noise = Vec::new();
    while noise.len() < 3 << 20 {
        noise.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    }
    std::fs::write(root.join("noise"), noise).unwrap();
    root
}

struct Published {
    pin: Pin,
    size: usize,
}

struct Publisher {
    key: ring::signature::Ed25519KeyPair,
}

impl Publisher {
    fn new() -> Publisher {
        let random = ring::rand::SystemRandom::new();
        let document = ring::signature::Ed25519KeyPair::generate_pkcs8(&random).unwrap();
        Publisher {
            key: ring::signature::Ed25519KeyPair::from_pkcs8(document.as_ref()).unwrap(),
        }
    }

    fn public(&self) -> Vec<u8> {
        use ring::signature::KeyPair;
        self.key.public_key().as_ref().to_vec()
    }

    fn publish(&self, server: &Server, root: &Path, version: &str) -> Published {
        self.publish_with(server, root, version, |_| ())
    }

    fn publish_with(
        &self,
        server: &Server,
        root: &Path,
        version: &str,
        edit: impl FnOnce(&mut serde_json::Value),
    ) -> Published {
        use base64::Engine;
        let mut archive = zstd::Encoder::new(Vec::new(), 1).unwrap();
        {
            let mut tar = tar::Builder::new(&mut archive);
            tar.follow_symlinks(false);
            tar.append_dir_all(".", root).unwrap();
            tar.finish().unwrap();
        }
        let archive = archive.finish().unwrap();
        let sha256 = hex(&Sha256::digest(&archive));
        let size = archive.len();
        let file = format!("hydra-wine-{version}.tar.zst");
        let mut manifest = serde_json::json!({
            "schema": 1, "name": NAME, "version": version, "minimumMacos": "26.0", "team": null,
            "archive": {"file": file, "size": size, "sha256": sha256, "installedSize": 4 << 20},
        });
        edit(&mut manifest);
        let manifest = manifest.to_string().into_bytes();
        let signature = self.key.sign(&manifest);
        let name = format!("hydra-wine-{version}.json");
        server.put(&file, archive);
        server.put(
            &format!("{name}.sig"),
            base64::engine::general_purpose::STANDARD
                .encode(signature.as_ref())
                .into_bytes(),
        );
        server.put(&name, manifest);
        Published {
            pin: Pin {
                version: version.into(),
                manifest: format!("{}/{name}", server.address),
                sha256,
            },
            size,
        }
    }
}

struct Bench {
    folder: Folder,
    server: Server,
    publisher: Publisher,
    store: Store,
}

impl Bench {
    fn new() -> Bench {
        // one TLS provider for the process, as the app sets it
        let _ = rustls::crypto::ring::default_provider().install_default();
        let folder = Folder::new();
        Bench {
            store: Store::new(&folder.0.join("data")),
            server: Server::start(),
            publisher: Publisher::new(),
            folder,
        }
    }

    fn publish(&self, version: &str) -> Published {
        let root = build(&self.folder.0, version, 0);
        self.publisher.publish(&self.server, &root, version)
    }

    fn install(&self, pin: &Pin) -> Result<(), Failure> {
        self.install_with(pin, &|_, _, _| (), &AtomicBool::new(false))
    }

    fn install_with(
        &self,
        pin: &Pin,
        progress: &dyn Fn(Step, u64, u64),
        cancel: &AtomicBool,
    ) -> Result<(), Failure> {
        let key = self.publisher.public();
        self.store
            .install(&hydra_update::client(), pin, Some(&key), progress, cancel)
    }

    fn version(&self, pin: &Pin) -> Option<String> {
        let built = self.store.runtime(pin)?;
        built.build_field("built").map(str::to_string)
    }

    fn entries(&self, folder: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.store.folder.join(folder))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

#[test]
fn installs_the_pinned_runtime() {
    let bench = Bench::new();
    let published = bench.publish("1.0.0");
    let steps = Mutex::new(Vec::new());
    let progress = |step, done, total| guard(&steps).push((step, done, total));
    bench
        .install_with(&published.pin, &progress, &AtomicBool::new(false))
        .unwrap();
    assert_eq!(bench.version(&published.pin).as_deref(), Some("1.0.0"));
    assert_eq!(
        bench.entries("runtimes"),
        std::slice::from_ref(&published.pin.sha256)
    );
    assert!(bench.entries("downloads").is_empty());
    let steps = guard(&steps);
    let size = published.size as u64;
    assert!(steps.contains(&(Step::Download, size, size)));
    assert!(steps.contains(&(Step::Unpack, size, size)));
    assert!(steps.iter().all(|(_, done, total)| done <= total));
}

#[test]
fn an_interrupted_download_goes_on_where_it_stopped() {
    let bench = Bench::new();
    let published = bench.publish("1.0.0");
    let file = "hydra-wine-1.0.0.tar.zst";
    bench
        .server
        .change(file, |f| f.cut_after = Some((1_000_000, 2)));
    bench.install(&published.pin).unwrap();
    // within one run
    assert_eq!(bench.server.archive_requests(), [0, 1_000_000, 2_000_000]);

    // and after Hydra was closed in the middle
    let next = bench.publish("1.1.0");
    let cancel = AtomicBool::new(false);
    let stop = |step, done, _| {
        if step == Step::Download && done > 1_500_000 {
            cancel.store(true, Ordering::Relaxed);
        }
    };
    assert_eq!(
        bench.install_with(&next.pin, &stop, &cancel),
        Err(Failure::Cancelled)
    );
    let part = bench.store.downloads().join(&bench.entries("downloads")[0]);
    let have = std::fs::metadata(&part).unwrap().len() as usize;
    assert!(have > 1_500_000 && have < next.size);
    bench.install(&next.pin).unwrap();
    assert_eq!(bench.server.archive_requests().last(), Some(&have));
    assert_eq!(bench.version(&next.pin).as_deref(), Some("1.1.0"));
}

#[test]
fn starts_over_with_a_server_that_knows_no_ranges() {
    let bench = Bench::new();
    let published = bench.publish("1.0.0");
    bench.server.change("hydra-wine-1.0.0.tar.zst", |f| {
        f.cut_after = Some((1_000_000, 1));
        f.ignores_ranges = true;
    });
    bench.install(&published.pin).unwrap();
    assert_eq!(bench.version(&published.pin).as_deref(), Some("1.0.0"));
}

#[test]
fn refuses_what_was_changed_on_the_way() {
    let bench = Bench::new();
    let published = bench.publish("1.0.0");
    let damaged = |result| matches!(result, Err(Failure::Damaged(_)));
    let (archive, manifest) = ("hydra-wine-1.0.0.tar.zst", "hydra-wine-1.0.0.json");

    // one byte of the archive
    bench.server.change(archive, |f| f.body[2_000_000] ^= 1);
    assert!(damaged(bench.install(&published.pin)));
    assert!(bench.entries("downloads").is_empty());
    bench.server.change(archive, |f| f.body[2_000_000] ^= 1);

    // more than was announced
    bench.server.change(archive, |f| f.body.push(0));
    assert!(damaged(bench.install(&published.pin)));
    bench
        .server
        .change(archive, |f| f.body.truncate(published.size));

    // one byte of the manifest: its signature no longer fits
    let original = guard(&bench.server.feed.files)[manifest].clone();
    bench.server.change(manifest, |f| f.body.push(b' '));
    assert!(damaged(bench.install(&published.pin)));
    bench.server.change(manifest, |f| *f = original);

    // another developer's signature
    let root = bench.folder.0.join("build-1.0.0");
    Publisher::new().publish(&bench.server, &root, "1.0.0");
    assert!(damaged(bench.install(&published.pin)));

    assert!(bench.entries("runtimes").is_empty());
    assert_eq!(bench.version(&published.pin), None);
}

#[test]
fn refuses_a_signed_runtime_that_is_not_the_pinned_one() {
    let bench = Bench::new();
    let old = bench.publish("1.0.0");
    let new = bench.publish("2.0.0");
    // a server that hands out an old, properly signed release
    let pin = Pin {
        manifest: old.pin.manifest.clone(),
        ..new.pin
    };
    assert!(matches!(bench.install(&pin), Err(Failure::Damaged(_))));
    assert!(bench.server.archive_requests().is_empty());
}

#[test]
fn says_what_is_missing_before_it_downloads() {
    let bench = Bench::new();
    let root = build(&bench.folder.0, "1.0.0", 0);
    let publish = |edit: &dyn Fn(&mut serde_json::Value)| {
        bench
            .publisher
            .publish_with(&bench.server, &root, "1.0.0", |m| edit(m))
            .pin
    };
    let pin = publish(&|m| m["minimumMacos"] = "99.1".into());
    assert_eq!(bench.install(&pin), Err(Failure::NeedsMacos("99.1".into())));
    let pin = publish(&|m| m["archive"]["installedSize"] = (1_u64 << 50).into());
    assert!(matches!(bench.install(&pin), Err(Failure::NoSpace(bytes)) if bytes > 1 << 50));
    assert!(bench.server.archive_requests().is_empty());

    // a build that names its developer has to carry that signature
    let pin = publish(&|m| m["team"] = "ABCDE12345".into());
    assert!(matches!(bench.install(&pin), Err(Failure::Damaged(_))));
    assert!(bench.entries("runtimes").is_empty());

    let pin = Pin {
        manifest: "http://127.0.0.1:9/none.json".into(),
        ..pin
    };
    assert!(matches!(bench.install(&pin), Err(Failure::Network(_))));
}

/// A disk that fills up during the work, because its real size was unknown
/// or another program took the space.
#[test]
fn a_full_disk_leaves_no_half_runtime() {
    let bench = Bench::new();
    let root = build(&bench.folder.0, "1.0.0", 0);
    let image = bench.folder.0.join("small.dmg");
    let mount = bench.folder.0.join("small");
    std::fs::create_dir(&mount).unwrap();
    let hdiutil = |arguments: &[&str]| {
        let done = Command::new("/usr/bin/hdiutil")
            .args(arguments)
            .output()
            .unwrap();
        assert!(
            done.status.success(),
            "{}",
            String::from_utf8_lossy(&done.stderr)
        );
    };
    let (image, mounted) = (image.to_str().unwrap(), mount.to_str().unwrap());
    let small = ["-size", "8m", "-fs", "HFS+", "-volname", "small"];
    hdiutil(&[&["create", image, "-quiet"][..], &small].concat());
    hdiutil(&[
        "attach",
        image,
        "-mountpoint",
        mounted,
        "-nobrowse",
        "-quiet",
    ]);
    let store = Store::new(&mount);
    let run = |size: usize| {
        // the archive fits, its content doesn't
        std::fs::write(root.join("large"), vec![7_u8; size]).unwrap();
        let manifest = bench
            .publisher
            .publish(&bench.server, &root, &format!("1.0.{size}"));
        let part = store
            .downloads()
            .join(format!("{}.part", manifest.pin.sha256));
        std::fs::create_dir_all(store.downloads()).unwrap();
        std::fs::create_dir_all(store.runtimes()).unwrap();
        let key = bench.publisher.public();
        let client = hydra_update::client();
        // past the check for free space, which would stop here
        let read = fetch_manifest(&client, &manifest.pin, Some(&key)).unwrap();
        let url = archive_url(&manifest.pin, &read);
        let never = AtomicBool::new(false);
        let result = download(&client, &url, &part, &read.archive, 42, &|_| (), &never)
            .and_then(|()| store.unpack(&part, &manifest.pin, &read, 42, &|_, _, _| (), &never));
        (result, store.runtime(&manifest.pin))
    };
    let unpacking = run(20 << 20);
    let left = std::fs::read_dir(store.runtimes()).unwrap().count();
    // and one where the download itself doesn't fit
    let filler = std::fs::write(mount.join("filler"), vec![1_u8; 4 << 20]);
    std::fs::remove_dir_all(store.downloads()).unwrap();
    let downloading = run(1);
    let checked = store.install(
        &hydra_update::client(),
        &bench.publish("1.2.0").pin,
        Some(&bench.publisher.public()),
        &|_, _, _| (),
        &AtomicBool::new(false),
    );
    hdiutil(&["detach", mounted, "-force", "-quiet"]);
    assert_eq!(unpacking, (Err(Failure::NoSpace(42)), None));
    assert_eq!(left, 0);
    filler.unwrap();
    assert_eq!(downloading, (Err(Failure::NoSpace(42)), None));
    assert!(matches!(checked, Err(Failure::NoSpace(bytes)) if bytes > SPARE_SPACE));
}

#[test]
fn an_update_keeps_the_runtime_before_it_and_what_runs() {
    let bench = Bench::new();
    let versions: Vec<Published> = ["1.0.0", "2.0.0", "3.0.0"]
        .iter()
        .map(|version| {
            let published = bench.publish(version);
            // until the update has arrived, the one before it plays
            let before = bench.version(&published.pin);
            bench.install(&published.pin).unwrap();
            assert_eq!(bench.version(&published.pin).as_deref(), Some(*version));
            assert_eq!(before.is_none(), *version == "1.0.0");
            std::thread::sleep(Duration::from_millis(5));
            published
        })
        .collect();
    let folder = |p: &Published| bench.store.runtimes().join(&p.pin.sha256);
    let current = &versions[2].pin;

    // a game still runs from the oldest
    let program = folder(&versions[0])
        .canonicalize()
        .unwrap()
        .join("bin/wine");
    assert_eq!(bench.store.remove_unused(current, &[program]), 0);
    assert!(folder(&versions[0]).exists());

    // it ended; an interrupted run left something too
    std::fs::create_dir(bench.store.runtimes().join(".part-x")).unwrap();
    std::fs::create_dir(bench.store.runtimes().join(".trash-x")).unwrap();
    assert_eq!(bench.store.remove_unused(current, &[]), 3);
    assert!(!folder(&versions[0]).exists());
    assert!(folder(&versions[1]).exists() && folder(&versions[2]).exists());

    // Hydra itself was rolled back: its older pin finds its runtime
    assert_eq!(bench.version(&versions[1].pin).as_deref(), Some("2.0.0"));
    // the newest failed where the one before works
    let newest = bench.store.runtime(current).unwrap();
    let previous = bench.store.fallback(current, &newest).unwrap();
    assert_eq!(previous.build_field("built"), Some("2.0.0"));
    bench.store.refuse(&newest);
    assert_eq!(bench.version(current).as_deref(), Some("2.0.0"));
    // asked for again, it gets another chance
    bench.install(current).unwrap();
    assert_eq!(bench.version(current).as_deref(), Some("3.0.0"));
}

#[test]
fn a_runtime_that_does_not_start_is_not_installed() {
    let bench = Bench::new();
    let good = bench.publish("1.0.0");
    bench.install(&good.pin).unwrap();
    let root = build(&bench.folder.0, "2.0.0", 3);
    let bad = bench.publisher.publish(&bench.server, &root, "2.0.0");
    assert!(matches!(
        bench.install(&bad.pin),
        Err(Failure::DoesNotStart(_))
    ));
    assert_eq!(
        bench.entries("runtimes"),
        std::slice::from_ref(&good.pin.sha256)
    );
    assert_eq!(bench.version(&bad.pin).as_deref(), Some("1.0.0"));
    // and isn't downloaded again by itself
    assert!(bench.store.refused().contains(&bad.pin.sha256));
}

#[test]
fn a_damaged_copy_is_not_used() {
    let bench = Bench::new();
    let published = bench.publish("1.0.0");
    bench.install(&published.pin).unwrap();
    let folder = bench.store.runtimes().join(&published.pin.sha256);
    std::fs::remove_file(folder.join("bin/wineserver")).unwrap();
    assert_eq!(bench.version(&published.pin), None);
    bench.install(&published.pin).unwrap();
    assert_eq!(bench.version(&published.pin).as_deref(), Some("1.0.0"));
    assert_eq!(bench.entries("runtimes"), [published.pin.sha256]);
}

#[test]
fn the_built_in_pin_is_valid() {
    let pin: Option<Pin> = serde_json::from_str(BUILT_IN_PIN).unwrap();
    if let Some(pin) = pin {
        assert!(is_hash(&pin.sha256) && pin.manifest.starts_with("https://"));
    }
}
