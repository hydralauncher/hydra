//! What input does to the navigation and to the input mode.
//!
//! Two sources feed it:
//!
//! - the keyboard, from the window's key events ([`key_down`], [`key_up`],
//!   [`modifiers_changed`]): arrows and WASD move (repeating after 400 ms,
//!   then every 81 ms), Enter and Space run the primary action, Escape goes
//!   back;
//! - the gamepad, as [`NavInput`] events sent with [`dispatch`]. The
//!   gamepad crate owns polling, the active gamepad, stick thresholds and
//!   the direction repeat; this side owns the hold sessions (press on
//!   release, hold after 400 ms, Y on press).
//!
//! The mouse switches the input mode ([`pointer_activity`]).

use std::collections::HashSet;
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, KeyDownEvent, KeyUpEvent, ModifiersChangedEvent, Pixels, Point, Window,
};
use hydra_analytics::Input;
use hydra_bp_nav::helpers::{
    GAMEPAD_REPEAT_INITIAL_DELAY, HOLD_THRESHOLD_MS, get_gamepad_repeat_interval,
};
use hydra_bp_nav::input_mode::InputMode;
use hydra_bp_nav::item_actions::{FocusItemHoldButton, FocusItemPressButton};
use hydra_bp_nav::screen_actions::NavigationActionButton;
use hydra_bp_nav::{FocusDirection, NavigationNodeState};

use super::{Handler, audio, with};

/// A gamepad button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PadButton {
    A,
    B,
    X,
    Y,
    LeftBumper,
    RightBumper,
    LeftTrigger,
    RightTrigger,
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    LeftStickPress,
    RightStickPress,
    /// Back (Select / View / Share)
    Back,
    Start,
    Home,
    Trackpad,
}

/// A gamepad stick.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stick {
    Left,
    Right,
}

/// One input from the active gamepad, already filtered by the gamepad crate
/// (accepted events of the active gamepad only, echoes and duplicates
/// dropped).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NavInput {
    /// The D-pad or the left stick asked for a move: once when pressed or
    /// pushed past the threshold, then again on every repeat (400 ms, then
    /// every 81 ms: `GAMEPAD_REPEAT_INITIAL_DELAY`,
    /// `get_gamepad_repeat_interval`).
    Direction(FocusDirection),
    /// A button went down or up. The D-pad sends this too, next to its
    /// `Direction`s.
    Button { button: PadButton, pressed: bool },
    /// A stick was pushed past the threshold in a direction, or a repeat of
    /// it. The left stick sends this next to its `Direction`s; pages listen
    /// to the right stick to scroll.
    StickMove {
        stick: Stick,
        direction: FocusDirection,
    },
    /// A held button repeated (the button listeners run again on the
    /// gamepad crate's repeats: LB / RB step tabs while held). Runs the
    /// page listeners only; the pressed set and the hold sessions are left
    /// alone.
    ButtonRepeat(PadButton),
    /// The active gamepad changed (another controller took over, or the
    /// last one left): held buttons are forgotten.
    ActiveGamepadChanged,
    /// Any press the gamepad crate saw while input was on (any controller,
    /// repeats included): the input mode becomes gamepad.
    AnyButtonPress,
}

hydra_gamepad::nav_input_adapter!(
    NavInput,
    PadButton,
    Stick,
    FocusDirection,
    repeat: ButtonRepeat,
    any_press: AnyButtonPress
);

/// A button with a hold session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum HoldButton {
    A,
    B,
    X,
    Y,
    Start,
    Select,
}

const HOLD_BUTTONS: [HoldButton; 6] = [
    HoldButton::A,
    HoldButton::B,
    HoldButton::X,
    HoldButton::Y,
    HoldButton::Start,
    HoldButton::Select,
];

