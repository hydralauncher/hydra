#![cfg_attr(not(any(target_os = "linux", target_os = "windows")), allow(dead_code))]

mod binding;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod unsupported;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(not(any(target_os = "linux", target_os = "windows")))]
use unsupported as platform;
#[cfg(target_os = "windows")]
use windows as platform;

use binding::{
    find_key, gamepad, overlay_metrics_binding, overlay_toggle_binding, Backend, HotkeyBinding,
    HotkeyMatcher, InputBinding, Modifiers, TriggerSource,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

pub struct ScreenshotInputConfig {
    pub key: String,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub gamepad_enabled: bool,
    pub gamepad_buttons: Vec<String>,
    pub overlay_toggle: bool,
}

pub struct ScreenshotInputEvent {
    pub kind: String,
    pub source: String,
    pub backend: String,
}

pub struct ScreenshotInputNativeStatus {
    pub keyboard_backend: String,
    pub gamepad_backend: String,
    pub keyboard_error: Option<String>,
    pub gamepad_error: Option<String>,
    pub wayland_session: bool,
}

pub struct BackendResult {
    pub backend: Backend,
    pub error: Option<&'static str>,
}

impl BackendResult {
    pub fn active(backend: Backend) -> Self {
        Self {
            backend,
            error: None,
        }
    }

    pub fn unavailable(error: &'static str) -> Self {
        Self {
            backend: Backend::Unavailable,
            error: Some(error),
        }
    }

    pub fn disabled() -> Self {
        Self {
            backend: Backend::Unavailable,
            error: None,
        }
    }
}

pub struct PlatformStatus {
    pub keyboard: BackendResult,
    pub gamepad: BackendResult,
    pub wayland_session: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Trigger,
    Stopped,
    OverlayToggle,
    OverlayMetrics,
    OverlayPreview(OverlayPreview),
}

impl EventKind {
    fn as_str(self) -> &'static str {
        match self {
            EventKind::Trigger => "trigger",
            EventKind::Stopped => "stopped",
            EventKind::OverlayToggle => "overlay-toggle",
            EventKind::OverlayMetrics => "overlay-metrics",
            EventKind::OverlayPreview(preview) => preview.event(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayPreview {
    Achievement,
    Combined,
    Screenshot,
    ScreenshotError,
    RareAchievement,
    Platinum,
}

impl OverlayPreview {
    pub const ALL: [Self; 6] = [
        Self::Achievement,
        Self::Combined,
        Self::Screenshot,
        Self::ScreenshotError,
        Self::RareAchievement,
        Self::Platinum,
    ];

    fn event(self) -> &'static str {
        match self {
            Self::Achievement => "overlay-preview-1",
            Self::Combined => "overlay-preview-2",
            Self::Screenshot => "overlay-preview-3",
            Self::ScreenshotError => "overlay-preview-4",
            Self::RareAchievement => "overlay-preview-5",
            Self::Platinum => "overlay-preview-6",
        }
    }

    pub fn from_event(event: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|preview| preview.event() == event)
    }

    fn key(self) -> &'static str {
        match self {
            Self::Achievement => "Digit1",
            Self::Combined => "Digit2",
            Self::Screenshot => "Digit3",
            Self::ScreenshotError => "Digit4",
            Self::RareAchievement => "Digit5",
            Self::Platinum => "Digit6",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|preview| preview.key() == key)
    }
}

static OVERLAY_PREVIEWS_ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn set_overlay_previews_active(active: bool) {
    OVERLAY_PREVIEWS_ACTIVE.store(active, Ordering::Release);
}

pub fn overlay_previews_active() -> bool {
    OVERLAY_PREVIEWS_ACTIVE.load(Ordering::Acquire)
}

#[derive(Default)]
pub(crate) struct OverlayPreviewKeys {
    keys: [HotkeyMatcher; OverlayPreview::ALL.len()],
}

impl OverlayPreviewKeys {
    fn on_key(
        &mut self,
        context: &Context,
        code: u16,
        pressed: bool,
        modifiers: Modifiers,
        backend: Backend,
    ) -> bool {
        for (preview, matcher) in OverlayPreview::ALL.into_iter().zip(&mut self.keys) {
            let Some(key) = find_key(preview.key()).filter(|key| key.platform_code() == code)
            else {
                continue;
            };
            let binding = HotkeyBinding {
                key,
                ctrl: true,
                alt: false,
                shift: true,
            };
            let fired = matcher.on_key(code, pressed, &binding, modifiers);
            if context.is_stopped()
                || !overlay_previews_active()
                || !binding.matches_modifiers(modifiers)
            {
                return false;
            }
            if fired {
                (context.emit)(
                    EventKind::OverlayPreview(preview),
                    TriggerSource::Keyboard,
                    backend,
                );
            }
            return true;
        }
        false
    }
}

pub struct Context {
    stopped: AtomicBool,
    binding: RwLock<InputBinding>,
    emit: Box<dyn Fn(EventKind, TriggerSource, Backend) + Send + Sync>,
}

impl Context {
    pub fn new(
        binding: InputBinding,
        emit: Box<dyn Fn(EventKind, TriggerSource, Backend) + Send + Sync>,
    ) -> Self {
        Self {
            stopped: AtomicBool::new(false),
            binding: RwLock::new(binding),
            emit,
        }
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    pub fn binding(&self) -> InputBinding {
        self.binding
            .read()
            .map(|binding| *binding)
            .unwrap_or_default()
    }

    pub fn emit(&self, source: TriggerSource, backend: Backend) {
        if !self.is_stopped() {
            (self.emit)(EventKind::Trigger, source, backend);
        }
    }

    pub fn emit_overlay_toggle(&self, source: TriggerSource, backend: Backend) {
        if !self.is_stopped() {
            (self.emit)(EventKind::OverlayToggle, source, backend);
        }
    }

    pub fn emit_overlay_metrics(&self, source: TriggerSource, backend: Backend) {
        if !self.is_stopped() {
            (self.emit)(EventKind::OverlayMetrics, source, backend);
        }
    }

    pub fn report_stopped(&self, source: TriggerSource, backend: Backend) {
        if !self.is_stopped() {
            (self.emit)(EventKind::Stopped, source, backend);
        }
    }

    fn set_binding(&self, binding: InputBinding) {
        if let Ok(mut current) = self.binding.write() {
            *current = binding;
        }
    }

    fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }
}

#[derive(Clone, Copy)]
pub struct StartOptions {
    pub keyboard: bool,
    pub gamepad: bool,
}

struct ParsedConfig {
    binding: InputBinding,
    options: StartOptions,
    keyboard_error: Option<&'static str>,
    gamepad_error: Option<&'static str>,
}

fn parse_config(config: &ScreenshotInputConfig) -> ParsedConfig {
    let hotkey = find_key(&config.key).map(|key| HotkeyBinding {
        key,
        ctrl: config.ctrl,
        alt: config.alt,
        shift: config.shift,
    });
    let gamepad_mask = gamepad::combo_mask(&config.gamepad_buttons).unwrap_or(0);
    // A combination the user gave to screenshots does only that.
    let free = |binding: &HotkeyBinding| hotkey.as_ref() != Some(binding);
    let overlay_hotkey = config
        .overlay_toggle
        .then(overlay_toggle_binding)
        .flatten()
        .filter(free);
    let metrics_hotkey = config
        .overlay_toggle
        .then(overlay_metrics_binding)
        .flatten()
        .filter(free);
    let keyboard = hotkey.is_some() || overlay_hotkey.is_some() || metrics_hotkey.is_some();
    let gamepad = config.gamepad_enabled && gamepad_mask != 0;

    ParsedConfig {
        binding: InputBinding {
            hotkey,
            overlay_hotkey,
            metrics_hotkey,
            gamepad_mask,
        },
        options: StartOptions { keyboard, gamepad },
        keyboard_error: hotkey.is_none().then_some("unsupported-key"),
        gamepad_error: (config.gamepad_enabled && gamepad_mask == 0).then_some("invalid-combo"),
    }
}

fn to_native_status(status: PlatformStatus, parsed: &ParsedConfig) -> ScreenshotInputNativeStatus {
    ScreenshotInputNativeStatus {
        keyboard_backend: status.keyboard.backend.as_str().to_string(),
        gamepad_backend: status.gamepad.backend.as_str().to_string(),
        keyboard_error: parsed
            .keyboard_error
            .or(status.keyboard.error)
            .map(str::to_string),
        gamepad_error: parsed
            .gamepad_error
            .or(status.gamepad.error)
            .map(str::to_string),
        wayland_session: status.wayland_session,
    }
}

struct Runtime {
    context: Arc<Context>,
    platform: platform::Runtime,
}

impl Runtime {
    fn shutdown(self) {
        self.context.stop();
        self.platform.stop();
    }
}

static RUNTIME: OnceLock<Mutex<Option<Runtime>>> = OnceLock::new();

fn runtime() -> &'static Mutex<Option<Runtime>> {
    RUNTIME.get_or_init(|| Mutex::new(None))
}

