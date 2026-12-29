//! The notification list over the `localNotifications` sublevel: reading
//! it, the unread count, marking read or unread, and deleting.
//!
//! Creating a notification stays with the services that raise them.

use hydra_db::{Batch, Db, Result, keys};
use serde_json::{Value, json};

/// `createdAt` in milliseconds; a date that cannot be read sorts as the
/// oldest.
fn created_at_ms(notification: &Value) -> i64 {
    notification
        .get("createdAt")
        .and_then(Value::as_str)
        .and_then(|text| chrono::DateTime::parse_from_rfc3339(text).ok())
        .map_or(i64::MIN, |date| date.timestamp_millis())
}

fn is_read(notification: &Value) -> bool {
    notification.get("isRead").and_then(Value::as_bool) == Some(true)
}

/// Every notification, newest first.
pub fn notifications(db: &Db) -> Vec<Value> {
    let mut list: Vec<Value> = db.values(keys::LOCAL_NOTIFICATIONS).unwrap_or_default();
    list.sort_by_key(|notification| std::cmp::Reverse(created_at_ms(notification)));
    list
}

pub fn unread_count(db: &Db) -> usize {
    db.values::<Value>(keys::LOCAL_NOTIFICATIONS)
        .unwrap_or_default()
        .iter()
        .filter(|notification| !is_read(notification))
        .count()
}

fn set_read(db: &Db, id: &str, read: bool) -> Result<bool> {
    let Some(mut notification) = db.get_in::<Value>(keys::LOCAL_NOTIFICATIONS, id) else {
        return Ok(false);
    };
    let Some(fields) = notification.as_object_mut() else {
        return Ok(false);
    };
    fields.insert("isRead".into(), json!(read));
    db.put_in(keys::LOCAL_NOTIFICATIONS, id, &notification)?;
    Ok(true)
}

/// False when there is no such notification.
pub fn mark_as_read(db: &Db, id: &str) -> Result<bool> {
    set_read(db, id, true)
}

/// False when there is no such notification.
pub fn mark_as_unread(db: &Db, id: &str) -> Result<bool> {
    set_read(db, id, false)
}

/// One batch. Returns how many changed.
pub fn mark_all_as_read(db: &Db) -> Result<usize> {
    let mut batch = Batch::default();
    for (key, mut notification) in db.entries::<Value>(keys::LOCAL_NOTIFICATIONS)? {
        if is_read(&notification) {
            continue;
        }
        if let Some(fields) = notification.as_object_mut() {
            fields.insert("isRead".into(), json!(true));
            batch.put_in(keys::LOCAL_NOTIFICATIONS, &key, &notification)?;
        }
    }
    let changed = batch.len();
    if changed > 0 {
        db.write(batch)?;
    }
    Ok(changed)
}

pub fn delete(db: &Db, id: &str) -> Result<()> {
    db.delete_in(keys::LOCAL_NOTIFICATIONS, id)
}

/// Deletes every notification, in one batch.
pub fn clear_all(db: &Db) -> Result<()> {
    delete_where(db, |_| true)
}

/// Deletes the notifications of a `type`, in one batch.
pub fn delete_type(db: &Db, kind: &str) -> Result<()> {
    delete_where(db, |notification| {
        notification.get("type").and_then(Value::as_str) == Some(kind)
    })
}

fn delete_where(db: &Db, matches: impl Fn(&Value) -> bool) -> Result<()> {
    let mut batch = Batch::default();
    for (key, notification) in db.entries::<Value>(keys::LOCAL_NOTIFICATIONS)? {
        if matches(&notification) {
            batch.delete_in(keys::LOCAL_NOTIFICATIONS, &key);
        }
    }
    if !batch.is_empty() {
        db.write(batch)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deleting_a_type_keeps_the_others() {
        let folder =
            std::env::temp_dir().join(format!("hydra-local-notifications-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let db = Db::open(&folder).unwrap();
        for (id, kind) in [("a", "UPDATE_AVAILABLE"), ("b", "DOWNLOAD_COMPLETE")] {
            let notification = json!({ "id": id, "type": kind });
            db.put_in(keys::LOCAL_NOTIFICATIONS, id, &notification)
                .unwrap();
        }
        delete_type(&db, "UPDATE_AVAILABLE").unwrap();
        let left = db.values::<Value>(keys::LOCAL_NOTIFICATIONS).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0]["id"], "b");
        drop(db);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
