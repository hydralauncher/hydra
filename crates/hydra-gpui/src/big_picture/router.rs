//! Big Picture's routes and the history of its window: a stack of
//! locations with an index, `navigate` (push or replace) and `go(delta)`.
//! Paths are Big Picture's own (`/library`, not `/big-picture/library`).

/// A page of the Big Picture window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// `/`
    Home,
    Catalogue,
    ComponentLab,
    Downloads,
    Settings,
    Library,
    /// `profile/:userId?`
    Profile {
        user_id: Option<String>,
    },
    /// `game/:shop/:objectId`
    Game {
        shop: String,
        object_id: String,
    },
    /// `game/:shop/:objectId/achievements`
    GameAchievements {
        shop: String,
        object_id: String,
    },
    /// No route matches: the page area stays empty.
    NotFound,
}

impl Route {
    /// Matches a pathname against the nine routes.
    pub fn parse(pathname: &str) -> Route {
        let path = normalize(pathname);
        let segments: Vec<String> = path
            .split('/')
            .filter(|s| !s.is_empty())
            .map(percent_decode)
            .collect();
        let segments: Vec<&str> = segments.iter().map(String::as_str).collect();
        match segments.as_slice() {
            [] => Route::Home,
            ["catalogue"] => Route::Catalogue,
            ["component-lab"] => Route::ComponentLab,
            ["downloads"] => Route::Downloads,
            ["settings"] => Route::Settings,
            ["library"] => Route::Library,
            ["profile"] => Route::Profile { user_id: None },
            ["profile", user] => Route::Profile {
                user_id: Some(user.to_string()),
            },
            ["game", shop, object_id] => Route::Game {
                shop: shop.to_string(),
                object_id: object_id.to_string(),
            },
            ["game", shop, object_id, "achievements"] => Route::GameAchievements {
                shop: shop.to_string(),
                object_id: object_id.to_string(),
            },
            _ => Route::NotFound,
        }
    }
}

/// The pathname without its query, its trailing slashes and a
/// `/big-picture` prefix.
pub fn normalize(pathname: &str) -> String {
    let pathname = pathname.split(['?', '#']).next().unwrap_or("");
    let trimmed = pathname.trim_end_matches('/');
    let trimmed = if trimmed.is_empty() { "/" } else { trimmed };
    if trimmed == "/big-picture" {
        return "/".into();
    }
    if let Some(rest) = trimmed.strip_prefix("/big-picture/") {
        return format!("/{rest}");
    }
    trimmed.to_string()
}

/// Percent-decodes a path segment (malformed escapes are kept).
fn percent_decode(segment: &str) -> String {
    let bytes = segment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = segment.get(i + 1..i + 3)
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| segment.to_string())
}

/// One entry of the history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    /// "default" for the first entry, unique after.
    pub key: String,
    pub pathname: String,
    /// The query, with its `?` (empty when there is none).
    pub search: String,
}

impl Location {
    pub fn route(&self) -> Route {
        Route::parse(&self.pathname)
    }
}

/// How a location was reached: back or forward, a push or a replace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationType {
    Pop,
    Push,
    Replace,
}

/// The history of the Big Picture window.
pub struct Router {
    entries: Vec<Location>,
    index: usize,
    next_key: u64,
    /// How the current location was reached.
    pub navigation_type: NavigationType,
}

impl Router {
    pub fn new(path: &str) -> Self {
        let (pathname, search) = split(path);
        Router {
            entries: vec![Location {
                key: "default".into(),
                pathname,
                search,
            }],
            index: 0,
            next_key: 1,
            navigation_type: NavigationType::Pop,
        }
    }

    pub fn location(&self) -> &Location {
        &self.entries[self.index]
    }

    /// Whether `path` is the current page (its query aside).
    pub fn shows(&self, path: &str) -> bool {
        self.location().pathname == normalize(path)
    }

    fn key(&mut self) -> String {
        let key = format!("k{}", self.next_key);
        self.next_key += 1;
        key
    }

    /// Pushes `path`, or puts it in place of the current entry. A push drops
    /// the forward entries.
    pub fn navigate(&mut self, path: &str, replace: bool) {
        let (pathname, search) = split(path);
        let location = Location {
            key: self.key(),
            pathname,
            search,
        };
        if replace {
            self.entries[self.index] = location;
            self.navigation_type = NavigationType::Replace;
        } else {
            self.entries.truncate(self.index + 1);
            self.entries.push(location);
            self.index += 1;
            self.navigation_type = NavigationType::Push;
        }
    }

    /// Moves `delta` entries back or forward: false when the history has no
    /// such entry.
    pub fn go(&mut self, delta: isize) -> bool {
        let target = self.index as isize + delta;
        if delta == 0 || target < 0 || target as usize >= self.entries.len() {
            return false;
        }
        self.index = target as usize;
        self.navigation_type = NavigationType::Pop;
        true
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn can_go_back(&self) -> bool {
        self.index > 0
    }
}

/// The pairs of `?a=1&b=2`, decoded (`+` is a space).
pub fn parse_search(search: &str) -> Vec<(String, String)> {
    let query = search.strip_prefix('?').unwrap_or(search);
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let decode = |s: &str| percent_decode(&s.replace('+', " "));
            (decode(key), decode(value))
        })
        .collect()
}

/// The first value of `name` in `search`.
pub fn search_param(search: &str, name: &str) -> Option<String> {
    parse_search(search)
        .into_iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
}

/// `pairs` as application/x-www-form-urlencoded (spaces become `+`; `*-._`
/// and alphanumerics stay).
pub fn encode_search(pairs: &[(&str, &str)]) -> String {
    fn encode(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for byte in s.bytes() {
            match byte {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                    out.push(byte as char)
                }
                b' ' => out.push('+'),
                _ => out.push_str(&format!("%{byte:02X}")),
            }
        }
        out
    }
    pairs
        .iter()
        .map(|(key, value)| format!("{}={}", encode(key), encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

fn split(path: &str) -> (String, String) {
    let path = path.split('#').next().unwrap_or("");
    let (pathname, search) = match path.split_once('?') {
        Some((p, s)) => (p, format!("?{s}")),
        None => (path, String::new()),
    };
    (normalize(pathname), search)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_shows_whatever_its_query_says() {
        let router = Router::new("/game/epic/abc?title=A");
        assert!(router.shows("/game/epic/abc?title=B&openCloudSaveConflict=1"));
        assert!(router.shows("/big-picture/game/epic/abc"));
        assert!(!router.shows("/game/epic/abcd"));
        assert!(!router.shows("/game/epic/abc/achievements"));
    }
}