impl HoldButton {
    fn from_pad(button: PadButton) -> Option<Self> {
        Some(match button {
            PadButton::A => HoldButton::A,
            PadButton::B => HoldButton::B,
            PadButton::X => HoldButton::X,
            PadButton::Y => HoldButton::Y,
            PadButton::Start => HoldButton::Start,
            PadButton::Back => HoldButton::Select,
            _ => return None,
        })
    }

    fn index(self) -> usize {
        HOLD_BUTTONS.iter().position(|b| *b == self).unwrap_or(0)
    }

    fn screen(self) -> NavigationActionButton {
        match self {
            HoldButton::A => NavigationActionButton::A,
            HoldButton::B => NavigationActionButton::B,
            HoldButton::X => NavigationActionButton::X,
            HoldButton::Y => NavigationActionButton::Y,
            HoldButton::Start => NavigationActionButton::Start,
            HoldButton::Select => NavigationActionButton::Select,
        }
    }
}

/// One button's press and hold (the timers are generations: a stale one
/// does nothing).
#[derive(Clone, Copy, Default)]
struct HoldSession {
    is_pressed: bool,
    hold_triggered: bool,
    press_dispatched: bool,
    timer: u64,
}

/// A page's own button or stick listener, declared every frame under a
/// key.
#[derive(Clone)]
pub enum Listen {
    Button(PadButton),
    ButtonReleased(PadButton),
    Stick(Stick, FocusDirection),
}

#[derive(Default)]
pub struct InputState {
    /// The keyboard's held direction and its repeat timer's generation.
    held_direction: Option<FocusDirection>,
    repeat: u64,
    /// The direction being run is the repeat of a held one.
    repeating: bool,
    sessions: [HoldSession; 6],
    /// Buttons that went down while input was inactive.
    ignored: HashSet<HoldButton>,
    pressed: HashSet<PadButton>,
    /// Alt or Meta is down (the system's window switcher).
    system_switcher: bool,
    /// ArrowLeft or A is down, from the raw key events until a blur (the
    /// focus carousel's left exit lock reads it).
    left_key_held: bool,
    /// The focus the hold sessions last saw (they reset when it changes).
    focus_seen: Option<String>,
    /// The last press or move of any controller, key or mouse button.
    last_input: Option<Instant>,
    /// Where the pointer was last seen.
    pointer: Option<Point<Pixels>>,
    /// Presses do nothing until then.
    shield: Option<Instant>,
    /// One step back in the history.
    pub go_back: Option<Handler>,
    /// Blur the focused text field (Escape inside an editable).
    pub blur_editable: Option<Handler>,
    listeners: Vec<(String, Listen, Handler)>,
    next_listeners: Vec<(String, Listen, Handler)>,
}

/// A Big Picture text field has the keyboard.
fn editable_focused(window: &Window) -> bool {
    crate::big_picture::components::input::any_focused(window)
}

/// The window takes input: it is active (or a test window) and the
/// system's window switcher is not up.
pub(super) fn input_active(window: &Window) -> bool {
    (window.is_window_active() || crate::big_picture::dev::input_always_active())
        && !with(|nav| nav.input.system_switcher)
}

/// [`input_active`], for the queue of `prompts`.
pub fn active(window: &Window) -> bool {
    input_active(window)
}

/// The mouse pressed or scrolled ([`pointer_activity`] sees it move).
pub fn pointer_used() {
    touch();
}

fn touch() {
    with(|nav| nav.input.last_input = Some(Instant::now()));
}

/// How long ago the last press was. None while a button or a direction key
/// is down. Before the first press it counts from the first call.
pub fn idle_for() -> Option<Duration> {
    with(|nav| {
        let input = &mut nav.input;
        let last = *input.last_input.get_or_insert_with(Instant::now);
        (input.pressed.is_empty() && input.held_direction.is_none()).then(|| last.elapsed())
    })
}

/// Presses do nothing for `time`: a dialog opened by itself, and the user
/// may have been about to press something else.
pub fn shield(time: Duration) {
    with(|nav| nav.input.shield = Some(Instant::now() + time));
}

