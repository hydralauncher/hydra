//! World files. Before 1.0 a world is `<name>.fwl` (metadata) and
//! `<name>.db` (every object, zone and global key). From 1.0 (world version
//! 41) it is a folder: `_main.N.fwl2` (metadata and the players seen),
//! `_main.N.db2` (clock, zones, global keys, raid), `_main.N.chunks` (an
//! index of the region files) and one `XX_YY__L_G.chunk` per region holding
//! that region's objects. Objects are summed per type here: pieces placed
//! (objects that record a builder), tamed creatures, and the inventories of
//! containers, carts, ships and tombstones by item and quality. Positions,
//! owners and builders are never read out.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use super::character;
use super::doc::{
    Bosses, ContainerKind, ContainerType, Containers, Item, PrefabCount, Preset, RandomEvent,
    StoredItem, TamedCount, WorldDb,
};
use super::tables::{
    self, CREATOR_KEY, DAY_SECONDS, ITEMS_KEY, PORTAL_PREFABS, TAME_LAST_FEEDING_KEY,
    TAME_TIME_LEFT_KEY, TAMED_KEY, TOMBSTONE_PREFABS,
};
use super::zpack::{Pkg, base64, clean, finite, stable_hash};
use crate::formats::gzip;

const MAX_KEYS: usize = 1024;
const MAX_KEY_CHARS: usize = 160;
/// The `.db2` payload holds zones and locations only; real ones are a few
/// MiB at most.
const MAX_DB2_BYTES: usize = 64 << 20;

pub struct Meta {
    pub version: u32,
    pub name: String,
    pub seed_name: String,
    pub seed: i32,
    pub world_gen_version: Option<i32>,
    pub needs_db: Option<bool>,
    pub starting_keys: Vec<String>,
    pub preset: Option<Preset>,
    pub player_count: Option<u32>,
}

/// `World.SaveWorldMetaData`: `i32 length`, then the package.
pub fn parse_meta(bytes: &[u8]) -> Option<Meta> {
    let len = usize::try_from(crate::bytes::i32_le(bytes, 0)?).ok()?;
    let body = bytes.get(4..len.checked_add(4)?)?;
    let mut pkg = Pkg::new(body);
    let version = u32::try_from(pkg.i32()?)
        .ok()
        .filter(|v| (1..=1000).contains(v))?;
    let name = clean(&pkg.string()?, 128).unwrap_or_default();
    let seed_name = clean(&pkg.string()?, 64).unwrap_or_default();
    let seed = pkg.i32()?;
    pkg.i64()?; // world id
    let world_gen_version = if version >= 26 {
        Some(pkg.i32()?)
    } else {
        None
    };
    let needs_db = if version >= 30 {
        Some(pkg.bool()?)
    } else {
        None
    };
    let mut starting_keys = Vec::new();
    if version >= 32 {
        let count = pkg.count(1)?;
        for _ in 0..count {
            let key = pkg.string()?;
            if let Some(key) = clean_key(&key)
                && starting_keys.len() < 256
            {
                starting_keys.push(key);
            }
        }
    }
    // 1.0 adds the players seen in the world: platform id, two names and a
    // hex id per player. Only the count is kept.
    let mut player_count = None;
    if version >= 41 && !pkg.at_end() {
        let count = pkg.count(4)?;
        for _ in 0..count {
            for _ in 0..4 {
                pkg.skip_string()?;
            }
        }
        player_count = u32::try_from(count).ok();
    }
    let preset = starting_keys.iter().find_map(|key| preset(key));
    Some(Meta {
        version,
        name,
        seed_name,
        seed,
        world_gen_version,
        needs_db,
        starting_keys,
        preset,
        player_count,
    })
}

