//! Cloud save v2 on the game page: the hero widget, the cloud save modal
//! and the game options panel (one panel), the file browser, the custom
//! path approval modal and the confirmation modals. What it shows is
//! computed by `hydra_cloud_save::{presentation, file_tree, errors}`.
//!
//! The backend (page.rs) drives it with the setters below and receives
//! every user action through [`CloudSaveActions`] ([`set_actions`]).
//!
//! Dev mock (no backend, no network): `HYDRA_CLOUD_SAVE_MOCK=<state>` fills
//! every game page with sample data; see [`mock`] for the states,
//! `HYDRA_CLOUD_SAVE_MOCK_FILES` for the file browser and
//! `HYDRA_CLOUD_SAVE_MOCK_OPEN` to open a modal on its own.

#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use hydra_cloud_save::errors::{self, ToastKeys};
use hydra_cloud_save::file_tree::{self, ExpandState, TreeRoot};
use hydra_cloud_save::model::{
    CloudSaveState, ConflictResolution, CustomPathApproval, FileDetails, Overview, SyncProgress,
};
use hydra_cloud_save::presentation::{self, OperationPresentation, PanelAction};
use hydra_i18n::Arg;

use crate::components::modal::ModalAnim;
use crate::components::toast;

// ---- the actions ------------------------------------------------------------

/// A completion the backend calls once, on the UI thread. `Err` carries the
/// error's message or code (`cloud_save_*`), which picks the toast.
pub type Done<T> = Box<dyn FnOnce(Result<T, String>)>;

/// `"dir" | "file"`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomPathKind {
    Dir,
    File,
}

impl CustomPathKind {
    pub fn as_str(self) -> &'static str {
        match self {
            CustomPathKind::Dir => "dir",
            CustomPathKind::File => "file",
        }
    }

    fn parse(value: &str) -> Self {
        if value == "file" {
            CustomPathKind::File
        } else {
            CustomPathKind::Dir
        }
    }
}

/// The outcome of "Add new location".
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddCustomPathResult {
    /// The dialog was cancelled.
    Canceled,
    /// Registered and synced (`cloud_save_v2_custom_path_added`).
    Added,
    /// Not registered: the selection error's message picks the toast.
    SelectionFailed(String),
    /// Registered, but the sync failed or ended in a conflict.
    SyncFailed(String),
}

/// Every user action of the cloud save screens. The default methods are the
/// stubs: they log `TODO(cloud-save): <action>` and, where the action needs
/// no backend, run the UI part (opening a modal).
pub trait CloudSaveActions {
    /// The hero widget: sign-in or the Hydra Cloud paywall, then the modal.
    fn open_manager(&self) {
        todo("open manager (sign-in / Hydra Cloud access check)");
        open_panel_modal(false);
    }

    /// The panel's sync, verify ("Check again") and confirm-location buttons:
    /// a sync from the modal (an approval-required result opens the approval
    /// modal through [`update_approval`]).
    fn sync(&self) {
        todo("sync (runCloudSaveOperation)");
    }

    /// Keep local / Use cloud: the confirmation modal is already open.
    fn request_conflict_resolution(&self, resolution: ConflictResolution) {
        todo(&format!(
            "request conflict resolution {}",
            resolution.as_str()
        ));
    }

    /// The confirmation was accepted: a sync with that resolution.
    fn confirm_conflict_resolution(&self, resolution: ConflictResolution) {
        todo(&format!(
            "confirm conflict resolution {}",
            resolution.as_str()
        ));
    }

    fn cancel_conflict_resolution(&self) {
        todo("cancel conflict resolution");
    }

    /// The switch (sets the automatic sync, then refreshes). `Err` reverts the
    /// switch and shows the toggle error toast, unless the message contains
    /// [`ACCESS_REQUIRED`] (sign-in or paywall shown instead).
    fn set_automatic_sync(&self, enabled: bool, done: Done<()>) {
        todo(&format!("set automatic sync {enabled}"));
        done(Ok(()));
    }

    /// The snapshot stats link, "Manage save locations", "View files": the file
    /// browser. The default opens it; load the details with
    /// [`update_file_browser`].
    fn open_file_browser(&self) {
        todo("open file browser (load the file details)");
        open_file_browser();
    }

    /// The missing-executable card: close the cloud modals and open game
    /// options on Locations ("general" for emulator games).
    fn select_executable(&self) {
        // emulator games pick their ROM or discs in the general category
        let emulator = with(|s| s.panel.missing_media != MissingMedia::Executable).unwrap_or(false);
        close_all_modals_now();
        if let Some((shop, object_id)) = current_game() {
            crate::game::request_modal(
                &shop,
                &object_id,
                crate::game::PageModal::Options(if emulator { "general" } else { "locations" }),
            );
        }
    }

    /// The file browser's retry / "Check again": the file details and the
    /// overview again.
    fn retry(&self) {
        todo("retry (refresh file details and overview)");
    }

    /// "Add new location": the picker for `kind`, then the sync.
    fn add_custom_path(&self, kind: CustomPathKind, done: Box<dyn FnOnce(AddCustomPathResult)>) {
        todo(&format!("add custom path ({})", kind.as_str()));
        done(AddCustomPathResult::Canceled);
    }

    /// The location's Remove, after its confirmation.
    fn remove_custom_path(&self, raw_path: &str, done: Done<()>) {
        todo(&format!("remove custom path {raw_path}"));
        done(Ok(()));
    }

    /// "Confirm location" on an unresolved location: a rebind approval (open
    /// it with [`update_approval`]).
    fn rebind_custom_path(&self, raw_path: &str, done: Done<()>) {
        todo(&format!("rebind custom path {raw_path}"));
        done(Ok(()));
    }

    /// "Delete everything". After `Ok` the UI calls
    /// [`CloudSaveActions::retry`].
    fn delete_cloud_save(&self, done: Done<()>) {
        todo("delete cloud save data");
        done(Ok(()));
    }

    /// The folder's Open: `Ok(false)` or `Err` shows the path unavailable
    /// toast.
    fn open_folder(&self, path: &str, done: Done<bool>) {
        todo(&format!("open folder {path}"));
        done(Ok(true));
    }

    /// The approval's Select / Folder / File.
    /// The UI sets `selecting` and clears the error first; set the new
    /// approval, the error and `selecting: false` with [`update_approval`].
    fn approval_choose_path(&self, approval_id: &str, kind: CustomPathKind) {
        todo(&format!(
            "choose approval path {approval_id} ({})",
            kind.as_str()
        ));
        update_approval(|a| a.selecting = false);
    }

    /// Selects the approval's suggested path. The desktop modal has no button
    /// for it (the suggestion comes preselected when usable).
    fn approval_use_suggested_path(&self, approval_id: &str) {
        todo(&format!("use suggested approval path {approval_id}"));
    }

    /// The approval's confirm button (rebind / manual sync / pre-launch, by
    /// purpose). The UI sets `confirming` and clears the error first.
    fn approval_confirm(&self, approval_id: &str) {
        todo(&format!("confirm approval {approval_id}"));
        update_approval(|a| a.confirming = false);
    }

    /// The approval modal was closed.
    fn approval_dismiss(&self, approval_id: &str) {
        todo(&format!("dismiss approval {approval_id}"));
    }

