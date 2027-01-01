//! How many connections a download opens to its server.
//!
//! Hosters limit the connections of one IP address, and some block an address
//! that keeps trying, so a download starts with few, adds more only while
//! they make it faster, and never goes past the hoster's limit ([`most_for`]).
//! A server that refuses a connection gets fewer for a while, also in the next
//! files.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use hydra_core::repacks::Downloader;

/// A download starts with its server's limit divided by this.
const START_DIVISOR: usize = 2;
/// It never starts with more than this.
const MOST_AT_FIRST: usize = 4;
/// Connections to a server whose limit is not known.
pub const MOST_BY_DEFAULT: usize = 4;
const MOST_FOR_DEBRID: usize = 12;
/// Services known to take more connections than the default.
const MOST_FOR_GENEROUS_HOSTS: usize = 8;
/// A new connection takes a moment to reach its speed.
const SETTLE: Duration = Duration::from_millis(1500);
const MEASURE: Duration = Duration::from_millis(1500);
/// How many times as many connections each step up tries.
const GROWTH: usize = 2;
/// More connections stay only when the download gets this much faster.
const WORTH_IT: f64 = 1.15;
/// The line or the server may have more to give later.
const TRY_AGAIN: Duration = Duration::from_secs(60);
const MAX_TRIES: u32 = 3;
/// The end of a host name that all servers of a hoster share: `example.com`.
const SHARED_HOST_LABELS: usize = 2;
/// How long a server's refusal counts.
const REFUSAL_LASTS: Duration = Duration::from_secs(10 * 60);

/// The most connections for a file of `downloader`, below what the service
/// allows or other download managers use with it. Real-Debrid names its own
/// with each link.
pub fn most_for(downloader: Downloader) -> usize {
    match downloader {
        // 16 per account
        Downloader::TorBox => MOST_FOR_DEBRID,
        // 16 per file, 32 per address
        Downloader::AllDebrid => MOST_FOR_DEBRID,
        Downloader::Premiumize | Downloader::Mediafire | Downloader::Datanodes => {
            MOST_FOR_GENEROUS_HOSTS
        }
        _ => MOST_BY_DEFAULT,
    }
}

// ---- what servers taught us

#[derive(Clone, Copy, Default)]
struct Known {
    /// The count that worked best last time
    best: Option<usize>,
    /// It refused more than this
    limit: Option<(usize, Instant)>,
    /// What fewer connections than `best` reached, until `best` is measured
    trying: Option<Level>,
}

static SERVERS: Mutex<Option<HashMap<String, Known>>> = Mutex::new(None);

fn servers() -> MutexGuard<'static, Option<HashMap<String, Known>>> {
    SERVERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The servers of a hoster share its limits: `file-eu-1.example.com` and
/// `file-us-2.example.com` are both `example.com`.
pub fn server_of(url: &str) -> String {
    let Some(host) = reqwest::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
    else {
        return String::new();
    };
    if host.parse::<std::net::IpAddr>().is_ok() || host.starts_with('[') {
        return host;
    }
    let labels: Vec<&str> = host.split('.').collect();
    labels[labels.len().saturating_sub(SHARED_HOST_LABELS)..].join(".")
}

fn limit_of(server: &str) -> Option<usize> {
    let (limit, at) = servers().as_ref()?.get(server)?.limit?;
    (at.elapsed() < REFUSAL_LASTS).then_some(limit)
}

fn learn(server: &str, change: impl FnOnce(&mut Known)) {
    change(
        servers()
            .get_or_insert_default()
            .entry(server.to_string())
            .or_default(),
    );
}

// ---- one download

/// What a level of connections reached.
#[derive(Clone, Copy)]
struct Level {
    connections: usize,
    speed: f64,
}

/// Decides how many connections a download uses while it runs.
pub struct Connections {
    server: String,
    /// What the hoster allows
    allowed: usize,
    /// The same, or less after a refusal
    most: usize,
    wanted: usize,
    /// When `wanted` last changed
    since: Instant,
    /// The bytes when the measurement began
    from: Option<(Instant, u64)>,
    previous: Option<Level>,
    /// No more changes until then
    rest_until: Option<Instant>,
    tries: u32,
}

