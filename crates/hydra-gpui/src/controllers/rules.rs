//! What a controller does while Big Picture is closed, as pure rules on a
//! caller's clock: which Guide presses count, when one may open Big Picture,
//! and when a controller that connects gets an offer.

use std::collections::{BTreeMap, HashSet};

use hydra_core::big_picture::{BigPicturePreferences, OnControllerConnect};
use hydra_gamepad::{HubEvent, HubEventKind, Pace};

/// A controller joins its virtual twin (DS4Windows and the like) within this
/// time, and a press that switched it on is over.
pub const SETTLE_MS: u64 = 1_500;
/// Controllers that appear this soon after Hydra starts to listen were
/// already connected.
const ALREADY_THERE_MS: u64 = 3_000;
/// From here on a press is a hold: Windows and the controllers have their own
/// use for it.
const HOLD_MS: u64 = 500;
/// A controller and its virtual twin both report one press.
const SAME_PRESS_MS: u64 = 300;
/// Steam's virtual controller.
const STEAM_VIRTUAL_ID: &str = "vendor: 28de product: 11ff";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub guide: bool,
    pub on_connect: OnControllerConnect,
}

impl From<BigPicturePreferences> for Settings {
    fn from(preferences: BigPicturePreferences) -> Self {
        Settings {
            guide: preferences.guide_button_enabled,
            on_connect: preferences.on_controller_connect,
        }
    }
}

/// How closely the controllers are read: fully for a window they drive, not
/// at all while a game runs or with both settings off.
pub fn pace(settings: Settings, drives_a_window: bool, game: bool) -> Pace {
    if drives_a_window {
        Pace::Full
    } else if game || (!settings.guide && settings.on_connect == OnControllerConnect::Nothing) {
        Pace::Off
    } else {
        Pace::Watch {
            guide: settings.guide,
        }
    }
}

/// Where Hydra's windows are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hydra {
    InFront,
    Behind,
    Minimized,
    Tray,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BigPicture {
    Closed,
    InFront,
    Behind,
}

/// What is going on as Guide is pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Situation {
    pub hydra: Hydra,
    pub big_picture: BigPicture,
    /// A game runs or is about to.
    pub game: bool,
    /// Another app fills the screen; None when that can't be told.
    pub full_screen: Option<bool>,
    pub steam: bool,
}

impl Situation {
    fn in_front(&self) -> bool {
        self.hydra == Hydra::InFront || self.big_picture == BigPicture::InFront
    }

