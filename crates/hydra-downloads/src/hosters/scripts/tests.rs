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
        storage: Some(Arc::new(engine::StorageFile::new(storage))),
        turn: None,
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
    let pixeldrain = |list: &List| list.manifests().into_iter().find(|m| m.id == "pixeldrain");
    let source = |list: &List| list.source(&pixeldrain(list)?);

    let list = site.list(&folder);
    assert_eq!(source(&list), None);
    site.publish(10, "first");
    list.refresh().await.unwrap();
    assert_eq!(source(&list).as_deref(), Some("first"));
    assert_eq!(list.manifests().len(), 1);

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
    let manifest = pixeldrain(&reopened).unwrap();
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
    assert!(list.manifests().is_empty());

    // and on disk
    site.publish(10, "first");
    list.refresh().await.unwrap();
    let saved = folder.join("index.signed");
    let text = std::fs::read_to_string(&saved)
        .unwrap()
        .replace("pixeldrain.com", "evil.com");
    std::fs::write(&saved, text).unwrap();
    assert!(site.list(&folder).manifests().is_empty());
    let _ = std::fs::remove_dir_all(folder);
}

// ---- the user's scripts

fn user_script(version: &str, hosts: &str) -> String {
    format!(
        r#"const SITE = "https://mine.example/*";
        export default {{
            id: "mine", name: " My\n hoster ", version: "{version}", apiVersion: 1,
            matches: [SITE], hosts: {hosts},
            settings: {{ apiKey: {{ type: "secret", label: "API key" }} }},
            async unlock(url, ctx) {{ return {{ url: `https://mine.example/${{ctx.settings.apiKey}}` }}; }},
        }};"#
    )
}

