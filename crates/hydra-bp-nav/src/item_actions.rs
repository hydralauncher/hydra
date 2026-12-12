//! Item actions: what the gamepad buttons do on the focused item.
//!
//! The handler type `H` is generic (a boxed closure, an id, an enum of the
//! UI's choosing) and the service **resolves** which handler applies: the
//! `trigger_*` methods return what to run and the caller runs it. A
//! returned `Some(..)` means the input was handled, `None` that it was not.
//!
//! An `Auto` primary action clicks the item's clickable target; the caller
//! tells through [`ClickableTargets`] whether the item has one
//! ([`pick_clickable_target`] holds the selection rule).

use std::collections::HashMap;

use crate::service::{NavError, NavigationService};

/// A button with a press action on the focused item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FocusItemPressButton {
    X,
    Y,
}

/// A button with a hold action on the focused item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FocusItemHoldButton {
    A,
    B,
    X,
    Y,
}

/// What the primary button does on the item.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum FocusItemPrimaryAction<H> {
    /// Click the item's clickable target.
    #[default]
    Auto,
    Off,
    /// Unset: [`resolve_focus_item_actions`] turns it into `Auto`; left
    /// unresolved the service treats it like `Off`.
    Null,
    Handler(H),
}

/// What the secondary button does on the item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FocusItemSecondaryAction<H> {
    Off,
    Handler(H),
}

/// The press actions of an item, per button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusItemPressActions<H> {
    pub x: Option<H>,
    pub y: Option<H>,
}

impl<H> Default for FocusItemPressActions<H> {
    fn default() -> Self {
        Self { x: None, y: None }
    }
}

impl<H> FocusItemPressActions<H> {
    pub fn get(&self, button: FocusItemPressButton) -> Option<&H> {
        match button {
            FocusItemPressButton::X => self.x.as_ref(),
            FocusItemPressButton::Y => self.y.as_ref(),
        }
    }
}

/// The hold actions of an item, per button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusItemHoldActions<H> {
    pub a: Option<H>,
    pub b: Option<H>,
    pub x: Option<H>,
    pub y: Option<H>,
}

impl<H> Default for FocusItemHoldActions<H> {
    fn default() -> Self {
        Self {
            a: None,
            b: None,
            x: None,
            y: None,
        }
    }
}

impl<H> FocusItemHoldActions<H> {
    pub fn get(&self, button: FocusItemHoldButton) -> Option<&H> {
        match button {
            FocusItemHoldButton::A => self.a.as_ref(),
            FocusItemHoldButton::B => self.b.as_ref(),
            FocusItemHoldButton::X => self.x.as_ref(),
            FocusItemHoldButton::Y => self.y.as_ref(),
        }
    }
}

/// The actions of a focus item. `Default` is an `Auto` primary action and
/// nothing else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusItemActions<H> {
    pub primary: FocusItemPrimaryAction<H>,
    pub secondary: Option<FocusItemSecondaryAction<H>>,
    pub press: FocusItemPressActions<H>,
    pub hold: FocusItemHoldActions<H>,
}

impl<H> Default for FocusItemActions<H> {
    fn default() -> Self {
        Self {
            primary: FocusItemPrimaryAction::Auto,
            secondary: None,
            press: FocusItemPressActions::default(),
            hold: FocusItemHoldActions::default(),
        }
    }
}

/// Which actions an item has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FocusItemActionsMeta {
    pub has_primary: bool,
    pub has_secondary: bool,
    pub has_press_x: bool,
    pub has_press_y: bool,
    pub has_hold_a: bool,
    pub has_hold_b: bool,
    pub has_hold_x: bool,
    pub has_hold_y: bool,
}

/// Missing actions become the default, and a `Null` primary becomes
/// `Auto`.
pub fn resolve_focus_item_actions<H>(actions: Option<FocusItemActions<H>>) -> FocusItemActions<H> {
    let Some(mut actions) = actions else {
        return FocusItemActions::default();
    };

    if matches!(actions.primary, FocusItemPrimaryAction::Null) {
        actions.primary = FocusItemPrimaryAction::Auto;
    }

    actions
}

