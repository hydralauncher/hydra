use std::mem::offset_of;
use std::ptr::{addr_of, null_mut};

use windows_sys::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, PROCESSOR_RELATIONSHIP, RelationProcessorCore,
    SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};

const BODY: usize = offset_of!(SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX, Anonymous);
/// A core never spans processor groups, so its record holds one mask.
const CORE_RECORD: usize = BODY + size_of::<PROCESSOR_RELATIONSHIP>();

/// One flag per logical processor, by group and then number: whether its core
/// is of the highest efficiency class. Empty when Windows does not say.
pub fn performance_flags() -> Vec<bool> {
    let mut length = 0;
    // SAFETY: a null buffer asks only for the length.
    unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, null_mut(), &mut length) };
    // u64 for the records' alignment.
    let mut buffer = vec![0_u64; (length as usize).div_ceil(size_of::<u64>())];
    if buffer.is_empty() {
        return Vec::new();
    }
    // SAFETY: the buffer holds at least `length` bytes.
    let filled = unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            buffer.as_mut_ptr().cast(),
            &mut length,
        )
    };
    if filled == 0 {
        return Vec::new();
    }
    let mut processors = processors(&buffer, length as usize);
    processors.sort_unstable();
    let highest = processors.iter().map(|(_, _, class)| *class).max();
    processors
        .iter()
        .map(|(_, _, class)| Some(*class) == highest)
        .collect()
}

/// `(group, number, efficiency class)` of every logical processor.
fn processors(buffer: &[u64], length: usize) -> Vec<(u16, u32, u8)> {
    let mut found = Vec::new();
    let mut offset = 0;
    let length = length.min(size_of_val(buffer));
    while offset + CORE_RECORD <= length {
        // SAFETY: the record starts inside the buffer and at least
        // `CORE_RECORD` bytes of it are there; fields are read in place
        // without referencing the whole, larger, union.
        let (size, class, group, mask) = unsafe {
            let record = buffer
                .as_ptr()
                .cast::<u8>()
                .add(offset)
                .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>();
            let core = addr_of!((*record).Anonymous).cast::<PROCESSOR_RELATIONSHIP>();
            let affinity = addr_of!((*core).GroupMask).read_unaligned()[0];
            (
                addr_of!((*record).Size).read_unaligned() as usize,
                addr_of!((*core).EfficiencyClass).read_unaligned(),
                affinity.Group,
                affinity.Mask,
            )
        };
        if size == 0 {
            break;
        }
        found.extend(
            (0..usize::BITS)
                .filter(|number| mask & (1 << number) != 0)
                .map(|number| (group, number, class)),
        );
        offset += size;
    }
    found
}
