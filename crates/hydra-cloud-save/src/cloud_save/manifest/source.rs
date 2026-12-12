pub const DEFAULT_CLOUD_SAVE_MANIFEST_URL: &str = "https://cdn.losbroxas.org/manifest.yaml";

pub fn resolve_source_url(configured_url: Option<String>) -> String {
    configured_url
        .map(|url| url.trim().to_string())
        .filter(|url| !url.is_empty())
        .unwrap_or_else(|| DEFAULT_CLOUD_SAVE_MANIFEST_URL.to_string())
}