pub(super) fn shielded() -> bool {
    with(|nav| nav.input.shield.is_some_and(|until| Instant::now() < until))
}

/// Recovers the gamepad focus: true when the input only brought the focus
/// back and must not do anything else.
fn recover(window: &mut Window) -> bool {
    let recovery = with(|nav| {
        let now = nav.now();
        let pathname = nav.pathname.clone();
        let super::NavState {
            input_mode,
            service,
            ..
        } = nav;
        input_mode.recover_gamepad_focus_or_fallback(&pathname, now, service)
    });
    if recovery.mode_changed || recovery.swallow_input {
        window.refresh();
    }
    recovery.swallow_input
}

/// A direction: the screen's own action, else a focus move.
fn run_direction(direction: FocusDirection, window: &mut Window, cx: &mut App) {
    if recover(window) {
        return;
    }
    if !super::trigger_screen_direction(direction, window, cx) {
        super::move_focus(direction, window);
    }
}

/// The back action: the screen's B, else one step back in the history.
pub fn trigger_back_action(input: Input, window: &mut Window, cx: &mut App) -> bool {
    if super::trigger_screen_press(NavigationActionButton::B, input, window, cx) {
        return true;
    }
    let (can_go_back, go_back) =
        with(|nav| (nav.history.stack().len() > 1, nav.input.go_back.clone()));
    if !can_go_back {
        return false;
    }
    crate::services::analytics::used("bp_back", input);
    audio::play(audio::Cue::Back);
    if let Some(go_back) = go_back {
        (go_back.0)(window, cx);
    }
    true
}

// ---- keyboard --------------------------------------------------------------

fn key_direction(key: &str) -> Option<FocusDirection> {
    match key {
        "up" | "w" => Some(FocusDirection::Up),
        "down" | "s" => Some(FocusDirection::Down),
        "left" | "a" => Some(FocusDirection::Left),
        "right" | "d" => Some(FocusDirection::Right),
        _ => None,
    }
}

fn stop_repeat() {
    with(|nav| {
        nav.input.repeat += 1;
        nav.input.held_direction = None;
    });
}

/// The direction that runs now repeats a held one: for screens where
/// holding must not go on.
pub fn direction_repeats() -> bool {
    with(|nav| nav.input.repeating)
}

pub(super) fn set_direction_repeats(repeats: bool) {
    with(|nav| nav.input.repeating = repeats);
}

fn schedule_repeat(direction: FocusDirection, delay_ms: u64, window: &mut Window, cx: &mut App) {
    let generation = with(|nav| nav.input.repeat);
    let handle = window.window_handle();
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(delay_ms))
            .await;
        let _ = cx.update_window(handle, |_, window, cx| {
            let live = with(|nav| {
                nav.input.repeat == generation && nav.input.held_direction == Some(direction)
            });
            if !live {
                return;
            }
            if !input_active(window) || editable_focused(window) {
                stop_repeat();
                return;
            }
            set_direction_repeats(true);
            run_direction(direction, window, cx);
            set_direction_repeats(false);
            schedule_repeat(direction, get_gamepad_repeat_interval() as u64, window, cx);
        });
    })
    .detach();
}

/// A listener that takes every key before the navigation, such as
/// Settings' hotkey recorder. Return `true` to swallow the key.
pub type KeyInterceptor = std::rc::Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App) -> bool>;

thread_local! {
    static KEY_INTERCEPTOR: std::cell::RefCell<Option<KeyInterceptor>> =
        const { std::cell::RefCell::new(None) };
}

/// Installs (or, with `None`, removes) the [`KeyInterceptor`].
pub fn set_key_interceptor(interceptor: Option<KeyInterceptor>) {
    KEY_INTERCEPTOR.with(|slot| *slot.borrow_mut() = interceptor);
}

