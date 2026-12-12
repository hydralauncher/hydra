//! Big Picture's single toast. Showing one replaces the current one and
//! bumps the version; a close only applies to the version it was set up for
//! (the auto-dismiss of an older toast must not close a newer one).
//!
//! The action's handler is the UI's: `A` is whatever the shell stores for
//! it (a callback, an id).

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToastType {
    #[default]
    Success,
    Error,
    Warning,
}

/// The picture shown without `image_url`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FallbackVisual {
    #[default]
    Hydra,
    Settings,
    Downloads,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Celebration {
    Confetti,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToastAction<A> {
    pub label: String,
    pub on_click: A,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToastOptions<A> {
    pub message: Option<String>,
    pub image_url: Option<String>,
    pub color: Option<String>,
    pub fallback_visual: Option<FallbackVisual>,
    pub celebration: Option<Celebration>,
    pub action: Option<ToastAction<A>>,
    /// Milliseconds; 3000 when unset.
    pub duration: Option<u64>,
}

impl<A> Default for ToastOptions<A> {
    fn default() -> Self {
        Self {
            message: None,
            image_url: None,
            color: None,
            fallback_visual: None,
            celebration: None,
            action: None,
            duration: None,
        }
    }
}

pub const DEFAULT_TOAST_DURATION: u64 = 3000;

/// The toast's state.
#[derive(Clone, Debug, PartialEq)]
pub struct ToastState<A> {
    pub title: String,
    pub message: Option<String>,
    pub image_url: Option<String>,
    pub color: Option<String>,
    pub fallback_visual: FallbackVisual,
    pub celebration: Option<Celebration>,
    pub action: Option<ToastAction<A>>,
    pub toast_type: ToastType,
    pub duration: u64,
    pub visible: bool,
    pub version: u64,
}

impl<A> Default for ToastState<A> {
    fn default() -> Self {
        Self {
            title: String::new(),
            message: Some(String::new()),
            image_url: None,
            color: None,
            fallback_visual: FallbackVisual::Hydra,
            celebration: None,
            action: None,
            toast_type: ToastType::Success,
            duration: DEFAULT_TOAST_DURATION,
            visible: false,
            version: 0,
        }
    }
}

impl<A> ToastState<A> {
    /// The new toast, visible, one version later. Returns its version (for the
    /// auto-dismiss timer).
    pub fn show(
        &mut self,
        toast_type: ToastType,
        title: impl Into<String>,
        options: ToastOptions<A>,
    ) -> u64 {
        self.title = title.into();
        self.message = options.message;
        self.image_url = options.image_url;
        self.color = options.color;
        self.fallback_visual = options.fallback_visual.unwrap_or_default();
        self.celebration = options.celebration;
        self.action = options.action;
        self.toast_type = toast_type;
        self.duration = options.duration.unwrap_or(DEFAULT_TOAST_DURATION);
        self.visible = true;
        self.version += 1;
        self.version
    }

    pub fn show_success(&mut self, title: impl Into<String>, options: ToastOptions<A>) -> u64 {
        self.show(ToastType::Success, title, options)
    }

    pub fn show_error(&mut self, title: impl Into<String>, options: ToastOptions<A>) -> u64 {
        self.show(ToastType::Error, title, options)
    }

    pub fn show_warning(&mut self, title: impl Into<String>, options: ToastOptions<A>) -> u64 {
        self.show(ToastType::Warning, title, options)
    }

    /// Hides it, unless a newer toast replaced the one the caller means. The
    /// other fields stay, so the exit animation still has its content.
    pub fn close(&mut self, expected_version: Option<u64>) {
        if expected_version.is_some_and(|v| v != self.version) {
            return;
        }
        self.visible = false;
    }
}