/// Starts (or restarts) the input backends. `emit` receives every trigger and
/// backend-stopped event, on the backend threads.
pub fn start_screenshot_input_with(
    config: &ScreenshotInputConfig,
    emit: Box<dyn Fn(ScreenshotInputEvent) + Send + Sync>,
) -> Result<ScreenshotInputNativeStatus, &'static str> {
    let mut guard = runtime()
        .lock()
        .map_err(|_| "Screenshot input lock poisoned")?;
    if let Some(previous) = guard.take() {
        previous.shutdown();
    }

    let parsed = parse_config(config);
    let context = Arc::new(Context::new(
        parsed.binding,
        Box::new(move |kind, source, backend| {
            emit(ScreenshotInputEvent {
                kind: kind.as_str().to_string(),
                source: source.as_str().to_string(),
                backend: backend.as_str().to_string(),
            });
        }),
    ));
    let (platform_runtime, status) = platform::start(context.clone(), parsed.options);
    *guard = Some(Runtime {
        context,
        platform: platform_runtime,
    });

    Ok(to_native_status(status, &parsed))
}

pub fn update_screenshot_input_binding(config: ScreenshotInputConfig) -> bool {
    let Ok(guard) = runtime().lock() else {
        return false;
    };
    let Some(current) = guard.as_ref() else {
        return false;
    };
    current.context.set_binding(parse_config(&config).binding);
    true
}

pub fn stop_screenshot_input() {
    let previous = runtime().lock().ok().and_then(|mut guard| guard.take());
    if let Some(previous) = previous {
        previous.shutdown();
    }
}

pub fn probe_screenshot_input(config: ScreenshotInputConfig) -> ScreenshotInputNativeStatus {
    let parsed = parse_config(&config);
    to_native_status(platform::probe(parsed.options), &parsed)
}
