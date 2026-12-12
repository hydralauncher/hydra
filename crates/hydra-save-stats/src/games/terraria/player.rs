//! `Players/<name>.plr`: AES-128-CBC with key and IV both the UTF-16LE bytes of `h3y_gUyZ`,
//! PKCS#7 padded, around `Player.Serialize`. Field order and version gates follow
//! `Player.Deserialize` (TEdit `PlayerFile.cs` and the decompiled 1.4.5.8 game).

use serde::Serialize;

use crate::bytes::Reader;
use crate::formats::aes::Aes128Decryptor;

use super::map::MapStats;
use super::names;
use super::net::{self, FILE_TYPE_PLAYER};
use super::tables::{coin_value, game_version};
use super::{ARMOR_KINDS, DYE_KINDS, Item, MAX_TEXT, MISC_DYE_KINDS, MISC_KINDS, item_list};

/// `Encoding.Unicode.GetBytes("h3y_gUyZ")`, used as both key and IV.
const KEY: [u8; 16] = *b"h\x003\x00y\x00_\x00g\x00U\x00y\x00Z\x00";
const AES: Aes128Decryptor = Aes128Decryptor::new(&KEY);
/// Real players are a few hundred KiB at most.
pub const MAX_PLAYER_BYTES: u64 = 16 * 1024 * 1024;
const TICKS_PER_SECOND: i64 = 10_000_000;
const MAX_RESEARCH: usize = 8192;
const MAX_DIALOGUES: usize = 4096;
const MAX_REFUNDS: usize = 4096;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Player {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// The game's own save time (`lastTimePlayerWasSaved`, UTC).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_300_000_000_000i64, max = 8_640_000_000_000_000i64))
    )]
    pub saved_at_ms: Option<i64>,
    /// File format release (`Main.curRelease` of the version that wrote it).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1000)))]
    pub release: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^1\.[0-9.]{1,12}$")))]
    pub game_version: Option<&'static str>,
    /// Starred in the character list.
    pub favorite: bool,
    /// Saved by tModLoader (its own folder); items and stats may come from mods.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tmodloader: bool,
    /// The character name the player typed (game limit 20 characters).
    #[cfg_attr(feature = "schemas", schemars(length(max = 20)))]
    pub name: String,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["classic", "mediumcore", "hardcore", "journey"])))]
    pub difficulty: &'static str,
    /// Time played with this character, from the save.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 504_576_000)))]
    pub play_time_seconds: i64,
    /// PvP team, 0 (none) to 5.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub team: Option<u8>,
    pub stats: Stats,
    pub upgrades: Upgrades,
    pub progress: Progress,
    pub appearance: Appearance,
    pub coins: Coins,
    #[cfg_attr(feature = "schemas", schemars(length(max = 20)))]
    pub armor: Vec<Item>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 10)))]
    pub dyes: Vec<Item>,
    /// Pet, light pet, minecart, mount and hook slots, 0 to 4.
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub misc_equips: Vec<Item>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 5)))]
    pub misc_dyes: Vec<Item>,
    /// Slots 0-49 are the inventory, 50-53 coins, 54-57 ammo.
    #[cfg_attr(feature = "schemas", schemars(length(max = 58)))]
    pub inventory: Vec<Item>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 40)))]
    pub piggy_bank: Vec<Item>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 40)))]
    pub safe: Vec<Item>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 40)))]
    pub defenders_forge: Vec<Item>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 40)))]
    pub void_vault: Vec<Item>,
    /// `voidVaultInfo` bits: bit 0 is the Void Bag pulling pickups in.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub void_vault_flags: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loadouts: Option<Loadouts>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 44)))]
    pub buffs: Vec<Buff>,
    /// Beds the player slept in, one per world (game cap 200).
    #[cfg_attr(feature = "schemas", schemars(length(max = 200)))]
    pub spawn_points: Vec<SpawnPoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub journey: Option<Journey>,
    /// Items held in the cursor, the research slot, the Guide slot and the reforge slot.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub temporary_items: Vec<TemporaryItem>,
    /// Crafting ingredients the game owes back after a crash (1.4.5+).
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub crafting_refunds: Vec<Item>,
    /// Keys of one-time NPC dialogues already shown (1.4.5+).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 4096), inner(length(max = 200)))
    )]
    pub one_time_dialogues_seen: Vec<String>,
    /// Map exploration of every world this character has a map file for.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    pub maps: Vec<MapStats>,
    pub integrity: PlayerIntegrity,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    /// Current life when saved; buffs and accessories can raise it past the 500 base cap.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2000)))]
    pub life: i32,
    /// Base max life: 100 + 20 per Life Crystal (15) + 5 per Life Fruit (20), at most 500.
    /// Hardcore deaths in a Constant + 10th-anniversary world take 60 off, down to 0.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 500)))]
    pub life_max: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 400)))]
    pub mana: i32,
    /// Base max mana: 20 + 20 per Mana Crystal (9), at most 200.
    #[cfg_attr(feature = "schemas", schemars(range(min = 20, max = 200)))]
    pub mana_max: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub life_crystals_used: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub life_fruits_used: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub mana_crystals_used: i32,
}