/// The interceptor's `keyup` and modifier changes (the hotkey recorder
/// takes PrintScreen on its release and tracks when modifiers were let go).
pub enum KeyUpOrModifiers<'a> {
    Up(&'a KeyUpEvent),
    Modifiers(&'a ModifiersChangedEvent),
}

pub type KeyUpInterceptor = std::rc::Rc<dyn Fn(KeyUpOrModifiers<'_>, &mut Window, &mut App)>;

thread_local! {
    static KEY_UP_INTERCEPTOR: std::cell::RefCell<Option<KeyUpInterceptor>> =
        const { std::cell::RefCell::new(None) };
}

/// Installs (or, with `None`, removes) the [`KeyUpInterceptor`].
pub fn set_key_up_interceptor(interceptor: Option<KeyUpInterceptor>) {
    KEY_UP_INTERCEPTOR.with(|slot| *slot.borrow_mut() = interceptor);
}

fn key_up_interceptor() -> Option<KeyUpInterceptor> {
    KEY_UP_INTERCEPTOR.with(|slot| slot.borrow().clone())
}

/// The window's key down. Returns whether the key was taken.
pub fn key_down(event: &KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
    if let Some(interceptor) = KEY_INTERCEPTOR.with(|slot| slot.borrow().clone())
        && interceptor(event, window, cx)
    {
        return true;
    }
    touch();
    if shielded() {
        return true;
    }
    let keystroke = &event.keystroke;
    if matches!(keystroke.key.to_lowercase().as_str(), "left" | "a") {
        with(|nav| nav.input.left_key_held = true);
    }
    // Alt or Meta: the system's window switcher
    if keystroke.modifiers.alt || keystroke.modifiers.platform {
        suspend_for_system_switcher();
        return false;
    }
    if !input_active(window) {
        return false;
    }
    let key = keystroke.key.to_lowercase();
    // in a text field, Escape blurs it and the other keys are the field's
    let editable = editable_focused(window);
    let blur = with(|nav| nav.input.blur_editable.clone());
    if editable {
        if key == "escape"
            && let Some(blur) = blur
        {
            (blur.0)(window, cx);
            return true;
        }
        return false;
    }
    if keystroke.modifiers.control {
        return false;
    }
    if let Some(direction) = key_direction(&key) {
        let held = with(|nav| nav.input.held_direction);
        if event.is_held || held == Some(direction) {
            return true;
        }
        stop_repeat();
        with(|nav| nav.input.held_direction = Some(direction));
        run_direction(direction, window, cx);
        schedule_repeat(direction, GAMEPAD_REPEAT_INITIAL_DELAY as u64, window, cx);
        return true;
    }
    if (key == "enter" || key == "space") && !event.is_held {
        if !super::trigger_primary(Input::Keyboard, window, cx) {
            super::trigger_screen_press(NavigationActionButton::A, Input::Keyboard, window, cx);
        }
        return true;
    }
    if key == "escape" && !event.is_held {
        trigger_back_action(Input::Keyboard, window, cx);
        return true;
    }
    false
}

/// The window's key up.
pub fn key_up(event: &KeyUpEvent, window: &mut Window, cx: &mut App) {
    if let Some(interceptor) = key_up_interceptor() {
        interceptor(KeyUpOrModifiers::Up(event), window, cx);
    }
    let key = event.keystroke.key.to_lowercase();
    if matches!(key.as_str(), "left" | "a") {
        with(|nav| nav.input.left_key_held = false);
    }
    if let Some(direction) = key_direction(&key)
        && with(|nav| nav.input.held_direction) == Some(direction)
    {
        stop_repeat();
    }
}

fn suspend_for_system_switcher() {
    with(|nav| {
        nav.input.system_switcher = true;
        reset_hold_sessions(&mut nav.input);
    });
    stop_repeat();
    super::gamepad::set_input_enabled(false);
}

/// Input became active again: the hold effect reruns and forgets the
/// ignored buttons that are no longer down.
fn input_resumed() {
    with(|nav| {
        let pressed: HashSet<HoldButton> = nav
            .input
            .pressed
            .iter()
            .filter_map(|b| HoldButton::from_pad(*b))
            .collect();
        nav.input.ignored.retain(|b| pressed.contains(b));
    });
}

/// Alt or Meta going down suspends input until it is released (the
/// system's window switcher); the window coming back releases it too.
pub fn modifiers_changed(event: &ModifiersChangedEvent, window: &mut Window, cx: &mut App) {
    if let Some(interceptor) = key_up_interceptor() {
        interceptor(KeyUpOrModifiers::Modifiers(event), window, cx);
    }
    if event.modifiers.alt || event.modifiers.platform {
        suspend_for_system_switcher();
    } else if with(|nav| std::mem::replace(&mut nav.input.system_switcher, false)) {
        input_resumed();
    }
}

/// The window lost or got the focus.
pub fn window_activation_changed(window: &mut Window) {
    if window.is_window_active() {
        with(|nav| nav.input.system_switcher = false);
        input_resumed();
    } else {
        stop_repeat();
        with(|nav| {
            reset_hold_sessions(&mut nav.input);
            nav.input.left_key_held = false;
        });
        super::gamepad::set_input_enabled(false);
    }
}

/// ArrowLeft or A is held (for the focus carousel).
pub fn keyboard_left_held() -> bool {
    with(|nav| nav.input.left_key_held)
}

// ---- gamepad ---------------------------------------------------------------

fn reset_hold_sessions(input: &mut InputState) {
    for session in &mut input.sessions {
        session.timer += 1;
        session.is_pressed = false;
        session.hold_triggered = false;
    }
}

/// A hold: the focused item's hold action, else the screen's.
fn dispatch_hold(button: HoldButton, window: &mut Window, cx: &mut App) -> bool {
    let item = match button {
        HoldButton::A => Some(FocusItemHoldButton::A),
        HoldButton::B => Some(FocusItemHoldButton::B),
        HoldButton::X => Some(FocusItemHoldButton::X),
        HoldButton::Y => Some(FocusItemHoldButton::Y),
        HoldButton::Start | HoldButton::Select => None,
    };
    if let Some(item) = item
        && super::trigger_item_hold(item, Input::Controller, window, cx)
    {
        return true;
    }
    super::trigger_screen_hold(button.screen(), Input::Controller, window, cx)
}

/// A press: the focused item's action, else the screen's (B goes back).
fn dispatch_press(button: HoldButton, window: &mut Window, cx: &mut App) -> bool {
    let input = Input::Controller;
    match button {
        HoldButton::A => {
            super::trigger_primary(input, window, cx)
                || super::trigger_screen_press(NavigationActionButton::A, input, window, cx)
        }
        HoldButton::B => trigger_back_action(input, window, cx),
        HoldButton::X => {
            super::trigger_item_press(FocusItemPressButton::X, input, window, cx)
                || super::trigger_screen_press(NavigationActionButton::X, input, window, cx)
        }
        HoldButton::Y => {
            super::trigger_item_press(FocusItemPressButton::Y, input, window, cx)
                || super::trigger_screen_press(NavigationActionButton::Y, input, window, cx)
        }
        HoldButton::Start | HoldButton::Select => {
            super::trigger_screen_press(button.screen(), input, window, cx)
        }
    }
}

/// The hold-session effect, for one button edge.
fn hold_button_changed(button: HoldButton, pressed: bool, window: &mut Window, cx: &mut App) {
    if !input_active(window) || shielded() {
        with(|nav| {
            if pressed {
                nav.input.ignored.insert(button);
            }
            reset_hold_sessions(&mut nav.input);
        });
        return;
    }
    // any pressed button first brings the focus back
    let any_pressed = with(|nav| {
        nav.input
            .pressed
            .iter()
            .any(|b| HoldButton::from_pad(*b).is_some())
    });
    if any_pressed && recover(window) {
        return;
    }
    let ignored = with(|nav| {
        if nav.input.ignored.contains(&button) {
            if !pressed {
                nav.input.ignored.remove(&button);
            }
            true
        } else {
            false
        }
    });
    if ignored {
        return;
    }
    let index = button.index();
    let session = with(|nav| nav.input.sessions[index]);
    if pressed && !session.is_pressed {
        let generation = with(|nav| {
            let session = &mut nav.input.sessions[index];
            session.is_pressed = true;
            session.hold_triggered = false;
            session.press_dispatched = false;
            session.timer += 1;
            session.timer
        });
        // Y acts on press: it has no hold action anywhere
        if button == HoldButton::Y {
            dispatch_press(button, window, cx);
            with(|nav| nav.input.sessions[index].press_dispatched = true);
            return;
        }
        let handle = window.window_handle();
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(Duration::from_millis(HOLD_THRESHOLD_MS as u64))
                .await;
            let _ = cx.update_window(handle, |_, window, cx| {
                let live = with(|nav| {
                    let session = nav.input.sessions[index];
                    session.is_pressed && session.timer == generation
                });
                if !live {
                    return;
                }
                if dispatch_hold(button, window, cx) {
                    with(|nav| nav.input.sessions[index].hold_triggered = true);
                }
            });
        })
        .detach();
        return;
    }
    if !pressed && session.is_pressed {
        // the release: a press, unless the hold or the press already ran
        with(|nav| nav.input.sessions[index].timer += 1);
        if !session.hold_triggered && !session.press_dispatched {
            dispatch_press(button, window, cx);
        }
        with(|nav| {
            let session = &mut nav.input.sessions[index];
            session.is_pressed = false;
            session.hold_triggered = false;
            session.press_dispatched = false;
        });
    }
}

