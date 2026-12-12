use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

use super::hook;
use crate::log::{data_folder, info};
use crate::memory::{read, read_text};
use crate::natives::{self, Handler, NativeContext};

const NAME_BYTES: usize = 128;
const SLOT_BYTES: usize = 8;
const MAX_DEPTH: usize = 24;

static SIZE_UNIT: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy)]
pub(super) enum Kind {
    StartData,
    StartStruct,
    StartArray,
    Bool,
    Int,
    Enum,
    Float,
}

pub(super) struct Native {
    pub(super) name: &'static str,
    pub(super) kind: Kind,
    pub(super) handler: Option<usize>,
}

struct Frame {
    name: String,
    start: usize,
    size: usize,
}

impl Frame {
    fn holds(&self, address: usize) -> bool {
        let unit = match SIZE_UNIT.load(Ordering::Relaxed) {
            0 => 1,
            unit => unit,
        };
        address >= self.start && address < self.start.saturating_add(self.size.saturating_mul(unit))
    }
}

struct Layout {
    stack: Vec<Frame>,
    values: HashMap<String, usize>,
    order: Vec<String>,
}

impl Layout {
    fn settle(&mut self, address: usize) {
        while self.stack.last().is_some_and(|frame| !frame.holds(address)) {
            self.stack.pop();
        }
    }

    fn path(&self, name: &str) -> String {
        self.stack
            .iter()
            .map(|frame| frame.name.as_str())
            .chain(std::iter::once(name))
            .collect::<Vec<_>>()
            .join("/")
    }

    fn remember(&mut self, path: String, address: usize) {
        if self.values.insert(path.clone(), address).is_none() {
            self.order.push(path);
        }
    }
}

static LAYOUT: LazyLock<Mutex<Layout>> = LazyLock::new(|| {
    Mutex::new(Layout {
        stack: Vec::new(),
        values: HashMap::new(),
        order: Vec::new(),
    })
});
static ORIGINAL_START_DATA: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_START_STRUCT: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_START_ARRAY: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_BOOL: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_INT: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_ENUM: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_FLOAT: AtomicUsize = AtomicUsize::new(0);
static APP_ID: Mutex<String> = Mutex::new(String::new());

pub(super) fn install(app_id: &str, natives: &[Native]) -> Vec<&'static str> {
    *APP_ID.lock().unwrap_or_else(|error| error.into_inner()) = app_id.to_string();
    let mut hooked: HashSet<usize> = HashSet::new();
    natives
        .iter()
        .filter_map(|native| {
            let handler = native.handler?;
            if hooked.contains(&handler) {
                return Some(native.name);
            }
            let (detour, slot): (*mut std::ffi::c_void, &AtomicUsize) = match native.kind {
                Kind::StartData => (start_data_detour as *mut _, &ORIGINAL_START_DATA),
                Kind::StartStruct => (start_struct_detour as *mut _, &ORIGINAL_START_STRUCT),
                Kind::StartArray => (start_array_detour as *mut _, &ORIGINAL_START_ARRAY),
                Kind::Bool => (bool_detour as *mut _, &ORIGINAL_BOOL),
                Kind::Int => (int_detour as *mut _, &ORIGINAL_INT),
                Kind::Enum => (enum_detour as *mut _, &ORIGINAL_ENUM),
                Kind::Float => (float_detour as *mut _, &ORIGINAL_FLOAT),
            };
            match hook(handler, detour, slot) {
                Ok(()) => {
                    hooked.insert(handler);
                    Some(native.name)
                }
                Err(error) => {
                    info!("{} not hooked: {error}", native.name);
                    None
                }
            }
        })
        .collect()
}

pub(super) fn int(suffix: &str) -> Option<i32> {
    let address = {
        let layout = LAYOUT.lock().unwrap_or_else(|error| error.into_inner());
        layout
            .values
            .iter()
            .find(|(path, _)| ends_with_segment(path, suffix))
            .map(|(_, address)| *address)
    };
    address.and_then(read::<i32>)
}

pub(super) fn ints(filter: impl Fn(&str) -> bool) -> Vec<i32> {
    let addresses: Vec<usize> = {
        let layout = LAYOUT.lock().unwrap_or_else(|error| error.into_inner());
        layout
            .values
            .iter()
            .filter(|(path, _)| filter(path))
            .map(|(_, address)| *address)
            .collect()
    };
    addresses.into_iter().filter_map(read::<i32>).collect()
}

pub(super) fn captured() -> usize {
    LAYOUT
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .values
        .len()
}

