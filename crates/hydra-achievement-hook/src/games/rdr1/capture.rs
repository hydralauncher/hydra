use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use super::super::{elapsed_ms, hook};
use crate::log::{data_folder, info};
use crate::memory::{read, read_bytes, read_text};
use crate::natives::{self, Handler, NativeContext};

const CAPTURE_VARIABLE: &str = "HYDRA_HOOK_CAPTURE";
const APP_ID: &str = "2668510";
const CALLS_FILE: &str = "rdr1-calls.txt";
const VALUES_FILE: &str = "rdr1-save-values";
const WATCH_EVERY: Duration = Duration::from_secs(2);
const SETTLE: Duration = Duration::from_secs(5);
const FIRST_DUMP_AFTER: Duration = Duration::from_secs(60);
const SLOT_BYTES: usize = 8;
const MAX_BLOCK_SLOTS: usize = 65_536;
const MAX_CALL_LINES: usize = 60_000;
const MAX_CHANGES_PER_TICK: usize = 300;
const NOISY_AFTER: u32 = 6;
const MAX_DUMPS: usize = 20;
const TEXT_BYTES: usize = 96;

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Register,
    Load,
    Stat,
}

struct Watched {
    name: &'static str,
    hash: u32,
    arguments: usize,
    role: Role,
}

const WATCHED: [Watched; 14] = [
    Watched {
        name: "SAVE_MANAGER_REGISTER_DATA",
        hash: 0x20CE_8AA8,
        arguments: 5,
        role: Role::Register,
    },
    Watched {
        name: "SAVE_MANAGER_REGISTER_STATS",
        hash: 0xE863_7D2B,
        arguments: 5,
        role: Role::Register,
    },
    Watched {
        name: "SAVE_MANAGER_REGISTER_PROFILE_STATS",
        hash: 0x6D59_A25F,
        arguments: 2,
        role: Role::Register,
    },
    Watched {
        name: "SAVE_MANAGER_SET_SAVE_VERSION",
        hash: 0x8E86_7DDD,
        arguments: 1,
        role: Role::Register,
    },
    Watched {
        name: "CREATE_STAT",
        hash: 0x32A3_A7AE,
        arguments: 4,
        role: Role::Register,
    },
    Watched {
        name: "SAVE_MANAGER_HARD_LOAD",
        hash: 0x8C71_0D3E,
        arguments: 0,
        role: Role::Load,
    },
    Watched {
        name: "LOAD_SOFT_SAVE",
        hash: 0x0234_F932,
        arguments: 1,
        role: Role::Load,
    },
    Watched {
        name: "RETRIEVE_GAME_STATE",
        hash: 0x48FB_B83D,
        arguments: 3,
        role: Role::Stat,
    },
    Watched {
        name: "UPDATE_STAT",
        hash: 0xC921_2F76,
        arguments: 3,
        role: Role::Stat,
    },
    Watched {
        name: "SET_SAGPLAYER_STAT_INT",
        hash: 0xF1A7_23D0,
        arguments: 2,
        role: Role::Stat,
    },
    Watched {
        name: "SET_SAGPLAYER_STAT_FLOAT",
        hash: 0x2104_B1C0,
        arguments: 2,
        role: Role::Stat,
    },
    Watched {
        name: "SET_JOURNAL_ENTRY_PROGRESS",
        hash: 0x5DC0_73DE,
        arguments: 5,
        role: Role::Stat,
    },
    Watched {
        name: "SAVE_GAME",
        hash: 0x09C5_D8D5,
        arguments: 1,
        role: Role::Stat,
    },
    Watched {
        name: "SAVE_MANAGER_HARD_SAVE",
        hash: 0xED40_F27D,
        arguments: 1,
        role: Role::Stat,
    },
];

type Detour = unsafe extern "C" fn(*mut NativeContext);

const DETOURS: [Detour; WATCHED.len()] = [
    detour::<0>,
    detour::<1>,
    detour::<2>,
    detour::<3>,
    detour::<4>,
    detour::<5>,
    detour::<6>,
    detour::<7>,
    detour::<8>,
    detour::<9>,
    detour::<10>,
    detour::<11>,
    detour::<12>,
    detour::<13>,
];

