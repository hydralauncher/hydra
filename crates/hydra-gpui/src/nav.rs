//! Navigation: locations are paths (`/game/steam/1091500?title=…`), the
//! shell keeps the history, and views send navigation events (`navigate`,
//! back, forward).

/// A parsed location.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub pathname: String,
    pub query: Vec<(String, String)>,
}

impl Location {
    pub fn parse(path: &str) -> Self {
        // the `#fragment` isn't part of the query (as in a URL):
        // "/settings?tab=content_gameplay#achievement-souvenirs"
        let path = path.split_once('#').map_or(path, |(p, _)| p);
        let (pathname, query) = path.split_once('?').unwrap_or((path, ""));
        let query = query
            .split('&')
            .filter(|p| !p.is_empty())
            .map(|pair| {
                let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                (decode(k), decode(v))
            })
            .collect();
        Location {
            pathname: if pathname.is_empty() {
                "/".into()
            } else {
                pathname.to_string()
            },
            query,
        }
    }

    pub fn param(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// The path segments after the route name (`/game/steam/1` -> `steam`, `1`).
    pub fn segments(&self) -> Vec<&str> {
        self.pathname
            .trim_start_matches('/')
            .split('/')
            .skip(1)
            .filter(|s| !s.is_empty())
            .collect()
    }

    /// The page this location mounts.
    pub fn route(&self) -> RouteName {
        let mut parts = self.pathname.trim_start_matches('/').split('/');
        match parts.next().unwrap_or("") {
            "catalogue" => RouteName::Catalogue,
            "library" => RouteName::Library,
            "downloads" => RouteName::Downloads,
            "game" => RouteName::Game,
            "recompilation" => RouteName::Recompilation,
            "settings" => RouteName::Settings,
            "profile" => RouteName::Profile,
            "achievements" => RouteName::Achievements,
            "notifications" => RouteName::Notifications,
            "shop" => RouteName::Shop,
            "leaderboards" => RouteName::Leaderboards,
            _ => RouteName::Home,
        }
    }

    /// `/game/:shop/:objectId?title=`.
    pub fn game(&self) -> Option<GameRoute> {
        if self.route() != RouteName::Game {
            return None;
        }
        let segments = self.segments();
        Some(GameRoute {
            shop: segments.first().copied().unwrap_or("steam").to_string(),
            object_id: segments.get(1).copied().unwrap_or_default().to_string(),
            title: self.param("title").unwrap_or_default().to_string(),
        })
    }

    /// Back to a path, with the query in its order.
    pub fn to_path(&self) -> String {
        if self.query.is_empty() {
            return self.pathname.clone();
        }
        let query: Vec<String> = self
            .query
            .iter()
            .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
            .collect();
        format!("{}?{}", self.pathname, query.join("&"))
    }

    /// The same location without `name` in its query.
    pub fn without(&self, name: &str) -> Location {
        Location {
            pathname: self.pathname.clone(),
            query: self
                .query
                .iter()
                .filter(|(k, _)| k != name)
                .cloned()
                .collect(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RouteName {
    Home,
    Catalogue,
    Library,
    Downloads,
    Game,
    Recompilation,
    Settings,
    Profile,
    Achievements,
    Notifications,
    Shop,
    Leaderboards,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameRoute {
    pub shop: String,
    pub object_id: String,
    pub title: String,
}

impl GameRoute {
    /// `--game steam:1091500`
    pub fn parse(arg: &str) -> Option<Self> {
        let (shop, object_id) = arg.split_once(':')?;
        Some(GameRoute {
            shop: shop.to_string(),
            object_id: object_id.to_string(),
            title: String::new(),
        })
    }

    /// The game page's path, with the title when there is one.
    pub fn path(&self) -> String {
        if self.title.is_empty() {
            format!("/game/{}/{}", self.shop, self.object_id)
        } else {
            format!(
                "/game/{}/{}?title={}",
                self.shop,
                self.object_id,
                encode(&self.title)
            )
        }
    }
}

#[derive(Clone, Debug)]
pub enum NavEvent {
    /// A new history entry.
    Navigate(String),
    /// The current entry's URL changes (its query, say), the page stays
    /// mounted.
    Replace(String),
    /// A fresh history on this path (a new main window from the tray).
    Reset(String),
    Back,
    Forward,
}

impl NavEvent {
    pub fn game(route: GameRoute) -> Self {
        NavEvent::Navigate(route.path())
    }
}

/// The achievements page's path for a game (and a user's achievements).
pub fn achievements_path(
    shop: &str,
    object_id: &str,
    title: &str,
    user_id: Option<&str>,
) -> String {
    format!(
        "/achievements/?title={}&shop={}&objectId={}&userId={}",
        encode(title),
        encode(shop),
        encode(object_id),
        encode(user_id.unwrap_or_default())
    )
}

/// Decodes a query value: `+` is a space, `%XX` an escaped byte.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(byte) => {
                        out.push(byte);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Encodes a query value: letters, digits and `-_.*` stay, a space becomes
/// `+`, any other byte `%XX`.
pub fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}