    /// Whether [`guide`] depends on Steam here (the process list is only
    /// read when it does).
    pub fn steam_matters(&self, settings: Settings) -> bool {
        let with = |steam| guide(settings, &Situation { steam, ..*self });
        with(true) != with(false)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuideAction {
    Nothing,
    OpenBigPicture,
    /// Big Picture is open behind another window: the same page and focus
    /// come to the front.
    RaiseBigPicture,
}

/// What a short Guide press does. A game or a full-screen app never loses
/// the focus to it, nor does anything when it can't be told.
pub fn guide(settings: Settings, situation: &Situation) -> GuideAction {
    if !settings.guide || situation.game || situation.big_picture == BigPicture::InFront {
        return GuideAction::Nothing;
    }
    if !situation.in_front() && (situation.full_screen != Some(false) || situation.steam) {
        return GuideAction::Nothing;
    }
    match situation.big_picture {
        BigPicture::Closed => GuideAction::OpenBigPicture,
        _ => GuideAction::RaiseBigPicture,
    }
}

/// The main window as a new controller settles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MainWindow {
    pub in_front: bool,
    pub big_picture_open: bool,
    pub game: bool,
    /// A dialog is open or the user is typing.
    pub busy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectAction {
    /// This time: the controller may ask when it connects again.
    Nothing,
    /// The controller needs no offer any more.
    Known,
    Wait,
    Offer,
    OpenBigPicture,
}

/// What a new controller does once it has settled.
pub fn connected(settings: Settings, main: &MainWindow) -> ConnectAction {
    if main.big_picture_open {
        return ConnectAction::Known;
    }
    if settings.on_connect == OnControllerConnect::Nothing || main.game || !main.in_front {
        return ConnectAction::Nothing;
    }
    if main.busy {
        return ConnectAction::Wait;
    }
    match settings.on_connect {
        OnControllerConnect::Open => ConnectAction::OpenBigPicture,
        _ => ConnectAction::Offer,
    }
}

/// An open offer goes away by itself when it no longer fits.
pub fn offer_stays(settings: Settings, main: &MainWindow, controllers: usize) -> bool {
    settings.on_connect == OnControllerConnect::Ask
        && main.in_front
        && !main.big_picture_open
        && !main.game
        && controllers > 0
}

struct Connected {
    id: String,
    since: u64,
    guide_down: Option<u64>,
    /// It just connected and nothing was decided about it yet.
    waits: bool,
}

/// What an event of the hub means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    None,
    /// Guide went down: what is in front now decides, not what the system
    /// opens on the same press.
    Down,
    /// It came up as a short press.
    Tap,
}

/// The connected controllers and the ones Hydra already asked about.
#[derive(Default)]
pub struct Tracker {
    connected: BTreeMap<usize, Connected>,
    /// By id: a controller that reconnects has a new index, and two of the
    /// same model count as one.
    known: HashSet<String>,
    /// The setting opens Big Picture on every connection, not once per
    /// controller.
    pub every_time: bool,
    listening_since: u64,
    /// When the controllers that just connected have settled.
    settles_at: Option<u64>,
    last_tap: Option<u64>,
}

impl Tracker {
    pub fn on_event(&mut self, event: &HubEvent) -> Press {
        let at = event.at;
        match &event.kind {
            HubEventKind::Listening => {
                self.connected.clear();
                self.settles_at = None;
                self.listening_since = at;
            }
            HubEventKind::Connected { index, id } => {
                let already_there = at < self.listening_since + ALREADY_THERE_MS;
                let waits = !already_there && self.asks_about(id);
                self.connected.insert(
                    *index,
                    Connected {
                        id: id.clone(),
                        since: at,
                        guide_down: None,
                        waits,
                    },
                );
                if already_there {
                    self.known.insert(id.clone());
                }
                if waits {
                    self.settles_at = Some(at + SETTLE_MS);
                }
            }
            HubEventKind::Disconnected { index } => {
                self.connected.remove(index);
                if !self.connected.values().any(|pad| pad.waits) {
                    self.settles_at = None;
                }
            }
            HubEventKind::Guide { index, pressed } => {
                let Some(pad) = self.connected.get_mut(index) else {
                    return Press::None;
                };
                if *pressed {
                    // the press that switched the controller on
                    let counts = at >= pad.since + SETTLE_MS;
                    pad.guide_down = counts.then_some(at);
                    return if counts { Press::Down } else { Press::None };
                }
                let Some(down) = pad.guide_down.take() else {
                    return Press::None;
                };
                let twin = self
                    .last_tap
                    .is_some_and(|last| at.saturating_sub(last) < SAME_PRESS_MS);
                if at.saturating_sub(down) >= HOLD_MS || twin {
                    return Press::None;
                }
                self.last_tap = Some(at);
                return Press::Tap;
            }
        }
        Press::None
    }

    fn asks_about(&self, id: &str) -> bool {
        (self.every_time || !self.known.contains(id))
            && !id.to_ascii_lowercase().contains(STEAM_VIRTUAL_ID)
    }

    /// When to ask [`connected`] about the new controllers.
    pub fn settles_at(&self) -> Option<u64> {
        self.settles_at
    }

    /// The new controllers got their answer from [`connected`].
    pub fn answered(&mut self, action: ConnectAction) {
        if action == ConnectAction::Wait {
            return;
        }
        if action == ConnectAction::Nothing {
            self.stop_waiting();
        } else {
            self.know_connected();
        }
    }

    /// The connected controllers need no offer any more.
    pub fn know_connected(&mut self) {
        self.stop_waiting();
        self.known
            .extend(self.connected.values().map(|pad| pad.id.clone()));
    }

    fn stop_waiting(&mut self) {
        self.settles_at = None;
        for pad in self.connected.values_mut() {
            pad.waits = false;
        }
    }

    /// How many controllers are connected.
    pub fn count(&self) -> usize {
        self.connected.len()
    }