/// One-time permanent consumables and unlocks.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Upgrades {
    /// Demon Heart: the extra accessory slot (Expert/Master).
    pub demon_heart: bool,
    pub torch_gods_favor: bool,
    pub biome_torches_enabled: bool,
    pub artisan_loaf: bool,
    pub vital_crystal: bool,
    pub aegis_fruit: bool,
    pub arcane_crystal: bool,
    pub galaxy_pearl: bool,
    pub gummy_worm: bool,
    pub ambrosia: bool,
    /// Minecart Upgrade Kit.
    pub super_cart: bool,
    pub super_cart_enabled: bool,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// Deaths outside PvP (1.4.4+).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub deaths_pve: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub deaths_pvp: Option<i32>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub angler_quests_finished: i32,
    /// Golf score accumulated for the Golfer's rewards, capped by the game at 1,000,000,000.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1_000_000_000)))]
    pub golfer_score: i32,
    /// Tavernkeep quest log; the first Defender Medals hand-out sets it.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub bartender_quest_log: i32,
    /// Beat the Old One's Army on any tier.
    pub defeated_old_ones_army: bool,
    /// Uncollected Tax Collector money in copper; 25 gold cap, doubled in 10th anniversary worlds.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 500_000)))]
    pub tax_money_copper: i32,
    pub dead: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 60_000)))]
    pub respawn_timer_ticks: Option<i32>,
    pub hotbar_locked: bool,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Appearance {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 227)))]
    pub hair: i32,
    pub hair_dye: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skin_variant: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_variant: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_pitch: Option<f32>,
    /// Hair, skin, eye, shirt, undershirt, pants and shoe colors as `rrggbb`.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 7), inner(regex(pattern = r"^[0-9a-f]{6}$")))
    )]
    pub colors: Vec<String>,
    /// Bit per armor/accessory slot whose visual is hidden.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1023)))]
    pub hidden_accessories: u16,
    pub hide_misc: u8,
}

