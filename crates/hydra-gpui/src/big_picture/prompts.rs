//! What Hydra tells or asks on its own while Big Picture is open: the main
//! window, hidden then, would show it to nobody.
//!
//! One queue. Messages (toasts) go first and never take the focus; then
//! questions (dialogs), oldest first. Everything waits while a dialog, a
//! menu, a viewer or the keyboard is open, while a game runs and while
//! another window has the input. A question also waits for a pause in the
//! presses, and ignores the buttons for a moment once it opens.
//!
//! What still waits when Big Picture closes goes to the main window.
//!
//! `HYDRA_BP_DEV_OPEN=prompt-<name>` (test mode only) queues samples, see
//! [`dev_samples`].

use std::cell::RefCell;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use gpui::{App, Context, SharedString, Window};
use hydra_bp_data::toast::{ToastAction, ToastOptions, ToastType};
use hydra_core::library::LibraryGame;

use super::app::BigPicture;
use super::components::exact;
use super::components::modal::ModalMotion;
use super::components::tv_dialog::{Rows, TvButton, TvDialog, game_row, paragraph, summary};
use super::modals::file_explorer::FileExplorerModal;
use super::nav::{self, Handler};
use super::router::Route;
use crate::app::{tr, tr_count, tr_with};

/// How long nothing was pressed before a question opens by itself.
const IDLE: Duration = Duration::from_millis(1500);
/// How long such a question ignores the buttons once it opened.
const SHIELD: Duration = Duration::from_millis(300);
/// How often a waiting queue looks again.
const RECHECK: Duration = Duration::from_millis(200);
/// The same while a game or another window holds it.
const RECHECK_BUSY: Duration = Duration::from_secs(1);
/// How long the Downloads page may take to show the game to focus.
const FOCUS_TIMEOUT: Duration = Duration::from_secs(2);
const WITH_ACTION_MS: u64 = 8000;
const PLAIN_MS: u64 = 5000;

const CLOSE: &str = "prompt-close";
const ACCEPT: &str = "prompt-accept";

/// What a message is about. A newer one about the same thing (and the same
/// game) replaces the one that waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    ExtractionFailed,
    DiskFull,
    Installed,
    DownloadComplete,
    ExtractionComplete,
    Ps4Package,
    Transfer,
    SignedIn,
}

/// What the Menu button does while the message shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Downloads,
    Launch,
}

impl Subject {
    fn action(self) -> Option<Action> {
        match self {
            Subject::ExtractionFailed | Subject::DiskFull => Some(Action::Downloads),
            Subject::Installed => Some(Action::Launch),
            _ => None,
        }
    }