    /// The cloud save modal closed.
    fn panel_closed(&self) {}

    /// The file browser closed (stop loading its details).
    fn file_browser_closed(&self) {}
}

/// The message part that marks a sign-in / paywall refusal of the switch.
pub const ACCESS_REQUIRED: &str = "cloud_save_access_required";

/// The stub backend: every action logs `TODO(cloud-save): ...`.
pub struct StubActions;

impl CloudSaveActions for StubActions {}

fn todo(action: &str) {
    eprintln!("TODO(cloud-save): {action}");
}

// ---- the state the backend sets ----------------------------------------------

/// What a game without media asks for (cloud_save_v2_{executable,rom,disc}_required_*).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MissingMedia {
    #[default]
    Executable,
    Rom,
    Disc,
}

/// The cloud save state for the widget and the panel.
#[derive(Clone, Debug, Default)]
pub struct PanelState {
    /// The hero's cloud save mode is v2 (the widget shows only then).
    pub widget_visible: bool,
    /// The cloud save access is "open" (no sign-in or paywall first).
    pub can_use_cloud_saves: bool,
    /// The game's executable (or ROM, or disc) is set.
    pub has_executable: bool,
    pub missing_media: MissingMedia,
    pub overview: Option<Overview>,
    /// The overview is refreshing.
    pub loading: bool,
    pub syncing: bool,
    pub progress: Option<SyncProgress>,
    pub game_running: bool,
    /// A refresh or a sync failed.
    pub has_error: bool,
    /// The error message: "cloud_save_v2_load_error" | "cloud_save_v2_sync_error"
    /// (see `errors::panel_error_key`)
    pub error_key: Option<String>,
    /// The automatic sync (None until known)
    pub automatic_sync: Option<bool>,
    /// The modal was opened by a blocked launch (its warning shows while the
    /// state is a conflict)
    pub launch_conflict_warning: bool,
    /// RetroArch's executable status: checking | ready | missing | invalid | error
    pub retroarch_status: Option<&'static str>,
    /// The game's disc-based emulator ("rpcs3"), whose cards the panel shows
    pub disc_provider: Option<&'static str>,
    /// The disc-based emulator's save location: checking | error | a save
    /// location status
    pub emulator_config_status: Option<&'static str>,
    /// The disc identity status
    pub disc_status: Option<hydra_cloud_save::emulator_disc_identity::DiscIdentityStatus>,
    /// The overview failed with the provider's
    /// `cloud_save_<provider>_save_wrong_game`
    pub disc_identity_error: bool,
}

/// The file browser's details.
#[derive(Clone, Debug, Default)]
pub struct FileBrowserState {
    pub details: Option<FileDetails>,
    pub loading: bool,
    pub has_error: bool,
}