/// Coin value in copper (1 platinum = 1,000,000) per storage.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Coins {
    // A slot holds at most 9999 Platinum Coins (9,999,000,000 copper): 58 inventory slots,
    // 40 per bank.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 579_942_000_000i64))
    )]
    pub inventory: i64,
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 399_960_000_000i64))
    )]
    pub piggy_bank: i64,
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 399_960_000_000i64))
    )]
    pub safe: i64,
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 399_960_000_000i64))
    )]
    pub defenders_forge: i64,
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 399_960_000_000i64))
    )]
    pub void_vault: i64,
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 2_179_782_000_000i64))
    )]
    pub total: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Loadouts {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub current: i32,
    /// The three equipment loadouts as stored; the active one's gear is in `armor`/`dyes`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub sets: Vec<Loadout>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Loadout {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub index: u8,
    #[cfg_attr(feature = "schemas", schemars(length(max = 20)))]
    pub armor: Vec<Item>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 10)))]
    pub dyes: Vec<Item>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1023)))]
    pub hidden_accessories: u16,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Buff {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 400)))]
    pub id: i32,
    /// English name from the Terraria Wiki buff list.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    /// Remaining time in game ticks (60 per second).
    pub time_ticks: i32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SpawnPoint {
    pub world_id: i32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub world_name: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8400)))]
    pub x: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2400)))]
    pub y: i32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Journey {
    /// Items with any research progress.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8192)))]
    pub researched_items: u32,
    /// Sum of all research counts.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 81_920_000)))]
    pub research_total: u64,
    /// Research progress per item, by the item's internal name (`ItemID` field name).
    #[cfg_attr(feature = "schemas", schemars(length(max = 8192)))]
    pub research: Vec<Research>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub godmode: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub far_placement: Option<bool>,
    /// Enemy spawn rate slider, 0 to 1 (0.5 is normal).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1)))]
    pub spawn_rate: Option<f32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Research {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 100)))]
    pub item: String,
    /// `ItemID` of the internal name, when it is a vanilla item.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 6195)))]
    pub id: Option<i32>,
    /// English name from the Terraria Wiki item list.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 100)))]
    pub name: Option<&'static str>,
    /// Items sacrificed, capped by the game at the item's research need (at most 9999).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub count: i32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TemporaryItem {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["cursor", "research", "guide", "reforge"])))]
    pub slot: &'static str,
    pub item: Item,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlayerIntegrity {
    /// PKCS#7 padding checked out after decryption (a wrong key or a cut file breaks it).
    pub padding_valid: bool,
    /// Every field up to the end of the known layout was read.
    pub fully_read: bool,
    /// Bytes left after the last known field (a newer release or an edited file).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16_777_216)))]
    pub trailing_bytes: u32,
    /// The file's release is newer than the layouts this parser knows.
    pub newer_than_known: bool,
}

/// Newest release whose player layout is known.
const KNOWN_RELEASE: u32 = 329;

pub fn read(bytes: &[u8], file: String, modified: Option<i64>) -> Option<Player> {
    let (data, padding_valid) = net::decrypt(&AES, &KEY, bytes)?;
    let mut r = Reader::new(&data);
    let release = u32::try_from(r.i32()?)
        .ok()
        .filter(|v| (1..=1000).contains(v))?;
    // The player's metadata revision is never incremented by the game, so only the flag is kept.
    let mut favorite = false;
    if release >= 135 {
        let meta = net::metadata(&mut r)?;
        if meta.file_type != FILE_TYPE_PLAYER {
            return None;
        }
        favorite = meta.favorite;
    }
    let name = net::string(&mut r, MAX_TEXT)?;
    let mut player = Player {
        file,
        file_modified_at_ms: modified,
        saved_at_ms: None,
        release,
        game_version: game_version(release),
        favorite,
        tmodloader: false,
        name,
        difficulty: "classic",
        play_time_seconds: 0,
        team: None,
        stats: Stats::default(),
        upgrades: Upgrades::default(),
        progress: Progress::default(),
        appearance: Appearance::default(),
        coins: Coins::default(),
        armor: Vec::new(),
        dyes: Vec::new(),
        misc_equips: Vec::new(),
        misc_dyes: Vec::new(),
        inventory: Vec::new(),
        piggy_bank: Vec::new(),
        safe: Vec::new(),
        defenders_forge: Vec::new(),
        void_vault: Vec::new(),
        void_vault_flags: 0,
        loadouts: None,
        buffs: Vec::new(),
        spawn_points: Vec::new(),
        journey: None,
        temporary_items: Vec::new(),
        crafting_refunds: Vec::new(),
        one_time_dialogues_seen: Vec::new(),
        maps: Vec::new(),
        integrity: PlayerIntegrity {
            padding_valid,
            newer_than_known: release > KNOWN_RELEASE,
            ..PlayerIntegrity::default()
        },
    };
    // A file cut short still yields the fields read so far.
    let fully_read = body(&mut r, release, &mut player).is_some();
    player.integrity.fully_read = fully_read;
    if fully_read {
        player.integrity.trailing_bytes = u32::try_from(r.remaining()).unwrap_or(u32::MAX);
    }
    player.coins.total = player.coins.inventory
        + player.coins.piggy_bank
        + player.coins.safe
        + player.coins.defenders_forge
        + player.coins.void_vault;
    Some(player)
}