/// `preset combat_hard:deathpenalty_casual:...` into its modifiers.
fn preset(key: &str) -> Option<Preset> {
    let rest = key.strip_prefix("preset ")?;
    let mut preset = Preset {
        combat: None,
        death_penalty: None,
        resources: None,
        raids: None,
        portals: None,
    };
    for part in rest.split(':') {
        let Some((kind, value)) = part.trim().split_once('_') else {
            continue;
        };
        let valid = (1..=32).contains(&value.len())
            && value
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
        if !valid {
            continue;
        }
        let slot = match kind {
            "combat" => &mut preset.combat,
            "deathpenalty" => &mut preset.death_penalty,
            "resources" => &mut preset.resources,
            "raids" => &mut preset.raids,
            "portals" => &mut preset.portals,
            _ => continue,
        };
        *slot = Some(value.to_owned());
    }
    Some(preset)
}

/// Global keys and modifiers; mod JSON blobs (which can embed ids) are left
/// out.
fn clean_key(key: &str) -> Option<String> {
    clean(key.trim(), MAX_KEY_CHARS).filter(|key| !key.contains(['{', '"']))
}

/// Header-only view of a database too big to read whole.
pub fn db_header(prefix: &[u8], file: &str) -> Option<WorldDb> {
    let mut pkg = Pkg::new(prefix);
    let version = u32::try_from(pkg.i32()?)
        .ok()
        .filter(|v| (1..=1000).contains(v))?;
    let net_time = pkg.f64()?;
    let mut db = empty_db(file, version, net_time);
    if version < 41 {
        pkg.i64()?; // this server's peer id
        pkg.u32()?; // next object id
        db.objects = u32::try_from(pkg.i32()?).ok();
    }
    Some(db)
}

fn empty_db(file: &str, version: u32, net_time: f64) -> WorldDb {
    let net_time_seconds = if net_time.is_finite() && net_time > 0.0 {
        net_time
    } else {
        0.0
    };
    WorldDb {
        file: file.to_owned(),
        version,
        fully_decoded: false,
        net_time_seconds,
        day: (net_time_seconds / DAY_SECONDS).floor() as u64,
        objects: None,
        built_pieces: None,
        tombstones: None,
        portals: None,
        built_by_type: Vec::new(),
        tamed: Vec::new(),
        containers: None,
        chunks: None,
        missing_chunks: None,
        global_keys: Vec::new(),
        bosses: None,
        generated_zones: None,
        locations: None,
        generated_locations: None,
        random_event: None,
    }
}

/// Types kept per map: more than the game has prefabs; new types past it
/// are counted as omitted.
const MAX_TYPES: usize = 4096;
const MAX_ITEM_ROWS: usize = 16_384;

#[derive(Default)]
pub struct Tame {
    tamed: u32,
    taming: u32,
}

#[derive(Default)]
pub struct Stored {
    count: u32,
    empty: u32,
}

#[derive(Default)]
pub struct ItemSum {
    stack: u32,
    slots: u32,
}

/// Sums over a run of objects.
#[derive(Default)]
pub struct ObjectCounts {
    pub objects: u32,
    pub built_pieces: u32,
    pub tombstones: u32,
    pub portals: u32,
    built: BTreeMap<i32, u32>,
    creatures: BTreeMap<i32, Tame>,
    containers: BTreeMap<(ContainerKind, i32), Stored>,
    items: BTreeMap<(ContainerKind, i32, u32), ItemSum>,
    /// Names from named item records, for hashes the tables lack.
    item_names: BTreeMap<i32, String>,
    unreadable: u32,
    omitted: u32,
}

/// The entry for `key`, unless the map is full and `key` new.
fn slot<'m, K: Ord, V: Default>(
    map: &'m mut BTreeMap<K, V>,
    key: K,
    cap: usize,
    omitted: &mut u32,
) -> Option<&'m mut V> {
    if map.len() >= cap && !map.contains_key(&key) {
        *omitted = omitted.saturating_add(1);
        return None;
    }
    Some(map.entry(key).or_default())
}

