use std::process::Command;

use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::connection::Connection as _;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::{AtomEnum, ClipOrdering, ConnectionExt as _, Rectangle};
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedValue, Value};

#[derive(Clone, Copy, PartialEq)]
pub struct Monitor {
    pub bounds: (i32, i32, i32, i32),
    pub work: (i32, i32, i32, i32),
    pub scale: f32,
}

const RESOURCES_LIMIT: u32 = 16_384;
const BASE_DPI: f32 = 96.0;
const MAX_TEXT_SCALE: f32 = 4.0;

pub fn wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|value| !value.is_empty())
}

pub fn handle(window: &Window) -> Option<isize> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Xcb(xcb) => Some(xcb.window.get() as isize),
        RawWindowHandle::Xlib(xlib) => Some(xlib.window as isize),
        _ => None,
    }
}

fn cardinals(conn: &impl x11rb::connection::Connection, window: u32, name: &[u8]) -> Vec<u32> {
    let read = || {
        let atom = conn.intern_atom(false, name).ok()?.reply().ok()?.atom;
        let reply = conn
            .get_property(false, window, atom, AtomEnum::ANY, 0, 256)
            .ok()?
            .reply()
            .ok()?;
        Some(reply.value32()?.collect::<Vec<_>>())
    };
    read().unwrap_or_default()
}

