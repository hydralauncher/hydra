//! Downloads from a small server that limits and drops connections.

use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Once};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::*;

const MB: usize = 1024 * 1024;
/// Longer than a connection may be silent before another one helps it.
const BREAK: Duration = Duration::from_millis(2200);
/// A silent connection is given up after ten seconds.
const BEFORE_IT_IS_GIVEN_UP: Duration = Duration::from_secs(9);

/// How the server behaves.
#[derive(Clone, Copy, Default)]
struct Rules {
    /// Transfers at once; more get HTTP 429
    most: Option<usize>,
    /// Each connection closes after this many bytes
    drop_after: Option<usize>,
    /// Requests allowed in all until `quiet` is over
    requests: Option<usize>,
    quiet: Duration,
    /// Bytes per second of each connection
    speed: Option<usize>,
    /// The second connection sends nothing more after this many bytes
    silent_after: Option<usize>,
    /// Each connection rests for [`BREAK`] after this many bytes
    burst: Option<usize>,
}

#[derive(Default)]
struct Seen {
    connections: usize,
    active: usize,
    peak: usize,
    requests: usize,
    refused: Vec<Instant>,
}

struct Server {
    url: String,
    data: Arc<Vec<u8>>,
    seen: Arc<Mutex<Seen>>,
    address: SocketAddr,
    stopping: Arc<AtomicBool>,
    listening: Option<JoinHandle<()>>,
}