impl ObjectCounts {
    pub fn add(&mut self, other: ObjectCounts) {
        self.objects = self.objects.saturating_add(other.objects);
        self.built_pieces = self.built_pieces.saturating_add(other.built_pieces);
        self.tombstones = self.tombstones.saturating_add(other.tombstones);
        self.portals = self.portals.saturating_add(other.portals);
        self.unreadable = self.unreadable.saturating_add(other.unreadable);
        self.omitted = self.omitted.saturating_add(other.omitted);
        for (key, count) in other.built {
            if let Some(sum) = slot(&mut self.built, key, MAX_TYPES, &mut self.omitted) {
                *sum = sum.saturating_add(count);
            }
        }
        for (key, tame) in other.creatures {
            if let Some(sum) = slot(&mut self.creatures, key, MAX_TYPES, &mut self.omitted) {
                sum.tamed = sum.tamed.saturating_add(tame.tamed);
                sum.taming = sum.taming.saturating_add(tame.taming);
            }
        }
        for (key, stored) in other.containers {
            if let Some(sum) = slot(&mut self.containers, key, MAX_TYPES, &mut self.omitted) {
                sum.count = sum.count.saturating_add(stored.count);
                sum.empty = sum.empty.saturating_add(stored.empty);
            }
        }
        for (key, item) in other.items {
            if let Some(sum) = slot(&mut self.items, key, MAX_ITEM_ROWS, &mut self.omitted) {
                sum.stack = sum.stack.saturating_add(item.stack);
                sum.slots = sum.slots.saturating_add(item.slots);
            }
        }
        for (hash, name) in other.item_names {
            if self.item_names.len() < MAX_TYPES {
                self.item_names.entry(hash).or_insert(name);
            }
        }
    }

    /// Writes the sums into the document.
    pub fn fill(self, db: &mut WorldDb) {
        let named = |hash: i32| {
            let prefab = tables::prefab_by_hash(hash);
            (prefab, prefab.and_then(tables::english_name))
        };
        db.built_pieces = Some(self.built_pieces);
        db.tombstones = Some(self.tombstones);
        db.portals = Some(self.portals);
        let mut built: Vec<PrefabCount> = self
            .built
            .into_iter()
            .map(|(prefab_hash, count)| {
                let (prefab, name) = named(prefab_hash);
                PrefabCount {
                    prefab,
                    name,
                    prefab_hash,
                    count,
                }
            })
            .collect();
        built.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then(a.prefab_hash.cmp(&b.prefab_hash))
        });
        db.built_by_type = built;
        db.tamed = self
            .creatures
            .into_iter()
            .map(|(prefab_hash, tame)| {
                let (prefab, name) = named(prefab_hash);
                TamedCount {
                    prefab,
                    name,
                    prefab_hash,
                    tamed: tame.tamed,
                    taming: tame.taming,
                }
            })
            .collect();
        if self.containers.is_empty() && self.unreadable == 0 {
            return;
        }
        let by_type = self
            .containers
            .into_iter()
            .map(|((kind, prefab_hash), stored)| {
                let (prefab, name) = named(prefab_hash);
                ContainerType {
                    kind,
                    prefab,
                    name,
                    prefab_hash,
                    count: stored.count,
                    empty: stored.empty,
                }
            })
            .collect();
        let item_names = self.item_names;
        let mut items: Vec<StoredItem> = self
            .items
            .into_iter()
            .map(|((kind, prefab_hash, quality), sum)| {
                let prefab = tables::prefab_by_hash(prefab_hash)
                    .map(str::to_owned)
                    .or_else(|| item_names.get(&prefab_hash).cloned());
                StoredItem {
                    kind,
                    name: prefab.as_deref().and_then(tables::english_name),
                    prefab,
                    prefab_hash,
                    quality,
                    stack: sum.stack,
                    slots: sum.slots,
                }
            })
            .collect();
        items.sort_by(|a, b| {
            (a.kind, &a.prefab, a.prefab_hash, a.quality).cmp(&(
                b.kind,
                &b.prefab,
                b.prefab_hash,
                b.quality,
            ))
        });
        db.containers = Some(Containers {
            by_type,
            items,
            unreadable: self.unreadable,
            omitted: self.omitted,
        });
    }
}

struct Hashes {
    creator: i32,
    items: i32,
    tamed: i32,
    tame_time_left: i32,
    tame_last_feeding: i32,
    tombstones: Vec<i32>,
    portals: Vec<i32>,
}

