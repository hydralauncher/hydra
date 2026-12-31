//! Hoster links through a TorBox on this computer.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;

use hydra_core::repacks::Downloader;
use hydra_db::{Db, keys};
use serde_json::json;

use super::*;
use crate::manager::{Event, Manager, StartPayload};

const LINK: &str = "https://1fichier.com/?game";
/// A magnet waits for 5 minutes.
const LONGER_THAN_A_MAGNET_WAITS_MS: f64 = 60.0 * 60.0 * 1000.0;
const GIVES_UP_AFTER: Duration = Duration::from_millis(500);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(Default)]
struct State {
    items: Vec<Value>,
    /// The links added, in order
    added: Vec<String>,
    /// The error every new link gets
    refuse: Option<(u16, &'static str)>,
    /// The list answers with an error
    down: bool,
    /// It does so this many times
    hiccups: usize,
    /// A new link is answered late
    slow: bool,
}

struct Server {
    url: String,
    state: Arc<Mutex<State>>,
}

fn data(id: usize) -> Vec<u8> {
    (0..300_000 + id).map(|i| (i * 31 + id) as u8).collect()
}

fn query(target: &str, key: &str) -> Option<String> {
    let (_, query) = target.split_once('?')?;
    let mut pairs = form_urlencoded::parse(query.as_bytes());
    pairs.find(|(k, _)| k == key).map(|(_, v)| v.into_owned())
}

fn serve(stream: TcpStream, url: &str, state: &Mutex<State>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut head = String::new();
    while reader.read_line(&mut head)? > 2 {}
    let header = |name: &str| {
        head.lines().find_map(|line| {
            let (key, value) = line.split_once(": ")?;
            key.eq_ignore_ascii_case(name).then(|| value.to_string())
        })
    };
    let length = header("content-length").and_then(|l| l.parse().ok());
    let mut body = vec![0; length.unwrap_or(0)];
    reader.read_exact(&mut body)?;
    let target = head.split(' ').nth(1).unwrap_or_default().to_string();
    let path = target.split('?').next().unwrap_or_default();
    let mut stream = &stream;
    if let Some(id) = path.strip_prefix("/file/") {
        let data = data(id.parse().unwrap());
        let range = header("range").unwrap_or("bytes=0-".into());
        let (from, to) = range.trim_start_matches("bytes=").split_once('-').unwrap();
        let from: usize = from.parse().unwrap();
        let to = to.parse().unwrap_or(data.len() - 1).min(data.len() - 1);
        write!(
            stream,
            "HTTP/1.1 206 Partial Content\r\nconnection: close\r\naccept-ranges: bytes\r\netag: \"{id}\"\r\ncontent-type: application/octet-stream\r\ncontent-range: bytes {from}-{to}/{}\r\ncontent-length: {}\r\n\r\n",
            data.len(),
            to + 1 - from
        )?;
        return stream.write_all(&data[from..=to]);
    }
    let mut state = state.lock().unwrap();
    let (status, answer) = match path {
        "/webdl/mylist" if state.hiccups > 0 => {
            state.hiccups -= 1;
            (502, json!({ "success": false }))
        }
        "/webdl/mylist" if state.down => (502, json!({ "success": false })),
        "/webdl/mylist" => (200, json!({ "success": true, "data": state.items })),
        "/webdl/requestdl" => {
            assert_eq!(query(&target, "file_id").as_deref(), Some("0"));
            let id = query(&target, "web_id").unwrap();
            let link = format!("{url}/file/{id}");
            (200, json!({ "success": true, "data": link }))
        }
        "/webdl/createwebdownload" => {
            let form = form_urlencoded::parse(&body).into_owned();
            let link = form.collect::<HashMap<_, _>>()["link"].clone();
            state.added.push(link.clone());
            if state.slow {
                std::thread::sleep(2 * GIVES_UP_AFTER);
            }
            match state.refuse {
                Some((status, error)) => (
                    status,
                    json!({ "success": false, "error": error, "detail": format!("no: {error}") }),
                ),
                None => {
                    let id = state.items.len();
                    state.items.push(json!({
                        "id": id, "name": format!("Game.part{}.rar", id + 1),
                        "original_url": link, "download_state": "downloading",
                        "download_finished": false, "download_present": false, "files": [],
                    }));
                    (
                        200,
                        json!({ "success": true, "data": { "webdownload_id": id } }),
                    )
                }
            }
        }
        _ => (404, json!({ "success": false })),
    };
    let answer = answer.to_string();
    write!(
        stream,
        "HTTP/1.1 {status} OK\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{answer}",
        answer.len()
    )
}

impl Server {
    fn start() -> Server {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let server = Server {
            url: url.clone(),
            state: state.clone(),
        };
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (url, state) = (url.clone(), state.clone());
                std::thread::spawn(move || serve(stream, &url, &state));
            }
        });
        server
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    fn client(&self) -> TorBox {
        TorBox::new(&self.url)
    }

    fn finish(&self) {
        for (id, item) in self.state().items.iter_mut().enumerate() {
            let name = item["name"].clone();
            item["download_state"] = json!("completed");
            item["download_finished"] = json!(true);
            item["download_present"] = json!(true);
            item["files"] = json!([{
                "id": 0, "name": format!("{}/{}", "a".repeat(32), name.as_str().unwrap()),
                "short_name": name, "size": data(id).len(), "zipped": false,
            }]);
        }
    }

    fn fail(&self) {
        self.state().items[0]["download_state"] = json!("failed (1Fichier Download)");
    }
}

