//! Which cloud save UI a game gets: the hero's cloud button, what opening it
//! leads to, and the cloud categories of the game options modal.
//!
//! Hydra has no legacy cloud saves. A classics game whose platform keeps
//! emulation saves (PS1, PS2, PSP, GameCube, Wii) still gets the hero's
//! "Cloud save" button and a Hydra Cloud category, which show that game's
//! emulation saves and not legacy backups.

/// The options modal's category for a classics game's emulation saves.
pub const EMULATION_SAVES_CATEGORY: &str = "hydra_cloud_legacy";

/// The hero's cloud button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeroMode {
    /// The "Cloud save" button with the animated cloud: the options modal on
    /// the emulation saves category.
    EmulationSaves,
    /// The cloud save v2 widget.
    V2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloudSaveVisibility {
    pub hero: Option<HeroMode>,
    /// The Hydra Cloud (v2) category.
    pub show_v2: bool,
    /// The emulation saves platform ([`emulation_save_platform`]) of a
    /// classics game that has them.
    pub emulation_saves: Option<&'static str>,
}

/// The cloud save UI a game gets.
pub fn get_cloud_save_visibility(shop: &str, platform: Option<&str>) -> CloudSaveVisibility {
    let v2 = CloudSaveVisibility {
        hero: Some(HeroMode::V2),
        show_v2: true,
        emulation_saves: None,
    };
    match shop {
        "steam" | "epic" | "custom" => v2,
        "launchbox" if cloud_save_emulator_provider(shop, platform).is_some() => v2,
        "launchbox" => {
            let emulation_saves = emulation_save_platform(platform);
            CloudSaveVisibility {
                hero: emulation_saves.map(|_| HeroMode::EmulationSaves),
                show_v2: false,
                emulation_saves,
            }
        }
        _ => CloudSaveVisibility {
            hero: None,
            show_v2: false,
            emulation_saves: None,
        },
    }
}

/// What opening the cloud saves leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessAction {
    SignIn,
    Paywall,
    Open,
}

/// Sign in when signed out, the paywall without a subscription, else open.
pub fn access_action(authenticated: bool, has_active_subscription: bool) -> AccessAction {
    if !authenticated {
        AccessAction::SignIn
    } else if !has_active_subscription {
        AccessAction::Paywall
    } else {
        AccessAction::Open
    }
}

/// What the options modal's categories depend on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CategoryAvailability {
    pub access: AccessAction,
    pub show_v2: bool,
    pub show_emulation_saves: bool,
    pub show_epic_cloud: bool,
    pub show_downloads: bool,
}

/// The cloud categories between Customization and Compatibility, in order.
/// Epic sits after Hydra Cloud.
pub fn cloud_categories(availability: CategoryAvailability) -> Vec<&'static str> {
    let mut categories = Vec::new();
    let show_hydra = availability.access != AccessAction::SignIn;
    if show_hydra && availability.show_v2 {
        categories.push("hydra_cloud");
    }
    if show_hydra && availability.show_emulation_saves {
        categories.push(EMULATION_SAVES_CATEGORY);
    }
    if availability.show_epic_cloud {
        categories.push("epic_cloud");
    }
    categories
}

/// A category that went away falls back to General.
pub fn available_category<'a>(category: &'a str, availability: CategoryAvailability) -> &'a str {
    let open = availability.access == AccessAction::Open;
    let unavailable = match category {
        "hydra_cloud" => !availability.show_v2 || !open,
        EMULATION_SAVES_CATEGORY => !availability.show_emulation_saves || !open,
        "downloads" => !availability.show_downloads,
        "epic_cloud" => !availability.show_epic_cloud,
        _ => false,
    };
    if unavailable { "general" } else { category }
}

/// Whether the modal picks its category again: (visible, initial category)
/// before and now.
pub fn should_initialize_category(
    previous: (bool, Option<&str>),
    current: (bool, Option<&str>),
) -> bool {
    current.0 && (!previous.0 || previous.1 != current.1)
}

