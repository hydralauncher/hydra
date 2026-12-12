//! Screen actions: what the gamepad buttons and directions do on the
//! current screen.
//!
//! Screen actions are a stack of registrations (one per mounted view that
//! registers actions); the most recently registered entry that defines an
//! action for the input wins. Like `item_actions`, the handler type `H` is
//! generic and the service returns what to run instead of running it.

use crate::service::{FocusDirection, NavigationService, SetFocusRegionOptions};

/// A gamepad button a screen action binds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavigationActionButton {
    A,
    B,
    X,
    Y,
    Start,
    Select,
}

/// Whether a button action fires on press or on hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavigationActionMode {
    Press,
    Hold,
}

/// A direction a screen action binds (the same four values as
/// [`FocusDirection`]).
pub type NavigationDirectionAction = FocusDirection;

/// Moves the focus instead of running a handler; `on_focused` runs after
/// the focus resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavigationScreenActionTarget<H> {
    Item {
        item_id: String,
        on_focused: Option<H>,
    },
    Region {
        region_id: String,
        /// Defaults to [`FocusDirection::Right`].
        entry_direction: Option<FocusDirection>,
        on_focused: Option<H>,
    },
}

/// What a screen action does: run a handler or move the focus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenActionDefinition<H> {
    Handler(H),
    Target(NavigationScreenActionTarget<H>),
}

/// The action of each button, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenButtonActions<H> {
    pub a: Option<ScreenActionDefinition<H>>,
    pub b: Option<ScreenActionDefinition<H>>,
    pub x: Option<ScreenActionDefinition<H>>,
    pub y: Option<ScreenActionDefinition<H>>,
    pub start: Option<ScreenActionDefinition<H>>,
    pub select: Option<ScreenActionDefinition<H>>,
}

impl<H> Default for ScreenButtonActions<H> {
    fn default() -> Self {
        Self {
            a: None,
            b: None,
            x: None,
            y: None,
            start: None,
            select: None,
        }
    }
}

impl<H> ScreenButtonActions<H> {
    pub fn get(&self, button: NavigationActionButton) -> Option<&ScreenActionDefinition<H>> {
        match button {
            NavigationActionButton::A => self.a.as_ref(),
            NavigationActionButton::B => self.b.as_ref(),
            NavigationActionButton::X => self.x.as_ref(),
            NavigationActionButton::Y => self.y.as_ref(),
            NavigationActionButton::Start => self.start.as_ref(),
            NavigationActionButton::Select => self.select.as_ref(),
        }
    }

    pub fn set(
        &mut self,
        button: NavigationActionButton,
        action: Option<ScreenActionDefinition<H>>,
    ) {
        match button {
            NavigationActionButton::A => self.a = action,
            NavigationActionButton::B => self.b = action,
            NavigationActionButton::X => self.x = action,
            NavigationActionButton::Y => self.y = action,
            NavigationActionButton::Start => self.start = action,
            NavigationActionButton::Select => self.select = action,
        }
    }
}

/// The action of each direction, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenDirectionActions<H> {
    pub up: Option<ScreenActionDefinition<H>>,
    pub down: Option<ScreenActionDefinition<H>>,
    pub left: Option<ScreenActionDefinition<H>>,
    pub right: Option<ScreenActionDefinition<H>>,
}

impl<H> Default for ScreenDirectionActions<H> {
    fn default() -> Self {
        Self {
            up: None,
            down: None,
            left: None,
            right: None,
        }
    }
}

impl<H> ScreenDirectionActions<H> {
    pub fn get(&self, direction: NavigationDirectionAction) -> Option<&ScreenActionDefinition<H>> {
        match direction {
            FocusDirection::Up => self.up.as_ref(),
            FocusDirection::Down => self.down.as_ref(),
            FocusDirection::Left => self.left.as_ref(),
            FocusDirection::Right => self.right.as_ref(),
        }
    }