async fn error_of(client: &TorBox) -> String {
    let result = client.download_files(LINK, false).await;
    result.unwrap_err().message()
}

#[tokio::test]
async fn a_link_is_added_once_and_waited_for() {
    let server = Server::start();
    let client = server.client();
    assert_eq!(error_of(&client).await, key::TORBOX_TORRENT_NOT_READY);
    // a moment without an answer
    server.state().down = true;
    assert_eq!(error_of(&client).await, key::TORBOX_TORRENT_NOT_READY);
    server.state().down = false;
    assert_eq!(error_of(&client).await, key::TORBOX_TORRENT_NOT_READY);
    server.finish();
    let manifest = client.download_files(LINK, false).await.unwrap();
    assert_eq!(server.state().added, [LINK]);
    // one file: no folder
    assert_eq!(manifest.files[0].path, "Game.part1.rar");
    assert_eq!(manifest.total_size, data(0).len() as u64);
    let url = client
        .request_link(Kind::Web, manifest.torrent_id, manifest.files[0].id, None)
        .await;
    assert_eq!(url.unwrap(), format!("{}/file/0", server.url));
}

#[tokio::test]
async fn a_link_the_account_has_is_not_added() {
    let server = Server::start();
    assert!(server.client().add_link(LINK).await.unwrap());
    // added elsewhere, and named only by the link's hash
    accounts().remove(&server.url);
    let hash = data_encoding::HEXLOWER.encode(&Md5::digest(LINK));
    server.state().items[0]["original_url"] = Value::Null;
    server.state().items[0]["hash"] = json!(hash);
    server.finish();
    server.client().download_files(LINK, false).await.unwrap();
    assert_eq!(server.state().added.len(), 1);
}

#[tokio::test]
async fn a_failed_link_is_reported_then_added_again() {
    let server = Server::start();
    let client = server.client();
    assert!(client.add_link(LINK).await.unwrap());
    server.fail();
    assert_eq!(error_of(&client).await, key::TORBOX_WEB_DOWNLOAD_FAILED);
    assert_eq!(server.state().added.len(), 1);
    assert_eq!(error_of(&client).await, key::TORBOX_TORRENT_NOT_READY);
    assert_eq!(server.state().added.len(), 2);
}

#[tokio::test]
async fn a_link_waits_for_a_free_slot() {
    let server = Server::start();
    let client = server.client();
    server.state().refuse = Some((429, "ACTIVE_LIMIT"));
    assert_eq!(error_of(&client).await, key::TORBOX_TORRENT_NOT_READY);
    assert_eq!(error_of(&client).await, key::TORBOX_TORRENT_NOT_READY);
    // TorBox takes 60 links an hour: not asked again right away
    assert_eq!(server.state().added.len(), 1);
}

#[tokio::test]
async fn a_link_torbox_did_not_answer_for_is_not_sent_again_at_once() {
    let server = Server::start();
    let client = server.client();
    server.state().refuse = Some((503, ""));
    let error = client.download_files(LINK, false).await.unwrap_err();
    assert!(is_passing(&error));
    assert_eq!(error_of(&client).await, key::TORBOX_TORRENT_NOT_READY);
    assert_eq!(server.state().added.len(), 1);
}

#[tokio::test]
async fn a_cancelled_link_is_not_sent_again_at_once() {
    let server = Server::start();
    let client = server.client();
    server.state().slow = true;
    let cancelled = tokio::time::timeout(GIVES_UP_AFTER, client.add_link(LINK)).await;
    assert!(cancelled.is_err());
    assert!(!client.add_link(LINK).await.unwrap());
    assert_eq!(server.state().added.len(), 1);
}

#[tokio::test]
async fn a_refused_link_tells_why() {
    let server = Server::start();
    let client = server.client();
    server.state().refuse = Some((403, "PLAN_RESTRICTED_FEATURE"));
    assert_eq!(error_of(&client).await, "no: PLAN_RESTRICTED_FEATURE");
    server.state().refuse = Some((401, "BAD_TOKEN"));
    let error = client.download_files(LINK, false).await.unwrap_err();
    assert_eq!(
        crate::errors::describe(&error, Downloader::TorBox),
        key::TORBOX_ACCOUNT_NOT_AUTHORIZED
    );
}