/// The classics whose Hydra Cloud category is the emulation saves list.
pub fn emulation_save_platform(platform: Option<&str>) -> Option<&'static str> {
    let normalized = platform?.trim().to_lowercase();
    let spaced = |words: &[&str]| contains_spaced(&normalized, words);
    let word = |w: &str| has_word(&normalized, w);
    if spaced(&["playstation", "portable"]) || word("psp") {
        return Some("psp");
    }
    // /playstation\s*[34]|ps[34]/: trophies, no emulation saves
    if spaced(&["playstation", "3"]) || word("ps3") || spaced(&["playstation", "4"]) || word("ps4")
    {
        return None;
    }
    if spaced(&["playstation", "2"]) || word("ps2") {
        return Some("ps2");
    }
    // /playstation(?!\s*(?:[5-9]|vita))/: not the PS5 and later or the Vita
    let first_playstation = normalized.match_indices("playstation").any(|(at, word)| {
        let rest = normalized[at + word.len()..].trim_start();
        !(rest.starts_with(|c: char| ('5'..='9').contains(&c)) || rest.starts_with("vita"))
    });
    if first_playstation || word("ps1") || word("psx") {
        return Some("ps1");
    }
    if spaced(&["game", "cube"]) {
        return Some("gamecube");
    }
    // /^(nintendo\s+)?wii$/
    let wii = normalized
        .strip_prefix("nintendo")
        .filter(|rest| rest.starts_with(char::is_whitespace))
        .map(str::trim_start)
        .unwrap_or(&normalized);
    if wii == "wii" {
        return Some("wii");
    }
    None
}

/// The RetroArch platform of a game's platform name.
pub fn retroarch_platform(platform: Option<&str>) -> Option<&'static str> {
    let p = platform?.to_lowercase();
    let word = |w: &str| has_word(&p, w);
    if contains_spaced(&p, &["game", "boy", "advance"]) || word("gba") {
        return Some("gba");
    }
    if contains_spaced(&p, &["game", "boy", "color"]) || word("gbc") {
        return Some("gbc");
    }
    if contains_spaced(&p, &["game", "boy"]) || word("gb") {
        return Some("gb");
    }
    if contains_spaced(&p, &["nintendo", "64"]) || word("n64") {
        return Some("n64");
    }
    if contains_spaced(&p, &["super", "nintendo"]) || word("snes") {
        return Some("snes");
    }
    if contains_spaced(&p, &["nintendo", "entertainment", "system"])
        || word("nes")
        || word("famicom")
    {
        return Some("nes");
    }
    None
}

/// The emulator whose saves Hydra Cloud keeps for a LaunchBox game:
/// `rpcs3`, `shadps4` or `retroarch`.
pub fn cloud_save_emulator_provider(shop: &str, platform: Option<&str>) -> Option<&'static str> {
    let platform = platform.filter(|p| !p.is_empty())?;
    if shop != "launchbox" {
        return None;
    }
    let p = platform.to_lowercase();
    if contains_spaced(&p, &["playstation", "3"]) || has_word(&p, "ps3") {
        return Some("rpcs3");
    }
    if contains_spaced(&p, &["playstation", "4"]) || has_word(&p, "ps4") {
        return Some("shadps4");
    }
    retroarch_platform(Some(platform)).map(|_| "retroarch")
}

/// `/a\s*b\s*c/`: the words in order, with only whitespace between them.
fn contains_spaced(text: &str, words: &[&str]) -> bool {
    let Some((first, rest)) = words.split_first() else {
        return true;
    };
    text.match_indices(first).any(|(start, _)| {
        let mut tail = &text[start + first.len()..];
        rest.iter().all(|word| {
            tail = tail.trim_start();
            match tail.strip_prefix(word) {
                Some(after) => {
                    tail = after;
                    true
                }
                None => false,
            }
        })
    })
}

/// `/\bword\b/` for an ASCII word.
fn has_word(text: &str, word: &str) -> bool {
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.match_indices(word).any(|(start, _)| {
        let before = text[..start].chars().next_back();
        let after = text[start + word.len()..].chars().next();
        !before.is_some_and(is_word) && !after.is_some_and(is_word)
    })
}