/// Which actions an item has. The actions are resolved first, so only an
/// explicit `Off` primary reports `has_primary: false`.
pub fn get_focus_item_actions_meta<H>(
    actions: Option<&FocusItemActions<H>>,
) -> FocusItemActionsMeta {
    let Some(actions) = actions else {
        return FocusItemActionsMeta {
            has_primary: true,
            ..FocusItemActionsMeta::default()
        };
    };

    FocusItemActionsMeta {
        has_primary: !matches!(actions.primary, FocusItemPrimaryAction::Off),
        has_secondary: matches!(
            actions.secondary,
            Some(FocusItemSecondaryAction::Handler(_))
        ),
        has_press_x: actions.press.x.is_some(),
        has_press_y: actions.press.y.is_some(),
        has_hold_a: actions.hold.a.is_some(),
        has_hold_b: actions.hold.b.is_some(),
        has_hold_x: actions.hold.x.is_some(),
        has_hold_y: actions.hold.y.is_some(),
    }
}

/// The context a handler runs with: the item, and whether it has a
/// clickable target for the caller to click. The input event stays with
/// the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationActionContext {
    pub item_id: String,
    pub has_clickable_target: bool,
}

/// Tells whether an item has a clickable target; implemented by the UI.
pub trait ClickableTargets {
    /// Whether the item's element has a valid clickable target (see
    /// [`pick_clickable_target`]). `false` when the item has no element.
    fn has_clickable_target(&self, item_id: &str) -> bool;
}

impl<F: Fn(&str) -> bool> ClickableTargets for F {
    fn has_clickable_target(&self, item_id: &str) -> bool {
        self(item_id)
    }
}

/// One element considered by [`pick_clickable_target`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClickableCandidate {
    /// The element is clickable: a button, a link, or marked clickable.
    pub is_clickable: bool,
    /// The element is disabled.
    pub is_disabled: bool,
    /// The element is marked as the item's primary click target.
    pub is_primary_marker: bool,
}

impl ClickableCandidate {
    /// Clickable and not disabled.
    fn is_valid(&self) -> bool {
        self.is_clickable && !self.is_disabled
    }
}

/// What [`pick_clickable_target`] selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickableTargetPick {
    /// The item element itself.
    Item,
    /// The descendant at this index of the `descendants` slice.
    Descendant(usize),
}

/// The first valid descendant marked as the primary click target, else the
/// item element when valid, else the first valid descendant. `descendants`
/// are in tree order.
pub fn pick_clickable_target(
    item: ClickableCandidate,
    descendants: &[ClickableCandidate],
) -> Option<ClickableTargetPick> {
    if let Some(index) = descendants
        .iter()
        .position(|candidate| candidate.is_primary_marker && candidate.is_valid())
    {
        return Some(ClickableTargetPick::Descendant(index));
    }

    if item.is_valid() {
        return Some(ClickableTargetPick::Item);
    }

    descendants
        .iter()
        .position(ClickableCandidate::is_valid)
        .map(ClickableTargetPick::Descendant)
}

/// Why a primary action did not resolve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimaryUnresolvedReason {
    PrimaryOff,
    MissingItem,
    InactiveItem,
    /// An `Auto` primary action found nothing to click; see
    /// [`no_clickable_target_warning`].
    NoClickableTarget,
}

/// What the primary action of an item resolves to.
#[derive(Debug, PartialEq, Eq)]
pub enum PrimaryResolution<'a, H> {
    /// Run `handler` with `context`.
    ExplicitAction {
        handler: &'a H,
        context: NavigationActionContext,
    },
    /// Click the item's clickable target.
    AutoClick { context: NavigationActionContext },
    Unresolved {
        item_id: String,
        reason: PrimaryUnresolvedReason,
    },
}

/// What a handled `trigger_*` call asks the caller to do.
#[derive(Debug, PartialEq, Eq)]
pub enum ItemActionTrigger<'a, H> {
    /// Run `handler` with `context`.
    Handler {
        handler: &'a H,
        context: NavigationActionContext,
    },
    /// Click the item's clickable target (an `Auto` primary action).
    AutoClick { context: NavigationActionContext },
}

