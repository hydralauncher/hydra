//! The service URLs, analytics settings and app version, fixed at build time.
//! Runtime environment variables win, so a build can point at staging.

fn runtime_or(name: &str, built: &'static str) -> String {
    std::env::var(name).unwrap_or_else(|_| built.to_string())
}

pub fn api_url() -> String {
    runtime_or("MAIN_VITE_API_URL", env!("HYDRA_BUILD_MAIN_VITE_API_URL"))
}

pub fn auth_url() -> String {
    runtime_or("MAIN_VITE_AUTH_URL", env!("HYDRA_BUILD_MAIN_VITE_AUTH_URL"))
}

pub fn checkout_url() -> String {
    runtime_or(
        "MAIN_VITE_CHECKOUT_URL",
        env!("HYDRA_BUILD_MAIN_VITE_CHECKOUT_URL"),
    )
}

/// PostHog's project token (public: it can only add events). Empty: no analytics.
pub fn posthog_token() -> String {
    runtime_or(
        "HYDRA_POSTHOG_TOKEN",
        env!("HYDRA_BUILD_HYDRA_POSTHOG_TOKEN"),
    )
}

/// The analytics' remote settings file. Empty: no analytics.
pub fn analytics_config_url() -> String {
    runtime_or(
        "HYDRA_ANALYTICS_CONFIG_URL",
        env!("HYDRA_BUILD_HYDRA_ANALYTICS_CONFIG_URL"),
    )
}

pub fn app_version() -> &'static str {
    env!("HYDRA_APP_VERSION")
}

/// Staging when the API URL says so.
pub fn is_staging() -> bool {
    api_url().contains("staging")
}