fn body(r: &mut Reader, v: u32, p: &mut Player) -> Option<()> {
    if v >= 10 {
        let difficulty = if v >= 17 {
            r.u8()?
        } else if net::bool(r)? {
            2
        } else {
            0
        };
        p.difficulty = match difficulty {
            1 => "mediumcore",
            2 => "hardcore",
            3 => "journey",
            _ => "classic",
        };
    }
    if v >= 138 {
        p.play_time_seconds = r.i64()?.max(0) / TICKS_PER_SECOND;
    }
    let a = &mut p.appearance;
    a.hair = r.i32()?;
    if v >= 82 {
        a.hair_dye = r.u8()?;
    }
    if v >= 283 {
        p.team = Some(r.u8()?);
    }
    if v >= 124 {
        a.hidden_accessories = u16::from(r.u8()?) | (u16::from(r.u8()? & 0b11) << 8);
    } else if v >= 83 {
        a.hidden_accessories = u16::from(r.u8()?);
    }
    if v >= 119 {
        a.hide_misc = r.u8()?;
    }
    if v >= 107 {
        a.skin_variant = Some(r.u8()?);
    } else if v > 17 {
        net::bool(r)?;
    }
    let s = &mut p.stats;
    s.life = r.i32()?;
    s.life_max = r.i32()?;
    s.mana = r.i32()?;
    s.mana_max = r.i32()?;
    s.life_crystals_used = ((s.life_max.min(400) - 100) / 20).max(0);
    s.life_fruits_used = ((s.life_max - 400) / 5).max(0);
    s.mana_crystals_used = ((s.mana_max - 20) / 20).max(0);
    let u = &mut p.upgrades;
    if v >= 125 {
        u.demon_heart = net::bool(r)?;
    }
    if v >= 229 {
        u.torch_gods_favor = net::bool(r)?;
        u.biome_torches_enabled = net::bool(r)?;
        if v >= 256 {
            u.artisan_loaf = net::bool(r)?;
        }
        if v >= 324 {
            // Written as false by the game; reserved.
            net::bool(r)?;
        }
        if v >= 260 {
            u.vital_crystal = net::bool(r)?;
            u.aegis_fruit = net::bool(r)?;
            u.arcane_crystal = net::bool(r)?;
            u.galaxy_pearl = net::bool(r)?;
            u.gummy_worm = net::bool(r)?;
            u.ambrosia = net::bool(r)?;
        }
    }
    if v >= 182 {
        p.progress.defeated_old_ones_army = net::bool(r)?;
    }
    if v >= 128 {
        p.progress.tax_money_copper = r.i32()?;
    }
    if v >= 254 {
        p.progress.deaths_pve = Some(r.i32()?);
        p.progress.deaths_pvp = Some(r.i32()?);
    }
    for _ in 0..7 {
        let &[red, green, blue] = r.take(3)? else {
            return None;
        };
        p.appearance
            .colors
            .push(format!("{red:02x}{green:02x}{blue:02x}"));
    }
    if v < 38 {
        // Item names instead of ids; nothing worth reading past here.
        return None;
    }
    equipment(r, v, p)?;
    if v >= 11 {
        let count = if v >= 252 {
            44
        } else if v >= 74 {
            22
        } else {
            10
        };
        for _ in 0..count {
            let id = r.i32()?;
            let time_ticks = r.i32()?;
            if id != 0 {
                p.buffs.push(Buff {
                    id,
                    name: names::buff(id),
                    time_ticks,
                });
            }
        }
    }
    for _ in 0..200 {
        let x = r.i32()?;
        if x == -1 {
            break;
        }
        let y = r.i32()?;
        let world_id = r.i32()?;
        let world_name = net::string(r, MAX_TEXT)?;
        p.spawn_points.push(SpawnPoint {
            world_id,
            world_name,
            x,
            y,
        });
    }
    if v >= 16 {
        p.progress.hotbar_locked = net::bool(r)?;
    }
    if v >= 115 {
        // Info accessory display toggles: UI state only.
        r.skip(13)?;
    }
    if v >= 98 {
        p.progress.angler_quests_finished = r.i32()?;
    }
    if v >= 162 {
        // Gamepad radial bindings.
        r.skip(16)?;
    }
    if v >= 164 {
        // Builder accessory toggles (ruler, actuation, wire visibility): UI state only.
        let count = if v >= 230 {
            12
        } else if v >= 197 {
            11
        } else if v >= 167 {
            10
        } else {
            8
        };
        r.skip(count * 4)?;
    }
    if v >= 181 {
        p.progress.bartender_quest_log = r.i32()?;
    }
    if v >= 200 {
        p.progress.dead = net::bool(r)?;
        if p.progress.dead {
            p.progress.respawn_timer_ticks = Some(r.i32()?.clamp(0, 60_000));
        }
    }
    if v >= 202 {
        p.saved_at_ms = net::date_time_ms(r.i64()?);
    }
    if v >= 206 {
        p.progress.golfer_score = r.i32()?;
    }
    let mut journey = Journey {
        researched_items: 0,
        research_total: 0,
        research: Vec::new(),
        godmode: None,
        far_placement: None,
        spawn_rate: None,
    };
    if v >= 218 {
        if v >= 282 {
            net::bool(r)?;
        }
        let count = usize::try_from(r.i32()?).ok()?;
        for _ in 0..count.min(MAX_RESEARCH) {
            let item = net::string(r, MAX_TEXT)?;
            let count = r.i32()?;
            journey.research_total += u64::try_from(count.max(0)).unwrap_or(0);
            if count > 0 {
                journey.researched_items += 1;
            }
            let id = names::item_by_key(&item);
            journey.research.push(Research {
                id,
                name: id.and_then(names::item),
                item,
                count,
            });
        }
        if count > MAX_RESEARCH {
            return None;
        }
    }
    if v >= 214 {
        let present = r.u8()?;
        for (bit, slot) in ["cursor", "research", "guide", "reforge"]
            .into_iter()
            .enumerate()
        {
            if present & (1 << bit) != 0 {
                let item = stacked_item(r, 0, false)?;
                p.temporary_items.push(TemporaryItem { slot, item });
            }
        }
    }
    if v >= 220 {
        // Per-player Journey powers; the game stops at an id it does not know.
        for _ in 0..64 {
            if !net::bool(r)? {
                break;
            }
            match r.u16()? {
                5 => journey.godmode = Some(net::bool(r)?),
                11 => journey.far_placement = Some(net::bool(r)?),
                14 => journey.spawn_rate = Some(r.f32()?),
                // Only the three powers above carry per-player data.
                _ => break,
            }
        }
    }
    if p.difficulty == "journey" || !journey.research.is_empty() {
        p.journey = Some(journey);
    }
    if v >= 253 {
        let bits = r.u8()?;
        p.upgrades.super_cart = bits & 1 != 0;
        p.upgrades.super_cart_enabled = bits & 2 != 0;
    }
    if v >= 262 {
        let current = r.i32()?.clamp(0, 2);
        let mut sets = Vec::with_capacity(3);
        for index in 0..3u8 {
            let favorite = v >= 322;
            let armor = item_list(r, 20, |r, slot| {
                Some(stacked_item(r, slot, favorite)?.with_kind(&ARMOR_KINDS))
            })?;
            let dyes = item_list(r, 10, |r, slot| {
                Some(stacked_item(r, slot, favorite)?.with_kind(&DYE_KINDS))
            })?;
            let mut hidden = 0u16;
            for bit in 0..10 {
                if net::bool(r)? {
                    hidden |= 1 << bit;
                }
            }
            sets.push(Loadout {
                index,
                armor,
                dyes,
                hidden_accessories: hidden,
            });
        }
        p.loadouts = Some(Loadouts { current, sets });
    }
    if v >= 280 {
        p.appearance.voice_variant = Some(r.u8()?);
    }
    if v >= 281 {
        p.appearance.voice_pitch = Some(r.f32()?).filter(|pitch| pitch.is_finite());
    }
    if v >= 300 {
        let count = usize::try_from(r.i32()?)
            .ok()
            .filter(|&n| n <= MAX_REFUNDS)?;
        for slot in 0..count {
            let item = stacked_item(r, slot as u16, false)?;
            if item.id != 0 {
                p.crafting_refunds.push(item);
            }
        }
    }
    if v >= 310 {
        let count = usize::try_from(r.i32()?)
            .ok()
            .filter(|&n| n <= MAX_DIALOGUES)?;
        for _ in 0..count {
            p.one_time_dialogues_seen.push(net::string(r, MAX_TEXT)?);
        }
    }
    Some(())
}