/// The warning for an `Auto` primary action that finds nothing to click.
pub fn no_clickable_target_warning(item_id: &str) -> String {
    format!(
        "Navigation primary action could not be resolved for focused item \"{item_id}\". \"primary: \\\"auto\\\"\" did not find a valid clickable target. Add an explicit primary action, render a clickable element or `data-navigation-click`, or mark the intended target with `data-navigation-primary`."
    )
}

/// The actions registered per focus item.
#[derive(Debug, Clone)]
pub struct NavigationItemActionsService<H> {
    items: HashMap<String, FocusItemActions<H>>,
}

impl<H> Default for NavigationItemActionsService<H> {
    fn default() -> Self {
        Self {
            items: HashMap::new(),
        }
    }
}

impl<H> NavigationItemActionsService<H> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers the actions of an item. `FocusItem` passes resolved
    /// actions (see [`resolve_focus_item_actions`]).
    pub fn register_item_actions(
        &mut self,
        item_id: &str,
        actions: FocusItemActions<H>,
    ) -> Result<(), NavError> {
        if self.items.contains_key(item_id) {
            return Err(NavError::ItemActionsAlreadyRegistered {
                item_id: item_id.to_string(),
            });
        }

        self.items.insert(item_id.to_string(), actions);
        Ok(())
    }

    /// Removes the actions of an item. Returns whether the item was
    /// registered.
    pub fn unregister_item_actions(&mut self, item_id: &str) -> bool {
        self.items.remove(item_id).is_some()
    }

    /// The actions registered for an item.
    pub fn item_actions(&self, item_id: &str) -> Option<&FocusItemActions<H>> {
        self.items.get(item_id)
    }

    /// The primary action of the focused item; `Some` when handled.
    pub fn trigger_primary_for_focused_item(
        &self,
        navigation: &NavigationService,
        clickable_targets: &dyn ClickableTargets,
    ) -> Option<ItemActionTrigger<'_, H>> {
        match self.resolve_primary_for_focused_item(navigation, clickable_targets)? {
            PrimaryResolution::ExplicitAction { handler, context } => {
                Some(ItemActionTrigger::Handler { handler, context })
            }
            PrimaryResolution::AutoClick { context } => {
                Some(ItemActionTrigger::AutoClick { context })
            }
            PrimaryResolution::Unresolved { .. } => None,
        }
    }

    /// Whether the primary action of the focused item resolves.
    pub fn can_resolve_primary_for_focused_item(
        &self,
        navigation: &NavigationService,
        clickable_targets: &dyn ClickableTargets,
    ) -> bool {
        matches!(
            self.resolve_primary_for_focused_item(navigation, clickable_targets),
            Some(PrimaryResolution::ExplicitAction { .. } | PrimaryResolution::AutoClick { .. })
        )
    }

    /// The secondary action of the focused item.
    pub fn trigger_secondary_for_focused_item(
        &self,
        navigation: &NavigationService,
        clickable_targets: &dyn ClickableTargets,
    ) -> Option<ItemActionTrigger<'_, H>> {
        let (item_id, actions) = self.get_focused_registered_item(navigation)?;

        let Some(FocusItemSecondaryAction::Handler(handler)) = actions.secondary.as_ref() else {
            return None;
        };

        Some(ItemActionTrigger::Handler {
            handler,
            context: self.create_action_context(item_id, clickable_targets),
        })
    }

    /// Whether the focused item has a secondary action.
    pub fn has_secondary_action_for_focused_item(&self, navigation: &NavigationService) -> bool {
        self.get_focused_registered_item(navigation)
            .is_some_and(|(_, actions)| {
                matches!(
                    actions.secondary,
                    Some(FocusItemSecondaryAction::Handler(_))
                )
            })
    }

    /// The press action of `button` on the focused item.
    pub fn trigger_press_action_for_focused_item(
        &self,
        button: FocusItemPressButton,
        navigation: &NavigationService,
        clickable_targets: &dyn ClickableTargets,
    ) -> Option<ItemActionTrigger<'_, H>> {
        let (item_id, actions) = self.get_focused_registered_item(navigation)?;
        let handler = actions.press.get(button)?;

        Some(ItemActionTrigger::Handler {
            handler,
            context: self.create_action_context(item_id, clickable_targets),
        })
    }

    /// Whether the focused item has a press action for `button`.
    pub fn has_press_action_for_focused_item(
        &self,
        button: FocusItemPressButton,
        navigation: &NavigationService,
    ) -> bool {
        self.get_focused_registered_item(navigation)
            .is_some_and(|(_, actions)| actions.press.get(button).is_some())
    }

    /// The hold action of `button` on the focused item.
    pub fn trigger_hold_action_for_focused_item(
        &self,
        button: FocusItemHoldButton,
        navigation: &NavigationService,
        clickable_targets: &dyn ClickableTargets,
    ) -> Option<ItemActionTrigger<'_, H>> {
        let (item_id, actions) = self.get_focused_registered_item(navigation)?;
        let handler = actions.hold.get(button)?;

        Some(ItemActionTrigger::Handler {
            handler,
            context: self.create_action_context(item_id, clickable_targets),
        })
    }

    /// Whether the focused item has a hold action for `button`.
    pub fn has_hold_action_for_focused_item(
        &self,
        button: FocusItemHoldButton,
        navigation: &NavigationService,
    ) -> bool {
        self.get_focused_registered_item(navigation)
            .is_some_and(|(_, actions)| actions.hold.get(button).is_some())
    }

    /// The focused item's actions, when the focused node is active and has
    /// actions registered.
    fn get_focused_registered_item<'s, 'n>(
        &'s self,
        navigation: &'n NavigationService,
    ) -> Option<(&'n str, &'s FocusItemActions<H>)> {
        let focused_item_id = navigation.current_focus_id()?;

        if !navigation.is_node_active(focused_item_id) {
            return None;
        }

        self.items
            .get(focused_item_id)
            .map(|actions| (focused_item_id, actions))
    }

    /// What the primary action of the focused item resolves to; `None` when
    /// nothing is focused.
    pub fn resolve_primary_for_focused_item(
        &self,
        navigation: &NavigationService,
        clickable_targets: &dyn ClickableTargets,
    ) -> Option<PrimaryResolution<'_, H>> {
        let focused_item_id = navigation.current_focus_id()?;

        Some(self.resolve_primary_for_item(focused_item_id, navigation, clickable_targets))
    }

    /// What the primary action of an item resolves to.
    pub fn resolve_primary_for_item(
        &self,
        item_id: &str,
        navigation: &NavigationService,
        clickable_targets: &dyn ClickableTargets,
    ) -> PrimaryResolution<'_, H> {
        let unresolved = |reason| PrimaryResolution::Unresolved {
            item_id: item_id.to_string(),
            reason,
        };

        let Some(registered_item) = self.items.get(item_id) else {
            return unresolved(PrimaryUnresolvedReason::MissingItem);
        };

        if !navigation.is_node_active(item_id) {
            return unresolved(PrimaryUnresolvedReason::InactiveItem);
        }

        let context = self.create_action_context(item_id, clickable_targets);

        match &registered_item.primary {
            FocusItemPrimaryAction::Handler(handler) => {
                PrimaryResolution::ExplicitAction { handler, context }
            }
            FocusItemPrimaryAction::Off | FocusItemPrimaryAction::Null => {
                unresolved(PrimaryUnresolvedReason::PrimaryOff)
            }
            FocusItemPrimaryAction::Auto => {
                if context.has_clickable_target {
                    PrimaryResolution::AutoClick { context }
                } else {
                    unresolved(PrimaryUnresolvedReason::NoClickableTarget)
                }
            }
        }
    }

    /// The context a handler of the item runs with.
    fn create_action_context(
        &self,
        item_id: &str,
        clickable_targets: &dyn ClickableTargets,
    ) -> NavigationActionContext {
        NavigationActionContext {
            item_id: item_id.to_string(),
            // Only a registered item's element is searched for a target.
            has_clickable_target: self.items.contains_key(item_id)
                && clickable_targets.has_clickable_target(item_id),
        }
    }
}