fn intersect(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> Option<(i32, i32, i32, i32)> {
    let x = a.0.max(b.0);
    let y = a.1.max(b.1);
    let width = (a.0 + a.2).min(b.0 + b.2) - x;
    let height = (a.1 + a.3).min(b.1 + b.3) - y;
    (width > 0 && height > 0).then_some((x, y, width, height))
}

pub fn monitor(window: Option<isize>, scale: f32) -> Option<Monitor> {
    let (conn, screen) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(screen)?.root;
    let monitors = conn
        .randr_get_monitors(root, true)
        .ok()?
        .reply()
        .ok()?
        .monitors;
    let center = window.and_then(|window| {
        let window = window as u32;
        let geometry = conn.get_geometry(window).ok()?.reply().ok()?;
        let origin = conn
            .translate_coordinates(window, root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        Some((
            i32::from(origin.dst_x) + i32::from(geometry.width) / 2,
            i32::from(origin.dst_y) + i32::from(geometry.height) / 2,
        ))
    });
    let bounds_of = |m: &x11rb::protocol::randr::MonitorInfo| {
        (
            i32::from(m.x),
            i32::from(m.y),
            i32::from(m.width),
            i32::from(m.height),
        )
    };
    let chosen = center
        .and_then(|(x, y)| {
            monitors.iter().find(|m| {
                let (left, top, width, height) = bounds_of(m);
                x >= left && y >= top && x < left + width && y < top + height
            })
        })
        .or_else(|| monitors.iter().find(|m| m.primary))
        .or_else(|| monitors.first())?;
    let bounds = bounds_of(chosen);
    let desktop = cardinals(&conn, root, b"_NET_CURRENT_DESKTOP")
        .first()
        .copied()
        .unwrap_or(0) as usize;
    let areas = cardinals(&conn, root, b"_NET_WORKAREA");
    let work = areas
        .chunks_exact(4)
        .nth(desktop)
        .and_then(|a| intersect(bounds, (a[0] as i32, a[1] as i32, a[2] as i32, a[3] as i32)))
        .unwrap_or(bounds);
    Some(Monitor {
        bounds,
        work,
        scale,
    })
}

pub fn composited() -> bool {
    let read = || {
        if wayland() {
            return Some(true);
        }
        let (conn, screen) = x11rb::connect(None).ok()?;
        let name = format!("_NET_WM_CM_S{screen}");
        let atom = conn
            .intern_atom(false, name.as_bytes())
            .ok()?
            .reply()
            .ok()?
            .atom;
        let owner = conn.get_selection_owner(atom).ok()?.reply().ok()?.owner;
        Some(owner != x11rb::NONE)
    };
    read().unwrap_or(false)
}

pub fn text_scale() -> f32 {
    let read = || {
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        let reply = conn
            .get_property(
                false,
                root,
                AtomEnum::RESOURCE_MANAGER,
                AtomEnum::STRING,
                0,
                RESOURCES_LIMIT,
            )
            .ok()?
            .reply()
            .ok()?;
        String::from_utf8_lossy(&reply.value)
            .lines()
            .find_map(|line| line.strip_prefix("Xft.dpi:")?.trim().parse::<f32>().ok())
    };
    read().map_or(1.0, |dpi| (dpi / BASE_DPI).clamp(1.0, MAX_TEXT_SCALE))
}

pub fn foreground() -> Option<isize> {
    hydra_capture::foreground::foreground_window()
        .and_then(|window| window.window_id?.parse::<u32>().ok())
        .map(|id| id as isize)
}

pub fn fullscreen_app() -> bool {
    let Some(window) = foreground().map(|id| id as u32) else {
        return false;
    };
    let Ok((conn, _)) = x11rb::connect(None) else {
        return false;
    };
    let Some(fullscreen) = conn
        .intern_atom(false, b"_NET_WM_STATE_FULLSCREEN")
        .ok()
        .and_then(|cookie| cookie.reply().ok())
    else {
        return false;
    };
    cardinals(&conn, window, b"_NET_WM_STATE").contains(&fullscreen.atom)
}

pub fn set_input_shape(window: isize, rect: Option<(i32, i32, i32, i32)>) {
    let Ok((conn, _)) = x11rb::connect(None) else {
        return;
    };
    let rects: Vec<Rectangle> = rect
        .into_iter()
        .map(|(x, y, width, height)| Rectangle {
            x: x as i16,
            y: y as i16,
            width: width.max(0) as u16,
            height: height.max(0) as u16,
        })
        .collect();
    if conn
        .shape_rectangles(
            SO::SET,
            SK::INPUT,
            ClipOrdering::UNSORTED,
            window as u32,
            0,
            0,
            &rects,
        )
        .is_ok()
    {
        let _ = conn.flush();
    }
}

fn screensaver_active(bus: &Connection, name: &str, path: &str) -> Option<bool> {
    bus.call_method(Some(name), path, Some(name), "GetActive", &())
        .ok()?
        .body()
        .deserialize()
        .ok()
}

pub fn away() -> bool {
    let Ok(bus) = Connection::session() else {
        return false;
    };
    [
        (
            "org.freedesktop.ScreenSaver",
            "/org/freedesktop/ScreenSaver",
        ),
        ("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver"),
    ]
    .into_iter()
    .any(|(name, path)| screensaver_active(&bus, name, path) == Some(true))
}

fn inhibited() -> Option<bool> {
    let bus = Connection::session().ok()?;
    let reply = bus
        .call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &("org.freedesktop.Notifications", "Inhibited"),
        )
        .ok()?;
    let value: OwnedValue = reply.body().deserialize().ok()?;
    bool::try_from(value).ok()
}

pub fn quiet() -> bool {
    let gnome = std::env::var("XDG_CURRENT_DESKTOP")
        .is_ok_and(|desktop| desktop.to_ascii_lowercase().contains("gnome"));
    let banners_off = gnome
        && Command::new("gsettings")
            .args(["get", "org.gnome.desktop.notifications", "show-banners"])
            .output()
            .is_ok_and(|output| output.stdout.starts_with(b"false"));
    banners_off || inhibited() == Some(true)
}

fn setting(bus: &Connection, namespace: &str, key: &str) -> Option<OwnedValue> {
    bus.call_method(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        Some("org.freedesktop.portal.Settings"),
        "Read",
        &(namespace, key),
    )
    .ok()?
    .body()
    .deserialize()
    .ok()
}

fn inner(value: &Value) -> Option<(Option<bool>, Option<String>)> {
    match value {
        Value::Value(value) => inner(value),
        Value::Bool(value) => Some((Some(*value), None)),
        Value::Str(value) => Some((None, Some(value.to_string()))),
        _ => None,
    }
}

pub fn reduced_motion() -> bool {
    let Ok(bus) = Connection::session() else {
        return false;
    };
    let gnome = setting(&bus, "org.gnome.desktop.interface", "enable-animations")
        .and_then(|value| inner(&value)?.0);
    let kde = setting(&bus, "org.kde.kdeglobals.KDE", "AnimationDurationFactor")
        .and_then(|value| inner(&value)?.1);
    gnome == Some(false) || kde.and_then(|v| v.parse::<f32>().ok()) == Some(0.0)
}