fn hashes() -> &'static Hashes {
    static HASHES: OnceLock<Hashes> = OnceLock::new();
    HASHES.get_or_init(|| Hashes {
        creator: stable_hash(CREATOR_KEY),
        items: stable_hash(ITEMS_KEY),
        tamed: stable_hash(TAMED_KEY),
        tame_time_left: stable_hash(TAME_TIME_LEFT_KEY),
        tame_last_feeding: stable_hash(TAME_LAST_FEEDING_KEY),
        tombstones: TOMBSTONE_PREFABS
            .iter()
            .map(|name| stable_hash(name))
            .collect(),
        portals: PORTAL_PREFABS
            .iter()
            .map(|name| stable_hash(name))
            .collect(),
    })
}

/// What one object record says about itself.
struct ObjectFacts<'a> {
    prefab: i32,
    built: bool,
    tamed: bool,
    fed: bool,
    /// The container inventory: raw bytes (1.0) or base64 text (before).
    inventory: Option<Inventory<'a>>,
}

enum Inventory<'a> {
    Raw(&'a [u8]),
    Base64(&'a [u8]),
}

impl ObjectFacts<'_> {
    fn new(prefab: i32) -> Self {
        ObjectFacts {
            prefab,
            built: false,
            tamed: false,
            fed: false,
            inventory: None,
        }
    }
}

#[derive(Clone, Copy)]
enum ZdoLayout {
    /// `.db` 31+: sector, full position, rotation as a vector.
    Classic,
    /// `.chunk`: no sector, position packed to 4 bytes when flagged,
    /// rotation packed to one or two `u16`.
    Chunk,
}

const ZDO_ROTATION: u16 = 0x1000;
const ZDO_SHORT_POSITION: u16 = 0x2000;

/// One `ZDO.Save` record: header, then typed key/value maps chosen by the
/// low flag bits. Counts the record into `counts`.
fn zdo(pkg: &mut Pkg, version: u32, layout: ZdoLayout, counts: &mut ObjectCounts) -> Option<()> {
    let flags = pkg.u16()?;
    match layout {
        ZdoLayout::Classic => pkg.skip(4 + 12)?,
        ZdoLayout::Chunk if flags & ZDO_SHORT_POSITION != 0 => pkg.skip(4)?,
        ZdoLayout::Chunk => pkg.skip(12)?,
    }
    let prefab = pkg.i32()?;
    if flags & ZDO_ROTATION != 0 {
        match layout {
            ZdoLayout::Classic => pkg.skip(12)?,
            ZdoLayout::Chunk => {
                if pkg.u16()? & 0x8000 == 0 {
                    pkg.u16()?;
                }
            }
        }
    }
    let mut facts = ObjectFacts::new(prefab);
    if flags & 0x01 != 0 {
        pkg.u8()?; // connection type
        pkg.i32()?; // connection hash
    }
    // Floats, vectors, quaternions, ints, longs, strings, byte arrays.
    let maps: [(u16, usize); 5] = [(0x02, 4), (0x04, 12), (0x08, 16), (0x10, 4), (0x20, 8)];
    for (index, (flag, size)) in maps.into_iter().enumerate() {
        if flags & flag != 0 {
            value_map(pkg, version, index, size, &mut facts)?;
        }
    }
    if flags & 0x40 != 0 {
        string_map(pkg, version, &mut facts)?;
    }
    if flags & 0x80 != 0 {
        byte_map(pkg, version, &mut facts)?;
    }
    count_object(counts, facts);
    Some(())
}

/// One fixed-size map: floats (0), vectors, quaternions, ints (3) or longs
/// (4). Notes the keys that matter; values are skipped.
fn value_map(
    pkg: &mut Pkg,
    version: u32,
    index: usize,
    size: usize,
    facts: &mut ObjectFacts,
) -> Option<()> {
    let hashes = hashes();
    for _ in 0..pkg.num_items(version)? {
        let key = pkg.i32()?;
        match index {
            0 if key == hashes.tame_time_left => facts.fed = true,
            3 if key == hashes.tamed => {
                facts.tamed = pkg.i32()? != 0;
                continue;
            }
            4 if key == hashes.creator => facts.built = true,
            4 if key == hashes.tame_last_feeding => facts.fed = true,
            _ => {}
        }
        pkg.skip(size)?;
    }
    Some(())
}