    pub fn set(
        &mut self,
        direction: NavigationDirectionAction,
        action: Option<ScreenActionDefinition<H>>,
    ) {
        match direction {
            FocusDirection::Up => self.up = action,
            FocusDirection::Down => self.down = action,
            FocusDirection::Left => self.left = action,
            FocusDirection::Right => self.right = action,
        }
    }
}

/// The press, hold and direction actions of one registration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenActions<H> {
    pub press: ScreenButtonActions<H>,
    pub hold: ScreenButtonActions<H>,
    pub direction: ScreenDirectionActions<H>,
}

impl<H> Default for ScreenActions<H> {
    fn default() -> Self {
        Self {
            press: ScreenButtonActions::default(),
            hold: ScreenButtonActions::default(),
            direction: ScreenDirectionActions::default(),
        }
    }
}

impl<H> ScreenActions<H> {
    /// The action bound to `button` for `mode`.
    pub fn get(
        &self,
        mode: NavigationActionMode,
        button: NavigationActionButton,
    ) -> Option<&ScreenActionDefinition<H>> {
        match mode {
            NavigationActionMode::Press => self.press.get(button),
            NavigationActionMode::Hold => self.hold.get(button),
        }
    }
}

/// The context a handler runs with; the input event stays with the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationScreenActionContext {
    pub current_focus_id: Option<String>,
}

/// Result of `trigger_action` / `trigger_direction`.
#[derive(Debug, PartialEq, Eq)]
pub enum ScreenActionTrigger<'a, H> {
    /// No registration defines the action.
    NotHandled,
    /// Run `handler` with `context`.
    Handler {
        handler: &'a H,
        context: NavigationScreenActionContext,
    },
    /// The target took the focus; run `on_focused` if present.
    TargetFocused {
        focus_id: String,
        on_focused: Option<&'a H>,
    },
    /// The winning registration names a target that could not be focused
    /// (see [`ScreenActionTrigger::warning`]). Lower registrations are not
    /// tried.
    TargetUnresolved {
        target_description: String,
        skipped_on_focused: bool,
        context: NavigationScreenActionContext,
    },
}

impl<H> ScreenActionTrigger<'_, H> {
    /// Whether the input was handled.
    pub fn is_handled(&self) -> bool {
        matches!(
            self,
            ScreenActionTrigger::Handler { .. } | ScreenActionTrigger::TargetFocused { .. }
        )
    }

    /// The warning for a target that could not be focused.
    pub fn warning(&self) -> Option<String> {
        let ScreenActionTrigger::TargetUnresolved {
            target_description,
            skipped_on_focused,
            ..
        } = self
        else {
            return None;
        };

        let on_focused_message = if *skipped_on_focused {
            " The optional onFocused callback was skipped because the target could not be resolved."
        } else {
            ""
        };

        Some(format!(
            "Navigation screen action could not resolve {target_description} while handling the active shell shortcut. Focus was left unchanged.{on_focused_message}"
        ))
    }
}

#[derive(Debug, Clone)]
struct RegisteredScreenActions<H> {
    id: u64,
    actions: ScreenActions<H>,
}

/// The stack of screen action registrations.
#[derive(Debug, Clone)]
pub struct NavigationScreenActionsService<H> {
    stack: Vec<RegisteredScreenActions<H>>,
    next_id: u64,
}

impl<H> Default for NavigationScreenActionsService<H> {
    fn default() -> Self {
        Self {
            stack: Vec::new(),
            next_id: 0,
        }
    }
}