fn equipment(r: &mut Reader, v: u32, p: &mut Player) -> Option<()> {
    let favorite = v >= 322;
    if v >= 124 {
        p.armor = item_list(r, 20, |r, slot| {
            Some(unstacked_item(r, slot, favorite)?.with_kind(&ARMOR_KINDS))
        })?;
    } else {
        // Before 1.2.4 there were two fewer accessory slots; the game shifts slot 8 on by two.
        let count = if v >= 81 { 16 } else { 11 };
        p.armor = item_list(r, count, |r, slot| {
            let slot = if slot >= 8 { slot + 2 } else { slot };
            Some(unstacked_item(r, slot, false)?.with_kind(&ARMOR_KINDS))
        })?;
    }
    if v >= 47 {
        let count = if v >= 124 {
            10
        } else if v >= 81 {
            8
        } else {
            3
        };
        p.dyes = item_list(r, count, |r, slot| {
            Some(unstacked_item(r, slot, favorite)?.with_kind(&DYE_KINDS))
        })?;
    }
    if v >= 58 {
        p.inventory = item_list(r, 58, |r, slot| {
            Some(stacked_item(r, slot, v >= 114)?.in_inventory())
        })?;
    } else {
        let count = if v >= 15 { 48 } else { 44 };
        // Coins and ammo sat at 40-47 then; the game moves them to 50-57 on load.
        p.inventory = item_list(r, count, |r, slot| {
            let slot = if slot >= 40 { slot + 10 } else { slot };
            Some(stacked_item(r, slot, false)?.in_inventory())
        })?;
    }
    if v >= 117 {
        for slot in 0..5u16 {
            if v < 136 && slot == 1 {
                continue;
            }
            let equip = unstacked_item(r, slot, false)?.with_kind(&MISC_KINDS);
            if let Some(item) = equip.filter_empty() {
                p.misc_equips.push(item);
            }
            let dye = unstacked_item(r, slot, false)?.with_kind(&MISC_DYE_KINDS);
            if let Some(item) = dye.filter_empty() {
                p.misc_dyes.push(item);
            }
        }
    }
    let bank = if v >= 58 { 40 } else { 20 };
    p.piggy_bank = item_list(r, bank, |r, slot| {
        Some(stacked_item(r, slot, false)?.in_grid())
    })?;
    p.safe = item_list(r, bank, |r, slot| {
        Some(stacked_item(r, slot, false)?.in_grid())
    })?;
    if v >= 182 {
        p.defenders_forge = item_list(r, 40, |r, slot| {
            Some(stacked_item(r, slot, false)?.in_grid())
        })?;
    }
    if v >= 198 {
        p.void_vault = item_list(r, 40, |r, slot| {
            Some(stacked_item(r, slot, v >= 255)?.in_grid())
        })?;
    }
    if v >= 199 {
        p.void_vault_flags = r.u8()?;
    }
    let coins = |items: &[Item]| -> i64 {
        items
            .iter()
            .map(|item| coin_value(item.id, i64::from(item.stack.unwrap_or(0))))
            .sum()
    };
    p.coins.inventory = coins(&p.inventory);
    p.coins.piggy_bank = coins(&p.piggy_bank);
    p.coins.safe = coins(&p.safe);
    p.coins.defenders_forge = coins(&p.defenders_forge);
    p.coins.void_vault = coins(&p.void_vault);
    Some(())
}

/// `type`, `prefix`, optional `favorited`: armor, dye and misc slots keep no stack.
fn unstacked_item(r: &mut Reader, slot: u16, favorite: bool) -> Option<Item> {
    let id = r.i32()?;
    let prefix = r.u8()?;
    let favorited = favorite && net::bool(r)?;
    Some(Item::new(slot, id, None, prefix, favorited))
}

/// `type`, `stack`, `prefix`, optional `favorited`.
fn stacked_item(r: &mut Reader, slot: u16, favorite: bool) -> Option<Item> {
    let id = r.i32()?;
    let stack = r.i32()?;
    let prefix = r.u8()?;
    let favorited = favorite && net::bool(r)?;
    Some(Item::new(slot, id, Some(stack), prefix, favorited))
}