fn string_map<'a>(pkg: &mut Pkg<'a>, version: u32, facts: &mut ObjectFacts<'a>) -> Option<()> {
    let items = hashes().items;
    for _ in 0..pkg.num_items(version)? {
        let key = pkg.i32()?;
        let value = pkg.string_bytes()?;
        if key == items {
            facts.inventory = Some(Inventory::Base64(value));
        }
    }
    Some(())
}

fn byte_map<'a>(pkg: &mut Pkg<'a>, version: u32, facts: &mut ObjectFacts<'a>) -> Option<()> {
    let items = hashes().items;
    for _ in 0..pkg.num_items(version)? {
        let key = pkg.i32()?;
        let value = pkg.byte_array()?;
        if key == items {
            facts.inventory = Some(Inventory::Raw(value));
        }
    }
    Some(())
}

/// The classic `.db`: header, objects, dead objects (before 31), then the
/// zone system and the raid state.
pub fn parse_db(bytes: &[u8], file: &str) -> Option<WorldDb> {
    let mut pkg = Pkg::new(bytes);
    let version = u32::try_from(pkg.i32()?)
        .ok()
        .filter(|v| (1..=40).contains(v))?;
    let mut db = empty_db(file, version, pkg.f64()?);
    pkg.i64()?; // this server's peer id
    pkg.u32()?; // next object id
    let count = pkg.count(if version >= 31 { 22 } else { 16 })?;
    db.objects = u32::try_from(count).ok();
    let mut counts = ObjectCounts::default();
    let mut objects_full = true;
    if version >= 31 {
        for _ in 0..count {
            zdo(&mut pkg, version, ZdoLayout::Classic, &mut counts)?;
        }
    } else {
        // Each older object is its id and a length-prefixed record.
        for _ in 0..count {
            pkg.skip(12)?;
            let record = pkg.byte_array()?;
            objects_full &= old_zdo(record, version, &mut counts).is_some();
        }
        let dead = pkg.count(20)?;
        pkg.skip(dead * 20)?;
    }
    counts.fill(&mut db);
    let zones = pkg.count(8)?;
    pkg.skip(zones * 8)?;
    db.generated_zones = u32::try_from(zones).ok();
    pkg.i32()?; // generator version
    pkg.i32()?; // location version
    keys_and_locations(&mut pkg, &mut db, LocationName::String)?;
    db.random_event = Some(random_event(&mut pkg)?);
    db.fully_decoded = objects_full && pkg.at_end();
    Some(db)
}

/// An object record of world versions before 31 (checked on 26 to 29):
/// revisions, owner, creation time, generator version, type (23+), distant
/// flag (22+), prefab, sector, position, rotation, then one map per value
/// type with a one-character count; byte arrays from 27 on.
fn old_zdo(record: &[u8], version: u32, counts: &mut ObjectCounts) -> Option<()> {
    let mut pkg = Pkg::new(record);
    pkg.skip(4 + 4 + 1 + 8 + 8 + 4)?;
    if version >= 23 {
        pkg.u8()?;
    }
    if version >= 22 {
        pkg.u8()?;
    }
    let prefab = pkg.i32()?;
    pkg.skip(8 + 12 + 16)?;
    let mut facts = ObjectFacts::new(prefab);
    // Floats, vectors, quaternions, ints, longs.
    for (index, size) in [4usize, 12, 16, 4, 8].into_iter().enumerate() {
        value_map(&mut pkg, version, index, size, &mut facts)?;
    }
    string_map(&mut pkg, version, &mut facts)?;
    if version >= 27 {
        byte_map(&mut pkg, version, &mut facts)?;
    }
    if !pkg.at_end() {
        return None;
    }
    count_object(counts, facts);
    Some(())
}