impl Connections {
    pub fn new(url: &str, most: usize, now: Instant) -> Self {
        let server = server_of(url);
        let allowed = most.max(1);
        let most = limit_of(&server).map_or(allowed, |limit| limit.clamp(1, allowed));
        let known = servers()
            .as_ref()
            .and_then(|s| s.get(&server))
            .copied()
            .unwrap_or_default();
        let wanted = known
            .best
            .unwrap_or((most / START_DIVISOR).min(MOST_AT_FIRST))
            .clamp(1, most);
        Connections {
            server,
            allowed,
            most,
            wanted,
            since: now,
            from: None,
            // this file may allow fewer connections than the last one
            previous: known.trying.filter(|level| level.connections < wanted),
            rest_until: None,
            tries: 0,
        }
    }

    pub fn wanted(&self) -> usize {
        self.wanted
    }

    fn set(&mut self, wanted: usize, now: Instant) {
        self.wanted = wanted;
        self.since = now;
        self.from = None;
    }

    /// The count is right for now.
    fn rest(&mut self, now: Instant) {
        self.previous = None;
        self.from = None;
        self.tries += 1;
        self.rest_until = Some(now + TRY_AGAIN);
        let best = self.wanted;
        learn(&self.server, |known| {
            known.best = Some(best);
            known.trying = None;
        });
    }

    /// Call it a few times a second with the bytes received so far; `may_grow`
    /// is false when more connections would be pointless.
    pub fn update(&mut self, now: Instant, bytes: u64, running: usize, may_grow: bool) {
        if let Some(until) = self.rest_until {
            if now < until || self.tries >= MAX_TRIES {
                return;
            }
            self.rest_until = None;
            self.most = limit_of(&self.server).map_or(self.allowed, |l| l.clamp(1, self.allowed));
            self.set(self.wanted, now);
        }
        // connections still start or end, or the last ones have no work
        if running != self.wanted || (!may_grow && self.previous.is_none()) {
            self.set(self.wanted, now);
            return;
        }
        if now - self.since < SETTLE {
            return;
        }
        let Some((start, first)) = self.from else {
            self.from = Some((now, bytes));
            return;
        };
        if now - start < MEASURE {
            return;
        }
        let speed = bytes.saturating_sub(first) as f64 / (now - start).as_secs_f64();
        if let Some(previous) = &self.previous
            && speed < previous.speed * WORTH_IT
        {
            self.set(previous.connections, now);
            return self.rest(now);
        }
        if self.wanted >= self.most || !may_grow {
            return self.rest(now);
        }
        let reached = Level {
            connections: self.wanted,
            speed,
        };
        self.previous = Some(reached);
        self.set((self.wanted * GROWTH).min(self.most), now);
        // a short file ends before this is measured: the next one goes on here
        let best = self.wanted;
        learn(&self.server, |known| {
            known.best = Some(best);
            known.trying = Some(reached);
        });
    }

    /// The server refused a connection while `others` went on. It gets no
    /// more than those for a while; `remember` also for its next files.
    pub fn refused(&mut self, others: usize, remember: bool, now: Instant) {
        let limit = others.max(1);
        self.most = self.most.min(limit);
        self.previous = None;
        self.tries = 0;
        self.rest_until = Some(now + REFUSAL_LASTS);
        self.set(self.wanted.min(limit), now);
        if remember {
            learn(&self.server, |known| {
                let limit = known
                    .limit
                    .filter(|(_, at)| at.elapsed() < REFUSAL_LASTS)
                    .map_or(limit, |(old, _)| old.min(limit));
                known.limit = Some((limit, now));
                known.best = known.best.map(|best| best.min(limit));
                known.trying = None;
            });
        }
    }

