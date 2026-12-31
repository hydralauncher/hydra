//! Runs small scripts, and loads lists, from a server on this computer.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use ring::signature::{Ed25519KeyPair, KeyPair};

use super::*;

type Answers = Arc<Mutex<HashMap<String, (String, Vec<u8>)>>>;

/// Answers GET and POST with `<header lines>` and a body; the request itself
/// at /echo.
struct Server {
    url: String,
    answers: Answers,
}

impl Server {
    fn start() -> Server {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let answers = Answers::default();
        let known = answers.clone();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut head = String::new();
                while reader.read_line(&mut head).is_ok_and(|read| read > 2) {}
                let length = head
                    .lines()
                    .find_map(|line| {
                        line.to_lowercase()
                            .strip_prefix("content-length: ")?
                            .parse()
                            .ok()
                    })
                    .unwrap_or(0);
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let path = head.split(' ').nth(1).unwrap_or_default().to_string();
                let (headers, body) = match path.as_str() {
                    "/echo" => (String::new(), [head.as_bytes(), &body].concat()),
                    _ => known
                        .lock()
                        .unwrap()
                        .get(&path)
                        .cloned()
                        .unwrap_or_default(),
                };
                let status = if headers.contains("location:") {
                    302
                } else {
                    200
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} OK\r\nconnection: close\r\ncontent-length: {}\r\n{headers}\r\n",
                    body.len()
                );
                let _ = stream.write_all(&body);
            }
        });
        Server { url, answers }
    }

    fn put(&self, path: &str, headers: &str, body: impl Into<Vec<u8>>) {
        self.answers
            .lock()
            .unwrap()
            .insert(path.into(), (headers.into(), body.into()));
    }
}