/// An input from the gamepad crate. Call on the UI thread with the Big
/// Picture window (`big_picture::input`).
pub fn dispatch(input: NavInput, window: &mut Window, cx: &mut App) {
    // the hold sessions reset when the focus changes
    with(|nav| {
        let focus = nav.service.current_focus_id().map(str::to_string);
        if nav.input.focus_seen != focus {
            nav.input.focus_seen = focus;
            reset_hold_sessions(&mut nav.input);
        }
    });
    if !matches!(input, NavInput::ActiveGamepadChanged) {
        touch();
    }
    match input {
        NavInput::Direction(direction) => {
            if !input_active(window) || shielded() {
                return;
            }
            run_direction(direction, window, cx);
        }
        NavInput::Button { button, pressed } => {
            let changed = with(|nav| {
                if pressed {
                    nav.input.pressed.insert(button)
                } else {
                    nav.input.pressed.remove(&button)
                }
            });
            if !changed {
                return;
            }
            if let Some(hold) = HoldButton::from_pad(button) {
                hold_button_changed(hold, pressed, window, cx);
            }
            if input_active(window) {
                run_listeners(
                    |listen| match (pressed, listen) {
                        (true, Listen::Button(b)) => *b == button,
                        (false, Listen::ButtonReleased(b)) => *b == button,
                        _ => false,
                    },
                    window,
                    cx,
                );
            }
        }
        NavInput::StickMove { stick, direction } => {
            if !input_active(window) {
                return;
            }
            run_listeners(
                |listen| matches!(listen, Listen::Stick(s, d) if *s == stick && *d == direction),
                window,
                cx,
            );
        }
        NavInput::ButtonRepeat(button) => {
            if input_active(window) {
                run_listeners(
                    |listen| matches!(listen, Listen::Button(b) if *b == button),
                    window,
                    cx,
                );
            }
        }
        // the hold sessions reset; the pressed and ignored buttons follow
        // the store, which keeps them
        NavInput::ActiveGamepadChanged => with(|nav| reset_hold_sessions(&mut nav.input)),
        NavInput::AnyButtonPress => {
            // any press switches to gamepad mode
            let mode_changed = with(|nav| {
                let now = nav.now();
                let super::NavState {
                    input_mode,
                    service,
                    ..
                } = nav;
                input_mode.set_gamepad_mode(now, service)
            });
            if mode_changed {
                window.refresh();
            }
        }
    }
}

