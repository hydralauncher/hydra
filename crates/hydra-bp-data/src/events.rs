//! The events that make Big Picture's stores fetch again.
//!
//! Big Picture runs in the same process as the main window, whose services
//! already hear about these changes. Each store here has an `on_event` that
//! says whether a refetch is due, so the shell forwards these as it notices
//! them. [`DataEvent::source`] names where the main window learns each one.

/// One change Big Picture's data reacts to.
#[derive(Clone, Debug, PartialEq)]
pub enum DataEvent {
    /// Games were added, removed or edited in bulk (library sync, imports,
    /// artwork, custom assets).
    LibraryBatchComplete,
    /// A download record or the layout changed.
    DownloadsUpdated,
    /// A Big Picture page changed the library itself (favourite, collection,
    /// remove).
    LibraryUpdate,
    /// The user preferences changed.
    UserPreferencesUpdated,
    /// The account changed (profile edits, subscription changes).
    AccountUpdated,
    /// The user signed in. Big Picture ignores it (see
    /// [`DataEvent::reaches_big_picture`]).
    SignIn,
    /// The user signed out.
    SignOut,
}

impl DataEvent {
    /// Where the main window's Rust code learns about it (the place the
    /// shell forwards it from).
    pub fn source(&self) -> &'static str {
        match self {
            DataEvent::LibraryBatchComplete => {
                "hydra-gpui shell::reload_library (every caller), library_sync's batch end"
            }
            DataEvent::DownloadsUpdated => {
                "hydra_downloads::Event::Updated, through services::downloads"
            }
            DataEvent::LibraryUpdate => "the Big Picture page that changed the library",
            DataEvent::UserPreferencesUpdated => "services::prefs::update / remove",
            DataEvent::AccountUpdated => "app::reload_user_then (profile edits, checkout)",
            DataEvent::SignIn => "services::auth sign-in completion",
            DataEvent::SignOut => "HydraApi::set_on_sign_out, services::auth::sign_out",
        }
    }

    /// Big Picture ignores sign-ins.
    pub fn reaches_big_picture(&self) -> bool {
        !matches!(self, DataEvent::SignIn)
    }
}