fn folder(name: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("hydra-hosters-{name}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn call(storage: PathBuf, unlock: &str) -> engine::Call {
    let manifest: Manifest = serde_json::from_value(serde_json::json!({
        "id": "test", "version": "1.0.0", "apiVersion": 1, "hosts": ["127.0.0.1"],
        "file": "test.js", "sha256": "0".repeat(64),
    }))
    .unwrap();
    let _ = rustls::crypto::ring::default_provider().install_default();
    engine::Call {
        network: net::Network::local(&["127.0.0.1".to_string()]),
        settings: Map::from_iter([("apiKey".to_string(), "secret".into())]),
        storage,
        source: format!("export default {{ async unlock(url, ctx) {{ {unlock} }} }};"),
        manifest,
    }
}

async fn run(unlock: &str, url: &str) -> Result<Value, Failure> {
    let folder = folder("run");
    let result = engine::run(call(folder.join("test.json"), unlock), "unlock", url.into()).await;
    let _ = std::fs::remove_dir_all(folder);
    result
}

#[tokio::test]
async fn a_script_uses_the_whole_context() {
    let server = Server::start();
    let answer = run(
        r#"
        const res = await ctx.http.post(url, { form: { a: "b c" }, headers: { "X-Key": ctx.settings.apiKey } });
        await ctx.sleep(1);
        const parsed = new URL("/p/q?x=1#h", "https://user@Example.com:8443/base");
        return {
          status: res.status, echo: res.text(), missing: res.headers.get("nope"),
          sha: ctx.sha256("abc").slice(0, 8), decoded: ctx.base64Decode("aGk="),
          parts: [parsed.origin, parsed.host, parsed.port, parsed.pathname, parsed.search, parsed.hash],
          isolated: ctx.runIsolated("x = 20; ({ sum: x + 1, ctx: typeof __ctx, host: typeof __host })"),
          changed: (parsed.searchParams.set("x", "a b"), String(parsed)),
          hidden: [typeof __host, typeof __bridge, typeof process],
        };
        "#,
        &format!("{}/echo", server.url),
    )
    .await
    .unwrap();
    assert_eq!(answer["status"], 200);
    let echo = answer["echo"].as_str().unwrap().to_lowercase();
    assert!(echo.starts_with("post /echo"), "{echo}");
    assert!(
        echo.contains("x-key: secret") && echo.ends_with("a=b+c"),
        "{echo}"
    );
    assert!(echo.contains(&crate::user_agent::browser().to_lowercase()));
    assert_eq!(answer["missing"], Value::Null);
    assert_eq!(answer["sha"], "ba7816bf");
    assert_eq!(answer["decoded"], "hi");
    assert_eq!(
        answer["parts"],
        serde_json::json!([
            "https://example.com:8443",
            "example.com:8443",
            "8443",
            "/p/q",
            "?x=1",
            "#h"
        ])
    );
    assert_eq!(
        answer["changed"],
        "https://user@example.com:8443/p/q?x=a+b#h"
    );
    assert_eq!(
        answer["isolated"],
        serde_json::json!({ "sum": 21, "ctx": "undefined", "host": "undefined" })
    );
    assert_eq!(
        answer["hidden"],
        serde_json::json!(["undefined", "undefined", "undefined"])
    );
}

#[tokio::test]
async fn a_script_cannot_leave_its_hosts() {
    let server = Server::start();
    server.put("/away", "location: https://example.com/\r\n", "");
    server.put("/near", "location: /echo\r\n", "");
    let get = "return (await ctx.http.get(url)).url;";
    let near = run(get, &format!("{}/near", server.url)).await.unwrap();
    assert_eq!(near, format!("{}/echo", server.url));
    for url in [
        "https://example.com/".to_string(),
        format!("{}/away", server.url),
    ] {
        let failure = run(get, &url).await.unwrap_err();
        assert!(
            failure.message.contains("Host not allowed"),
            "{}",
            failure.message
        );
    }
    let failure = run("await ctx.page.load(url)", &server.url)
        .await
        .unwrap_err();
    assert!(
        failure.message.contains("No page permission"),
        "{}",
        failure.message
    );
}

#[tokio::test]
async fn failures_keep_their_code() {
    let failure = run("throw ctx.error('not_found', 'gone')", "")
        .await
        .unwrap_err();
    assert_eq!(
        (failure.code.as_deref(), failure.message.as_str()),
        (Some("not_found"), "gone")
    );
    assert!(
        failure
            .into_error(Downloader::Rootz)
            .is(key::HOSTER_UNLOCK_FILE_NOT_FOUND)
    );

    let failure = run("null.x", "").await.unwrap_err();
    assert_eq!(failure.code, None);
    assert!(
        failure
            .into_error(Downloader::Rootz)
            .is(key::HOSTER_UNLOCK_UNAVAILABLE)
    );

    // nothing listens there
    let failure = run("await ctx.http.get(url)", "http://127.0.0.1:1/")
        .await
        .unwrap_err();
    assert!(matches!(
        failure.into_error(Downloader::Rootz),
        DlError::Network { .. }
    ));
}

#[tokio::test]
async fn a_stuck_script_stops() {
    let started = std::time::Instant::now();
    assert!(run("for (;;) {}", "").await.is_err());
    assert!(run("await ctx.sleep(1); for (;;) {}", "").await.is_err());
    assert!(run("await new Promise(() => {})", "").await.is_err());
    assert!(
        run("ctx.runIsolated('for (;;) {}', { timeoutMs: 100 })", "")
            .await
            .is_err()
    );
    assert!(
        run(
            "const a = []; for (;;) a.push('x'.repeat(1e6) + a.length)",
            ""
        )
        .await
        .is_err()
    );
    assert!(run("const f = () => f() + 1; f()", "").await.is_err());
    assert!(started.elapsed() < Duration::from_secs(20));
}

#[tokio::test]
async fn a_stored_value_expires_during_a_call() {
    let script = r#"
        ctx.storage.set("a", 1, { ttlSeconds: 0.01 });
        await ctx.sleep(50);
        return ctx.storage.get("a") ?? null;
    "#;
    assert_eq!(run(script, "").await.unwrap(), Value::Null);
}

#[tokio::test]
async fn an_expired_value_leaves_room() {
    let script = r#"
        ctx.storage.set("a", "x".repeat(1024 * 1024 - 10), { ttlSeconds: 0.01 });
        await ctx.sleep(50);
        ctx.storage.set("b", "x".repeat(100));
        return ctx.storage.get("b").length;
    "#;
    assert_eq!(run(script, "").await.unwrap(), 100);
}

#[tokio::test]
async fn a_range_size_must_make_sense() {
    let folder = folder("range");
    for (size, valid) in [("0", false), ("1e12", false), ("1048576", true)] {
        let script = format!("return {{ url: 'https://1.1.1.1/a', rangeSize: {size} }};");
        let mut call = call(folder.join("test.json"), &script);
        call.manifest.download_hosts = vec!["1.1.1.1".into()];
        let result = engine::unlock(call, "").await;
        assert_eq!(result.is_ok(), valid, "{size}: {result:?}");
    }
    let _ = std::fs::remove_dir_all(folder);
}

#[tokio::test]
async fn a_head_request_stays_one() {
    let server = Server::start();
    server.put("/moved", "location: /echo\r\n", "");
    let script = r#"
        const res = await ctx.http.head(url);
        return res.url.endsWith("/echo") && res.text() === "";
    "#;
    let url = format!("{}/moved", server.url);
    assert_eq!(run(script, &url).await.unwrap(), true);
}

#[tokio::test]
async fn storage_lasts_until_it_expires() {
    let folder = folder("storage");
    let file = folder.join("test.json");
    let script = r#"
        const before = [ctx.storage.get("a"), ctx.storage.get("b")];
        ctx.storage.set("a", { n: 1 });
        ctx.storage.set("b", 2, { ttlSeconds: 0.001 });
        return before.map((value) => value ?? null);
    "#;
    let none = engine::run(call(file.clone(), script), "unlock", "".into())
        .await
        .unwrap();
    assert_eq!(none, serde_json::json!([null, null]));
    tokio::time::sleep(Duration::from_millis(20)).await;
    let kept = engine::run(call(file, script), "unlock", "".into())
        .await
        .unwrap();
    assert_eq!(kept, serde_json::json!([{ "n": 1 }, null]));
    let _ = std::fs::remove_dir_all(folder);
}

// ---- the list

struct Site {
    server: Server,
    key: Ed25519KeyPair,
}

impl Site {
    fn new() -> Site {
        Site {
            server: Server::start(),
            key: Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap(),
        }
    }

    fn list(&self, folder: &std::path::Path) -> List {
        let key = self.key.public_key().as_ref().to_vec();
        List::with(
            folder.into(),
            format!("{}/index.json", self.server.url),
            vec![key],
        )
    }

    /// Publishes one script of PixelDrain.
    fn publish(&self, day: u32, source: &str) {
        let index = serde_json::json!({
            "apiVersion": 1,
            "publishedAt": format!("2026-12-{day:02}T00:00:00.000Z"),
            "hosters": [
                { "id": "pixeldrain", "version": format!("1.0.{day}"), "apiVersion": 1, "hosts": ["pixeldrain.com"],
                  "file": "files/pixeldrain.js", "sha256": list::hash(source.as_bytes()), "unknown": true },
                { "id": "later", "apiVersion": 2 },
            ],
        })
        .to_string();
        let signature = data_encoding::BASE64.encode(self.key.sign(index.as_bytes()).as_ref());
        self.server.put(
            "/index.json",
            &format!("x-hydra-signature: {signature}\r\n"),
            index,
        );
        self.server.put("/files/pixeldrain.js", "", source);
    }
}

#[tokio::test]
async fn the_list_updates_and_stays_on_disk() {
    let (site, folder) = (Site::new(), folder("list"));
    let source = |list: &List| list.script("pixeldrain").map(|(_, source)| source);

    let list = site.list(&folder);
    assert_eq!(source(&list), None);
    site.publish(10, "first");
    list.refresh().await.unwrap();
    assert_eq!(source(&list).as_deref(), Some("first"));
    assert!(list.manifest("later").is_none());

    site.publish(11, "second");
    list.refresh().await.unwrap();
    assert_eq!(source(&list).as_deref(), Some("second"));
    let scripts = std::fs::read_dir(&folder).unwrap().flatten();
    let scripts = scripts.filter(|e| e.path().extension().is_some_and(|e| e == "js"));
    assert_eq!(scripts.count(), 1);

    // an older list is refused
    site.publish(9, "old");
    assert!(list.refresh().await.is_err());
    // the site is down: the saved copy is used
    let reopened = site.list(&folder);
    assert_eq!(source(&reopened).as_deref(), Some("second"));

    // a script changed on disk doesn't run, and comes back with the next update
    let (manifest, _) = reopened.script("pixeldrain").unwrap();
    std::fs::write(folder.join(format!("{}.js", manifest.sha256)), "evil").unwrap();
    assert_eq!(source(&reopened), None);
    site.publish(11, "second");
    reopened.refresh().await.unwrap();
    assert_eq!(source(&reopened).as_deref(), Some("second"));
    let _ = std::fs::remove_dir_all(folder);
}

#[tokio::test]
async fn a_changed_list_or_script_is_refused() {
    let (site, folder) = (Site::new(), folder("forged"));
    let list = site.list(&folder);

    site.publish(10, "first");
    site.server.put("/files/pixeldrain.js", "", "evil");
    assert!(list.refresh().await.is_err());

    let (headers, body) = site.server.answers.lock().unwrap()["/index.json"].clone();
    let changed = String::from_utf8(body.clone())
        .unwrap()
        .replace("pixeldrain.com", "evil.com");
    site.server.put("/index.json", &headers, changed);
    assert!(list.refresh().await.is_err());
    site.server.put("/index.json", "", body);
    assert!(list.refresh().await.is_err());
    assert!(list.manifest("pixeldrain").is_none());

    // and on disk
    site.publish(10, "first");
    list.refresh().await.unwrap();
    let saved = folder.join("index.signed");
    let text = std::fs::read_to_string(&saved)
        .unwrap()
        .replace("pixeldrain.com", "evil.com");
    std::fs::write(&saved, text).unwrap();
    assert!(site.list(&folder).manifest("pixeldrain").is_none());
    let _ = std::fs::remove_dir_all(folder);
}

/// Real links through the scripts of `HYDRA_HOSTERS_URL`:
/// `HYDRA_HOSTERS_LINKS="gofile=https://… pixeldrain=https://…"`.
#[tokio::test]
#[ignore = "uses the real sites"]
async fn unlocks_real_links() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let folder = folder("live");
    let scripts = Scripts::open(folder.clone());
    scripts.list.refresh().await.unwrap();
    for link in std::env::var("HYDRA_HOSTERS_LINKS")
        .unwrap()
        .split_whitespace()
    {
        let (id, url) = link.split_once('=').unwrap();
        let downloader = [
            Downloader::ArchiveOrg,
            Downloader::FileKeeper,
            Downloader::Gofile,
            Downloader::Mediafire,
            Downloader::PixelDrain,
            Downloader::Rootz,
        ]
        .into_iter()
        .find(|d| script_id(*d) == Some(id))
        .unwrap();
        let result = scripts.unlock(downloader, url).await;
        assert!(matches!(result, Ok(Some(_))), "{id}: {result:?}");
    }
    let _ = std::fs::remove_dir_all(folder);
}