#[test]
fn only_file_hosters_that_work_are_offered() {
    let hoster = |domain: &str, kind: &str, status: bool, nsfw: bool| json!({ "domains": [domain], "type": kind, "status": status, "nsfw": nsfw });
    let body = json!({ "data": [
        hoster("1Fichier.com", "hoster", true, false),
        hoster("off.example", "hoster", false, false),
        hoster("video.example", "stream", true, false),
        hoster("adult.example", "hoster", true, true),
    ] });
    assert_eq!(domains_of(&body).unwrap(), ["1fichier.com"]);
    assert!(domains_of(&json!({ "data": null })).is_err());
}

/// Also after a restart, when no link is known yet.
fn keeps_waiting_through_an_outage(server: &Server, manager: &Manager, record: Value) {
    let mut record = record.as_object().unwrap().clone();
    accounts().remove(&server.url);
    server.state().down = true;
    assert!(!manager.is_awaiting_ready(&mut record, None).unwrap());
    server.state().down = false;
}

fn a_part_survives_an_outage(server: &Server, manager: &Manager) {
    server.state().hiccups = 1;
    let options = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(manager.torbox_part_options(LINK, ""));
    assert_eq!(options.unwrap().url, format!("{}/file/0", server.url));
    assert_eq!(server.state().hiccups, 0);
}

/// TorBox forgot the first part, which is on the disk.
fn a_finished_part_is_not_added_again(server: &Server, manager: &Manager, record: Value) {
    let mut record = record.as_object().unwrap().clone();
    assert!(record["folderName"].is_string());
    record.insert("awaitingDebrid".into(), json!(true));
    let count = {
        let mut state = server.state();
        state.items.remove(0);
        state.added.len()
    };
    accounts().remove(&server.url);
    assert!(manager.is_awaiting_ready(&mut record, None).unwrap());
    assert_eq!(server.state().added.len(), count);
}

/// The whole way: the start, the wait for TorBox, and the files on the disk.
fn download(parts: Option<Vec<String>>) {
    let server = Server::start();
    let folder = std::env::temp_dir().join(format!("hydra-torbox-{}", uuid::Uuid::new_v4()));
    let db = Arc::new(Db::open(folder.join("db")).unwrap());
    db.put(
        keys::USER_PREFERENCES,
        &json!({ "torBoxApiToken": server.url }),
    )
    .unwrap();
    let (sender, events) = std::sync::mpsc::channel();
    let manager = Manager::new(
        db.clone(),
        None,
        &folder,
        Box::new(move |event| {
            let _ = sender.send(event);
        }),
    );
    let target = folder.join("games");
    std::fs::create_dir_all(&target).unwrap();
    let count = parts.as_ref().map_or(1, Vec::len);
    manager
        .start_game_download(StartPayload {
            object_id: "torbox".into(),
            title: "Game".into(),
            shop: "custom".into(),
            download_path: target.to_string_lossy().into_owned(),
            downloader: Downloader::TorBox,
            uri: LINK.into(),
            parts,
            automatically_extract: false,
            automatically_delete_archive_files: false,
            file_size: Some("1 MB".into()),
            file_indices: None,
            selected_files_size: None,
        })
        .unwrap();
    // every part is on its way before the first one downloads
    assert_eq!(server.state().added.len(), count);
    let record = || {
        db.get_in::<Value>(keys::DOWNLOADS, "custom:torbox")
            .unwrap()
    };
    assert_eq!(record()["awaitingDebrid"], json!(true));
    let wait = record()["debridPreparationDeadline"].as_f64().unwrap()
        - std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as f64;
    assert!(wait > LONGER_THAN_A_MAGNET_WAITS_MS);
    keeps_waiting_through_an_outage(&server, &manager, record());

    server.finish();
    if count > 1 {
        a_part_survives_an_outage(&server, &manager);
    }
    manager.spawn_watch_loop();
    let end = Instant::now() + DOWNLOAD_TIMEOUT;
    loop {
        let left = end.saturating_duration_since(Instant::now());
        match events.recv_timeout(left).expect("a finished download") {
            Event::Completed { game_id, .. } => break assert_eq!(game_id, "custom:torbox"),
            Event::Failed { error, .. } => panic!("{error}"),
            _ => {}
        }
    }
    for id in 0..count {
        let name = format!("Game.part{}.rar", id + 1);
        let path = match count {
            1 => target.join(name),
            _ => target.join("Game").join(name),
        };
        assert!(std::fs::read(&path).unwrap() == data(id), "{path:?}");
    }
    assert_eq!(server.state().added.len(), count);
    assert_eq!(record()["progress"], json!(1.0));
    if count > 1 {
        a_finished_part_is_not_added_again(&server, &manager, record());
    }
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_hoster_link_downloads_through_torbox() {
    download(None);
}

#[test]
fn a_multi_part_hoster_download_goes_through_torbox() {
    let link = |part: usize| match part {
        0 => LINK.to_string(),
        part => format!("{LINK}{part}"),
    };
    download(Some((0..3).map(link).collect()));
}
