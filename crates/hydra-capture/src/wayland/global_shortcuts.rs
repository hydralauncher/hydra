//! The GlobalShortcuts portal (org.freedesktop.portal.GlobalShortcuts): the
//! screenshot hotkey's fallback on Wayland when no native keyboard backend
//! works.
//!
//! A session with one shortcut (`screenshot`, its preferred trigger in the
//! XDG shortcuts format), bound with BindShortcuts (the desktop may ask the
//! user), then its Activated signals call back on a thread of its own.
//! Dropping the binding closes the session and ends that thread.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use super::portal::{request, token, ShareError};

const DEST: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const GLOBAL_SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";
/// The one shortcut's id.
pub const SHORTCUT_ID: &str = "screenshot";
pub const OVERLAY_SHORTCUT_ID: &str = "overlay-toggle";
pub const METRICS_SHORTCUT_ID: &str = "overlay-metrics";

/// A bound shortcut; dropping it unbinds it.
pub struct ShortcutBinding {
    connection: Connection,
    session: OwnedObjectPath,
    stop: Arc<AtomicBool>,
}

impl Drop for ShortcutBinding {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let closed = Proxy::new(
            &self.connection,
            DEST,
            self.session.as_ref(),
            "org.freedesktop.portal.Session",
        )
        .and_then(|session| session.call_method("Close", &()).map(|_| ()));
        if let Err(error) = closed {
            log::debug!("Could not close the GlobalShortcuts session: {error}");
        }
        // wake the listener (it only sees Activated signals): one of our
        // own with no shortcut id
        let options: HashMap<&str, Value<'_>> = HashMap::new();
        let session: ObjectPath<'_> = self.session.as_ref();
        if let Ok(path) = ObjectPath::try_from(PATH) {
            let _ = self.connection.emit_signal(
                Option::<&str>::None,
                &path,
                GLOBAL_SHORTCUTS,
                "Activated",
                &(session, "", 0u64, options),
            );
        }
    }
}

/// Is there a GlobalShortcuts portal on this bus (no prompt).
pub fn available(connection: &Connection) -> bool {
    Proxy::new(connection, DEST, PATH, GLOBAL_SHORTCUTS)
        .and_then(|proxy| proxy.get_property::<u32>("version"))
        .is_ok()
}

/// Is there a GlobalShortcuts portal on the session bus.
pub fn available_on_session() -> bool {
    Connection::session().is_ok_and(|c| available(&c))
}

/// An accelerator ("Control+Shift+F12") in the XDG shortcuts format the
/// portal takes as `preferred_trigger` ("CTRL+SHIFT+F12").
pub fn xdg_trigger(accelerator: &str) -> String {
    accelerator
        .split('+')
        .map(|part| match part {
            "Control" | "Ctrl" | "CommandOrControl" | "CmdOrCtrl" => "CTRL".to_string(),
            "Alt" | "Option" => "ALT".to_string(),
            "Shift" => "SHIFT".to_string(),
            "Super" | "Meta" | "Command" | "Cmd" => "LOGO".to_string(),
            "PrintScreen" => "Print".to_string(),
            "Space" => "space".to_string(),
            "Escape" => "Escape".to_string(),
            "Enter" | "Return" => "Return".to_string(),
            key if key.len() == 1 => key.to_lowercase(),
            key => key.to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Bind `accelerator` on the session bus; `on_activated` runs on the
/// listener thread for each press.
pub fn bind(
    accelerator: &str,
    description: &str,
    on_activated: impl Fn() + Send + 'static,
) -> Result<ShortcutBinding, ShareError> {
    bind_as(SHORTCUT_ID, accelerator, description, on_activated)
}

pub fn bind_as(
    id: &str,
    accelerator: &str,
    description: &str,
    on_activated: impl Fn() + Send + 'static,
) -> Result<ShortcutBinding, ShareError> {
    let connection = Connection::session().map_err(|_| ShareError::Unavailable)?;
    bind_on_as(connection, id, accelerator, description, on_activated)
}

/// [`bind`] on a given bus (tests use a private one).
pub fn bind_on(
    connection: Connection,
    accelerator: &str,
    description: &str,
    on_activated: impl Fn() + Send + 'static,
) -> Result<ShortcutBinding, ShareError> {
    bind_on_as(
        connection,
        SHORTCUT_ID,
        accelerator,
        description,
        on_activated,
    )
}

fn bind_on_as(
    connection: Connection,
    id: &str,
    accelerator: &str,
    description: &str,
    on_activated: impl Fn() + Send + 'static,
) -> Result<ShortcutBinding, ShareError> {
    if !available(&connection) {
        return Err(ShareError::Unavailable);
    }
    let proxy = Proxy::new(&connection, DEST, PATH, GLOBAL_SHORTCUTS)?;
    let session_token = token();
    let results = request(&connection, |handle_token| {
        let options = HashMap::from([
            ("handle_token", Value::from(handle_token)),
            ("session_handle_token", Value::from(session_token.as_str())),
        ]);
        proxy.call_method("CreateSession", &(options,))
    })?;
    let session = match results.get("session_handle").map(|v| &**v) {
        Some(Value::Str(path)) => OwnedObjectPath::try_from(path.as_str())
            .map_err(|e| ShareError::Failed(e.to_string()))?,
        Some(Value::ObjectPath(path)) => OwnedObjectPath::from(path.clone()),
        _ => return Err(ShareError::Failed("no session handle".into())),
    };
    // from here on the session closes with the binding (or on an error)
    let binding = ShortcutBinding {
        connection: connection.clone(),
        session,
        stop: Arc::new(AtomicBool::new(false)),
    };
    // listen before binding, so no press is missed
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(GLOBAL_SHORTCUTS)?
        .member("Activated")?
        .path(PATH)?
        .build();
    let activations = MessageIterator::for_match_rule(rule, &connection, Some(16))?;
    let session_path: ObjectPath<'_> = binding.session.as_ref();
    let trigger = xdg_trigger(accelerator);
    request(&connection, |handle_token| {
        let properties = HashMap::from([
            ("description", Value::from(description)),
            ("preferred_trigger", Value::from(trigger.as_str())),
        ]);
        let shortcuts = vec![(id, properties)];
        let options = HashMap::from([("handle_token", Value::from(handle_token))]);
        proxy.call_method("BindShortcuts", &(&session_path, shortcuts, "", options))
    })?;
    let (stop, session) = (binding.stop.clone(), binding.session.clone());
    let shortcut = id.to_string();
    std::thread::Builder::new()
        .name("screenshot-portal-shortcut".into())
        .spawn(move || {
            for message in activations {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(message) = message else { continue };
                let body = message.body();
                let Ok((from, id, _, _)) = body.deserialize::<(
                    OwnedObjectPath,
                    String,
                    u64,
                    HashMap<String, OwnedValue>,
                )>() else {
                    continue;
                };
                if from == session && id == shortcut {
                    on_activated();
                }
            }
        })
        .map_err(|e| ShareError::Failed(e.to_string()))?;
    Ok(binding)
}
