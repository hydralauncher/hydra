//! Terraria (Steam 105600). The snapshot is the game's save folder:
//!
//! - `Players/<name>.plr`: one character each, AES-128-CBC with a fixed public key (`player.rs`).
//! - `Players/<name>/<world>.map`: what that character revealed of each world (`map.rs`).
//! - `Worlds/<name>.wld`: one world each, a sectioned binary with an offset table (`world.rs`).
//! - `achievements.dat`: non-Steam and tModLoader achievements, AES + BSON (`achievements.rs`).
//!   The Steam build's `achievements-steam.dat` is keyed by the account's SteamID: counted only.
//! - `.bak` files are the game's copy of the previous save and are skipped; tModLoader's
//!   `.tplr`/`.twld`/`.tmap` side files (gzip NBT with mod data) are counted, not read. Vanilla-format
//!   `.plr`/`.wld`/`.map` files in tModLoader's folders are read and flagged `tmodloader`.
//!
//! There is no checksum or signature in any of them. The document reports what the game itself
//! validates on load: the player's PKCS#7 padding, the world's section offsets and its footer.
//!
//! Sources (facts only, no code copied):
//! - TEdit (github.com/TEdit/Terraria-Map-Editor, MS-PL): `PlayerFile.cs`, `World.FileV2.cs`,
//!   `TileEntity.cs`, `Bestiary.cs`, `CreativePowers.cs` for field order and version gates;
//!   `versions.json` for release numbers; `docs/architecture/world-property-ranges.md` for
//!   value ranges.
//! - The decompiled 1.4.5.8 game (github.com/11NU0/Terraria-1.4.5.8-decomp-recomp, no license):
//!   `Player.Serialize`/`Deserialize`, `WorldFile`, `MapHelper.LoadMapVersion2`,
//!   `BannerSystem`, `NPCKillsTracker`, `ItemsSacrificedUnlocksTracker`,
//!   `CreativePowerManager` and the tile entity classes, for gates, caps and id constants;
//!   `WorldFile.LoadWorldTiles`, `WorldGen.AddUpAlignmentCounts`/`CountTiles` and `TileID.Sets`
//!   for the tile grid and biome shares; `BannerSystem.BannerToItem` for banner names;
//!   `Player.Deserialize` and the equipment code for what each slot holds.
//! - The Terraria Wiki ID lists (terraria.wiki.gg, CC BY-SA 3.0, id-to-name facts only) for item,
//!   prefix, buff, tile and wall names (`names.rs`, generated).

mod achievements;
mod map;
mod names;
mod net;
mod player;
mod tables;
mod tiles;
mod world;

use serde::Serialize;
use serde_json::Value;

use crate::Game;
use crate::bytes::Reader;
use crate::source::{MAX_READ_BYTES, SaveFile};

use self::achievements::Achievements;
use self::map::MapStats;
use self::player::Player;
use self::world::World;

pub const GAME: Game = Game {
    slug: "terraria",
    contract_version: 1,
    steam_app_ids: &["105600"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Longest string read from any file; names, seeds and keys are far shorter.
pub const MAX_TEXT: usize = 1024;
const MAX_PLAYERS: usize = 1000;
const MAX_WORLDS: usize = 1000;
const MAX_MAPS: usize = 2000;
const MAX_ACHIEVEMENT_FILES: usize = 100;
/// A map file is a few MiB at most for a large world.
const MAX_MAP_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    pub players: Vec<Player>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    pub worlds: Vec<World>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 100)))]
    pub achievements: Vec<Achievements>,
    /// Map files whose character file is not in the snapshot (usually a deleted character).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 2000)))]
    pub orphan_maps: Vec<MapStats>,
    pub files: Files,
}

/// Files seen but not turned into a player or world.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Files {
    /// The game's `.bak` copies of the previous save.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub backups: u32,
    /// tModLoader `.tplr`/`.twld`/`.tmap`/`.tmod` mod data.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub tmodloader: u32,
    /// Steam's `achievements-steam.dat`, encrypted with a per-account key.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub steam_achievements: u32,
    /// `.plr`, `.wld`, `.map` or `achievements.dat` files that did not decode.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100_000)))]
    pub unreadable: u32,
}

/// One item stack in a slot. Empty slots are left out.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Index in the game's array for this container.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4095)))]
    pub slot: u16,
    /// What the slot is for, from the game's equipment and inventory layout.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = SLOT_KINDS)))]
    pub kind: Option<&'static str>,
    /// Row in the container's grid, top row 0 (the hotbar is row 0 of the inventory; banks are
    /// 10 x 4; coins and ammo are each one column of four).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub row: Option<u8>,
    /// Column in the container's grid, left column 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub column: Option<u8>,
    /// `ItemID`; 6195 is the last item of 1.4.5/1.4.6.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 6195)))]
    pub id: i32,
    /// English name from the Terraria Wiki item list.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 100)))]
    pub name: Option<&'static str>,
    /// Absent for equipment slots, which hold one item.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 9999)))]
    pub stack: Option<i32>,
    /// `PrefixID` (reforge), 0 to 97.
    #[serde(skip_serializing_if = "is_zero")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 97)))]
    pub prefix: u8,
    /// English prefix name, such as "Legendary".
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 32)))]
    pub prefix_name: Option<&'static str>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub favorited: bool,
}