fn count_object(counts: &mut ObjectCounts, facts: ObjectFacts) {
    let hashes = hashes();
    let prefab = facts.prefab;
    counts.objects = counts.objects.saturating_add(1);
    let tombstone = hashes.tombstones.contains(&prefab);
    if tombstone {
        counts.tombstones = counts.tombstones.saturating_add(1);
    }
    if hashes.portals.contains(&prefab) {
        counts.portals = counts.portals.saturating_add(1);
    }
    if facts.built {
        counts.built_pieces = counts.built_pieces.saturating_add(1);
        if let Some(count) = slot(&mut counts.built, prefab, MAX_TYPES, &mut counts.omitted) {
            *count = count.saturating_add(1);
        }
    }
    if (facts.tamed || facts.fed)
        && let Some(tame) = slot(
            &mut counts.creatures,
            prefab,
            MAX_TYPES,
            &mut counts.omitted,
        )
    {
        if facts.tamed {
            tame.tamed = tame.tamed.saturating_add(1);
        } else {
            tame.taming = tame.taming.saturating_add(1);
        }
    }
    let Some(inventory) = facts.inventory else {
        return;
    };
    let kind = if tombstone {
        ContainerKind::Tombstone
    } else if facts.built {
        ContainerKind::Built
    } else {
        ContainerKind::World
    };
    let decoded = match inventory {
        Inventory::Raw(bytes) => read_inventory(bytes),
        Inventory::Base64([]) => Some(Vec::new()),
        Inventory::Base64(text) => base64(text).and_then(|bytes| read_inventory(&bytes)),
    };
    let Some(items) = decoded else {
        counts.unreadable = counts.unreadable.saturating_add(1);
        return;
    };
    if let Some(stored) = slot(
        &mut counts.containers,
        (kind, prefab),
        MAX_TYPES,
        &mut counts.omitted,
    ) {
        stored.count = stored.count.saturating_add(1);
        stored.empty = stored.empty.saturating_add(u32::from(items.is_empty()));
    }
    for item in items {
        let hash = match (item.prefab_hash, &item.prefab) {
            (Some(hash), _) => hash,
            (None, Some(name)) => stable_hash(name),
            (None, None) => continue,
        };
        if let Some(name) = item.prefab
            && tables::prefab_by_hash(hash).is_none()
            && counts.item_names.len() < MAX_TYPES
        {
            counts.item_names.entry(hash).or_insert(name);
        }
        if let Some(sum) = slot(
            &mut counts.items,
            (kind, hash, item.quality),
            MAX_ITEM_ROWS,
            &mut counts.omitted,
        ) {
            sum.stack = sum.stack.saturating_add(item.stack);
            sum.slots = sum.slots.saturating_add(1);
        }
    }
}

/// A container inventory; it must fill its bytes exactly.
fn read_inventory(bytes: &[u8]) -> Option<Vec<Item>> {
    let mut pkg = Pkg::new(bytes);
    let mut dropped = 0;
    let (_, items) = character::inventory(&mut pkg, &mut dropped)?;
    pkg.at_end().then_some(items)
}

#[derive(Clone, Copy)]
enum LocationName {
    String,
    Hash,
}

fn keys_and_locations(pkg: &mut Pkg, db: &mut WorldDb, names: LocationName) -> Option<()> {
    let key_count = pkg.count(1)?;
    let mut keys = BTreeSet::new();
    for _ in 0..key_count {
        if let Some(key) = clean_key(&pkg.string()?)
            && keys.len() < MAX_KEYS
        {
            keys.insert(key);
        }
    }
    pkg.bool()?; // locations placed
    let location_count = pkg.count(14)?;
    let mut generated = 0u32;
    for _ in 0..location_count {
        match names {
            LocationName::String => pkg.skip_string()?,
            LocationName::Hash => pkg.skip(4)?,
        }
        pkg.skip(12)?;
        generated = generated.saturating_add(u32::from(pkg.bool()?));
    }
    db.bosses = Some(bosses(&keys));
    db.global_keys = keys.into_iter().collect();
    db.locations = u32::try_from(location_count).ok();
    db.generated_locations = Some(generated);
    Some(())
}