#[tokio::test]
async fn a_user_script_is_added_updated_and_removed() {
    let (server, folder) = (Server::start(), folder("user"));
    let url = format!("{}/mine.js", server.url);
    let version = |scripts: &UserScripts| scripts.all()[0].manifest.version.clone();
    server.put(
        "/mine.js",
        "",
        user_script("1", r#"["mine.example", "*.mine.example"]"#),
    );

    let scripts = UserScripts::open(&folder);
    let found = scripts.find(&url).await.unwrap();
    assert_eq!(found.manifest.name, "My hoster");
    assert_eq!(found.manifest.sites(), ["mine.example"]);
    assert_eq!(found.manifest.settings["apiKey"].label, "API key");
    assert!(scripts.all().is_empty());
    // the script can't change between the question and the answer
    server.put(
        "/mine.js",
        "",
        user_script("2", r#"["mine.example", "cdn.mine.example"]"#),
    );
    scripts.add(&found).unwrap();
    assert_eq!(version(&scripts), "1");
    assert_eq!(
        scripts.find(&url).await.unwrap_err(),
        AddError::AlreadyAdded
    );

    // hosts it already reached: no question
    scripts.refresh().await.unwrap();
    assert_eq!(version(&scripts), "2");

    // another host: a question, asked once
    let refused = user_script("3", r#"["mine.example", "other.example"]"#);
    server.put("/mine.js", "", refused.clone());
    scripts.refresh().await.unwrap();
    let script = scripts.all().remove(0);
    assert_eq!(script.manifest.version, "2");
    let update = script.update.unwrap();
    assert_eq!(new_hosts(&script.manifest, &update), ["other.example"]);
    scripts.answer_update("mine", &update, false).unwrap();
    scripts.refresh().await.unwrap();
    assert!(scripts.all()[0].update.is_none());

    let more = user_script("4", r#"["mine.example", "other.example"]"#);
    server.put("/mine.js", "", more.clone());
    scripts.refresh().await.unwrap();
    // the author goes back to the refused version, then forward again
    server.put("/mine.js", "", refused);
    scripts.refresh().await.unwrap();
    assert!(scripts.all()[0].update.is_none());
    server.put("/mine.js", "", more);
    scripts.refresh().await.unwrap();
    // an answer to an earlier version doesn't count
    assert!(scripts.answer_update("mine", &update, true).is_err());
    assert_eq!(version(&scripts), "2");
    // and after a restart
    let scripts = UserScripts::open(&folder);
    let update = scripts.all().remove(0).update.unwrap();
    scripts.answer_update("mine", &update, true).unwrap();
    assert_eq!(version(&scripts), "4");
    let manifest = scripts.all()[0].manifest.clone();
    assert!(scripts.source(&manifest).is_some());

    scripts.remove("mine").unwrap();
    assert!(scripts.all().is_empty() && scripts.source(&manifest).is_none());
    assert!(UserScripts::open(&folder).all().is_empty());
    let _ = std::fs::remove_dir_all(folder);
}

#[tokio::test]
async fn what_is_not_a_hoster_is_refused() {
    let (server, folder) = (Server::start(), folder("refused"));
    let scripts = UserScripts::open(&folder);
    let good = user_script("1", r#"["mine.example"]"#);
    let cases = [
        ("<!doctype html>".to_string(), AddError::NotAHoster),
        ("export default {}".to_string(), AddError::NotAHoster),
        ("for (;;) {}".to_string(), AddError::NotAHoster),
        (
            good.replace("async unlock", "async open"),
            AddError::NotAHoster,
        ),
        (
            good.replace("\"mine\"", "\"../mine\""),
            AddError::NotAHoster,
        ),
        (
            good.replace("[SITE]", "[{ regex: '(' }]"),
            AddError::NotAHoster,
        ),
        (
            good.replace("[\"mine.example\"]", "[\"localhost\"]"),
            AddError::NotAHoster,
        ),
        (
            good.replace("apiVersion: 1", "apiVersion: 2"),
            AddError::NotSupported,
        ),
        (
            good.replace("apiVersion: 1", "apiVersion: 1, permissions: ['page']"),
            AddError::NotSupported,
        ),
    ];
    for (source, error) in cases {
        server.put("/mine.js", "", source.clone());
        let found = scripts.find(&format!("{}/mine.js", server.url)).await;
        assert_eq!(found.unwrap_err(), error, "{source}");
    }
    for url in [
        "",
        "mine.js",
        "http://mine.example/a.js",
        "https://localhost/a.js",
    ] {
        assert_eq!(scripts.find(url).await.unwrap_err(), AddError::InvalidUrl);
    }
    let gone = scripts.find("http://127.0.0.1:1/mine.js").await;
    assert_eq!(gone.unwrap_err(), AddError::Unreachable);
    // a redirect to an address the user couldn't enter
    let port = server.url.rsplit(':').next().unwrap();
    for (host, allowed) in [("localhost", false), ("127.0.0.1", true)] {
        let location = format!("location: http://{host}:{port}/good.js\r\n");
        server.put("/moved.js", &location, "");
        server.put("/good.js", "", good.clone());
        let found = scripts.find(&format!("{}/moved.js", server.url)).await;
        assert_eq!(found.is_ok(), allowed, "{host}");
    }
    let _ = std::fs::remove_dir_all(folder);
}

#[tokio::test]
async fn a_script_checks_links() {
    let folder = folder("check");
    let urls = [
        "https://a.example/1".to_string(),
        "https://a.example/2".into(),
    ];
    let check = async |method: &str| {
        let mut call = call(folder.join("test.json"), "");
        call.source = format!("export default {{ {method} async unlock() {{}} }};");
        engine::check(call, &urls).await
    };
    let answer = check(
        "async check(urls) { return urls.map((u) => u.endsWith(1) ? 'online' : 'offline'); },",
    );
    assert_eq!(answer.await.unwrap(), ["online", "offline"]);
    assert!(check("").await.unwrap().is_empty());
    assert!(
        check("async check() { return ['online']; },")
            .await
            .is_err()
    );
    assert!(check("async check() { return 'online'; },").await.is_err());
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn the_sites_are_the_links_a_script_opens() {
    let sites = |matches: Value, from_user: bool| {
        let mut manifest = call(PathBuf::new(), "").manifest;
        manifest.hosts = vec!["api.example".into()];
        manifest.matches = matches.as_array().unwrap().clone();
        manifest.from_user = from_user;
        manifest.sites()
    };
    let links = serde_json::json!(["https://www.a.example/*", "https://*.b.example/x", "*"]);
    assert_eq!(sites(links, true), ["a.example", "*.b.example", "*"]);
    let regex = serde_json::json!([{ "regex": "^https://.*" }]);
    assert_eq!(sites(regex.clone(), true), ["^https://.*"]);
    assert_eq!(sites(regex, false), ["api.example"]);
}

#[tokio::test]
async fn two_scripts_never_share_a_number() {
    let (server, folder) = (Server::start(), folder("numbers"));
    let ids = ["collision-1647", "collision-23591"];
    let [first, second] = ids.map(|id| registry::downloader(&user_key(id)));
    assert_eq!(first, second);
    for id in ids {
        let script =
            user_script("1", r#"["mine.example"]"#).replace("\"mine\"", &format!("\"{id}\""));
        server.put(&format!("/{id}.js"), "", script);
    }
    let scripts = UserScripts::open(&folder);
    let [first, second] = ids.map(|id| format!("{}/{id}.js", server.url));
    let first = scripts.find(&first).await.unwrap();
    let second = scripts.find(&second).await.unwrap();
    scripts.add(&first).unwrap();
    assert_eq!(scripts.add(&second).unwrap_err(), AddError::AlreadyAdded);
    let _ = std::fs::remove_dir_all(folder);
}

/// The storage of a removed script stays gone, and a check that was given up
/// ends before the next call begins.
#[tokio::test]
async fn a_running_call_keeps_its_turn_and_no_removed_storage() {
    const CALL_MS: u64 = 300;
    const DURING_CALL: Duration = Duration::from_millis(CALL_MS / 2);
    let (server, folder) = (Server::start(), folder("turns"));
    let script = user_script("1", r#"["mine.example"]"#).replace(
        "async unlock(url, ctx) {",
        &format!("async unlock(url, ctx) {{ ctx.storage.set('a', 1); await ctx.sleep({CALL_MS});"),
    );
    server.put("/mine.js", "", script);
    let list = List::with(folder.clone(), String::new(), Vec::new());
    let scripts = Scripts::with_list(folder.clone(), None, list);
    scripts.set_enabled(true);
    let url = format!("{}/mine.js", server.url);
    scripts.add(&scripts.find(&url).await.unwrap()).unwrap();
    let mine = registry::downloader("user/mine");
    let file = folder.join("storage/user/mine.json");

    // given up: its worker still has the turn until it saved
    let given_up = scripts.unlock(mine, "https://mine.example/1");
    let _ = tokio::time::timeout(DURING_CALL, given_up).await;
    let running = scripts.call(mine).unwrap().unwrap().1;
    let _turn = running.lock_owned().await;
    assert!(file.exists());
    drop(_turn);

    let remove = async {
        tokio::time::sleep(DURING_CALL).await;
        scripts.remove("user/mine").unwrap();
        assert!(!file.exists());
    };
    let _ = tokio::join!(scripts.unlock(mine, "https://mine.example/1"), remove);
    let _turn = scripts.turns();
    assert!(_turn.is_empty() && !file.exists());
    drop(_turn);
    let _ = std::fs::remove_dir_all(folder);
}

#[tokio::test]
async fn preferences_reach_a_script() {
    let (server, folder) = (Server::start(), folder("preferences"));
    let db = Arc::new(Db::open(&folder.join("db")).unwrap());
    let mine = registry::downloader("user/mine");
    let own = registry::downloader("user/off-test");
    let set = |hosters: Value| {
        let preferences = serde_json::json!({ registry::PREFERENCE: hosters });
        db.put(hydra_db::keys::USER_PREFERENCES, &preferences)
            .unwrap();
    };
    set(serde_json::json!({ "user/off-test": { "enabled": false } }));
    let list = List::with(folder.clone(), String::new(), Vec::new());
    let scripts = Scripts::with_list(folder.clone(), Some(db.clone()), list);
    assert!(!registry::is_off(own));
    scripts.set_enabled(true);
    assert!(registry::is_off(own) && !registry::is_off(mine));

    server.put("/mine.js", "", user_script("1", r#"["mine.example"]"#));
    let found = scripts
        .find(&format!("{}/mine.js", server.url))
        .await
        .unwrap();
    scripts.add(&found).unwrap();
    assert!(scripts.has(mine));
    scripts.set_enabled(false);
    assert!(!scripts.has(mine));
    scripts.set_enabled(true);
    set(serde_json::json!({ "user/mine": { "settings": { "apiKey": "k", "other": "x" } } }));
    scripts.preferences_changed();
    assert!(!registry::is_off(own));
    let settings = scripts.settings("user/mine", &found.manifest);
    assert_eq!(
        Value::Object(settings),
        serde_json::json!({ "apiKey": "k" })
    );
    scripts.remove("user/mine").unwrap();
    assert!(!scripts.has(mine));
    let _ = std::fs::remove_dir_all(folder);
}

/// Real links through the scripts of `HYDRA_HOSTERS_URL`:
/// `HYDRA_HOSTERS_LINKS="gofile=https://… pixeldrain=https://…"`.
#[tokio::test]
#[ignore = "uses the real sites"]
async fn unlocks_real_links() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let folder = folder("live");
    let scripts = Scripts::open(folder.clone(), None);
    scripts.set_enabled(true);
    scripts.list.refresh().await.unwrap();
    for link in std::env::var("HYDRA_HOSTERS_LINKS")
        .unwrap()
        .split_whitespace()
    {
        let (id, url) = link.split_once('=').unwrap();
        let downloader = own_downloader(id).unwrap_or_else(|| registry::downloader(id));
        let checked = scripts.check(downloader, &[url.to_string()]).await;
        println!("{id} check: {checked:?}");
        let result = scripts.unlock(downloader, url).await;
        assert!(matches!(result, Ok(Some(_))), "{id}: {result:?}");

        // the same script, added by its URL
        let script = format!("https://hosters.hydra-images.net/hosters/{id}.js");
        let found = match scripts.find(&script).await {
            Ok(found) => found,
            // It uses the hidden page, which only Hydra's own can.
            Err(AddError::NotSupported) => continue,
            Err(error) => panic!("user/{id}: {error:?}"),
        };
        scripts.add(&found).unwrap();
        let mine = registry::downloader(&user_key(id));
        assert!(hydra_core::repacks::downloaders_for_uri(url).contains(&mine));
        let result = scripts.unlock(mine, url).await;
        assert!(matches!(result, Ok(Some(_))), "user/{id}: {result:?}");
    }
    let _ = std::fs::remove_dir_all(folder);
}
