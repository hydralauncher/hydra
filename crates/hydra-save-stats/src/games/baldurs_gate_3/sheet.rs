//! Character sheet parts of the NewAge store: level-up choices, prepared
//! spells and action resources.
//!
//! Level-up choices (bg3-newage `levelup.py`, MIT): each level-up record
//! points at seven ranges of selector pointers, in order ability increase,
//! racial bonus, skills, expertise, spells, passives, equipment. A selector
//! starts with a pointer to its info (the selector id string view sits 16
//! bytes in), a 16-byte list GUID and the range of picks. Ability and skill
//! picks point at enum values (i64); spell, passive and equipment picks are
//! 16-byte string views. Racial bonuses add a range of i32 amounts at 40;
//! spell and passive selectors add a range of 32-byte swaps (old, new view).
//!
//! Prepared spells (bg3-newage `spells.py`): `SpellBookPrepares` starts with
//! a range of 24-byte records whose first field is the name view.
//!
//! Action resources: `action_resources.v1.Component` is a range of 64-byte
//! entries {resource GUID, i32 level, i32, f64 amount, f64 max, u16
//! replenish type, u16, ...}. Read from the corpus: resource GUIDs match
//! `ActionResourceDefinitions` ids, spell slots carry their level, and the
//! u16 after the replenish type is 0 or 1 (unknown, not exported).

use crate::bytes::{i32_le, u16_le, u64_le};
use crate::formats::lsf;

use super::document::{
    Ability, AbilityBonus, ActionResource, ChoiceKind, LevelUpChoice, RawId, Refill, Skill, Swap,
};
use super::newage::NewAge;
use super::tables;

const EMPTY: u64 = u64::MAX;
const KINDS: [ChoiceKind; 7] = [
    ChoiceKind::AbilityIncrease,
    ChoiceKind::RacialBonus,
    ChoiceKind::Skill,
    ChoiceKind::Expertise,
    ChoiceKind::Spell,
    ChoiceKind::Passive,
    ChoiceKind::Equipment,
];
/// Skill ids are positions in this list (bg3-newage `SKILL_IDS`).
const SKILLS: [Skill; 18] = [
    Skill::Deception,
    Skill::Intimidation,
    Skill::Performance,
    Skill::Persuasion,
    Skill::Acrobatics,
    Skill::SleightOfHand,
    Skill::Stealth,
    Skill::Arcana,
    Skill::History,
    Skill::Investigation,
    Skill::Nature,
    Skill::Religion,
    Skill::Athletics,
    Skill::AnimalHandling,
    Skill::Insight,
    Skill::Medicine,
    Skill::Perception,
    Skill::Survival,
];
/// Actions every character has; listing them adds nothing (bg3-newage).
const BASIC_ACTIONS: [&str; 13] = [
    "Projectile_Jump",
    "Target_Dip",
    "Shout_Hide",
    "Target_Shove",
    "Throw_Throw",
    "Throw_ImprovisedWeapon",
    "Shout_Dash",
    "Target_Help",
    "Shout_Disengage",
    "Target_MainHandAttack",
    "Projectile_MainHandAttack",
    "Target_OffhandAttack",
    "Projectile_OffhandAttack",
];
const MAX_PICKS: usize = 64;

pub fn skill(id: i64) -> Option<Skill> {
    usize::try_from(id)
        .ok()
        .and_then(|index| SKILLS.get(index))
        .copied()
}

/// Ability ids start at 1 (0 means none).
fn ability(id: i64) -> Option<Ability> {
    Some(match id {
        1 => Ability::Strength,
        2 => Ability::Dexterity,
        3 => Ability::Constitution,
        4 => Ability::Intelligence,
        5 => Ability::Wisdom,
        6 => Ability::Charisma,
        _ => return None,
    })
}