fn bosses(keys: &BTreeSet<String>) -> Bosses {
    let has = |key: &str| keys.iter().any(|stored| stored.eq_ignore_ascii_case(key));
    let mut bosses = Bosses {
        eikthyr: has("defeated_eikthyr"),
        elder: has("defeated_gdking"),
        bonemass: has("defeated_bonemass"),
        moder: has("defeated_dragon"),
        yagluth: has("defeated_goblinking"),
        queen: has("defeated_queen"),
        fader: has("defeated_fader"),
        defeated: 0,
    };
    bosses.defeated = [
        bosses.eikthyr,
        bosses.elder,
        bosses.bonemass,
        bosses.moder,
        bosses.yagluth,
        bosses.queen,
        bosses.fader,
    ]
    .into_iter()
    .map(u32::from)
    .sum();
    bosses
}

/// `RandEventSystem` state: time since the last check, the running event.
fn random_event(pkg: &mut Pkg) -> Option<RandomEvent> {
    let timer = finite(pkg.f32()?);
    let name = pkg.string()?;
    let time = finite(pkg.f32()?);
    pkg.skip(12)?; // event position
    let active = clean(&name, 96);
    Some(RandomEvent {
        timer_seconds: timer,
        active_seconds: active.as_ref().map(|_| time),
        active,
    })
}

/// The 1.0 `.db2`: version, clock, a gzip of the zone system, the raid
/// state, then a small Brotli blob (left alone).
pub fn parse_db2(bytes: &[u8], file: &str) -> Option<WorldDb> {
    let mut pkg = Pkg::new(bytes);
    let version = u32::try_from(pkg.i32()?)
        .ok()
        .filter(|v| (41..=1000).contains(v))?;
    let mut db = empty_db(file, version, pkg.f64()?);
    let packed = pkg.byte_array()?;
    let zones_data = gzip::decompress(packed, MAX_DB2_BYTES)?;
    let mut zones = Pkg::new(&zones_data);
    let zone_count = zones.count(4)?;
    zones.skip(zone_count * 4)?;
    db.generated_zones = u32::try_from(zone_count).ok();
    zones.i32()?; // location version
    keys_and_locations(&mut zones, &mut db, LocationName::Hash)?;
    db.random_event = Some(random_event(&mut pkg)?);
    pkg.byte_array()?;
    db.fully_decoded = zones.at_end() && pkg.at_end();
    Some(db)
}

pub struct ChunkIndex {
    pub total_objects: u32,
    /// Expected `.chunk` file names, lower case.
    pub files: Vec<String>,
    pub fully_decoded: bool,
}

/// `_main.N.chunks`: version, total objects, then one 11-byte entry per
/// region file (y, x, layer, generation, object count).
pub fn parse_chunk_index(bytes: &[u8]) -> Option<ChunkIndex> {
    let mut pkg = Pkg::new(bytes);
    pkg.u16()?;
    let total_objects = pkg.u32()?;
    let count = usize::try_from(pkg.u32()?).ok()?;
    if count.checked_mul(11)? > pkg.remaining() {
        return None;
    }
    let mut files = Vec::new();
    for _ in 0..count {
        let first = pkg.u8()?;
        let second = pkg.u8()?;
        let layer = pkg.u8()?;
        let generation = pkg.u32()?;
        pkg.u32()?; // objects in the file
        if files.len() < 65_536 {
            files.push(format!(
                "{second:02x}_{first:02x}__{layer}_{generation}.chunk"
            ));
        }
    }
    Some(ChunkIndex {
        total_objects,
        files,
        fully_decoded: pkg.at_end(),
    })
}

/// One `.chunk` file: version, object count, objects.
pub fn scan_chunk(bytes: &[u8]) -> Option<(ObjectCounts, bool)> {
    let mut pkg = Pkg::new(bytes);
    let version = u32::from(pkg.u16()?);
    let count = pkg.count(6)?;
    let mut counts = ObjectCounts::default();
    for _ in 0..count {
        zdo(&mut pkg, version, ZdoLayout::Chunk, &mut counts)?;
    }
    Some((counts, pkg.at_end()))
}