impl<H> NavigationScreenActionsService<H> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Pushes the actions and returns the registration id (for
    /// [`Self::update_actions`] and [`Self::unregister`]).
    pub fn create_registration(&mut self, actions: ScreenActions<H>) -> u64 {
        let id = self.next_id;

        self.next_id += 1;
        self.stack.push(RegisteredScreenActions { id, actions });
        id
    }

    /// Removes a registration. Returns whether the id was registered.
    pub fn unregister(&mut self, id: u64) -> bool {
        let Some(index) = self.stack.iter().position(|candidate| candidate.id == id) else {
            return false;
        };

        self.stack.remove(index);
        true
    }

    /// Replaces the actions in place (the entry keeps its position in the
    /// stack). Returns whether the id was registered.
    pub fn update_actions(&mut self, id: u64, actions: ScreenActions<H>) -> bool {
        let Some(entry) = self.stack.iter_mut().find(|candidate| candidate.id == id) else {
            return false;
        };

        entry.actions = actions;
        true
    }

    /// Number of live registrations.
    pub fn registration_count(&self) -> usize {
        self.stack.len()
    }

    /// Resolves `button` for `mode` with the most recent registration that
    /// defines it.
    pub fn trigger_action(
        &self,
        mode: NavigationActionMode,
        button: NavigationActionButton,
        navigation: &mut NavigationService,
    ) -> ScreenActionTrigger<'_, H> {
        let action = self
            .stack
            .iter()
            .rev()
            .find_map(|entry| entry.actions.get(mode, button));

        self.run(action, navigation)
    }

    /// Whether any registration defines `button` for `mode`.
    pub fn has_action(&self, mode: NavigationActionMode, button: NavigationActionButton) -> bool {
        self.stack
            .iter()
            .any(|entry| entry.actions.get(mode, button).is_some())
    }

    /// Resolves `direction` with the most recent registration that defines
    /// it.
    pub fn trigger_direction(
        &self,
        direction: NavigationDirectionAction,
        navigation: &mut NavigationService,
    ) -> ScreenActionTrigger<'_, H> {
        let action = self
            .stack
            .iter()
            .rev()
            .find_map(|entry| entry.actions.direction.get(direction));

        self.run(action, navigation)
    }

    /// Whether any registration defines `direction`.
    pub fn has_direction(&self, direction: NavigationDirectionAction) -> bool {
        self.stack
            .iter()
            .any(|entry| entry.actions.direction.get(direction).is_some())
    }

    /// The shared tail of [`Self::trigger_action`] and
    /// [`Self::trigger_direction`].
    fn run<'a>(
        &self,
        action: Option<&'a ScreenActionDefinition<H>>,
        navigation: &mut NavigationService,
    ) -> ScreenActionTrigger<'a, H> {
        let Some(action) = action else {
            return ScreenActionTrigger::NotHandled;
        };

        let context = NavigationScreenActionContext {
            current_focus_id: navigation.current_focus_id().map(str::to_string),
        };

        match action {
            ScreenActionDefinition::Handler(handler) => {
                ScreenActionTrigger::Handler { handler, context }
            }
            ScreenActionDefinition::Target(target) => {
                Self::resolve_target_action(target, context, navigation)
            }
        }
    }

    /// Focuses the target item or region.
    fn resolve_target_action<'a>(
        action: &'a NavigationScreenActionTarget<H>,
        context: NavigationScreenActionContext,
        navigation: &mut NavigationService,
    ) -> ScreenActionTrigger<'a, H> {
        let (resolved_focus_id, on_focused, target_description) = match action {
            NavigationScreenActionTarget::Item {
                item_id,
                on_focused,
            } => (
                navigation.set_focus(item_id),
                on_focused.as_ref(),
                format!("item \"{item_id}\""),
            ),
            NavigationScreenActionTarget::Region {
                region_id,
                entry_direction,
                on_focused,
            } => (
                navigation.set_focus_region(
                    region_id,
                    entry_direction.unwrap_or(FocusDirection::Right),
                    &SetFocusRegionOptions::default(),
                ),
                on_focused.as_ref(),
                format!("region \"{region_id}\""),
            ),
        };

        match resolved_focus_id {
            Some(focus_id) => ScreenActionTrigger::TargetFocused {
                focus_id,
                on_focused,
            },
            None => ScreenActionTrigger::TargetUnresolved {
                target_description,
                skipped_on_focused: on_focused.is_some(),
                context,
            },
        }
    }
}