/// Every `Item.kind` value.
#[cfg(feature = "schemas")]
const SLOT_KINDS: [&str; 26] = [
    "hotbar",
    "main",
    "coin",
    "ammo",
    "head",
    "body",
    "legs",
    "accessory",
    "vanity_head",
    "vanity_body",
    "vanity_legs",
    "vanity_accessory",
    "head_dye",
    "body_dye",
    "legs_dye",
    "accessory_dye",
    "pet",
    "light_pet",
    "minecart",
    "mount",
    "hook",
    "pet_dye",
    "light_pet_dye",
    "minecart_dye",
    "mount_dye",
    "hook_dye",
];

/// `Player.armor`: 0-2 armor, 3-9 accessories (8 is the Demon Heart slot, 9 the Master Mode
/// slot), 10-12 vanity armor, 13-19 vanity accessories.
pub const ARMOR_KINDS: [&str; 20] = [
    "head",
    "body",
    "legs",
    "accessory",
    "accessory",
    "accessory",
    "accessory",
    "accessory",
    "accessory",
    "accessory",
    "vanity_head",
    "vanity_body",
    "vanity_legs",
    "vanity_accessory",
    "vanity_accessory",
    "vanity_accessory",
    "vanity_accessory",
    "vanity_accessory",
    "vanity_accessory",
    "vanity_accessory",
];

/// `Player.dye`: slot n colors armor slots n and n + 10.
pub const DYE_KINDS: [&str; 10] = [
    "head_dye",
    "body_dye",
    "legs_dye",
    "accessory_dye",
    "accessory_dye",
    "accessory_dye",
    "accessory_dye",
    "accessory_dye",
    "accessory_dye",
    "accessory_dye",
];

/// `Player.miscEquips`, in the order the game reads them (pet buff, light pet buff,
/// `MountID.Sets.Cart`, mount, `Main.projHook`).
pub const MISC_KINDS: [&str; 5] = ["pet", "light_pet", "minecart", "mount", "hook"];
pub const MISC_DYE_KINDS: [&str; 5] = [
    "pet_dye",
    "light_pet_dye",
    "minecart_dye",
    "mount_dye",
    "hook_dye",
];

/// Width of every item grid: inventory, banks and chests.
pub const GRID_WIDTH: u16 = 10;

impl Item {
    fn new(slot: u16, id: i32, stack: Option<i32>, prefix: u8, favorited: bool) -> Item {
        Item {
            slot,
            kind: None,
            row: None,
            column: None,
            id,
            name: names::item(id),
            stack,
            prefix,
            prefix_name: names::prefix(prefix),
            favorited,
        }
    }

    fn filter_empty(self) -> Option<Item> {
        (self.id != 0).then_some(self)
    }

    /// Labels the slot from a layout table indexed by slot.
    fn with_kind(mut self, kinds: &[&'static str]) -> Item {
        self.kind = kinds.get(usize::from(self.slot)).copied();
        self
    }

    /// Places the slot in a grid `GRID_WIDTH` wide.
    fn in_grid(mut self) -> Item {
        self.row = u8::try_from(self.slot / GRID_WIDTH).ok();
        self.column = u8::try_from(self.slot % GRID_WIDTH).ok();
        self
    }

    /// `Player.inventory`: 0-9 hotbar, 10-49 main grid (10 x 5 with the hotbar on top),
    /// 50-53 coins and 54-57 ammo, each a column of four.
    fn in_inventory(mut self) -> Item {
        let (kind, row, column) = match self.slot {
            0..=9 => ("hotbar", 0, self.slot),
            10..=49 => ("main", self.slot / GRID_WIDTH, self.slot % GRID_WIDTH),
            50..=53 => ("coin", self.slot - 50, 0),
            54..=57 => ("ammo", self.slot - 54, 0),
            _ => return self,
        };
        self.kind = Some(kind);
        self.row = u8::try_from(row).ok();
        self.column = u8::try_from(column).ok();
        self
    }
}

fn is_zero(value: &u8) -> bool {
    *value == 0
}

/// A raw game id with a name when the document knows one.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Named {
    pub id: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub name: Option<&'static str>,
}

/// Reads `count` slots and keeps the non-empty ones.
fn item_list(
    r: &mut Reader,
    count: u16,
    mut read: impl FnMut(&mut Reader, u16) -> Option<Item>,
) -> Option<Vec<Item>> {
    let mut items = Vec::new();
    for slot in 0..count {
        if let Some(item) = read(r, slot)?.filter_empty() {
            items.push(item);
        }
    }
    Some(items)
}

