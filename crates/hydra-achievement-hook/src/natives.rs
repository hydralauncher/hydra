pub(crate) use crate::hash::joaat;
use crate::memory::read;

const MAX_CHAIN: usize = 4096;

#[repr(C)]
pub(crate) struct NativeContext {
    returns: *mut u64,
    argument_count: u32,
    arguments: *mut u64,
    vector_count: i32,
    vector_space: [u8; 0xC0],
}

pub(crate) type Handler = unsafe extern "C" fn(*mut NativeContext);

pub(crate) unsafe fn call(handler: Handler, arguments: &[u64]) -> u64 {
    let mut values = [0u64; 16];
    let count = arguments.len().min(values.len());
    values[..count].copy_from_slice(&arguments[..count]);
    let mut returns = [0u64; 4];
    let mut context = NativeContext {
        returns: returns.as_mut_ptr(),
        argument_count: count as u32,
        arguments: values.as_mut_ptr(),
        vector_count: 0,
        vector_space: [0; 0xC0],
    };
    unsafe { handler(&mut context) };
    returns[0]
}

pub(crate) fn first_argument(context: *mut NativeContext) -> Option<u64> {
    argument(context, 0)
}

pub(crate) fn argument(context: *mut NativeContext, index: usize) -> Option<u64> {
    let arguments: usize = read(context as usize + 16)?;
    read(arguments + index * 8)
}

pub(crate) fn result(context: *mut NativeContext) -> Option<u32> {
    let returns: usize = read(context as usize)?;
    read(returns)
}

pub(crate) fn set_result(context: *mut NativeContext, value: u32) {
    if let Some(returns) = read::<usize>(context as usize).filter(|address| *address != 0) {
        unsafe { (returns as *mut u32).write(value) };
    }
}

fn scramble_rdr3(hash: u64, seed: u64) -> u64 {
    let mixed = seed.rotate_right(5).rotate_left(32);
    mixed
        ^ (!hash)
            .rotate_left(32)
            .rotate_right(((mixed & 0x1F) + 1) as u32)
}

pub(crate) fn rdr3_handler(seed_address: usize, table: usize, hash: u64) -> Option<usize> {
    let seed: u64 = read(seed_address)?;
    let key = scramble_rdr3(hash, seed);
    for bucket in 0..256usize {
        let mut node: usize = read(table + bucket * 8)?;
        let mut steps = 0;
        while node != 0 && steps < MAX_CHAIN {
            let count: u32 = read(node + 64)?;
            for index in 0..(count as usize).min(7) {
                let stored: u64 = read(node + 72 + index * 8)?;
                if stored == key {
                    return read::<usize>(node + 8 + index * 8).filter(|h| *h != 0);
                }
            }
            node = read(node)?;
            steps += 1;
        }
    }
    None
}

fn decrypt_gta5(at: usize) -> Option<u64> {
    let a: u32 = read(at)?;
    let b: u32 = read(at + 4)?;
    let c: u32 = read(at + 8)?;
    let nonce = (at as u64) ^ u64::from(c);
    Some(u64::from((nonce ^ u64::from(a)) as u32) | ((nonce ^ u64::from(b)) << 32))
}

pub(crate) fn gta5_handler(table: usize, hash: u64) -> Option<usize> {
    let mut node: usize = read(table + (hash & 0xFF) as usize * 8)?;
    let mut steps = 0;
    while node != 0 && steps < MAX_CHAIN {
        let first: u32 = read(node + 72)?;
        let second: u32 = read(node + 76)?;
        let count = first ^ second ^ ((node + 72) as u32);
        for index in 0..(count as usize).min(7) {
            if decrypt_gta5(node + 84 + index * 16)? == hash {
                return read::<usize>(node + 16 + index * 8).filter(|h| *h != 0);
            }
        }
        node = decrypt_gta5(node)? as usize;
        steps += 1;
    }
    None
}

pub(crate) fn rdr1_handler(table: usize, hash: u32) -> Option<usize> {
    let entries: usize = read(table)?;
    let size: u32 = read(table + 8)?;
    if entries == 0 || size == 0 {
        return None;
    }
    let entry = |index: u32| entries + index as usize * 16;
    let mut index = hash % size;
    let mut probe = hash;
    let mut current: u32 = read(entry(index))?;
    let mut steps = 0u32;
    while current != hash {
        if current == 0 || steps > size {
            return None;
        }
        probe = (probe >> 1).wrapping_add(1);
        index = index.wrapping_add(probe) % size;
        current = read(entry(index))?;
        steps += 1;
    }
    read::<usize>(entry(index) + 8).filter(|h| *h != 0)
}