    /// The id of a connected controller, the newest first.
    pub fn newest(&self) -> Option<&str> {
        self.connected
            .values()
            .next_back()
            .map(|pad| pad.id.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON: Settings = Settings {
        guide: true,
        on_connect: OnControllerConnect::Ask,
    };
    const XBOX: &str = "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b12)";
    const PS5: &str = "DualSense (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)";
    const STEAM: &str = "Steam Virtual Gamepad (STANDARD GAMEPAD Vendor: 28de Product: 11ff)";

    /// Another app in a window is in front, Big Picture is closed.
    const BEHIND: Situation = Situation {
        hydra: Hydra::Behind,
        big_picture: BigPicture::Closed,
        game: false,
        full_screen: Some(false),
        steam: false,
    };

    fn guide_with(change: impl FnOnce(&mut Situation)) -> GuideAction {
        let mut situation = BEHIND;
        change(&mut situation);
        guide(ON, &situation)
    }

    #[test]
    fn guide_opens_big_picture_wherever_hydra_is() {
        for hydra in [Hydra::InFront, Hydra::Behind, Hydra::Minimized, Hydra::Tray] {
            assert_eq!(
                guide_with(|s| s.hydra = hydra),
                GuideAction::OpenBigPicture,
                "{hydra:?}"
            );
        }
    }

    #[test]
    fn guide_does_nothing_with_the_setting_off() {
        for hydra in [Hydra::InFront, Hydra::Tray] {
            let off = Settings { guide: false, ..ON };
            assert_eq!(
                guide(off, &Situation { hydra, ..BEHIND }),
                GuideAction::Nothing
            );
        }
    }

    #[test]
    fn a_game_keeps_the_screen_in_every_state() {
        for hydra in [Hydra::InFront, Hydra::Behind, Hydra::Minimized, Hydra::Tray] {
            for big_picture in [BigPicture::Closed, BigPicture::InFront, BigPicture::Behind] {
                let action = guide_with(|s| {
                    s.game = true;
                    s.hydra = hydra;
                    s.big_picture = big_picture;
                });
                assert_eq!(action, GuideAction::Nothing, "{hydra:?} {big_picture:?}");
            }
        }
    }

    #[test]
    fn a_full_screen_app_keeps_the_screen_and_so_does_an_unknown_one() {
        for full_screen in [Some(true), None] {
            for hydra in [Hydra::Behind, Hydra::Minimized, Hydra::Tray] {
                assert_eq!(
                    guide_with(|s| {
                        s.full_screen = full_screen;
                        s.hydra = hydra;
                    }),
                    GuideAction::Nothing
                );
            }
            assert_eq!(
                guide_with(|s| {
                    s.full_screen = full_screen;
                    s.big_picture = BigPicture::Behind;
                }),
                GuideAction::Nothing
            );
            // Hydra's own window is the one in front
            assert_eq!(
                guide_with(|s| {
                    s.full_screen = full_screen;
                    s.hydra = Hydra::InFront;
                }),
                GuideAction::OpenBigPicture
            );
        }
    }

    #[test]
    fn steam_keeps_the_button_unless_hydra_is_in_front() {
        for hydra in [Hydra::Behind, Hydra::Minimized, Hydra::Tray] {
            assert_eq!(
                guide_with(|s| {
                    s.steam = true;
                    s.hydra = hydra;
                }),
                GuideAction::Nothing
            );
        }
        assert_eq!(
            guide_with(|s| {
                s.steam = true;
                s.big_picture = BigPicture::Behind;
            }),
            GuideAction::Nothing
        );
        assert_eq!(
            guide_with(|s| {
                s.steam = true;
                s.hydra = Hydra::InFront;
            }),
            GuideAction::OpenBigPicture
        );
    }

    #[test]
    fn steam_is_only_looked_for_when_it_decides() {
        assert!(BEHIND.steam_matters(ON));
        for unaffected in [
            Situation {
                hydra: Hydra::InFront,
                ..BEHIND
            },
            Situation {
                game: true,
                ..BEHIND
            },
            Situation {
                full_screen: Some(true),
                ..BEHIND
            },
        ] {
            assert!(!unaffected.steam_matters(ON));
        }
        assert!(!BEHIND.steam_matters(Settings { guide: false, ..ON }));
    }

    #[test]
    fn guide_raises_an_open_big_picture_and_never_closes_it() {
        assert_eq!(
            guide_with(|s| s.big_picture = BigPicture::Behind),
            GuideAction::RaiseBigPicture
        );
        assert_eq!(
            guide_with(|s| s.big_picture = BigPicture::InFront),
            GuideAction::Nothing
        );
    }

    const FRONT: MainWindow = MainWindow {
        in_front: true,
        big_picture_open: false,
        game: false,
        busy: false,
    };

    #[test]
    fn a_new_controller_gets_an_offer_only_with_hydra_in_front() {
        assert_eq!(connected(ON, &FRONT), ConnectAction::Offer);
        // behind, minimized or in the tray
        assert_eq!(
            connected(
                ON,
                &MainWindow {
                    in_front: false,
                    ..FRONT
                }
            ),
            ConnectAction::Nothing
        );
        assert_eq!(
            connected(
                ON,
                &MainWindow {
                    game: true,
                    ..FRONT
                }
            ),
            ConnectAction::Nothing
        );
        assert_eq!(
            connected(
                ON,
                &MainWindow {
                    busy: true,
                    ..FRONT
                }
            ),
            ConnectAction::Wait
        );
        // typing in a window that then leaves the front
        assert_eq!(
            connected(
                ON,
                &MainWindow {
                    busy: true,
                    in_front: false,
                    ..FRONT
                }
            ),
            ConnectAction::Nothing
        );
    }

    #[test]
    fn an_open_big_picture_makes_the_controller_known() {
        for in_front in [true, false] {
            for game in [true, false] {
                let main = MainWindow {
                    big_picture_open: true,
                    in_front,
                    game,
                    ..FRONT
                };
                assert_eq!(connected(ON, &main), ConnectAction::Known);
            }
        }
    }

    #[test]
    fn the_connect_setting_opens_at_once_or_does_nothing() {
        let with = |on_connect| connected(Settings { on_connect, ..ON }, &FRONT);
        assert_eq!(
            with(OnControllerConnect::Open),
            ConnectAction::OpenBigPicture
        );
        assert_eq!(with(OnControllerConnect::Nothing), ConnectAction::Nothing);
        // the same limits as the offer
        let open = Settings {
            on_connect: OnControllerConnect::Open,
            ..ON
        };
        for main in [
            MainWindow {
                in_front: false,
                ..FRONT
            },
            MainWindow {
                game: true,
                ..FRONT
            },
        ] {
            assert_eq!(connected(open, &main), ConnectAction::Nothing);
        }
    }

    #[test]
    fn an_offer_leaves_with_what_it_needs() {
        assert!(offer_stays(ON, &FRONT, 1));
        // a dialog that opens over it doesn't close it
        assert!(offer_stays(
            ON,
            &MainWindow {
                busy: true,
                ..FRONT
            },
            1
        ));
        assert!(!offer_stays(ON, &FRONT, 0));
        for main in [
            MainWindow {
                in_front: false,
                ..FRONT
            },
            MainWindow {
                game: true,
                ..FRONT
            },
            MainWindow {
                big_picture_open: true,
                ..FRONT
            },
        ] {
            assert!(!offer_stays(ON, &main, 1));
        }
    }

    #[test]
    fn the_controllers_are_read_only_as_closely_as_needed() {
        let nothing = Settings {
            guide: false,
            on_connect: OnControllerConnect::Nothing,
        };
        assert_eq!(pace(nothing, false, false), Pace::Off);
        assert_eq!(pace(ON, false, true), Pace::Off);
        assert_eq!(pace(ON, false, false), Pace::Watch { guide: true });
        assert_eq!(
            pace(Settings { guide: false, ..ON }, false, false),
            Pace::Watch { guide: false }
        );
        // only Guide is left on
        assert_eq!(
            pace(
                Settings {
                    guide: true,
                    ..nothing
                },
                false,
                false
            ),
            Pace::Watch { guide: true }
        );
        // Big Picture reads them itself, whatever the settings
        assert_eq!(pace(nothing, true, true), Pace::Full);
    }

    fn event(at: u64, kind: HubEventKind) -> HubEvent {
        HubEvent { at, kind }
    }

    /// Hydra has listened for a while.
    fn tracker() -> Tracker {
        let mut tracker = Tracker::default();
        tracker.on_event(&event(0, HubEventKind::Listening));
        tracker
    }

    fn connect(tracker: &mut Tracker, at: u64, index: usize, id: &str) {
        tracker.on_event(&event(
            at,
            HubEventKind::Connected {
                index,
                id: id.into(),
            },
        ));
    }

    fn disconnect(tracker: &mut Tracker, at: u64, index: usize) {
        tracker.on_event(&event(at, HubEventKind::Disconnected { index }));
    }

    fn press(tracker: &mut Tracker, down: u64, up: u64, index: usize) -> (Press, Press) {
        let mut guide =
            |at, pressed| tracker.on_event(&event(at, HubEventKind::Guide { index, pressed }));
        (guide(down, true), guide(up, false))
    }

    #[test]
    fn a_short_press_counts_and_a_hold_does_not() {
        let mut tracker = tracker();
        connect(&mut tracker, 10_000, 0, XBOX);
        assert_eq!(
            press(&mut tracker, 20_000, 20_120, 0),
            (Press::Down, Press::Tap)
        );
        assert_eq!(
            press(&mut tracker, 30_000, 30_499, 0),
            (Press::Down, Press::Tap)
        );
        assert_eq!(
            press(&mut tracker, 40_000, 40_500, 0),
            (Press::Down, Press::None)
        );
        assert_eq!(
            press(&mut tracker, 50_000, 56_000, 0),
            (Press::Down, Press::None)
        );
    }

    #[test]
    fn the_press_that_switches_the_controller_on_only_connects_it() {
        let mut tracker = tracker();
        connect(&mut tracker, 10_000, 0, XBOX);
        assert_eq!(
            press(&mut tracker, 10_000, 10_200, 0),
            (Press::None, Press::None)
        );
        assert_eq!(
            press(&mut tracker, 11_499, 11_600, 0),
            (Press::None, Press::None)
        );
        assert_eq!(
            press(&mut tracker, 11_700, 11_800, 0),
            (Press::Down, Press::Tap)
        );
    }

    #[test]
    fn a_twin_controller_reports_one_press() {
        let mut tracker = tracker();
        connect(&mut tracker, 10_000, 0, PS5);
        connect(&mut tracker, 10_100, 1, XBOX);
        assert_eq!(press(&mut tracker, 20_000, 20_100, 0).1, Press::Tap);
        assert_eq!(press(&mut tracker, 20_010, 20_110, 1).1, Press::None);
        assert_eq!(press(&mut tracker, 21_000, 21_100, 1).1, Press::Tap);
    }

    #[test]
    fn a_new_controller_settles_with_its_twin() {
        let mut tracker = tracker();
        connect(&mut tracker, 10_000, 0, PS5);
        assert_eq!(tracker.settles_at(), Some(11_500));
        connect(&mut tracker, 10_800, 1, XBOX);
        assert_eq!(tracker.settles_at(), Some(12_300));
        tracker.answered(ConnectAction::Offer);
        assert_eq!(tracker.settles_at(), None);
        // both are known now
        disconnect(&mut tracker, 20_000, 1);
        connect(&mut tracker, 21_000, 2, XBOX);
        assert_eq!(tracker.settles_at(), None);
    }

    #[test]
    fn a_controller_connected_at_start_is_known() {
        let mut tracker = tracker();
        connect(&mut tracker, 0, 0, XBOX);
        // a slow Bluetooth driver
        connect(&mut tracker, 2_900, 1, PS5);
        assert_eq!(tracker.settles_at(), None);
        // it slept and woke up
        disconnect(&mut tracker, 600_000, 0);
        connect(&mut tracker, 700_000, 2, XBOX);
        assert_eq!(tracker.settles_at(), None);
    }

    #[test]
    fn a_controller_is_asked_about_once() {
        let mut tracker = tracker();
        connect(&mut tracker, 10_000, 0, XBOX);
        tracker.answered(ConnectAction::Offer);
        disconnect(&mut tracker, 20_000, 0);
        connect(&mut tracker, 30_000, 1, XBOX);
        assert_eq!(tracker.settles_at(), None);
        // another one of the same model
        connect(&mut tracker, 40_000, 2, XBOX);
        assert_eq!(tracker.settles_at(), None);
        // a different one
        connect(&mut tracker, 50_000, 3, PS5);
        assert_eq!(tracker.settles_at(), Some(51_500));
    }

    #[test]
    fn a_controller_nobody_was_asked_about_may_ask_when_it_returns() {
        let mut tracker = tracker();
        connect(&mut tracker, 10_000, 0, XBOX);
        tracker.answered(ConnectAction::Nothing);
        assert_eq!(tracker.settles_at(), None);
        disconnect(&mut tracker, 20_000, 0);
        connect(&mut tracker, 30_000, 1, XBOX);
        assert_eq!(tracker.settles_at(), Some(31_500));
        tracker.answered(ConnectAction::Wait);
        assert_eq!(tracker.settles_at(), Some(31_500));
        // it left while the offer waited
        disconnect(&mut tracker, 32_000, 1);
        assert_eq!(tracker.settles_at(), None);
    }

    #[test]
    fn a_controller_that_only_blinks_settles_from_its_last_connection() {
        let mut tracker = tracker();
        connect(&mut tracker, 10_000, 0, XBOX);
        disconnect(&mut tracker, 10_500, 0);
        assert_eq!(tracker.settles_at(), None);
        connect(&mut tracker, 11_000, 1, XBOX);
        assert_eq!(tracker.settles_at(), Some(12_500));
    }

    #[test]
    fn steams_virtual_controller_never_asks() {
        let mut tracker = tracker();
        connect(&mut tracker, 10_000, 0, STEAM);
        assert_eq!(tracker.settles_at(), None);
        // the real one next to it does
        connect(&mut tracker, 10_100, 1, XBOX);
        assert_eq!(tracker.settles_at(), Some(11_600));
        disconnect(&mut tracker, 10_200, 1);
        assert_eq!(tracker.settles_at(), None);
    }

    #[test]
    fn big_picture_makes_its_controllers_known() {
        let mut tracker = tracker();
        connect(&mut tracker, 10_000, 0, XBOX);
        tracker.answered(ConnectAction::Nothing);
        // opened with the mouse, with the controller connected
        tracker.know_connected();
        disconnect(&mut tracker, 20_000, 0);
        connect(&mut tracker, 30_000, 1, XBOX);
        assert_eq!(tracker.settles_at(), None);
    }

    #[test]
    fn the_open_setting_counts_every_connection() {
        let mut tracker = tracker();
        tracker.every_time = true;
        // connected at start: Big Picture doesn't open by itself
        connect(&mut tracker, 0, 0, XBOX);
        assert_eq!(tracker.settles_at(), None);
        // another one that only blinks
        connect(&mut tracker, 10_000, 1, PS5);
        disconnect(&mut tracker, 10_500, 1);
        assert_eq!(tracker.settles_at(), None);
        for at in [20_000, 40_000] {
            disconnect(&mut tracker, at, 0);
            connect(&mut tracker, at + 5_000, 0, XBOX);
            assert_eq!(tracker.settles_at(), Some(at + 6_500));
            tracker.answered(ConnectAction::OpenBigPicture);
            assert_eq!(tracker.settles_at(), None);
        }
        connect(&mut tracker, 60_000, 2, STEAM);
        assert_eq!(tracker.settles_at(), None);
    }

    #[test]
    fn controllers_found_after_a_game_are_already_there() {
        let mut tracker = tracker();
        connect(&mut tracker, 10_000, 0, XBOX);
        tracker.on_event(&event(500_000, HubEventKind::Listening));
        assert_eq!(tracker.count(), 0);
        connect(&mut tracker, 500_010, 1, PS5);
        assert_eq!(tracker.settles_at(), None);
        // the Guide held while the game closed
        assert_eq!(press(&mut tracker, 500_010, 500_200, 1).1, Press::None);
        assert_eq!(press(&mut tracker, 502_000, 502_100, 1).1, Press::Tap);
    }

    #[test]
    fn a_press_the_controller_leaves_with_is_nothing() {
        let mut tracker = tracker();
        connect(&mut tracker, 10_000, 0, XBOX);
        assert_eq!(
            tracker.on_event(&event(
                20_000,
                HubEventKind::Guide {
                    index: 0,
                    pressed: true
                }
            )),
            Press::Down
        );
        disconnect(&mut tracker, 20_100, 0);
        assert_eq!(
            tracker.on_event(&event(
                20_200,
                HubEventKind::Guide {
                    index: 0,
                    pressed: false
                }
            )),
            Press::None
        );
    }
}
