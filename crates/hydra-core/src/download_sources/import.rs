//! Copies the sources that older versions kept on the user's account to this
//! computer, once per account. Removing a source does not remove it from the
//! account, so a second import would bring it back.

use hydra_db::{Db, keys};
use serde_json::{Value, json};

use super::{fetch, lock_new_sources, new_id, stored, text, url_of};
use crate::api::{ApiError, HydraApi, Options};
use crate::library_actions::now_iso;

/// Stores the account's sources that are not on this computer yet; the next
/// refresh downloads and matches them. Does nothing when signed out or when the
/// account was imported before. Returns the ids it stored. Blocking.
pub fn from_account(db: &Db, api: &HydraApi) -> Result<Vec<String>, ApiError> {
    let generation = api.auth_generation();
    let Some(account) = api.auth_context() else {
        return Ok(Vec::new());
    };
    let account = format!("{}:{}", account.environment, account.user_id);
    if db.get_in::<bool>(keys::DOWNLOAD_SOURCES_IMPORTED, &account) == Some(true) {
        return Ok(Vec::new());
    }
    let answer = api.get("/profile/download-sources", &[], Options::default())?;
    // another account's answer must not count for this one
    if !api.is_generation_current(generation) {
        return Ok(Vec::new());
    }
    let Value::Array(remote) = answer else {
        log::warn!("[download-sources] the account's sources are not a list");
        return Ok(Vec::new());
    };
    let _adding = lock_new_sources();
    let sources = missing(&remote, &stored(db));
    let mut batch = hydra_db::Batch::default();
    let result = sources
        .iter()
        .try_for_each(|source| batch.put_in(keys::DOWNLOAD_SOURCES, text(source, "id"), source))
        .and_then(|()| batch.put_in(keys::DOWNLOAD_SOURCES_IMPORTED, &account, &true))
        .and_then(|()| db.write(batch));
    match result {
        Ok(()) => {
            log::info!(
                "[download-sources] imported {} from the account",
                sources.len()
            );
            Ok(sources.iter().map(super::id_of).collect())
        }
        Err(error) => {
            log::error!("[download-sources] store the account's sources: {error}");
            Ok(Vec::new())
        }
    }
}

/// The records to store for the `remote` sources that `local` does not have.
fn missing(remote: &[Value], local: &[Value]) -> Vec<Value> {
    let mut known: Vec<String> = local.iter().map(url_of).collect();
    let mut sources = Vec::new();
    for source in remote {
        let Some(url) = fetch::normalize_url(text(source, "url")) else {
            continue;
        };
        if known.contains(&url) {
            continue;
        }
        let name = Some(text(source, "name")).filter(|name| !name.is_empty());
        sources.push(json!({
            "id": new_id(),
            "name": name.unwrap_or(&url),
            "url": url,
            "status": "PENDING_MATCHING",
            "downloadCount": 0,
            "createdAt": now_iso(),
        }));
        known.push(url);
    }
    sources
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    const TOKEN_LIFETIME_SECONDS: f64 = 24.0 * 60.0 * 60.0;

    #[test]
    fn a_removed_source_is_not_imported_again() {
        crate::api::set_mock(Box::new(|method, path, _| {
            (method == "get" && path == "/profile/download-sources").then(|| {
                Ok(json!([{ "id": "1", "name": "A", "url": "https://a.example/list.json" }]))
            })
        }));
        let folder = std::env::temp_dir().join(format!("hydra-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let db = Arc::new(Db::open(&folder).unwrap());
        let _ = rustls::crypto::ring::default_provider().install_default();
        let api = HydraApi::new(db.clone(), reqwest::blocking::Client::new());

        // signed out: nothing is imported, and it is not counted as done
        assert!(from_account(&db, &api).unwrap().is_empty());
        assert!(stored(&db).is_empty());

        // the token's payload is {"userId":"u1"}
        api.sign_in(
            "h.eyJ1c2VySWQiOiJ1MSJ9.s",
            "refresh",
            TOKEN_LIFETIME_SECONDS,
        );
        let imported = from_account(&db, &api).unwrap();
        let sources = stored(&db);
        assert_eq!(sources.len(), 1);
        assert_eq!(imported, [text(&sources[0], "id")]);
        assert_eq!(text(&sources[0], "url"), "https://a.example/list.json");

        db.delete_in(keys::DOWNLOAD_SOURCES, text(&sources[0], "id"))
            .unwrap();
        assert!(from_account(&db, &api).unwrap().is_empty());
        assert!(stored(&db).is_empty());

        drop((api, db));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn only_new_sources_are_imported() {
        let local = [json!({ "url": "https://a.example/list.json?utm_source=x" })];
        let remote = [
            json!({ "id": "1", "name": "A", "url": "https://a.example/list.json" }),
            json!({ "id": "2", "name": "B", "url": "https://b.example/list.json" }),
            json!({ "id": "3", "name": "B again", "url": "https://b.example/list.json#top" }),
            json!({ "id": "4", "name": "", "url": "https://c.example/list.json" }),
            json!({ "id": "5", "name": "Not a URL", "url": "magnet:?xt=1" }),
        ];
        let sources = missing(&remote, &local);
        let names: Vec<&str> = sources.iter().map(|source| text(source, "name")).collect();
        assert_eq!(names, ["B", "https://c.example/list.json"]);
        assert!(sources.iter().all(super::super::is_pending));
        assert_ne!(text(&sources[0], "id"), text(&sources[1], "id"));
    }
}