    /// The main window shows it too (the others are system notifications
    /// there).
    fn on_desktop(self) -> bool {
        !matches!(
            self,
            Subject::DownloadComplete | Subject::ExtractionComplete
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub subject: Subject,
    pub kind: ToastType,
    pub title: SharedString,
    pub text: Option<SharedString>,
    /// `shop:objectId`.
    pub game: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
enum Question {
    /// Delete the archives of a finished extraction?
    Archives { game: String, paths: Vec<String> },
    /// The installer closed and left no executable Hydra knows.
    NoExecutable { game: String },
    /// Play on a PS4 package that has to be extracted first.
    ExtractPs4 { object_id: String },
    /// Hydra stays open: Epic's operations couldn't be stopped.
    QuitRefused,
}

/// What keeps the queue waiting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    /// The user does something a message must not cover.
    Busy,
    /// A message shows.
    Message,
    /// Something was pressed a moment ago: only messages go.
    Pressing,
    Nothing,
}

#[derive(Clone, Debug, PartialEq)]
enum Next {
    Message(Message),
    Question(Question),
}

#[derive(Default)]
struct Queue {
    messages: VecDeque<Message>,
    questions: VecDeque<Question>,
}

impl Queue {
    fn is_empty(&self) -> bool {
        self.messages.is_empty() && self.questions.is_empty()
    }

    fn tell(&mut self, message: Message) {
        // the question about the archives says the extraction is over
        if message.subject == Subject::ExtractionComplete
            && message
                .game
                .as_ref()
                .is_some_and(|game| self.asks_archives(game))
        {
            return;
        }
        if message.subject == Subject::Installed
            && let Some(game) = &message.game
        {
            self.found(&game.clone());
        }
        self.messages
            .retain(|m| m.subject != message.subject || m.game != message.game);
        self.messages.push_back(message);
    }

    fn ask(&mut self, question: Question) {
        if let Question::Archives { game, .. } = &question {
            self.messages.retain(|m| {
                m.subject != Subject::ExtractionComplete || m.game.as_ref() != Some(game)
            });
        }
        if !self.questions.contains(&question) {
            self.questions.push_back(question);
        }
    }

    /// Asks before the questions that already wait.
    fn ask_next(&mut self, question: Question) {
        self.questions.retain(|q| *q != question);
        self.questions.push_front(question);
    }

    fn asks_archives(&self, id: &str) -> bool {
        self.questions
            .iter()
            .any(|q| matches!(q, Question::Archives { game, .. } if game == id))
    }

    /// The game's executable is known now.
    fn found(&mut self, id: &str) {
        self.questions
            .retain(|q| !matches!(q, Question::NoExecutable { game } if game == id));
    }

    fn next(&mut self, hold: Hold) -> Option<Next> {
        if matches!(hold, Hold::Busy | Hold::Message) {
            return None;
        }
        if let Some(message) = self.messages.pop_front() {
            return Some(Next::Message(message));
        }
        if hold == Hold::Pressing {
            return None;
        }
        self.questions.pop_front().map(Next::Question)
    }
}

struct Open {
    question: Question,
    /// The archives' number and size, or the game's picture and name.
    files: Option<(usize, u64)>,
    game: Option<LibraryGame>,
}

#[derive(Default)]
struct State {
    queue: Queue,
    /// The message on screen and its toast's version.
    showing: Option<(u64, Message)>,
    open: Option<Open>,
    motion: ModalMotion,
    /// Hydra found the executable while the user looked for it: the question
    /// closes with the file list.
    resolved: bool,
    /// The focus to give once the question or the page is there.
    focus_launch: Option<String>,
    focus_download: Option<(String, Instant)>,
    /// The sidebar button whose menu made room for the question.
    focus_sidebar: Option<&'static str>,
    timer: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn redraw(cx: &mut App) {
    // the caller may be updating the root
    cx.defer(|cx| {
        if let Some(root) = super::root() {
            root.update(cx, |_, cx| cx.notify());
        }
    });
}

/// Tells the user something: in Big Picture while it is open, else as the
/// main window's toast.
pub fn tell(message: Message, cx: &mut App) {
    if super::is_open() {
        with(|s| {
            // the question on screen already says so
            let asked = message.subject == Subject::ExtractionComplete
                && s.motion.visible()
                && matches!(
                    &s.open,
                    Some(Open { question: Question::Archives { game, .. }, .. })
                        if message.game.as_ref() == Some(game)
                );
            if !asked {
                s.queue.tell(message);
            }
        });
        redraw(cx);
    } else {
        tell_desktop(message, cx);
    }
}

fn tell_desktop(message: Message, cx: &mut App) {
    use crate::components::toast::{DEFAULT_MS, Kind, show};
    if !message.subject.on_desktop() {
        return;
    }
    let kind = match message.kind {
        ToastType::Success => Kind::Success,
        ToastType::Error => Kind::Error,
        ToastType::Warning => Kind::Warning,
    };
    show(kind, message.title, message.text, DEFAULT_MS, cx);
}

/// The system notification may hide behind a full screen Big Picture.
pub fn tell_download_complete(game: &str, cx: &mut App) {
    tell_done(
        Subject::DownloadComplete,
        game,
        "notifications.download_complete",
        "notifications.game_ready_to_install",
        cx,
    );
}

pub fn tell_extraction_complete(game: &str, cx: &mut App) {
    tell_done(
        Subject::ExtractionComplete,
        game,
        "notifications.extraction_complete",
        "notifications.game_extracted",
        cx,
    );
}

fn tell_done(subject: Subject, id: &str, title: &str, text: &str, cx: &mut App) {
    if !super::is_open() {
        return;
    }
    let name = record(id).map(|game| game.title().to_string());
    tell(
        Message {
            subject,
            kind: ToastType::Success,
            title: tr(title),
            text: name.map(|name| tr_with(text, &[("title", name.into())])),
            game: Some(id.to_string()),
        },
        cx,
    );
}

/// Asks whether to delete the archives an extraction left. False while Big
/// Picture is closed.
pub fn ask_archives(game: &str, paths: &[String], cx: &mut App) -> bool {
    ask(
        Question::Archives {
            game: game.to_string(),
            paths: paths.to_vec(),
        },
        cx,
    )
}

/// The installer closed without an executable Hydra knows.
pub fn ask_executable(game: &str, cx: &mut App) {
    if !ask(
        Question::NoExecutable {
            game: game.to_string(),
        },
        cx,
    ) {
        no_executable_desktop(cx);
    }
}

fn no_executable_desktop(cx: &mut App) {
    crate::components::toast::show(
        crate::components::toast::Kind::Warning,
        tr("downloads.installed_game_not_found_title"),
        Some(tr("downloads.installed_game_not_found_description")),
        crate::components::toast::DEFAULT_MS,
        cx,
    );
}

/// Play was pressed on a PS4 package: the question opens at once, or after
/// the one on screen.
pub fn ask_ps4_extraction(object_id: &str, cx: &mut App) {
    let question = Question::ExtractPs4 {
        object_id: object_id.to_string(),
    };
    with(|s| s.show(question));
    redraw(cx);
}

/// The quit asked for in a menu failed: the message opens at once, and the
/// focus goes to the menu's `button` after it.
pub(super) fn show_quit_refused(button: &'static str, cx: &mut App) {
    if super::is_open() {
        with(|s| {
            s.show(Question::QuitRefused);
            s.focus_sidebar = Some(button);
        });
        redraw(cx);
    }
}

/// The quit failed. False while Big Picture is closed.
pub fn tell_quit_refused(cx: &mut App) -> bool {
    let on_screen = with(|s| {
        s.motion.visible()
            && matches!(&s.open, Some(open) if open.question == Question::QuitRefused)
    });
    if on_screen {
        return true;
    }
    ask(Question::QuitRefused, cx)
}

fn ask(question: Question, cx: &mut App) -> bool {
    if !super::is_open() {
        return false;
    }
    with(|s| s.queue.ask(question));
    redraw(cx);
    true
}

/// Hydra found the game's executable by itself.
pub fn executable_found(id: &str) {
    with(|s| {
        s.queue.found(id);
        s.resolved |= matches!(
            &s.open,
            Some(Open { question: Question::NoExecutable { game }, .. }) if game == id
        );
    });
}

/// Big Picture closed: the main window takes what still waits.
pub fn closed(cx: &mut App) {
    let state = with(std::mem::take);
    let shown = state.showing.map(|(_, message)| message);
    for message in shown.into_iter().chain(state.queue.messages) {
        tell_desktop(message, cx);
    }
    let open = state
        .open
        .filter(|_| state.motion.visible())
        .map(|open| open.question);
    for question in open.into_iter().chain(state.queue.questions) {
        match question {
            Question::Archives { game, paths } => {
                crate::services::downloads::archive_deletion_prompt(&game, paths, cx)
            }
            Question::NoExecutable { .. } => no_executable_desktop(cx),
            Question::ExtractPs4 { .. } => {}
            Question::QuitRefused => crate::services::quit::show_refused(),
        }
    }
}

pub(super) fn record(id: &str) -> Option<LibraryGame> {
    super::library::games()
        .iter()
        .find(|game| game.id() == id)
        .cloned()
}

pub(super) fn picture(game: &LibraryGame) -> Option<String> {
    ["coverImageUrl", "libraryImageUrl", "iconUrl"]
        .into_iter()
        .find_map(|key| game.str(key))
        .map(str::to_string)
}

/// The message still says something true.
fn holds(message: &Message) -> bool {
    let Some(id) = &message.game else {
        return true;
    };
    let status = || {
        hydra_downloads::layout::get(&crate::app::db(), id)
            .map(|download| hydra_downloads::layout::status(&download).to_string())
    };
    match message.subject {
        // resumed or removed since
        Subject::DiskFull => status().is_some_and(|status| status != "active"),
        Subject::ExtractionFailed => hydra_downloads::layout::get(&crate::app::db(), id)
            .is_some_and(|download| {
                download.get("extracting").and_then(|v| v.as_bool()) != Some(true)
            }),
        _ => true,
    }
}

impl State {
    /// Opens the question; after the one on screen, when there is one.
    fn show(&mut self, question: Question) {
        if self.motion.visible()
            && let Some(open) = &self.open
        {
            if open.question != question {
                self.queue.ask_next(question);
            }
            return;
        }
        let files = match &question {
            Question::Archives { paths, .. } => {
                let sizes: Vec<u64> = paths
                    .iter()
                    .filter_map(|path| std::fs::metadata(path).ok())
                    .map(|file| file.len())
                    .collect();
                // deleted since
                if sizes.is_empty() {
                    return;
                }
                Some((sizes.len(), sizes.iter().sum()))
            }
            _ => None,
        };
        let game = match &question {
            Question::Archives { .. } | Question::QuitRefused => None,
            Question::NoExecutable { game } => record(game),
            Question::ExtractPs4 { object_id } => record(&format!("launchbox:{object_id}")),
        };
        // chosen since
        if matches!(question, Question::NoExecutable { .. })
            && game.as_ref().is_some_and(|game| {
                game.str("executablePath")
                    .is_some_and(|path| !path.is_empty())
            })
        {
            return;
        }
        self.resolved = false;
        self.open = Some(Open {
            question,
            files,
            game,
        });
        self.motion.set_visible(true, Instant::now());
    }
}

fn close(cx: &mut App) {
    with(|s| s.motion.set_visible(false, Instant::now()));
    redraw(cx);
}

fn explorer(root: &mut BigPicture) -> &mut FileExplorerModal {
    &mut root.prompt_explorer
}

pub(super) fn new_explorer() -> FileExplorerModal {
    FileExplorerModal::new(explorer, "prompt-executable-picker")
}

fn split(id: &str) -> Option<(&str, &str)> {
    id.split_once(':')
}

impl BigPicture {
    /// A game runs, another window has the input, or something is open over
    /// the page.
    fn prompts_hold(&self, window: &mut Window) -> bool {
        !nav::input::active(window)
            || nav::active_layer_id().as_deref() != Some(nav::layout::BIG_PICTURE_APP_LAYER_ID)
            || self.keyboard.is_open()
            || super::components::input::any_focused(window)
            || !super::pages::running_games().running_game_ids().is_empty()
    }

    /// Shows what is next, when nothing holds it. Once per frame, before the
    /// page's modals are taken.
    pub(super) fn render_prompts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let busy = self.prompts_hold(window);
        self.prompts_message(busy);
        self.prompts_focus(busy, window);
        let idle = nav::input::idle_for();
        let hold = if busy || with(|s| s.motion.mounted(Instant::now())) {
            Hold::Busy
        } else if self.toast.on_screen() {
            Hold::Message
        } else if idle.is_some_and(|idle| idle >= IDLE) {
            Hold::Nothing
        } else {
            Hold::Pressing
        };
        match with(|s| s.queue.next(hold)) {
            Some(Next::Message(message)) => {
                if holds(&message) {
                    self.show_message(message, cx);
                }
            }
            Some(Next::Question(question)) => {
                nav::input::shield(SHIELD);
                with(|s| s.show(question));
            }
            None => {}
        }
        if with(|s| {
            let waits = !s.queue.is_empty() && !s.timer;
            s.timer |= waits;
            waits
        }) {
            // a game or another window can hold the queue for hours, and
            // nothing else redraws the page then
            let wait = if busy { RECHECK_BUSY } else { RECHECK };
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                with(|s| s.timer = false);
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
        render_question(window);
        self.prompt_explorer.render(window);
        let choosing = self.prompt_explorer.is_open();
        with(|s| {
            if s.resolved && !choosing {
                s.resolved = false;
                s.motion.set_visible(false, Instant::now());
            }
        });
    }

    /// The message on screen: finished, or put back because something came
    /// over it.
    fn prompts_message(&mut self, busy: bool) {
        let Some((version, message)) = with(|s| s.showing.take()) else {
            return;
        };
        let store = &mut self.toast.store;
        let current = store.version == version;
        if current && !store.visible {
            return;
        }
        if current && !busy {
            with(|s| s.showing = Some((version, message)));
            return;
        }
        store.close(Some(version));
        // the game it announced already runs
        let running = super::pages::running_games();
        let launched = message.subject == Subject::Installed
            && message
                .game
                .as_ref()
                .is_some_and(|id| running.is_running(Some(id)));
        if !launched {
            with(|s| s.queue.messages.push_front(message));
        }
    }

    /// The focus a finished question or an opened page is owed.
    fn prompts_focus(&mut self, busy: bool, window: &mut Window) {
        // also while a game runs
        if nav::active_layer_id().as_deref() == Some(nav::layout::BIG_PICTURE_APP_LAYER_ID)
            && let Some(button) = with(|s| s.focus_sidebar.take_if(|_| !s.motion.visible()))
        {
            nav::request_focus_when_available(button, window);
        }
        if busy || self.route_focus_pending() {
            return;
        }
        let route = self.route();
        if let Some(id) = with(|s| s.focus_launch.take())
            && matches!(&route, Route::Game { shop, object_id } if id == format!("{shop}:{object_id}"))
        {
            nav::request_focus_when_available(super::pages::GAME_PRIMARY_ACTION_ID, window);
        }
        // the page and its list may take a moment
        if let Some((id, asked)) = with(|s| s.focus_download.take())
            && asked.elapsed() < FOCUS_TIMEOUT
            && !(route == Route::Downloads && self.pages.focus_download(&id, window))
        {
            with(|s| s.focus_download = Some((id, asked)));
            window.request_animation_frame();
        }
    }

    fn show_message(&mut self, message: Message, cx: &mut Context<Self>) {
        let game = message.game.as_deref().and_then(record);
        let action = message.subject.action().filter(|action| {
            // the game's own page has this button
            let on_page = matches!(
                self.route(),
                Route::Game { shop, object_id }
                    if message.game == Some(format!("{shop}:{object_id}"))
            );
            !(*action == Action::Launch && on_page)
        });
        let options = ToastOptions {
            message: message.text.as_ref().map(ToString::to_string),
            image_url: game.as_ref().and_then(picture),
            duration: Some(if action.is_some() {
                WITH_ACTION_MS
            } else {
                PLAIN_MS
            }),
            action: action
                .zip(message.game.clone())
                .map(|(action, id)| ToastAction {
                    label: match action {
                        Action::Downloads => "Open Downloads".into(),
                        Action::Launch => "Launch Game".into(),
                    },
                    on_click: Handler::new(move |_, cx| run(action, &id, cx)),
                }),
            ..Default::default()
        };
        self.toast_show(message.kind, message.title.to_string(), options, cx);
        let version = self.toast.store.version;
        with(|s| s.showing = Some((version, message)));
    }
}

fn run(action: Action, id: &str, cx: &mut App) {
    // read: another toast must not bring it back
    with(|s| s.showing = None);
    match action {
        Action::Downloads => {
            with(|s| s.focus_download = Some((id.to_string(), Instant::now())));
            super::open_page("/downloads", cx);
        }
        Action::Launch => {
            if let Some((shop, object_id)) = split(id) {
                super::modals::blocked_launch::play(shop, object_id, cx);
            }
        }
    }
}

fn render_question(window: &mut Window) {
    let now = Instant::now();
    if !with(|s| s.motion.mounted(now)) {
        return;
    }
    let Some(open) = with(|s| s.open.take()) else {
        return;
    };
    let motion = with(|s| std::mem::take(&mut s.motion));
    let on_close = Handler::new(|_, cx| close(cx));
    let (title, back, accept) = match &open.question {
        Question::Archives { paths, .. } => {
            let paths = paths.clone();
            (
                tr_with(
                    "downloads.delete_archive_title",
                    &[(
                        "fileName",
                        crate::services::downloads::short_file_name(&paths).into(),
                    )],
                ),
                tr("downloads.no"),
                Some(
                    TvButton::new(ACCEPT, tr("downloads.yes")).on_click(Handler::new(
                        move |_, cx| {
                            close(cx);
                            crate::services::downloads::delete_archives(paths.clone());
                        },
                    )),
                ),
            )
        }
        Question::NoExecutable { game } => {
            let id = game.clone();
            (
                tr("downloads.installed_game_not_found_title"),
                exact("Close"),
                Some(
                    TvButton::new(ACCEPT, tr("downloads.select_executable"))
                        .icon("file")
                        .on_click(Handler::new(move |_, cx| choose_executable(&id, cx))),
                ),
            )
        }
        Question::ExtractPs4 { object_id } => {
            let object_id = object_id.clone();
            (
                tr("game_details.ps4_pkg_extract_title"),
                exact("Cancel"),
                Some(
                    TvButton::new(ACCEPT, tr("game_details.ps4_pkg_extract_confirm"))
                        .icon("archive")
                        .on_click(Handler::new(move |_, cx| {
                            close(cx);
                            crate::services::ps4_pkg::extract_game(&object_id);
                        })),
                ),
            )
        }
        Question::QuitRefused => (tr("settings.epic_games"), exact("Close"), None),
    };
    TvDialog {
        layer_id: "app-prompt",
        title,
        // only deleting is not to be undone
        initial_focus: match open.question {
            Question::Archives { .. } | Question::QuitRefused => CLOSE,
            _ => ACCEPT,
        }
        .into(),
        back_label: match open.question {
            Question::Archives { .. } => "No",
            Question::NoExecutable { .. } | Question::QuitRefused => "Close",
            Question::ExtractPs4 { .. } => "Cancel",
        },
        on_close: on_close.clone(),
        busy: false,
        narrow: true,
        rows: Rows::new([match accept {
            Some(_) => vec![CLOSE, ACCEPT],
            None => vec![CLOSE],
        }]),
        footer: std::iter::once(TvButton::new(CLOSE, back).on_click(on_close))
            .chain(accept)
            .collect(),
    }
    .render(&motion, window, |sizes, _, window| {
        let row = |detail: SharedString, window: &mut Window| {
            open.game.as_ref().map(|game| {
                game_row(
                    picture(game),
                    game.title().to_string().into(),
                    detail,
                    sizes,
                    window,
                )
            })
        };
        let mut content = Vec::new();
        match &open.question {
            Question::Archives { .. } => {
                content.push(paragraph(tr("downloads.delete_archive_description"), sizes));
                if let Some((count, bytes)) = open.files {
                    content.push(summary(
                        "archive",
                        tr_count(
                            "big_picture.archive_files",
                            count as f64,
                            &[
                                ("formattedCount", count.to_string().into()),
                                ("size", crate::data::format_bytes(bytes as f64).into()),
                            ],
                        ),
                        sizes,
                    ));
                }
            }
            Question::NoExecutable { .. } => {
                content.extend(row(exact("The installer has closed"), window));
                content.push(paragraph(
                    tr("downloads.installed_game_not_found_description"),
                    sizes,
                ));
            }
            Question::ExtractPs4 { .. } => {
                content.extend(row("PlayStation 4".into(), window));
                content.push(paragraph(
                    tr("game_details.ps4_pkg_extract_description"),
                    sizes,
                ));
            }
            Question::QuitRefused => {
                content.push(paragraph(tr("settings.epic_shutdown_failed"), sizes));
            }
        }
        content
    });
    with(|s| {
        s.motion = motion;
        s.open = Some(open);
    });
}

fn choose_executable(id: &str, cx: &mut App) {
    let Some((shop, object_id)) = split(id) else {
        return;
    };
    let saved = id.to_string();
    super::modals::executable_picker::open(
        explorer,
        shop,
        object_id,
        Some(std::rc::Rc::new(move |cx: &mut App| {
            with(|s| s.focus_launch = Some(saved.clone()));
            close(cx);
        })),
        cx,
    );
}

/// `HYDRA_BP_DEV_OPEN=prompt-<archives|executable|ps4|extraction|disk|installed|complete|quit|many>`
/// about the first game with a download (else the first one), once. The archives are made-up files
/// of the test's data folder.
pub(super) fn dev_samples(cx: &mut App) {
    let open = super::pages::game_dev_open;
    let games = super::library::games();
    let db = crate::app::db();
    let downloaded = |game: &&LibraryGame| hydra_downloads::layout::get(&db, game.id()).is_some();
    let Some(game) = games.iter().find(downloaded).or(games.first()).cloned() else {
        return;
    };
    let id = game.id().to_string();
    let message = |subject, kind, title: &str, text: SharedString| Message {
        subject,
        kind,
        title: tr(title),
        text: Some(text),
        game: Some(id.clone()),
    };
    let archives = open("prompt-archives");
    let many = open("prompt-many");
    if archives || many {
        let folder = crate::app::core().native_dir.join("prompt-sample");
        let paths: Vec<String> = (1..=4)
            .map(|part| folder.join(format!("Sample.part{part}.rar")))
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        let made = std::fs::create_dir_all(&folder).is_ok()
            && paths
                .iter()
                .all(|path| std::fs::write(path, [0; 4096]).is_ok());
        if made {
            ask_archives(&id, &paths, cx);
        }
    }
    if open("prompt-executable") {
        ask_executable(&id, cx);
    }
    if open("prompt-ps4") {
        with(|s| {
            s.show(Question::ExtractPs4 {
                object_id: "sample".into(),
            });
            if let Some(open) = &mut s.open {
                open.game = Some(game.clone());
            }
        });
    }
    if open("prompt-installed") || many {
        tell(
            message(
                Subject::Installed,
                ToastType::Success,
                "downloads.game_installed_title",
                tr("downloads.game_installed_description"),
            ),
            cx,
        );
    }
    if open("prompt-extraction") || many {
        tell(
            message(
                Subject::ExtractionFailed,
                ToastType::Error,
                "downloads.extraction_failed_title",
                tr("downloads.extraction_failed_description"),
            ),
            cx,
        );
    }
    if open("prompt-disk") {
        tell(
            message(
                Subject::DiskFull,
                ToastType::Error,
                "downloads.download_halted_title",
                tr_with(
                    "downloads.download_halted_description",
                    &[("title", game.title().to_string().into())],
                ),
            ),
            cx,
        );
    }
    if open("prompt-quit") {
        tell_quit_refused(cx);
    }
    if open("prompt-complete") {
        tell_download_complete(&id, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(subject: Subject, game: &str) -> Message {
        Message {
            subject,
            kind: ToastType::Success,
            title: "t".into(),
            text: None,
            game: Some(game.into()),
        }
    }

    fn archives(game: &str) -> Question {
        Question::Archives {
            game: game.into(),
            paths: vec!["a.rar".into()],
        }
    }

    fn executable(game: &str) -> Question {
        Question::NoExecutable { game: game.into() }
    }

    #[test]
    fn nothing_covers_what_the_user_does() {
        let mut queue = Queue::default();
        queue.tell(message(Subject::DiskFull, "a"));
        queue.ask(archives("a"));
        assert_eq!(queue.next(Hold::Busy), None);
        assert_eq!(queue.next(Hold::Message), None);
        assert!(!queue.is_empty());
    }

    #[test]
    fn a_question_on_screen_is_answered_before_the_next() {
        let extract = Question::ExtractPs4 {
            object_id: "b".into(),
        };
        let mut state = State {
            open: Some(Open {
                question: executable("a"),
                files: None,
                game: None,
            }),
            ..State::default()
        };
        state.motion.set_visible(true, Instant::now());
        state.queue.ask(archives("c"));
        state.show(extract.clone());
        assert_eq!(state.open.unwrap().question, executable("a"));
        assert_eq!(state.queue.questions, [extract, archives("c")]);
    }

    #[test]
    fn messages_go_first_then_questions_after_a_pause() {
        let mut queue = Queue::default();
        queue.ask(archives("a"));
        queue.ask(executable("b"));
        queue.tell(message(Subject::DiskFull, "a"));
        assert!(matches!(queue.next(Hold::Pressing), Some(Next::Message(_))));
        assert_eq!(queue.next(Hold::Pressing), None);
        assert_eq!(
            queue.next(Hold::Nothing),
            Some(Next::Question(archives("a")))
        );
        assert_eq!(
            queue.next(Hold::Nothing),
            Some(Next::Question(executable("b")))
        );
    }

    #[test]
    fn a_newer_message_about_the_same_thing_replaces_the_old_one() {
        let mut queue = Queue::default();
        queue.tell(message(Subject::DiskFull, "a"));
        queue.tell(message(Subject::DiskFull, "b"));
        queue.tell(message(Subject::DiskFull, "a"));
        let games: Vec<_> = queue.messages.iter().map(|m| m.game.clone()).collect();
        assert_eq!(games, [Some("b".into()), Some("a".into())]);
    }

    #[test]
    fn the_archives_question_stands_for_extraction_complete() {
        let mut queue = Queue::default();
        queue.ask(archives("a"));
        queue.tell(message(Subject::ExtractionComplete, "a"));
        queue.tell(message(Subject::ExtractionComplete, "b"));
        assert_eq!(queue.messages.len(), 1);
        queue.ask(archives("b"));
        assert!(queue.messages.is_empty());
    }

    #[test]
    fn a_found_game_needs_no_executable_question() {
        let mut queue = Queue::default();
        queue.ask(executable("a"));
        queue.ask(executable("b"));
        queue.tell(message(Subject::Installed, "a"));
        assert_eq!(queue.questions, [executable("b")]);
    }
}