impl Server {
    /// Each test has its own `address`: downloads remember a server's limits.
    fn start(address: &str, size: usize, rules: Rules) -> Server {
        let listener = TcpListener::bind((address, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let url = format!("http://{address}/file.bin");
        let data: Arc<Vec<u8>> = Arc::new(
            (0..size as u32)
                .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
                .collect(),
        );
        let seen = Arc::new(Mutex::new(Seen::default()));
        let (served, counts) = (data.clone(), seen.clone());
        let stopping = Arc::new(AtomicBool::new(false));
        let stop = stopping.clone();
        let listening = std::thread::spawn(move || {
            let mut connections = Vec::new();
            for stream in listener.incoming().flatten() {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(handle) = stream.try_clone() else {
                    continue;
                };
                let (data, seen) = (served.clone(), counts.clone());
                let serving = std::thread::spawn(move || {
                    let _ = serve(&stream, &data, &seen, rules);
                    // the handle kept for stopping would hold it open
                    let _ = stream.shutdown(Shutdown::Both);
                });
                connections.push((handle, serving));
            }
            for (stream, serving) in connections {
                let _ = stream.shutdown(Shutdown::Both);
                let _ = serving.join();
            }
        });
        Server {
            url,
            data,
            seen,
            address,
            stopping,
            listening: Some(listening),
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::SeqCst);
        // a last connection wakes the listener
        if TcpStream::connect(self.address).is_ok()
            && let Some(listening) = self.listening.take()
        {
            let _ = listening.join();
        }
    }
}

fn serve(
    mut stream: &TcpStream,
    data: &[u8],
    seen: &Mutex<Seen>,
    rules: Rules,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut left = rules.drop_after.unwrap_or(usize::MAX);
    let second = {
        let mut seen = seen.lock().unwrap();
        seen.connections += 1;
        seen.connections == 2
    };
    let mut until_break = rules.burst.unwrap_or(usize::MAX);
    let mut until_silent = rules.silent_after.filter(|_| second).unwrap_or(usize::MAX);
    loop {
        let (mut start, mut end) = (0, data.len() - 1);
        let mut line = String::new();
        while reader.read_line(&mut line)? > 0 && line != "\r\n" {
            if let Some(range) = line.to_lowercase().strip_prefix("range: bytes=") {
                let (from, to) = range.trim().split_once('-').unwrap();
                start = from.parse().unwrap();
                end = to.parse().unwrap_or(end).min(end);
            }
            line.clear();
        }
        if line.is_empty() {
            return Ok(());
        }
        let refused = {
            let mut seen = seen.lock().unwrap();
            seen.requests += 1;
            let refused = rules.most.is_some_and(|most| seen.active >= most)
                || rules.requests.is_some_and(|allowed| {
                    let quiet = seen.refused.first().map(Instant::elapsed);
                    seen.requests > allowed && quiet.is_none_or(|quiet| quiet < rules.quiet)
                });
            if refused {
                seen.refused.push(Instant::now());
            } else {
                seen.active += 1;
                seen.peak = seen.peak.max(seen.active);
            }
            refused
        };
        if refused {
            let quiet = rules.quiet.as_secs();
            write!(
                stream,
                "HTTP/1.1 429 No\r\nRetry-After: {quiet}\r\nContent-Length: 0\r\n\r\n"
            )?;
            continue;
        }
        let sent = (|| -> std::io::Result<()> {
            write!(
                stream,
                "HTTP/1.1 206 Yes\r\nETag: \"1\"\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{}\r\n\r\n",
                end + 1 - start,
                data.len()
            )?;
            for piece in data[start..=end].chunks(64 * 1024) {
                if left < piece.len() {
                    return Err(std::io::ErrorKind::ConnectionReset.into());
                }
                left -= piece.len();
                if until_silent < piece.len() {
                    // until the client closes it
                    reader.read_line(&mut String::new())?;
                    return Err(std::io::ErrorKind::ConnectionReset.into());
                }
                until_silent -= piece.len();
                if until_break < piece.len() {
                    std::thread::sleep(BREAK);
                    until_break = rules.burst.unwrap_or(usize::MAX);
                }
                until_break -= piece.len();
                stream.write_all(piece)?;
                if let Some(speed) = rules.speed {
                    std::thread::sleep(Duration::from_secs_f64(piece.len() as f64 / speed as f64));
                }
            }
            Ok(())
        })();
        seen.lock().unwrap().active -= 1;
        sent?;
    }
}

/// An empty folder for one test, with the range metadata beside it.
fn folder(name: &str) -> PathBuf {
    static SETUP: Once = Once::new();
    let root = std::env::temp_dir().join(format!("hydra-http-{}", std::process::id()));
    SETUP.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
        range_state::configure_directory(root.join("ranges"));
    });
    let folder = root.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn options(server: &Server, folder: &Path, connections: usize) -> Options {
    let mut options = Options::new(&server.url, folder, Some("file.bin".into()));
    options.parallel_range_connections = Some(connections);
    options
}

/// The file is the server's, byte for byte, and nothing else is left.
fn assert_complete(server: &Server, folder: &Path) {
    let file = folder.join("file.bin");
    assert!(std::fs::read(&file).unwrap() == *server.data, "wrong bytes");
    assert!(range_state::read(&file).unwrap().is_none());
    std::fs::remove_dir_all(folder).unwrap();
    // the last test leaves nothing behind
    let root = folder.parent().unwrap();
    let _ = std::fs::remove_dir(root.join("ranges"));
    let _ = std::fs::remove_dir(root);
}

#[tokio::test(flavor = "multi_thread")]
async fn keeps_to_the_connections_a_server_allows() {
    let rules = Rules {
        most: Some(2),
        speed: Some(20 * MB),
        ..Rules::default()
    };
    let (server, folder) = (Server::start("127.0.0.2", 60 * MB, rules), folder("limit"));
    HttpDownloader::new()
        .start(options(&server, &folder, 8))
        .await
        .unwrap();
    assert_complete(&server, &folder);
    let seen = server.seen.lock().unwrap();
    assert_eq!(seen.peak, 2);
    assert!(seen.refused.len() <= 3, "{} refused", seen.refused.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dropped_connection_goes_on_where_it_stopped() {
    let rules = Rules {
        drop_after: Some(9 * MB),
        speed: Some(40 * MB),
        ..Rules::default()
    };
    let (server, folder) = (Server::start("127.0.0.3", 80 * MB, rules), folder("drop"));
    HttpDownloader::new()
        .start(options(&server, &folder, 4))
        .await
        .unwrap();
    assert_complete(&server, &folder);
}

#[tokio::test(flavor = "multi_thread")]
async fn asks_nothing_while_the_server_wants_quiet() {
    let rules = Rules {
        requests: Some(1),
        quiet: Duration::from_secs(2),
        speed: Some(20 * MB),
        ..Rules::default()
    };
    let (server, folder) = (Server::start("127.0.0.4", 60 * MB, rules), folder("quiet"));
    HttpDownloader::new()
        .start(options(&server, &folder, 4))
        .await
        .unwrap();
    assert_complete(&server, &folder);
    let seen = server.seen.lock().unwrap();
    let first = seen.refused[0];
    // only requests that were already on their way
    assert!(
        seen.refused
            .iter()
            .all(|at| at.duration_since(first) < Duration::from_millis(500)),
        "asked again too early"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn resumes_after_pauses() {
    let rules = Rules {
        speed: Some(10 * MB),
        ..Rules::default()
    };
    let (server, folder) = (Server::start("127.0.0.5", 60 * MB, rules), folder("pause"));
    for _ in 0..3 {
        let downloader = HttpDownloader::new();
        let run = tokio::spawn({
            let (downloader, options) = (downloader.clone(), options(&server, &folder, 4));
            async move { downloader.start(options).await }
        });
        tokio::time::sleep(Duration::from_millis(700)).await;
        downloader.pause();
        run.await.unwrap().unwrap();
    }
    let saved = range_state::downloaded_bytes(&folder.join("file.bin")).unwrap();
    assert!(saved > 10 * MB as u64 && saved < 60 * MB as u64, "{saved}");
    HttpDownloader::new()
        .start(options(&server, &folder, 4))
        .await
        .unwrap();
    assert_complete(&server, &folder);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_silent_connection_does_not_hold_up_the_file() {
    let rules = Rules {
        silent_after: Some(5 * MB),
        speed: Some(20 * MB),
        ..Rules::default()
    };
    let (server, folder) = (Server::start("127.0.0.6", 60 * MB, rules), folder("silent"));
    let began = Instant::now();
    HttpDownloader::new()
        .start(options(&server, &folder, 4))
        .await
        .unwrap();
    assert!(began.elapsed() < BEFORE_IT_IS_GIVEN_UP);
    assert_complete(&server, &folder);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_that_sends_in_bursts_is_kept() {
    /// The file in the shortest ranges
    const RANGES: usize = 2;
    let rules = Rules {
        burst: Some(3 * MB),
        ..Rules::default()
    };
    let (server, folder) = (Server::start("127.0.0.7", 16 * MB, rules), folder("bursts"));
    HttpDownloader::new()
        .start(options(&server, &folder, 1))
        .await
        .unwrap();
    assert_complete(&server, &folder);
    assert_eq!(server.seen.lock().unwrap().requests, RANGES);
}