    /// A connection kept failing while `others` went on.
    pub fn lost(&mut self, others: usize, now: Instant) {
        self.previous = None;
        self.rest_until = Some(now + TRY_AGAIN);
        self.set(self.wanted.min(others.max(1)), now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `c` for `seconds` against a server that gives `per` bytes per
    /// second to each connection and `line` in all.
    fn run(c: &mut Connections, start: Instant, seconds: u64, per: f64, line: f64) -> usize {
        let mut bytes = 0.0;
        let mut most = 0;
        for step in 0..seconds * 4 {
            bytes += (per * c.wanted() as f64).min(line) / 4.0;
            let now = start + Duration::from_millis(250 * step);
            c.update(now, bytes as u64, c.wanted(), true);
            most = most.max(c.wanted());
        }
        most
    }

    #[test]
    fn grows_while_the_server_limits_each_connection() {
        let now = Instant::now();
        let mut c = Connections::new("https://a.capped.test/f", 12, now);
        assert_eq!(c.wanted(), 4);
        run(&mut c, now, 30, 10e6, 1e9);
        assert_eq!(c.wanted(), 12);
        // the next file starts there
        let next = Connections::new("https://b.capped.test/g", 12, now);
        assert_eq!(next.wanted(), 12);
        assert_eq!(
            Connections::new("https://b.capped.test/g", 4, now).wanted(),
            4
        );
    }

    #[test]
    fn a_short_file_leaves_its_count_to_the_next() {
        let now = Instant::now();
        let mut c = Connections::new("https://short.test/1", 8, now);
        run(&mut c, now, 4, 10e6, 1e9);
        assert_eq!(c.wanted(), 8);
        // faster with them: they stay
        let mut next = Connections::new("https://short.test/2", 8, now);
        assert_eq!(next.wanted(), 8);
        run(&mut next, now, 10, 10e6, 1e9);
        assert_eq!(next.wanted(), 8);
    }

    #[test]
    fn the_next_file_drops_connections_that_bring_nothing() {
        let now = Instant::now();
        let mut c = Connections::new("https://capped-line.test/1", 8, now);
        run(&mut c, now, 4, 10e6, 40e6);
        assert_eq!(c.wanted(), 8);
        let mut next = Connections::new("https://capped-line.test/2", 8, now);
        run(&mut next, now, 10, 10e6, 40e6);
        assert_eq!(next.wanted(), 4);
        assert_eq!(
            Connections::new("https://capped-line.test/3", 8, now).wanted(),
            4
        );
    }

    #[test]
    fn a_file_never_goes_back_to_more_than_its_limit() {
        let now = Instant::now();
        let mut c = Connections::new("https://per-file.test/1", 8, now);
        run(&mut c, now, 4, 10e6, 40e6);
        assert_eq!(c.wanted(), 8);
        let mut next = Connections::new("https://per-file.test/2", 2, now);
        assert_eq!(run(&mut next, now, 30, 1e6, 40e6), 2);
        assert!(next.wanted() <= 2);
    }

    #[test]
    fn goes_back_when_the_line_is_the_limit() {
        let now = Instant::now();
        let mut c = Connections::new("https://line.test/f", 4, now);
        let most = run(&mut c, now, 40, 100e6, 110e6);
        assert_eq!((c.wanted(), most), (2, 4));
    }

    #[test]
    fn a_refusal_holds_for_the_next_files() {
        let now = Instant::now();
        let mut c = Connections::new("https://s1.strict.test/f", 12, now);
        run(&mut c, now, 4, 10e6, 1e9);
        assert_eq!(c.wanted(), 8);
        c.refused(3, true, now);
        assert_eq!(c.wanted(), 3);
        run(&mut c, now, 300, 10e6, 1e9);
        assert_eq!(c.wanted(), 3);
        let mut next = Connections::new("https://s2.strict.test/g", 12, now);
        assert_eq!(run(&mut next, now, 30, 10e6, 1e9), 3);
    }

    #[test]
    fn servers_of_a_hoster_are_one() {
        assert_eq!(server_of("https://file-eu-1.hoster.io/x?y"), "hoster.io");
        assert_eq!(server_of("https://hoster.io/x"), "hoster.io");
        assert_eq!(server_of("http://10.0.0.1:80/x"), "10.0.0.1");
        assert_eq!(server_of("not a url"), "");
    }
}