/// `button` is down on the active gamepad.
pub fn is_button_pressed(button: PadButton) -> bool {
    with(|nav| nav.input.pressed.contains(&button))
}

/// A controller was used recently.
fn gamepad_recently_active() -> bool {
    super::gamepad::recently_active()
}

/// A page's button or stick listener: declared on every render of the
/// owner, under a key of its own.
pub fn listen(key: impl Into<String>, what: Listen, handler: Handler) {
    with(|nav| nav.input.next_listeners.push((key.into(), what, handler)));
}

/// The listeners declared this frame replace the previous frame's.
pub(super) fn commit_listeners() {
    with(|nav| {
        nav.input.listeners = std::mem::take(&mut nav.input.next_listeners);
    });
}

fn run_listeners(matches: impl Fn(&Listen) -> bool, window: &mut Window, cx: &mut App) {
    let handlers: Vec<Handler> = with(|nav| {
        nav.input
            .listeners
            .iter()
            .filter(|(_, listen, _)| matches(listen))
            .map(|(_, _, handler)| handler.clone())
            .collect()
    });
    for handler in handlers {
        (handler.0)(window, cx);
    }
    window.refresh();
}

// ---- mouse -----------------------------------------------------------------

/// The focus item under the pointer (the innermost one, in the active
/// layer).
fn focus_item_at(position: Point<Pixels>) -> Option<String> {
    with(|nav| {
        let layer = nav.service.active_layer_id().map(str::to_string);
        let mut best: Option<(f32, String)> = None;
        for node in nav.service.nodes() {
            if node.navigation_state == NavigationNodeState::Hidden {
                continue;
            }
            if layer.as_deref().is_some_and(|l| l != node.layer_id) {
                continue;
            }
            let Some(bounds) = nav.node_rect(&node.id) else {
                continue;
            };
            if !bounds.contains(&position) {
                continue;
            }
            let area = f32::from(bounds.size.width) * f32::from(bounds.size.height);
            if best.as_ref().is_none_or(|(a, _)| area < *a) {
                best = Some((area, node.id.clone()));
            }
        }
        best.map(|(_, id)| id)
    })
}