/// The custom path approval modal: `approval` Some opens it, None closes it.
#[derive(Clone, Debug, Default)]
pub struct ApprovalState {
    pub approval: Option<CustomPathApproval>,
    /// A `game_details` key (see `errors::approval_error_key`).
    pub error_key: Option<String>,
    pub selecting: bool,
    pub confirming: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Confirm {
    Conflict(ConflictResolution),
    RemoveCustomPath(String),
    Delete,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Layer {
    Panel,
    Files,
    Approval,
    Confirm,
    /// The RetroArch battery pickers (emulator.rs).
    Battery,
}

pub(super) struct Trees {
    pub(super) local: Vec<TreeRoot>,
    pub(super) comparison: Vec<TreeRoot>,
}

pub(super) struct Ui {
    pub(super) actions: Rc<dyn CloudSaveActions>,
    /// The game the screens are for (the open game page).
    pub(super) game: Option<(String, String)>,
    /// The modals' open / close progress: the panel, the file browser, the
    /// approval and the confirmation, stacked in that order.
    pub(super) layers: [Option<ModalAnim>; 5],
    pub(super) panel: PanelState,
    pub(super) browser: FileBrowserState,
    pub(super) approval: ApprovalState,
    // the panel's switch: its shown value and whether it is being set
    pub(super) toggle_on: bool,
    pub(super) toggle_updating: bool,
    // the file browser's own state
    pub(super) show_only_changed: bool,
    pub(super) adding: bool,
    pub(super) rebinding: Option<String>,
    pub(super) removing: Option<String>,
    pub(super) deleting: bool,
    pub(super) confirm: Option<Confirm>,
    pub(super) trees: Option<Trees>,
    pub(super) local_expand: Option<ExpandState>,
    pub(super) comparison_expand: Option<ExpandState>,
    pub(super) approval_shown_id: Option<String>,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

pub(super) fn with<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    UI.with(|ui| ui.borrow_mut().as_mut().map(f))
}

pub(super) fn actions() -> Option<Rc<dyn CloudSaveActions>> {
    with(|s| s.actions.clone())
}

// ---- strings ------------------------------------------------------------------

pub(super) fn t(key: &str) -> String {
    crate::app::tr(&format!("game_details.{key}")).to_string()
}

pub(super) fn t_with(key: &str, args: &[(&str, Arg)]) -> String {
    crate::app::i18n().t_with(&format!("game_details.{key}"), args)
}

pub(super) fn t_count(key: &str, count: u64, args: &[(&str, Arg)]) -> String {
    crate::app::i18n().t_count(&format!("game_details.{key}"), count as f64, args)
}

pub(crate) fn bytes(size: u64) -> String {
    crate::data::format_bytes(size as f64)
}

/// A date and time in the app's language.
pub(super) fn date_time(iso: &str) -> String {
    let language = crate::app::i18n().language().to_string();
    hydra_core::library::parse_iso_millis(iso)
        .map(|ms| hydra_i18n::date::format_date_time(&language, ms))
        .unwrap_or_default()
}

/// A toast from code without the app at hand (it shows on the next turn).
pub fn toast_later(kind: toast::Kind, title: String, description: Option<String>) {
    crate::ui_thread::invoke(move |cx| {
        toast::show(
            kind,
            title,
            description.map(Into::into),
            toast::DEFAULT_MS,
            cx,
        )
    });
}

pub(super) fn toast_keys(kind: toast::Kind, keys: ToastKeys) {
    toast_later(kind, t(keys.title), Some(t(keys.description)));
}

fn toast_success(text: String) {
    toast_later(toast::Kind::Success, text, None);
}

/// The known sync errors: the too-large / too-many-files / restore metadata
/// toasts. Returns false for other errors, which the caller shows through
/// the panel's error message (`errors::panel_error_key`).
pub fn show_known_sync_error(message: &str) -> bool {
    match errors::known_sync_error_toast(message) {
        Some(keys) => {
            toast_keys(toast::Kind::Error, keys);
            true
        }
        None => false,
    }
}

/// A `game_details` toast (title and description keys), e.g.
/// `errors::AUTO_SYNC_FAILED` or `errors::REBIND_SYNC_ERROR`.
pub fn show_toast(kind: toast::Kind, keys: ToastKeys) {
    toast_keys(kind, keys);
}

// ---- setup ----------------------------------------------------------------------

pub fn init() {
    UI.with(|s| {
        *s.borrow_mut() = Some(Ui {
            actions: Rc::new(StubActions),
            game: None,
            layers: [None, None, None, None, None],
            panel: PanelState::default(),
            browser: FileBrowserState::default(),
            approval: ApprovalState::default(),
            toggle_on: false,
            toggle_updating: false,
            show_only_changed: true,
            adding: false,
            rebinding: None,
            removing: None,
            deleting: false,
            confirm: None,
            trees: None,
            local_expand: None,
            comparison_expand: None,
            approval_shown_id: None,
        })
    });
}

/// Plug in the backend.
pub fn set_actions(actions: Rc<dyn CloudSaveActions>) {
    with(|s| s.actions = actions);
}

/// The game page opened a game: everything starts over. The backend then
/// sets the new game's state.
pub fn on_game_opened(shop: &str, object_id: &str) {
    close_all_modals_now();
    with(|s| {
        s.game = Some((shop.to_string(), object_id.to_string()));
        s.panel = PanelState::default();
        s.browser = FileBrowserState::default();
        s.approval = ApprovalState::default();
        s.toggle_on = false;
        s.toggle_updating = false;
        s.adding = false;
        s.rebinding = None;
        s.removing = None;
        s.deleting = false;
        s.confirm = None;
        s.trees = None;
        s.approval_shown_id = None;
    });
    render_all();
    mock::on_game_opened(shop, object_id);
}

/// Leaving the game page unmounts its modals.
pub fn on_game_closed() {
    close_all_modals_now();
    with(|s| s.game = None);
}

pub(super) fn approval_id_if_idle() -> Option<String> {
    with(|s| {
        if s.approval.selecting || s.approval.confirming {
            None
        } else {
            s.approval.approval.as_ref().map(|a| a.id.clone())
        }
    })
    .flatten()
}

pub(super) fn toggle_automatic_sync(next: bool) {
    let Some(a) = actions() else { return };
    let started = with(|s| {
        if s.toggle_updating {
            return false;
        }
        s.toggle_on = next;
        s.toggle_updating = true;
        true
    })
    .unwrap_or(false);
    if !started {
        return;
    }
    render_panel();
    a.set_automatic_sync(
        next,
        Box::new(move |result| {
            with(|s| {
                s.toggle_updating = false;
                if result.is_err() {
                    s.toggle_on = !next;
                }
            });
            if let Err(message) = result
                && !message.contains(ACCESS_REQUIRED)
            {
                toast_keys(toast::Kind::Error, errors::TOGGLE_ERROR);
            }
            render_panel();
        }),
    );
}

pub(super) fn confirm_accepted() {
    let Some(a) = actions() else { return };
    let Some(confirm) = with(|s| s.confirm.clone()).flatten() else {
        return;
    };
    match confirm {
        Confirm::Conflict(resolution) => {
            with(|s| s.confirm = None);
            close_layer(Layer::Confirm);
            a.confirm_conflict_resolution(resolution);
        }
        Confirm::RemoveCustomPath(raw_path) => {
            // the confirmation closes right away
            with(|s| {
                s.confirm = None;
                s.removing = Some(raw_path.clone());
            });
            close_layer(Layer::Confirm);
            render_all();
            a.remove_custom_path(
                &raw_path,
                Box::new(|result| {
                    with(|s| s.removing = None);
                    match result {
                        Ok(()) => toast_success(t("cloud_save_v2_custom_path_removed")),
                        Err(message) => toast_keys(
                            toast::Kind::Error,
                            errors::remove_custom_path_error_keys(&message),
                        ),
                    }
                    render_all();
                }),
            );
        }
        Confirm::Delete => {
            if with(|s| s.deleting).unwrap_or(true) {
                return;
            }
            with(|s| s.deleting = true);
            render_all();
            a.delete_cloud_save(Box::new(|result| {
                let ok = result.is_ok();
                if ok {
                    with(|s| s.confirm = None);
                    close_layer(Layer::Confirm);
                    toast_success(t("cloud_save_v2_delete_success"));
                } else {
                    toast_keys(toast::Kind::Error, errors::DELETE_ERROR);
                }
                with(|s| s.deleting = false);
                render_all();
                if ok && let Some(a) = actions() {
                    a.retry();
                }
            }));
        }
    }
}

// ---- setters (UI thread) -------------------------------------------------------

/// The widget's and panel's state.
pub fn panel_state() -> PanelState {
    with(|s| s.panel.clone()).unwrap_or_default()
}

pub fn set_panel_state(state: PanelState) {
    update_panel(|p| *p = state);
}

/// Change part of the panel state, e.g.
/// `update_panel(|p| { p.overview = Some(o); p.loading = false; })`.
pub fn update_panel(f: impl FnOnce(&mut PanelState)) {
    let close_conflict = with(|s| {
        let was_running = s.panel.game_running;
        let automatic = s.panel.automatic_sync;
        f(&mut s.panel);
        // the switch follows the value when it changes
        if s.panel.automatic_sync != automatic {
            s.toggle_on = s.panel.automatic_sync.unwrap_or(false);
        }
        // a game that starts drops the pending conflict resolution
        !was_running && s.panel.game_running && matches!(s.confirm, Some(Confirm::Conflict(_)))
    })
    .unwrap_or(false);
    if close_conflict {
        close_conflict_confirmation();
    }
    render_all();
}

pub fn set_overview(overview: Option<Overview>) {
    update_panel(|p| p.overview = overview);
}

pub fn set_loading(loading: bool) {
    update_panel(|p| p.loading = loading);
}

/// The sync running and its latest progress (the hero bar, the syncing
/// button, the file browser's status).
pub fn set_syncing(syncing: bool, progress: Option<SyncProgress>) {
    update_panel(|p| {
        p.syncing = syncing;
        p.progress = progress;
    });
}

pub fn set_progress(progress: Option<SyncProgress>) {
    update_panel(|p| p.progress = progress);
}

pub fn set_game_running(running: bool) {
    update_panel(|p| p.game_running = running);
}

pub fn set_has_executable(has_executable: bool) {
    update_panel(|p| p.has_executable = has_executable);
}

/// The panel's error and its message key (None hides the message).
pub fn set_error(has_error: bool, error_key: Option<&str>) {
    update_panel(|p| {
        p.has_error = has_error;
        p.error_key = error_key.map(str::to_string);
    });
}

pub fn set_automatic_sync(enabled: Option<bool>) {
    update_panel(|p| p.automatic_sync = enabled);
}

pub fn set_launch_conflict_warning(shown: bool) {
    update_panel(|p| p.launch_conflict_warning = shown);
}

/// The file browser's details, loading and error state.
pub fn update_file_browser(f: impl FnOnce(&mut FileBrowserState)) {
    with(|s| {
        f(&mut s.browser);
        s.trees = None;
    });
    render_all();
}

pub fn set_file_details(details: Option<FileDetails>) {
    update_file_browser(|b| b.details = details);
}

pub fn set_file_browser_loading(loading: bool) {
    update_file_browser(|b| b.loading = loading);
}

pub fn set_file_browser_error(has_error: bool) {
    update_file_browser(|b| b.has_error = has_error);
}

/// The approval modal: `approval: Some` opens it (over whatever is open),
/// `None` closes it.
pub fn update_approval(f: impl FnOnce(&mut ApprovalState)) {
    let (was_open, open_now) = with(|s| {
        let was_open = s.approval.approval.is_some();
        f(&mut s.approval);
        let open_now = s.approval.approval.is_some();
        if !open_now {
            s.approval_shown_id = None;
        }
        (was_open, open_now)
    })
    .unwrap_or((false, false));
    if open_now && !was_open {
        open_layer(Layer::Approval);
    } else if !open_now && was_open {
        close_layer(Layer::Approval);
    }
    render_all();
}

pub fn set_approval(approval: Option<CustomPathApproval>) {
    update_approval(|a| {
        if approval.is_none() {
            a.error_key = None;
            a.selecting = false;
            a.confirming = false;
        }
        a.approval = approval;
    });
}

pub fn set_approval_error(error_key: Option<&str>) {
    update_approval(|a| a.error_key = error_key.map(str::to_string));
}

pub fn set_approval_selecting(selecting: bool) {
    update_approval(|a| a.selecting = selecting);
}

pub fn set_approval_confirming(confirming: bool) {
    update_approval(|a| a.confirming = confirming);
}

// ---- opening and closing ---------------------------------------------------------

/// The cloud save modal; `launch_conflict`: opened by a launch blocked on
/// a conflict.
pub fn open_panel_modal(launch_conflict: bool) {
    with(|s| s.panel.launch_conflict_warning = launch_conflict);
    open_layer(Layer::Panel);
}

/// Closes the cloud save modal with its exit animation.
pub fn close_panel_modal() {
    with(|s| s.panel.launch_conflict_warning = false);
    close_layer(Layer::Panel);
}

pub fn is_panel_open() -> bool {
    is_open(Layer::Panel)
}

/// The file browser, over the cloud save modal or game options.
pub fn open_file_browser() {
    if is_open(Layer::Files) {
        return;
    }
    reset_file_browser_view();
    open_layer(Layer::Files);
}

pub fn close_file_browser() {
    if is_open(Layer::Files) {
        close_layer(Layer::Files);
        reset_file_browser_view();
    }
}

pub fn is_file_browser_open() -> bool {
    is_open(Layer::Files)
}

/// The game started: the pending conflict resolution is dropped.
pub fn close_conflict_confirmation() {
    let closed = with(|s| {
        if matches!(s.confirm, Some(Confirm::Conflict(_))) {
            s.confirm = None;
            true
        } else {
            false
        }
    })
    .unwrap_or(false);
    if closed {
        close_layer(Layer::Confirm);
    }
}

/// Unmount everything at once (no exit animation), when the page or game
/// changes.
pub(super) fn close_all_modals_now() {
    super::destinations::reset();
    with(|s| {
        s.layers = [None, None, None, None, None];
        s.confirm = None;
        s.approval = ApprovalState::default();
        s.panel.launch_conflict_warning = false;
    });
    reset_file_browser_view();
    render_all();
}

pub(super) fn reset_file_browser_view() {
    with(|s| {
        // "only changed" is on again and the trees start over
        s.show_only_changed = true;
        s.local_expand = None;
        s.comparison_expand = None;
        s.trees = None;
    });
}

fn index(layer: Layer) -> usize {
    match layer {
        Layer::Panel => 0,
        Layer::Files => 1,
        Layer::Approval => 2,
        Layer::Confirm => 3,
        Layer::Battery => 4,
    }
}

/// Open and not closing.
pub(super) fn is_open(layer: Layer) -> bool {
    with(|s| s.layers[index(layer)].as_ref().is_some_and(|a| !a.closing)).unwrap_or(false)
}

/// A copy of a layer's animation, while it is shown.
pub(super) fn layer_anim(layer: Layer) -> Option<ModalAnim> {
    with(|s| {
        s.layers[index(layer)]
            .as_ref()
            .map(super::layers::clone_anim)
    })
    .flatten()
}

pub(super) fn open_layer(layer: Layer) {
    with(|s| {
        let slot = &mut s.layers[index(layer)];
        if !slot.as_ref().is_some_and(|a| !a.closing) {
            *slot = Some(ModalAnim::opening());
        }
    });
    render_all();
}

pub(super) fn close_layer(layer: Layer) {
    with(|s| {
        if let Some(anim) = s.layers[index(layer)].as_mut() {
            anim.close();
        }
    });
    render_all();
}

pub(super) fn open_confirm(confirm: Confirm) {
    let already = with(|s| {
        let already = s.confirm.is_some();
        s.confirm = Some(confirm);
        already
    })
    .unwrap_or(true);
    if !already {
        open_layer(Layer::Confirm);
    }
    render_all();
}

/// Redraw the screens (coalesced to one refresh per turn).
pub(super) fn render_all() {
    thread_local! {
        static PENDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if PENDING.with(|p| p.replace(true)) {
        return;
    }
    crate::ui_thread::invoke(|cx| {
        PENDING.with(|p| p.set(false));
        if let Some(layers) = super::layers::entity(cx) {
            layers.update(cx, |_, cx| cx.notify());
        }
        cx.refresh_windows();
    });
}

fn render_panel() {
    render_all();
}

fn render_rows() {
    render_all();
}

/// The open game (the page's shop and object id).
pub(super) fn current_game() -> Option<(String, String)> {
    with(|s| s.game.clone()).flatten()
}

// ---- what the views read ----

pub(super) fn current_action(p: &PanelState) -> PanelAction {
    let o = p.overview.as_ref();
    presentation::panel_action(
        o.map(|o| o.state),
        o.map(|o| o.suggested_action),
        o.is_some_and(|o| o.unconfigured_custom_path_count > 0),
    )
}

pub(super) fn progress_stage(p: &PanelState) -> Option<hydra_cloud_save::model::ProgressStage> {
    if p.syncing {
        p.progress.as_ref().map(|p| p.stage)
    } else {
        None
    }
}

/// `cloud_save_v2_progress_file_count` for an operation.
pub(super) fn operation_count(operation: &OperationPresentation) -> String {
    operation
        .file_count
        .map(|c| {
            t_count(
                "cloud_save_v2_progress_file_count",
                c.count,
                &[
                    ("processed", Arg::from(c.processed as i64)),
                    ("total", Arg::from(c.total as i64)),
                ],
            )
        })
        .unwrap_or_default()
}

/// The progress as a fraction (0..1).
pub(super) fn progress_fraction(progress: Option<&SyncProgress>) -> f32 {
    let Some(progress) = progress else { return 0.0 };
    if progress.stage == hydra_cloud_save::model::ProgressStage::Completed {
        return 1.0;
    }
    if progress.total_files == 0 {
        return 0.0;
    }
    (progress.processed_files as f32 / progress.total_files as f32).clamp(0.0, 1.0)
}

pub(super) fn browser_is_comparison(s: &Ui) -> bool {
    s.browser
        .details
        .as_ref()
        .is_some_and(|d| d.state == CloudSaveState::Conflict && d.active_snapshot.is_some())
}

pub(super) fn ensure_trees(s: &mut Ui) {
    if s.trees.is_some() {
        return;
    }
    let Some(details) = s.browser.details.as_ref() else {
        return;
    };
    let remote_files = details
        .active_snapshot
        .as_ref()
        .map(|a| a.files.as_slice())
        .unwrap_or_default();
    let local = file_tree::build_local_tree(
        &details.local.files,
        &details.custom_paths,
        &details.unresolved_custom_paths,
        remote_files,
    );
    let visible = file_tree::filter_comparisons(&details.comparisons, s.show_only_changed);
    let comparison = file_tree::build_comparison_tree(
        &visible,
        &details.custom_paths,
        &details.unresolved_custom_paths,
    );
    match &mut s.local_expand {
        Some(expand) => expand.sync_roots(&local),
        None => s.local_expand = Some(ExpandState::new(&local)),
    }
    match &mut s.comparison_expand {
        Some(expand) => expand.sync_roots(&comparison),
        None => s.comparison_expand = Some(ExpandState::new(&comparison)),
    }
    s.trees = Some(Trees { local, comparison });
}

// ---- the dev mock ----

pub mod mock {
    //! `HYDRA_CLOUD_SAVE_MOCK=<state>` fills the cloud save UI of every game
    //! page with sample data and answers the actions locally (nothing is
    //! synced, uploaded or restored). States:
    //!
    //! - `synced`, `local-ahead`, `remote-ahead`, `merge`, `conflict`,
    //!   `partial`, `scan-warning`, `deferred`, `unconfigured`, `empty`
    //!   (untracked, no cloud snapshot)
    //! - `syncing` (uploading 2/5 files), `checking` (first load: skeleton),
    //!   `error` (load error, no overview), `sync-error` (an overview and the
    //!   sync error), `missing-executable`, `running` (synced, game running),
    //!   `launch-conflict` (the conflict opened from a blocked launch),
    //!   `signed-out` (the widget without access), `progress` (a simulated
    //!   sync running in a loop)
    //! - the emulators' setup cards: `missing-disc`, `retroarch-config`,
    //!   `rpcs3-config`, `rpcs3-identity`, and shadPS4's
    //!   `shadps4-missing-disc`, `shadps4-config[:<status>]` (a save location
    //!   status or `error`; default `missing`) and `shadps4-identity[:<status>]`
    //!   (a disc identity status, or `remote` for a cloud snapshot of another
    //!   game, or `missing-error` for no disc and a failed overview; default
    //!   `unverified`)
    //!
    //! `HYDRA_CLOUD_SAVE_MOCK_FILES=local|conflict|empty|many|loading|error|refresh-error`
    //! picks the file browser's details (default: `conflict` for the
    //! conflict states, `local` otherwise).
    //!
    //! `HYDRA_CLOUD_SAVE_MOCK_OPEN=panel|files|approval|approval-file|approval-error|confirm-local|confirm-remote|confirm-delete|confirm-remove|options`
    //! opens that modal 1.5s after the page opens (`options`: game options
    //! on the Hydra Cloud category).

    use std::rc::Rc;
    use std::time::Duration;

    use hydra_cloud_save::model::*;

    use super::*;

    /// The mock's variables count only in test mode
    /// (`hydra_core::test_mode`): a normal run never takes its paths.
    fn var(name: &str) -> Option<String> {
        if !hydra_core::test_mode::account_writes_blocked() {
            return None;
        }
        std::env::var(name).ok().filter(|v| !v.is_empty())
    }

    pub fn state() -> Option<String> {
        var("HYDRA_CLOUD_SAVE_MOCK")
    }

    fn files_variant(state: &str) -> String {
        var("HYDRA_CLOUD_SAVE_MOCK_FILES").unwrap_or_else(|| {
            if state.contains("conflict") {
                "conflict".into()
            } else {
                "local".into()
            }
        })
    }

    const NOW: &str = "2026-11-08T14:32:00.000Z";
    const EARLIER: &str = "2026-11-06T09:05:00.000Z";

    fn snapshot() -> RemoteSnapshotSummary {
        RemoteSnapshotSummary {
            id: "mock-snapshot".into(),
            version: 7,
            created_at: EARLIER.into(),
            updated_at: EARLIER.into(),
            file_count: 12,
            total_size_bytes: 3_481_600,
            aggregate_hash: "0".repeat(64),
        }
    }

    fn overview(state: CloudSaveState, action: SyncAction) -> Overview {
        Overview {
            state,
            has_changed: true,
            active_remote_snapshot: Some(snapshot()),
            local_snapshot_summary: LocalSnapshotSummary {
                updated_at: Some(NOW.into()),
                total_size_bytes: 3_604_480,
            },
            is_automatic_sync_enabled: true,
            suggested_action: action,
            discovered_variant_count: 1,
            unresolved_remote_variant_count: 0,
            unconfigured_custom_path_count: 0,
            custom_path_count: 0,
            warnings: vec![],
        }
    }

    pub(crate) fn panel_for(state: &str) -> PanelState {
        let mut p = PanelState {
            widget_visible: true,
            can_use_cloud_saves: true,
            has_executable: true,
            automatic_sync: Some(true),
            ..Default::default()
        };
        let o = |s, a| Some(overview(s, a));
        match state {
            "synced" | "running" | "progress" => {
                p.overview = o(CloudSaveState::Synced, SyncAction::None);
                p.game_running = state == "running";
            }
            "local-ahead" => p.overview = o(CloudSaveState::LocalAhead, SyncAction::Upload),
            "remote-ahead" => p.overview = o(CloudSaveState::RemoteAhead, SyncAction::Restore),
            "merge" => p.overview = o(CloudSaveState::LocalAhead, SyncAction::Merge),
            "conflict" | "launch-conflict" => {
                p.overview = o(CloudSaveState::Conflict, SyncAction::Conflict);
            }
            "partial" => {
                let mut ov = overview(CloudSaveState::Partial, SyncAction::None);
                ov.unresolved_remote_variant_count = 1;
                p.overview = Some(ov);
            }
            "scan-warning" => {
                let mut ov = overview(CloudSaveState::Partial, SyncAction::None);
                ov.warnings = vec![Coverage {
                    candidate_id: "candidate".into(),
                    rule_id: "rule".into(),
                    variant_id: None,
                    raw_path: None,
                    relative_path: None,
                    selected_root: true,
                    authority: "authoritative".into(),
                    outcome: "failed".into(),
                    enumerated_completely: false,
                    warning_codes: vec!["permission-denied".into()],
                }];
                p.overview = Some(ov);
            }
            "deferred" => p.overview = o(CloudSaveState::Partial, SyncAction::None),
            "unconfigured" => {
                let mut ov = overview(CloudSaveState::Partial, SyncAction::None);
                ov.unconfigured_custom_path_count = 1;
                p.overview = Some(ov);
            }
            "empty" => {
                let mut ov = overview(CloudSaveState::Untracked, SyncAction::None);
                ov.active_remote_snapshot = None;
                p.overview = Some(ov);
            }
            "syncing" => {
                p.overview = o(CloudSaveState::LocalAhead, SyncAction::Upload);
                p.syncing = true;
                p.progress = Some(progress(ProgressStage::Uploading, 2, 5));
            }
            "checking" => {
                p.loading = true;
                p.automatic_sync = None;
            }
            "error" => {
                p.has_error = true;
                p.error_key = Some("cloud_save_v2_load_error".into());
                p.automatic_sync = None;
            }
            "sync-error" => {
                p.overview = o(CloudSaveState::LocalAhead, SyncAction::Upload);
                p.has_error = true;
                p.error_key = Some("cloud_save_v2_sync_error".into());
            }
            "missing-executable" => {
                p.has_executable = false;
            }
            // the emulators' setup cards
            "missing-disc" => {
                p.has_executable = false;
                p.disc_provider = Some("rpcs3");
                p.missing_media = MissingMedia::Disc;
            }
            "retroarch-config" => {
                p.missing_media = MissingMedia::Rom;
                p.retroarch_status = Some("invalid");
                p.overview = o(CloudSaveState::Synced, SyncAction::None);
            }
            "rpcs3-config" => {
                p.disc_provider = Some("rpcs3");
                p.missing_media = MissingMedia::Disc;
                p.emulator_config_status = Some("ambiguous");
                p.overview = o(CloudSaveState::Synced, SyncAction::None);
            }
            "rpcs3-identity" => {
                p.disc_provider = Some("rpcs3");
                p.missing_media = MissingMedia::Disc;
                p.emulator_config_status = Some("ready");
                p.disc_status = Some(
                    hydra_cloud_save::emulator_disc_identity::DiscIdentityStatus {
                        status: "mismatch",
                        path: Some("D:/PS3/Demon's Souls (USA).iso".into()),
                        title_id: Some("BLES00932".into()),
                    },
                );
                p.overview = o(CloudSaveState::Synced, SyncAction::None);
            }
            "shadps4-missing-disc" => {
                p.has_executable = false;
                p.disc_provider = Some("shadps4");
                p.missing_media = MissingMedia::Disc;
            }
            config if config.starts_with("shadps4-config") => {
                let status = match config.split_once(':').map(|(_, s)| s) {
                    Some("not-configured") => "not-configured",
                    Some("ambiguous") => "ambiguous",
                    Some("invalid-selection") => "invalid-selection",
                    Some("error") => "error",
                    Some("checking") => "checking",
                    _ => "missing",
                };
                p.disc_provider = Some("shadps4");
                p.missing_media = MissingMedia::Disc;
                p.emulator_config_status = Some(status);
                p.overview = o(CloudSaveState::Synced, SyncAction::None);
            }
            identity if identity.starts_with("shadps4-identity") => {
                let status = identity.split_once(':').map(|(_, s)| s);
                p.disc_provider = Some("shadps4");
                p.missing_media = MissingMedia::Disc;
                p.emulator_config_status = Some("ready");
                let path = "D:/PS4/The Last of Us Remastered/CUSA00552".to_string();
                p.disc_status = Some(
                    hydra_cloud_save::emulator_disc_identity::DiscIdentityStatus {
                        status: match status {
                            Some("mismatch") => "mismatch",
                            Some("stale-sku") => "stale-sku",
                            Some("catalogue-unavailable") => "catalogue-unavailable",
                            Some("remote") => "ready",
                            Some("missing-error") => "missing",
                            _ => "unverified",
                        },
                        path: (!matches!(status, Some("catalogue-unavailable" | "missing-error")))
                            .then_some(path),
                        title_id: matches!(status, Some("mismatch" | "stale-sku"))
                            .then(|| "CUSA00556".to_string()),
                    },
                );
                if status == Some("remote") {
                    // the overview failed with the wrong-game code: no
                    // switch value yet, and with a ready disc the main
                    // window keeps its load error
                    p.disc_identity_error = true;
                    p.has_error = true;
                    p.error_key = Some("cloud_save_v2_load_error".into());
                    p.automatic_sync = None;
                    p.overview = None;
                } else if status == Some("missing-error") {
                    // no disc, and the overview failed: the main window
                    // keeps its load error, Big Picture hides it
                    p.has_error = true;
                    p.error_key = Some("cloud_save_v2_load_error".into());
                    p.automatic_sync = None;
                    p.overview = None;
                } else {
                    p.overview = o(CloudSaveState::Synced, SyncAction::None);
                }
            }
            "signed-out" => {
                p.can_use_cloud_saves = false;
            }
            other => {
                eprintln!("HYDRA_CLOUD_SAVE_MOCK: unknown state {other:?}, showing synced");
                p.overview = o(CloudSaveState::Synced, SyncAction::None);
            }
        }
        p
    }

    fn progress(stage: ProgressStage, processed: u64, total: u64) -> SyncProgress {
        SyncProgress {
            game_id: GameId::new("steam", "mock"),
            stage,
            processed_files: processed,
            total_files: total,
        }
    }

    const SAVES: &str = "C:\\Users\\Hydra\\AppData\\Roaming\\Mock Game\\Saves";
    const RAW: &str = "<winAppData>/Mock Game/Saves";
    const CUSTOM_RAW: &str = "<custom><windows><winDocuments>/Mock Game";
    const CUSTOM: &str = "C:\\Users\\Hydra\\Documents\\Mock Game";
    const UNRESOLVED_RAW: &str = "<custom><windows>D:/Old PC/Mock Game";

    fn local(raw: &str, root: &str, relative: &str, size: u64, at: &str) -> V2File {
        V2File {
            variant_id: "variant-default".into(),
            raw_path: raw.into(),
            relative_path: relative.into(),
            size_bytes: size,
            last_modified_at: Some(at.into()),
            user_label: "Steam ••••4521".into(),
            display_name: None,
            source: "local".into(),
            absolute_path: Some(format!("{root}\\{}", relative.replace('/', "\\"))),
        }
    }

    fn remote(raw: &str, relative: &str, size: u64, at: &str) -> V2File {
        V2File {
            variant_id: "variant-default".into(),
            raw_path: raw.into(),
            relative_path: relative.into(),
            size_bytes: size,
            last_modified_at: Some(at.into()),
            user_label: "Steam ••••4521".into(),
            display_name: None,
            source: "remote".into(),
            absolute_path: None,
        }
    }

    fn custom_path() -> CustomPath {
        CustomPath {
            raw_path: CUSTOM_RAW.into(),
            path: CUSTOM.into(),
            platform: "windows".into(),
            store_user_id: None,
            kind: Some("dir".into()),
        }
    }

    fn unresolved_path() -> UnresolvedCustomPath {
        UnresolvedCustomPath {
            raw_path: UNRESOLVED_RAW.into(),
            path_hint: Some("D:\\Old PC\\Mock Game".into()),
            kind: Some("dir".into()),
            state: "needs-confirmation".into(),
            reason: "foreign-platform".into(),
            registered: true,
        }
    }

    fn details(variant: &str) -> FileDetails {
        let mut local_files = vec![
            local(RAW, SAVES, "slot1.sav", 1_204_224, NOW),
            local(RAW, SAVES, "slot2.sav", 1_198_080, EARLIER),
            local(RAW, SAVES, "slot10.sav", 1_105_920, EARLIER),
            local(RAW, SAVES, "profiles/main/settings.ini", 2_048, NOW),
            local(RAW, SAVES, "profiles/main/keybinds.cfg", 1_536, EARLIER),
            local(
                CUSTOM_RAW,
                CUSTOM,
                "photo-mode/capture-0001.png",
                92_160,
                EARLIER,
            ),
        ];
        if variant == "many" {
            for i in 0..400 {
                local_files.push(local(
                    RAW,
                    SAVES,
                    &format!("autosaves/auto{i:03}.sav"),
                    48_000 + i * 17,
                    EARLIER,
                ));
            }
        }
        let remote_files: Vec<V2File> = local_files
            .iter()
            .filter(|f| f.relative_path != "slot10.sav")
            .map(|f| remote(&f.raw_path, &f.relative_path, f.size_bytes, EARLIER))
            .chain([remote(RAW, "slot3.sav", 1_190_000, EARLIER)])
            .chain([remote(UNRESOLVED_RAW, "old/slot.sav", 640_000, EARLIER)])
            .collect();
        let empty = variant == "empty";
        let conflict = variant == "conflict";
        let mut comparisons = Vec::new();
        if conflict {
            for f in &local_files {
                let r = remote_files
                    .iter()
                    .find(|r| r.raw_path == f.raw_path && r.relative_path == f.relative_path);
                let status = match (r, f.relative_path.as_str()) {
                    (None, _) => ComparisonStatus::LocalOnly,
                    (Some(_), "slot1.sav" | "profiles/main/settings.ini") => {
                        ComparisonStatus::Modified
                    }
                    (Some(_), _) => ComparisonStatus::Unchanged,
                };
                comparisons.push(V2Comparison {
                    variant_id: f.variant_id.clone(),
                    raw_path: f.raw_path.clone(),
                    relative_path: f.relative_path.clone(),
                    status,
                    local: Some(f.clone()),
                    remote: r.cloned(),
                });
            }
            comparisons.push(V2Comparison {
                variant_id: "variant-default".into(),
                raw_path: RAW.into(),
                relative_path: "slot3.sav".into(),
                status: ComparisonStatus::RemoteOnly,
                local: None,
                remote: Some(remote(RAW, "slot3.sav", 1_190_000, EARLIER)),
            });
        }
        let local_total: u64 = local_files.iter().map(|f| f.size_bytes).sum();
        let remote_total: u64 = remote_files.iter().map(|f| f.size_bytes).sum();
        FileDetails {
            state: if conflict {
                CloudSaveState::Conflict
            } else if empty {
                CloudSaveState::Untracked
            } else {
                CloudSaveState::LocalAhead
            },
            local: V2LocalSource {
                file_count: if empty { 0 } else { local_files.len() as u64 },
                total_size_bytes: if empty { 0 } else { local_total },
                files: if empty { vec![] } else { local_files },
            },
            active_snapshot: (!empty).then(|| V2SnapshotSource {
                snapshot_id: "mock-snapshot".into(),
                version: 7,
                updated_at: EARLIER.into(),
                file_count: remote_files.len() as u64,
                total_size_bytes: remote_total,
                files: remote_files,
            }),
            custom_paths: if empty { vec![] } else { vec![custom_path()] },
            unresolved_custom_paths: if empty {
                vec![]
            } else {
                vec![unresolved_path()]
            },
            comparisons,
            variants: vec![],
            unresolved_remote_variant_count: 0,
            emulator_destinations: (variant == "destinations").then(mock_destinations),
        }
    }

    /// `destinations`: a pending save folder, an unavailable state folder
    /// and a bound one.
    pub(in super::super) fn mock_destinations()
    -> Vec<hydra_cloud_save::emulator_destination::Destination> {
        let d =
            |raw: &str, kind: &str, hint: Option<&str>, selected: Option<&str>, status: &str| {
                hydra_cloud_save::emulator_destination::Destination {
                    raw_path: raw.into(),
                    kind: kind.into(),
                    path_hint: hint.map(Into::into),
                    selected_path: selected.map(Into::into),
                    file_count: 3,
                    status: status.into(),
                }
            };
        vec![
            d(
                "<emulator>/rpcs3/BLUS30443/00000001",
                "save",
                Some("C:/RPCS3/dev_hdd0/home/00000001/savedata"),
                None,
                "pending",
            ),
            d(
                "<emulator>/rpcs3-state/BLUS30443",
                "state",
                None,
                None,
                "unavailable",
            ),
            d(
                "<emulator>/rpcs3-gamedata/BLUS30443",
                "save",
                Some("C:/RPCS3/dev_hdd0/game"),
                Some("C:/RPCS3/dev_hdd0/game"),
                "bound",
            ),
        ]
    }

    fn approval(variant: &str) -> CustomPathApproval {
        let file_kind = variant == "approval-file";
        CustomPathApproval {
            id: format!("mock-approval-{variant}"),
            game_id: GameId::new("steam", "mock"),
            purpose: if file_kind {
                "pre-launch".into()
            } else {
                "manual-sync".into()
            },
            raw_path: UNRESOLVED_RAW.into(),
            kind: Some(if file_kind { "file" } else { "dir" }.into()),
            suggested_path: Some("C:\\Users\\Hydra\\Documents\\Mock Game\\Old PC".into()),
            selected_path: (!file_kind)
                .then(|| "C:\\Users\\Hydra\\Documents\\Mock Game\\Old PC".into()),
            can_use_suggested_path: !file_kind,
            file_count: 3,
            total_size_bytes: 1_310_720,
            files: ["old/slot.sav", "old/slot.bak", "old/profile.dat"]
                .iter()
                .enumerate()
                .map(|(i, p)| ApprovalFile {
                    name: p.rsplit('/').next().unwrap_or(*p).to_string(),
                    relative_path: p.to_string(),
                    size_bytes: 436_906 + i as u64,
                    last_modified_at: EARLIER.into(),
                })
                .collect(),
            snapshot_id: Some("mock-snapshot".into()),
            snapshot_version: Some(7),
        }
    }

    /// Answers the actions locally, with short delays like the real thing.
    struct MockActions {
        files: String,
        // opened by a blocked launch (the launch-conflict state)
        launch_conflict: bool,
    }

    thread_local! {
        static LATER: RefCell<(u64, std::collections::HashMap<u64, Box<dyn FnOnce()>>)> =
            RefCell::new((0, std::collections::HashMap::new()));
    }

    /// `f` on the UI thread after `ms`.
    fn later(ms: u64, f: impl FnOnce() + 'static) {
        let id = LATER.with(|l| {
            let mut l = l.borrow_mut();
            l.0 += 1;
            let id = l.0;
            l.1.insert(id, Box::new(f));
            id
        });
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
            crate::ui_thread::invoke(move |_| {
                if let Some(f) = LATER.with(|l| l.borrow_mut().1.remove(&id)) {
                    f();
                }
            });
        });
    }

    fn simulate_sync(final_state: CloudSaveState) {
        const TOTAL: u64 = 5;
        update_panel(|p| {
            p.syncing = true;
            p.progress = Some(progress(ProgressStage::Analyzing, 0, 0));
        });
        for step in 0..=TOTAL {
            later(500 + step * 450, move || {
                update_panel(|p| p.progress = Some(progress(ProgressStage::Uploading, step, TOTAL)))
            });
        }
        later(500 + (TOTAL + 1) * 450, move || {
            update_panel(|p| {
                p.syncing = false;
                p.progress = None;
                if let Some(o) = p.overview.as_mut() {
                    o.state = final_state;
                    o.suggested_action = SyncAction::None;
                }
            })
        });
    }

    impl CloudSaveActions for MockActions {
        fn open_manager(&self) {
            eprintln!("cloud save mock: open manager");
            open_panel_modal(self.launch_conflict);
        }
        fn sync(&self) {
            eprintln!("cloud save mock: sync (simulated, nothing leaves the machine)");
            simulate_sync(CloudSaveState::Synced);
        }
        fn confirm_conflict_resolution(&self, resolution: ConflictResolution) {
            eprintln!("cloud save mock: resolve conflict {}", resolution.as_str());
            simulate_sync(CloudSaveState::Synced);
        }
        fn set_automatic_sync(&self, enabled: bool, done: Done<()>) {
            eprintln!("cloud save mock: automatic sync {enabled}");
            later(300, move || {
                update_panel(|p| p.automatic_sync = Some(enabled));
                done(Ok(()));
            });
        }
        fn open_file_browser(&self) {
            eprintln!("cloud save mock: open file browser ({})", self.files);
            open_file_browser();
            let files = self.files.clone();
            match files.as_str() {
                "loading" => update_file_browser(|b| {
                    b.details = None;
                    b.loading = true;
                }),
                "error" => update_file_browser(|b| {
                    b.details = None;
                    b.has_error = true;
                }),
                _ => {
                    update_file_browser(|b| {
                        b.details = None;
                        b.loading = true;
                    });
                    later(400, move || {
                        update_file_browser(|b| {
                            b.details = Some(details(&files));
                            b.loading = false;
                            b.has_error = files == "refresh-error";
                        })
                    });
                }
            }
        }
        fn retry(&self) {
            eprintln!("cloud save mock: retry");
            let files = self.files.clone();
            update_file_browser(|b| b.loading = true);
            later(500, move || {
                update_file_browser(|b| {
                    b.loading = false;
                    b.has_error = false;
                    if b.details.is_none() && files != "loading" {
                        b.details = Some(details(&files));
                    }
                })
            });
        }
        fn add_custom_path(
            &self,
            kind: CustomPathKind,
            done: Box<dyn FnOnce(AddCustomPathResult)>,
        ) {
            eprintln!("cloud save mock: add custom path ({})", kind.as_str());
            later(700, move || done(AddCustomPathResult::Added));
        }
        fn remove_custom_path(&self, raw_path: &str, done: Done<()>) {
            eprintln!("cloud save mock: remove custom path {raw_path}");
            later(600, move || done(Ok(())));
        }
        fn rebind_custom_path(&self, raw_path: &str, done: Done<()>) {
            eprintln!("cloud save mock: rebind custom path {raw_path}");
            later(300, move || {
                let mut a = approval("approval");
                a.purpose = "custom-path-rebind".into();
                set_approval(Some(a));
                done(Ok(()));
            });
        }
        fn delete_cloud_save(&self, done: Done<()>) {
            eprintln!("cloud save mock: delete cloud save");
            later(900, move || done(Ok(())));
        }
        fn open_folder(&self, path: &str, done: Done<bool>) {
            eprintln!("cloud save mock: open folder {path}");
            done(Ok(true));
        }
        fn approval_choose_path(&self, approval_id: &str, kind: CustomPathKind) {
            eprintln!(
                "cloud save mock: choose approval path {approval_id} ({})",
                kind.as_str()
            );
            later(400, || {
                update_approval(|a| {
                    a.selecting = false;
                    if let Some(approval) = a.approval.as_mut() {
                        approval.selected_path = Some("D:\\Saves\\Mock Game".into());
                    }
                })
            });
        }
        fn approval_confirm(&self, approval_id: &str) {
            eprintln!("cloud save mock: confirm approval {approval_id}");
            later(900, || set_approval(None));
        }
        fn approval_dismiss(&self, approval_id: &str) {
            eprintln!("cloud save mock: dismiss approval {approval_id}");
        }
    }

    /// Fill the page and open the requested modal.
    pub fn on_game_opened(_shop: &str, _object_id: &str) {
        let Some(state) = state() else { return };
        let files = files_variant(&state);
        set_actions(Rc::new(MockActions {
            files: files.clone(),
            launch_conflict: state == "launch-conflict",
        }));
        set_panel_state(panel_for(&state));
        if state == "progress" {
            simulate_loop();
        }
        let Some(open) = var("HYDRA_CLOUD_SAVE_MOCK_OPEN") else {
            return;
        };
        later(1500, move || open_mock(&open, &files));
    }

    fn simulate_loop() {
        simulate_sync(CloudSaveState::Synced);
        later(5200, || {
            if state().as_deref() == Some("progress") {
                simulate_loop();
            }
        });
    }

    fn open_mock(open: &str, files: &str) {
        let Some(actions) = super::actions() else {
            return;
        };
        match open {
            "panel" => actions.open_manager(),
            "files" => actions.open_file_browser(),
            "approval" | "approval-file" | "approval-error" => {
                let mut state = ApprovalState {
                    approval: Some(approval(open)),
                    ..Default::default()
                };
                if open == "approval-error" {
                    state.error_key = errors::approval_error_key(
                        Some(errors::approval_error(
                            "cloud_save_custom_path_mapped_location_overlap",
                        )),
                        Some("manual-sync"),
                    )
                    .map(str::to_string);
                }
                if crate::big_picture::is_open()
                    && let Some(approval) = &state.approval
                {
                    super::super::page::open_mock_approval(
                        approval.clone(),
                        state.error_key.is_some(),
                    );
                }
                update_approval(|a| *a = state);
            }
            "confirm-local" | "confirm-remote" => {
                open_panel_modal(false);
                later(450, {
                    let open = open.to_string();
                    move || {
                        open_confirm(Confirm::Conflict(if open == "confirm-local" {
                            ConflictResolution::KeepLocal
                        } else {
                            ConflictResolution::KeepRemote
                        }))
                    }
                });
            }
            "confirm-delete" | "confirm-remove" => {
                actions.open_file_browser();
                let open = open.to_string();
                later(900, move || {
                    if open == "confirm-delete" {
                        open_confirm(Confirm::Delete);
                    } else {
                        open_confirm(Confirm::RemoveCustomPath(CUSTOM_RAW.into()));
                    }
                });
            }
            "options" => open_options(),
            "battery-local" | "battery-legacy" => {
                open_panel_modal(false);
                let legacy = open == "battery-legacy";
                later(450, move || {
                    super::super::emulator::open_mock_picker(legacy)
                });
            }
            "destination" => {
                actions.open_file_browser();
                later(900, || super::super::destinations::open_mock());
            }
            other => {
                eprintln!("HYDRA_CLOUD_SAVE_MOCK_OPEN: unknown modal {other:?} (files: {files})")
            }
        }
    }

    /// Game options on the Hydra Cloud category.
    fn open_options() {
        let Some((shop, object_id)) = super::current_game() else {
            return;
        };
        crate::game::request_modal(
            &shop,
            &object_id,
            crate::game::PageModal::Options("hydra_cloud"),
        );
    }
}