#[derive(PartialEq)]
enum Kind {
    Player,
    World,
    Map,
    Achievements,
    SteamAchievements,
    Backup,
    TModLoader,
    Other,
}

fn kind(file: &SaveFile) -> Kind {
    let name = file.file_name().to_ascii_lowercase();
    if name.ends_with(".bak") || name.ends_with(".bak2") {
        Kind::Backup
    } else if name.ends_with(".plr") {
        Kind::Player
    } else if name.ends_with(".wld") {
        Kind::World
    } else if name.ends_with(".map") {
        Kind::Map
    } else if name == "achievements.dat" {
        Kind::Achievements
    } else if name == "achievements-steam.dat" {
        Kind::SteamAchievements
    } else if [".tplr", ".twld", ".tmap", ".tmod"]
        .iter()
        .any(|extension| name.ends_with(extension))
    {
        Kind::TModLoader
    } else {
        Kind::Other
    }
}

/// Where a file sits: the save location template plus the path below it.
fn full_path(file: &SaveFile) -> String {
    format!("{}/{}", file.raw_path, file.relative_path)
}

/// tModLoader keeps its own `tModLoader/Players` and `tModLoader/Worlds` folders.
fn is_tmodloader(file: &SaveFile) -> bool {
    full_path(file).to_ascii_lowercase().contains("tmodloader/")
}

fn parse(files: &[SaveFile]) -> Option<Value> {
    let mut sorted: Vec<&SaveFile> = files.iter().collect();
    sorted.sort_by_cached_key(|file| full_path(file));

    let mut counts = Files::default();
    let mut players: Vec<(String, Player)> = Vec::new();
    let mut worlds = Vec::new();
    let mut maps: Vec<(String, MapStats)> = Vec::new();
    let mut achievements = Vec::new();
    let mut orphan_maps = Vec::new();
    for file in sorted {
        match kind(file) {
            Kind::Backup => counts.backups += 1,
            Kind::TModLoader => counts.tmodloader += 1,
            Kind::SteamAchievements => counts.steam_achievements += 1,
            Kind::Achievements if achievements.len() < MAX_ACHIEVEMENT_FILES => {
                let read = file
                    .read_prefix(achievements::MAX_ACHIEVEMENT_BYTES)
                    .ok()
                    .and_then(|bytes| {
                        achievements::read(&bytes, file.relative_path.clone(), file.modified_at_ms)
                    });
                match read {
                    Some(mut read) => {
                        read.tmodloader = is_tmodloader(file);
                        achievements.push(read);
                    }
                    None => counts.unreadable += 1,
                }
            }
            Kind::Other => {}
            Kind::Player if players.len() < MAX_PLAYERS => {
                let read = file
                    .read_prefix(player::MAX_PLAYER_BYTES)
                    .ok()
                    .and_then(|bytes| {
                        player::read(&bytes, file.relative_path.clone(), file.modified_at_ms)
                    });
                match read {
                    Some(mut player) => {
                        player.tmodloader = is_tmodloader(file);
                        players.push((full_path(file), player));
                    }
                    None => counts.unreadable += 1,
                }
            }
            Kind::World if worlds.len() < MAX_WORLDS => {
                let read = file.read().ok().and_then(|bytes| {
                    let whole = (bytes.len() as u64) == file.size && file.size <= MAX_READ_BYTES;
                    world::read(
                        &bytes,
                        whole,
                        file.relative_path.clone(),
                        file.modified_at_ms,
                    )
                });
                match read {
                    Some(mut world) => {
                        world.tmodloader = is_tmodloader(file);
                        worlds.push(world);
                    }
                    None => counts.unreadable += 1,
                }
            }
            Kind::Map if maps.len() < MAX_MAPS => {
                let read = file.read_prefix(MAX_MAP_BYTES).ok().and_then(|bytes| {
                    map::read(&bytes, file.relative_path.clone(), file.modified_at_ms)
                });
                match read {
                    Some(stats) => maps.push((full_path(file), stats)),
                    None => counts.unreadable += 1,
                }
            }
            _ => {}
        }
    }
    // A map belongs to the character whose file name matches the map's folder.
    for (path, stats) in maps {
        let owner = path
            .rsplit_once('/')
            .map(|(dir, _)| format!("{dir}.plr"))
            .and_then(|plr| {
                players
                    .iter_mut()
                    .find(|(player_path, _)| player_path.eq_ignore_ascii_case(&plr))
            });
        match owner {
            Some((_, player)) => player.maps.push(stats),
            None => orphan_maps.push(stats),
        }
    }
    if players.is_empty() && worlds.is_empty() && achievements.is_empty() {
        return None;
    }
    let document = Document {
        players: players.into_iter().map(|(_, player)| player).collect(),
        worlds,
        achievements,
        orphan_maps,
        files: counts,
    };
    serde_json::to_value(document).ok()
}
