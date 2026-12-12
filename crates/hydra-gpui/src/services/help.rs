//! Help: the guide articles.
//!
//! A guide link carries an article key, mapped (by the language preference,
//! else English) to a WorkWonders translation id. Those ids are the help
//! center's public article pages
//! (`help.hydralauncher.gg/knowledge/article/<id>`), which Hydra opens in the
//! browser.
//!
//! The support chat (Chatwoot) and the WorkWonders changelog and feedback
//! widgets are not part of Hydra.

const ARTICLE_URL: &str = "https://help.hydralauncher.gg/knowledge/article";

/// The article's translation id per language.
fn article_id(language: &str, key: &str) -> Option<u32> {
    let id = match (language, key) {
        ("pt", "cannot-write-directory") => 1429,
        ("pt", "seeding") => 1442,
        ("pt", "peers-and-seeds") => 1449,
        ("pt", "steam-achievements") => 1412,
        ("pt", "install-duckstation") => 6441,
        ("pt", "install-pcsx2") => 6192,
        ("pt", "install-rpcs3") => 6510,
        ("pt", "install-retroarch") => 7108,
        ("pt", "install-ppsspp") => 7315,
        ("pt", "install-dolphin") => 7268,
        ("pt", "install-shadps4") => 7859,
        ("pt", "wii-saves") => 7384,
        ("pt", "retroachievements-emulators") => 6629,
        ("pt", "downloading-metadata") => 7719,
        ("en", "cannot-write-directory") => 4122,
        ("en", "seeding") => 4116,
        ("en", "peers-and-seeds") => 4119,
        ("en", "steam-achievements") => 4140,
        ("en", "install-duckstation") => 6465,
        ("en", "install-pcsx2") => 6390,
        ("en", "install-rpcs3") => 6524,
        ("en", "install-retroarch") => 7120,
        ("en", "install-ppsspp") => 7328,
        ("en", "install-dolphin") => 7281,
        ("en", "install-shadps4") => 7871,
        ("en", "wii-saves") => 7406,
        ("en", "retroachievements-emulators") => 6692,
        ("en", "downloading-metadata") => 7773,
        ("ru", "install-duckstation") => 6479,
        ("ru", "install-pcsx2") => 6429,
        ("ru", "install-rpcs3") => 6541,
        ("ru", "install-retroarch") => 7135,
        ("ru", "install-ppsspp") => 7338,
        ("ru", "install-dolphin") => 7292,
        ("ru", "install-shadps4") => 7880,
        ("ru", "wii-saves") => 7422,
        ("ru", "retroachievements-emulators") => 6717,
        ("ru", "downloading-metadata") => 7848,
        ("es", "install-duckstation") => 6492,
        ("es", "install-pcsx2") => 6410,
        ("es", "install-rpcs3") => 6552,
        ("es", "install-retroarch") => 7142,
        ("es", "install-ppsspp") => 7375,
        ("es", "install-dolphin") => 7303,
        ("es", "install-shadps4") => 7893,
        ("es", "wii-saves") => 7431,
        ("es", "retroachievements-emulators") => 6743,
        ("es", "downloading-metadata") => 7854,
        _ => return None,
    };
    Some(id)
}

/// The help center page for `key` in `language` (its first two letters),
/// else in English.
pub fn article_url(language: &str, key: &str) -> Option<String> {
    let short = language.get(..2).unwrap_or(language);
    article_id(short, key)
        .or_else(|| article_id("en", key))
        .map(|id| format!("{ARTICLE_URL}/{id}"))
}

/// A guide link's click: the article in the browser. Unknown keys do
/// nothing.
pub fn open_article(key: &str) {
    let language = crate::app::i18n().language().to_string();
    match article_url(&language, key) {
        Some(url) => crate::services::checkout::open_external(&url),
        None => log::warn!("No help article for {key}"),
    }
}
