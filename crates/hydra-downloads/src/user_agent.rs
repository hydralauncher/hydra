//! A real desktop browser User-Agent for hosters and downloads.

use std::sync::LazyLock;

use ua_generator::ua;

/// One value per run, so an unlock and the download it starts look like the same browser.
static BROWSER: LazyLock<&'static str> = LazyLock::new(|| {
    let agents = [
        ua::chrome_windows_agents(),
        ua::chrome_mac_agents(),
        ua::chrome_linux_agents(),
        ua::firefox_windows_agents(),
        ua::firefox_mac_agents(),
        ua::firefox_linux_agents(),
    ]
    .concat();
    ua_generator::fastrand::choice(agents).unwrap_or_else(ua::spoof_chrome_ua)
});

pub fn browser() -> &'static str {
    *BROWSER
}