static ORIGINALS: [AtomicUsize; WATCHED.len()] = [const { AtomicUsize::new(0) }; WATCHED.len()];
static STARTED: AtomicBool = AtomicBool::new(false);

struct Block {
    label: String,
    address: usize,
    slots: usize,
}

struct State {
    output: Option<BufWriter<File>>,
    lines: usize,
    blocks: Vec<Block>,
    last_stat: HashMap<(usize, u64), Vec<u64>>,
    load_pending: Option<(Instant, String)>,
    registrations: usize,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| {
    Mutex::new(State {
        output: None,
        lines: 0,
        blocks: Vec::new(),
        last_stat: HashMap::new(),
        load_pending: None,
        registrations: 0,
    })
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|error| error.into_inner())
}

fn folder() -> Option<PathBuf> {
    let folder = data_folder()?.join(APP_ID);
    std::fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

pub(super) fn install(table: usize, taken: &[usize]) -> String {
    if std::env::var(CAPTURE_VARIABLE).as_deref() != Ok("1") {
        return format!("save capture off (set {CAPTURE_VARIABLE}=1 to turn it on)");
    }
    let mut hooked: HashSet<usize> = taken.iter().copied().filter(|h| *h != 0).collect();
    let mut owners: HashMap<usize, &'static str> = HashMap::new();
    let mut count = 0;
    for (index, watched) in WATCHED.iter().enumerate() {
        let Some(handler) = natives::rdr1_handler(table, watched.hash) else {
            info!("{} is not registered", watched.name);
            continue;
        };
        if hooked.contains(&handler) {
            let owner = owners.get(&handler).copied().unwrap_or("another hook");
            info!("{} shares its handler with {owner}", watched.name);
            continue;
        }
        match hook(
            handler,
            DETOURS[index] as usize as *mut _,
            &ORIGINALS[index],
        ) {
            Ok(()) => {
                hooked.insert(handler);
                owners.insert(handler, watched.name);
                count += 1;
            }
            Err(error) => info!("{} not hooked: {error}", watched.name),
        }
    }
    if count > 0 && !STARTED.swap(true, Ordering::AcqRel) {
        open_output();
        let _ = std::thread::Builder::new()
            .name("hydra-rdr1-save-capture".into())
            .spawn(watch);
    }
    format!("save capture through {count} of {} natives", WATCHED.len())
}

pub(super) fn loaded(reason: &str) {
    let mut state = state();
    if state.load_pending.is_none() {
        state.load_pending = Some((Instant::now(), reason.to_string()));
    }
}

fn open_output() {
    let Some(path) = folder().map(|folder| folder.join(CALLS_FILE)) else {
        return;
    };
    match File::create(&path) {
        Ok(file) => {
            state().output = Some(BufWriter::new(file));
            info!("Recording save natives to {}", path.display());
        }
        Err(error) => info!("Could not open {}: {error}", path.display()),
    }
}

fn note(state: &mut State, line: &str) {
    if state.lines > MAX_CALL_LINES {
        return;
    }
    state.lines += 1;
    let seconds = elapsed_ms() as f64 / 1000.0;
    let Some(output) = state.output.as_mut() else {
        return;
    };
    let text = if state.lines > MAX_CALL_LINES {
        format!("[{seconds:.1}] line limit reached, recording stopped")
    } else {
        format!("[{seconds:.1}] {line}")
    };
    let _ = writeln!(output, "{text}");
    let _ = output.flush();
}

fn original(index: usize) -> Option<Handler> {
    let address = ORIGINALS[index].load(Ordering::Acquire);
    (address != 0).then(|| unsafe { std::mem::transmute::<usize, Handler>(address) })
}

unsafe extern "C" fn detour<const INDEX: usize>(context: *mut NativeContext) {
    let values: Vec<u64> = std::panic::catch_unwind(|| {
        (0..WATCHED[INDEX].arguments)
            .map(|position| natives::argument(context, position).unwrap_or(0))
            .collect()
    })
    .unwrap_or_default();
    if let Some(original) = original(INDEX) {
        unsafe { original(context) };
    }
    let _ = std::panic::catch_unwind(|| observe(INDEX, context, values));
}

fn text_at(value: u64) -> Option<String> {
    if value <= 0x1_0000 {
        return None;
    }
    read_text(value as usize, TEXT_BYTES)
        .filter(|text| text.len() >= 2 && text.bytes().all(|byte| (0x20..0x7F).contains(&byte)))
}

fn describe(value: u64) -> String {
    if let Some(text) = text_at(value) {
        return format!("{value:#x} \"{text}\"");
    }
    if value > u64::from(u32::MAX) {
        return format!("{value:#x}");
    }
    let low = value as u32;
    let float = f32::from_bits(low);
    if float.is_normal() && (1e-3..1e7).contains(&float.abs()) && low > 0x0080_0000 {
        format!("{} ({low:#x}, {float})", low as i32)
    } else if low > 0xFFFF {
        format!("{} ({low:#x})", low as i32)
    } else {
        format!("{}", low as i32)
    }
}

fn observe(index: usize, context: *mut NativeContext, values: Vec<u64>) {
    let watched = &WATCHED[index];
    let described: Vec<String> = values.iter().map(|value| describe(*value)).collect();
    let mut line = format!("{}({})", watched.name, described.join(", "));
    if watched.role != Role::Stat
        && let Some(result) = natives::result(context)
    {
        line.push_str(&format!(" -> {}", describe(u64::from(result))));
    }
    let mut state = state();
    match watched.role {
        Role::Register => {
            state.registrations += 1;
            remember_blocks(&mut state, watched.name, &values);
        }
        Role::Load => {
            state.load_pending = Some((Instant::now(), watched.name.to_string()));
        }
        Role::Stat => {
            let key = (index, values.first().copied().unwrap_or(0));
            if state.last_stat.get(&key) == Some(&values) {
                return;
            }
            state.last_stat.insert(key, values);
        }
    }
    note(&mut state, &line);
}

fn readable_pointer(value: u64) -> bool {
    value > u64::from(u32::MAX) && read::<u64>(value as usize).is_some() && text_at(value).is_none()
}

fn remember_blocks(state: &mut State, name: &str, values: &[u64]) {
    let size = values
        .iter()
        .copied()
        .find(|value| (1..=MAX_BLOCK_SLOTS as u64).contains(value))
        .map(|value| value as usize);
    let texts: Vec<String> = values.iter().filter_map(|value| text_at(*value)).collect();
    let base = if texts.is_empty() {
        format!("{name}#{}", state.registrations)
    } else {
        texts.join("/")
    };
    for (position, value) in values.iter().enumerate() {
        if !readable_pointer(*value) {
            continue;
        }
        let address = *value as usize;
        let slots = readable_slots(address, size.unwrap_or(1));
        let label = format!("{base}@{position}");
        match state
            .blocks
            .iter_mut()
            .find(|block| block.address == address)
        {
            Some(block) => {
                if slots > block.slots {
                    block.slots = slots;
                }
                block.label = label;
            }
            None => state.blocks.push(Block {
                label,
                address,
                slots,
            }),
        }
    }
}

fn readable_slots(address: usize, wanted: usize) -> usize {
    let mut slots = wanted.clamp(1, MAX_BLOCK_SLOTS);
    let mut buffer = vec![0u8; slots * SLOT_BYTES];
    while slots > 1 && !read_bytes(address, &mut buffer[..slots * SLOT_BYTES]) {
        slots /= 2;
    }
    slots
}

fn snapshot(blocks: &[(String, usize, usize)]) -> Vec<Vec<u64>> {
    blocks
        .iter()
        .map(|(_, address, slots)| {
            let mut buffer = vec![0u8; slots * SLOT_BYTES];
            if !read_bytes(*address, &mut buffer) {
                return Vec::new();
            }
            buffer
                .chunks_exact(SLOT_BYTES)
                .map(|chunk| u64::from_le_bytes(chunk.try_into().unwrap_or([0; SLOT_BYTES])))
                .collect()
        })
        .collect()
}

fn slot_text(value: u64) -> String {
    let low = value as u32;
    let float = f32::from_bits(low);
    let mut text = format!("{} ({value:#x})", low as i32);
    if float.is_normal() && (1e-3..1e7).contains(&float.abs()) && low > 0x0080_0000 {
        text.push_str(&format!(" {float}"));
    }
    text
}

fn dump(number: usize, reason: &str, blocks: &[(String, usize, usize)], values: &[Vec<u64>]) {
    let Some(path) = folder().map(|folder| folder.join(format!("{VALUES_FILE}-{number}.txt")))
    else {
        return;
    };
    let mut written = 0usize;
    let result = File::create(&path).and_then(|file| {
        let mut file = BufWriter::new(file);
        writeln!(file, "{reason}")?;
        for ((label, address, slots), block) in blocks.iter().zip(values) {
            writeln!(file, "# {label} at {address:#x}, {slots} slots")?;
            for (index, value) in block.iter().enumerate() {
                if *value != 0 {
                    writeln!(file, "{label}[{index}] = {}", slot_text(*value))?;
                    written += 1;
                }
            }
        }
        file.flush()
    });
    match result {
        Ok(()) => info!(
            "Wrote {written} saved values from {} blocks to {} ({reason})",
            blocks.len(),
            path.display()
        ),
        Err(error) => info!("Could not write {}: {error}", path.display()),
    }
}

fn watch() {
    let started = Instant::now();
    let mut previous: Vec<Vec<u64>> = Vec::new();
    let mut previous_shape: Vec<(String, usize, usize)> = Vec::new();
    let mut changes: HashMap<(usize, usize), u32> = HashMap::new();
    let mut dumps = 0usize;
    loop {
        std::thread::sleep(WATCH_EVERY);
        let (blocks, due) = {
            let mut state = state();
            let blocks: Vec<(String, usize, usize)> = state
                .blocks
                .iter()
                .map(|block| (block.label.clone(), block.address, block.slots))
                .collect();
            let due = match &state.load_pending {
                Some((when, reason)) if when.elapsed() >= SETTLE => {
                    let reason = reason.clone();
                    state.load_pending = None;
                    Some(format!("after {reason}"))
                }
                _ if dumps == 0 && !blocks.is_empty() && started.elapsed() >= FIRST_DUMP_AFTER => {
                    Some("one minute after the hook started".to_string())
                }
                _ => None,
            };
            (blocks, due)
        };
        if blocks.is_empty() {
            continue;
        }
        let values = snapshot(&blocks);
        if let Some(reason) = due.filter(|_| dumps < MAX_DUMPS) {
            dumps += 1;
            dump(dumps, &reason, &blocks, &values);
        }
        if previous_shape == blocks {
            let mut lines = Vec::new();
            let mut skipped = 0usize;
            for (block, (old, new)) in previous.iter().zip(&values).enumerate() {
                for (index, (before, after)) in old.iter().zip(new).enumerate() {
                    if before == after {
                        continue;
                    }
                    let seen = changes.entry((block, index)).or_insert(0);
                    *seen += 1;
                    if *seen > NOISY_AFTER {
                        continue;
                    }
                    if lines.len() >= MAX_CHANGES_PER_TICK {
                        skipped += 1;
                        continue;
                    }
                    let suffix = if *seen == NOISY_AFTER {
                        " (changes often, no longer shown)"
                    } else {
                        ""
                    };
                    lines.push(format!(
                        "change {}[{index}]: {} -> {}{suffix}",
                        blocks[block].0,
                        slot_text(*before),
                        slot_text(*after)
                    ));
                }
            }
            if skipped > 0 {
                lines.push(format!("{skipped} more changes not shown"));
            }
            if !lines.is_empty() {
                let mut state = state();
                for line in &lines {
                    note(&mut state, line);
                }
            }
        } else {
            changes.clear();
        }
        previous = values;
        previous_shape = blocks;
    }
}