pub(super) fn dump(label: &str) {
    let lines: Vec<String> = {
        let layout = LAYOUT.lock().unwrap_or_else(|error| error.into_inner());
        layout
            .order
            .iter()
            .filter_map(|path| {
                let address = *layout.values.get(path)?;
                let value = read::<i32>(address)?;
                Some(format!("{path} = {value}"))
            })
            .collect()
    };
    let app_id = APP_ID
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    let Some(path) = data_folder().map(|folder| folder.join(app_id).join("save-values.txt")) else {
        return;
    };
    let written = std::fs::File::create(&path).and_then(|file| {
        let mut file = std::io::BufWriter::new(file);
        writeln!(file, "{label}")?;
        lines.iter().try_for_each(|line| writeln!(file, "{line}"))?;
        file.flush()
    });
    match written {
        Ok(()) => info!("Wrote {} saved values to {}", lines.len(), path.display()),
        Err(error) => info!("Could not write {}: {error}", path.display()),
    }
}

pub(super) fn ends_with_segment(path: &str, suffix: &str) -> bool {
    path.strip_suffix(suffix)
        .is_some_and(|rest| rest.is_empty() || rest.ends_with('/'))
}

fn original(slot: &AtomicUsize) -> Option<Handler> {
    let address = slot.load(Ordering::Acquire);
    (address != 0).then(|| unsafe { std::mem::transmute::<usize, Handler>(address) })
}

fn call(slot: &AtomicUsize, context: *mut NativeContext) {
    if let Some(original) = original(slot) {
        unsafe { original(context) };
    }
}

fn name(context: *mut NativeContext, index: usize) -> String {
    natives::argument(context, index)
        .and_then(|address| read_text(address as usize, NAME_BYTES))
        .unwrap_or_default()
}

fn address(context: *mut NativeContext) -> Option<usize> {
    natives::first_argument(context)
        .map(|address| address as usize)
        .filter(|address| *address != 0)
}

fn learn_unit(start: usize, size: usize, name: &str) {
    if SIZE_UNIT.load(Ordering::Relaxed) != 0 {
        return;
    }
    let Some(count) = read::<i32>(start)
        .and_then(|count| usize::try_from(count).ok())
        .filter(|count| *count > 0)
    else {
        return;
    };
    let unit = if size == count + 1 {
        SLOT_BYTES
    } else if size == (count + 1) * SLOT_BYTES {
        1
    } else {
        return;
    };
    if SIZE_UNIT
        .compare_exchange(0, unit, Ordering::Relaxed, Ordering::Relaxed)
        .is_ok()
    {
        info!(
            "Save sizes are in {} ({name}: {count} items, size {size})",
            if unit == 1 { "bytes" } else { "slots" }
        );
    }
}

fn open(context: *mut NativeContext, array: bool) {
    let Some(start) = address(context) else {
        return;
    };
    let size = natives::argument(context, 1).unwrap_or(0) as u32 as usize;
    let name = name(context, 2);
    if array {
        learn_unit(start, size, &name);
    }
    let mut layout = LAYOUT.lock().unwrap_or_else(|error| error.into_inner());
    layout.settle(start);
    let path = layout.path(&name);
    layout.remember(path, start);
    if layout.stack.len() < MAX_DEPTH {
        layout.stack.push(Frame { name, start, size });
    }
}

fn value(context: *mut NativeContext) {
    let Some(address) = address(context) else {
        return;
    };
    let name = name(context, 1);
    let mut layout = LAYOUT.lock().unwrap_or_else(|error| error.into_inner());
    layout.settle(address);
    let path = layout.path(&name);
    layout.remember(path, address);
}

unsafe extern "C" fn start_data_detour(context: *mut NativeContext) {
    call(&ORIGINAL_START_DATA, context);
    let _ = std::panic::catch_unwind(|| {
        LAYOUT
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .stack
            .clear();
    });
}

unsafe extern "C" fn start_struct_detour(context: *mut NativeContext) {
    call(&ORIGINAL_START_STRUCT, context);
    let _ = std::panic::catch_unwind(|| open(context, false));
}

unsafe extern "C" fn start_array_detour(context: *mut NativeContext) {
    call(&ORIGINAL_START_ARRAY, context);
    let _ = std::panic::catch_unwind(|| open(context, true));
}

unsafe extern "C" fn bool_detour(context: *mut NativeContext) {
    call(&ORIGINAL_BOOL, context);
    let _ = std::panic::catch_unwind(|| value(context));
}

unsafe extern "C" fn int_detour(context: *mut NativeContext) {
    call(&ORIGINAL_INT, context);
    let _ = std::panic::catch_unwind(|| value(context));
}

unsafe extern "C" fn enum_detour(context: *mut NativeContext) {
    call(&ORIGINAL_ENUM, context);
    let _ = std::panic::catch_unwind(|| value(context));
}

unsafe extern "C" fn float_detour(context: *mut NativeContext) {
    call(&ORIGINAL_FLOAT, context);
    let _ = std::panic::catch_unwind(|| value(context));
}