fn is_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 128
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// The choices of one level-up record (96 bytes; selectors pointer at 72).
pub fn choices(store: &NewAge, record: &[u8]) -> Vec<LevelUpChoice> {
    let Some(pointer) = u64_le(record, 72).filter(|&pointer| pointer != EMPTY) else {
        return Vec::new();
    };
    let Some(ranges) = store.read(pointer, 16 * KINDS.len()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (index, kind) in KINDS.into_iter().enumerate() {
        for selector in store.range_at(ranges, index * 16, 8).into_iter().take(32) {
            let Some(selector) = u64_le(selector, 0) else {
                continue;
            };
            if let Some(choice) = read_selector(store, kind, selector)
                && out.len() < 64
            {
                out.push(choice);
            }
        }
    }
    out
}

fn read_selector(store: &NewAge, kind: ChoiceKind, pointer: u64) -> Option<LevelUpChoice> {
    let with_extra = matches!(
        kind,
        ChoiceKind::RacialBonus | ChoiceKind::Spell | ChoiceKind::Passive
    );
    let raw = store.read(pointer, if with_extra { 56 } else { 40 })?;
    let selector = u64_le(raw, 0)
        .and_then(|info| store.read(info, 32))
        .and_then(|info| store.string_at(info, 16))
        .map(str::trim)
        .filter(|id| is_id(id) && id.len() <= 64)
        .map(str::to_owned);
    let picks = store.range_at(
        raw,
        24,
        if matches!(
            kind,
            ChoiceKind::Spell | ChoiceKind::Passive | ChoiceKind::Equipment
        ) {
            16
        } else {
            8
        },
    );
    let enum_values = || -> Vec<i64> {
        picks
            .iter()
            .take(MAX_PICKS)
            .filter_map(|slot| u64_le(slot, 0))
            .filter_map(|value| store.read(value, 8))
            .filter_map(|value| u64_le(value, 0))
            .map(|value| value as i64)
            .collect()
    };
    let mut choice = LevelUpChoice {
        kind,
        selector,
        abilities: Vec::new(),
        skills: Vec::new(),
        picks: Vec::new(),
        swaps: Vec::new(),
    };
    match kind {
        ChoiceKind::AbilityIncrease => {
            // Each pick is +1; two picks of one ability make +2.
            for id in enum_values() {
                let Some(ability) = ability(id) else {
                    continue;
                };
                match choice
                    .abilities
                    .iter_mut()
                    .find(|bonus| bonus.ability == ability)
                {
                    Some(bonus) => bonus.amount += 1,
                    None => choice.abilities.push(AbilityBonus { ability, amount: 1 }),
                }
            }
        }
        ChoiceKind::RacialBonus => {
            let amounts: Vec<i64> = store
                .range_at(raw, 40, 4)
                .into_iter()
                .filter_map(|amount| i32_le(amount, 0))
                .map(i64::from)
                .collect();
            for (id, amount) in enum_values().into_iter().zip(amounts) {
                if let Some(ability) = ability(id) {
                    choice.abilities.push(AbilityBonus { ability, amount });
                }
            }
        }
        ChoiceKind::Skill | ChoiceKind::Expertise => {
            choice.skills = enum_values().into_iter().filter_map(skill).collect();
            choice.skills.sort();
            choice.skills.dedup();
        }
        ChoiceKind::Spell | ChoiceKind::Passive | ChoiceKind::Equipment => {
            choice.picks = picks
                .iter()
                .take(MAX_PICKS)
                .filter_map(|view| store.string_at(view, 0))
                .filter(|name| is_id(name))
                .map(str::to_owned)
                .collect();
            if kind != ChoiceKind::Equipment {
                for pair in store.range_at(raw, 40, 32).into_iter().take(32) {
                    let from = store.string_at(pair, 0).filter(|name| is_id(name));
                    let to = store.string_at(pair, 16).filter(|name| is_id(name));
                    // A swap the player declined is two empty names.
                    if let (Some(from), Some(to)) = (from, to) {
                        choice.swaps.push(Swap {
                            from: from.to_owned(),
                            to: to.to_owned(),
                        });
                    }
                }
            }
        }
    }
    choice.abilities.truncate(32);
    let empty = choice.abilities.is_empty()
        && choice.skills.is_empty()
        && choice.picks.is_empty()
        && choice.swaps.is_empty();
    (!empty).then_some(choice)
}

/// Spells and actions usable now, sorted, basic actions left out.
pub fn prepared_spells(store: &NewAge, raw: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = store
        .range_at(raw, 0, 24)
        .into_iter()
        .take(4096)
        .filter_map(|record| store.string_at(record, 0))
        .filter(|name| is_id(name) && !BASIC_ACTIONS.contains(name))
        .map(str::to_owned)
        .collect();
    out.sort();
    out.dedup();
    out.truncate(1024);
    out
}

pub fn resources(store: &NewAge, raw: &[u8]) -> Vec<ActionResource> {
    store
        .range_at(raw, 0, 64)
        .into_iter()
        .take(256)
        .filter_map(|entry| {
            let guid: [u8; 16] = entry.get(..16)?.try_into().ok()?;
            let id = lsf::uuid_string(&guid);
            let amount = f64::from_le_bytes(entry.get(24..32)?.try_into().ok()?);
            let max = f64::from_le_bytes(entry.get(32..40)?.try_into().ok()?);
            if !amount.is_finite() || !max.is_finite() {
                return None;
            }
            let replenish = u16_le(entry, 40)?;
            Some(ActionResource {
                resource: RawId {
                    name: tables::action_resource_name(&id).map(str::to_owned),
                    id,
                },
                level: i64::from(i32_le(entry, 16)?),
                amount,
                max,
                refill: match replenish {
                    2 => Some(Refill::Turn),
                    8 => Some(Refill::LongRest),
                    16 => Some(Refill::ShortRest),
                    _ => None,
                },
                replenish: i64::from(replenish),
            })
        })
        .collect()
}