/// The root's own press (its `track_focus`), for a layer over it that
/// ends its presses before they reach the root: a press on nothing
/// focusable takes the focus from a text field, so its blur commits.
pub fn press_blur(window: &mut Window, cx: &mut App) {
    if window.default_prevented() {
        return;
    }
    if let Some(blur) = with(|nav| nav.input.blur_editable.clone()) {
        (blur.0)(window, cx);
    }
}

/// The pointer moved, pressed, scrolled or opened a menu: it can switch to
/// mouse mode, and in mouse mode the focus follows the pointer.
pub fn pointer_activity(position: Point<Pixels>, window: &mut Window) {
    // a redraw can report the pointer where it already was
    if with(|nav| nav.input.pointer.replace(position)) != Some(position) {
        touch();
    }
    let target = focus_item_at(position);
    let recent = gamepad_recently_active();
    let entered = with(|nav| {
        let now = nav.now();
        let entered = nav
            .input_mode
            .on_pointer_activity(target.as_deref(), recent, now);
        if entered {
            // clean up the gamepad mode's focus
            let super::NavState {
                input_mode,
                service,
                ..
            } = nav;
            input_mode.on_mode_changed(InputMode::Gamepad, service);
        } else {
            let super::NavState {
                input_mode,
                service,
                ..
            } = nav;
            input_mode.on_mouse_over(target.as_deref(), service, now);
        }
        entered
    });
    if entered {
        stop_repeat();
        window.refresh();
    }
}
