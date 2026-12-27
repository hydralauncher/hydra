//! The service URLs and app version, fixed at build time.
//! Runtime environment variables win, so a build can point at staging.

use std::path::PathBuf;
use std::sync::OnceLock;

const BUILT_API_URL: &str = env!("HYDRA_BUILD_MAIN_VITE_API_URL");
const STAGING_API_URL: &str = "https://api-staging.hydralauncher.gg";
const STAGING_AUTH_URL: &str = "https://auth-staging.hydralauncher.gg";
const STAGING_CHECKOUT_URL: &str = "https://checkout-staging.hydralauncher.gg";
const STAGING_WEB_URL: &str = "https://staging.hydralauncher.gg";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Environment {
    Production,
    Staging,
}

impl Environment {
    pub fn id(self) -> &'static str {
        match self {
            Environment::Production => "production",
            Environment::Staging => "staging",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "production" => Some(Environment::Production),
            "staging" => Some(Environment::Staging),
            _ => None,
        }
    }
}

fn environment_file() -> Option<PathBuf> {
    hydra_db::paths::native_user_data().map(|dir| dir.join("environment"))
}

fn staging_selected() -> bool {
    static SELECTED: OnceLock<bool> = OnceLock::new();
    *SELECTED.get_or_init(|| {
        can_switch_environment()
            && environment_file()
                .and_then(|path| std::fs::read_to_string(path).ok())
                .and_then(|id| Environment::from_id(id.trim()))
                == Some(Environment::Staging)
    })
}

pub fn environment() -> Environment {
    if is_staging() {
        Environment::Staging
    } else {
        Environment::Production
    }
}

pub fn can_switch_environment() -> bool {
    std::env::var_os("MAIN_VITE_API_URL").is_none()
        && !BUILT_API_URL.is_empty()
        && !BUILT_API_URL.contains("staging")
}

pub fn save_environment(environment: Environment) -> std::io::Result<()> {
    let path = environment_file().ok_or_else(|| std::io::Error::other("no user data folder"))?;
    std::fs::write(path, environment.id())
}

fn service_url(name: &str, built: &'static str, staging: &'static str) -> String {
    runtime_or(name, if staging_selected() { staging } else { built })
}

pub fn runtime_or(name: &str, built: &'static str) -> String {
    std::env::var(name).unwrap_or_else(|_| built.to_string())
}

pub fn api_url() -> String {
    service_url("MAIN_VITE_API_URL", BUILT_API_URL, STAGING_API_URL)
}

pub fn release_api_url() -> String {
    runtime_or("MAIN_VITE_API_URL", BUILT_API_URL)
}

pub fn auth_url() -> String {
    service_url(
        "MAIN_VITE_AUTH_URL",
        env!("HYDRA_BUILD_MAIN_VITE_AUTH_URL"),
        STAGING_AUTH_URL,
    )
}

pub fn checkout_url() -> String {
    service_url(
        "MAIN_VITE_CHECKOUT_URL",
        env!("HYDRA_BUILD_MAIN_VITE_CHECKOUT_URL"),
        STAGING_CHECKOUT_URL,
    )
}

pub fn web_url() -> String {
    service_url(
        "MAIN_VITE_WEB_URL",
        env!("HYDRA_BUILD_MAIN_VITE_WEB_URL"),
        STAGING_WEB_URL,
    )
    .trim_end_matches('/')
    .to_string()
}

pub fn app_version() -> &'static str {
    env!("HYDRA_APP_VERSION")
}

pub use hydra_db::paths::mac_test_version;

/// What people call Hydra's way of running Windows games on macOS, which is
/// built on Wine and FEX. The only place with the name.
pub const MAC_ENGINE_NAME: &str = "Rebel";

/// The name where someone meets it first.
pub fn mac_engine_full_name() -> String {
    format!("Hydra {MAC_ENGINE_NAME}")
}

/// The full name, with the version that a test build tests.
pub fn mac_engine_label() -> String {
    match mac_test_version() {
        Some(version) => format!("{} {version} (test)", mac_engine_full_name()),
        None => mac_engine_full_name(),
    }
}

/// Hydra's version as people see it.
pub fn shown_version() -> String {
    match mac_test_version() {
        Some(_) => format!("{} with {}", app_version(), mac_engine_label()),
        None => app_version().to_string(),
    }
}

/// Staging when the API URL says so.
pub fn is_staging() -> bool {
    api_url().contains("staging")
}
