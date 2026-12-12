const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
const HEX: &[u8; 16] = b"0123456789abcdef";

pub const SESSION_ID_HEX_LENGTH: usize = 16;
pub const WINDOWS_NAME_CAPACITY: usize = 48;
pub const POSIX_NAME_CAPACITY: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SessionId(pub u64);

impl SessionId {
    pub const fn hex(self) -> [u8; SESSION_ID_HEX_LENGTH] {
        let mut digits = [0u8; SESSION_ID_HEX_LENGTH];
        let mut index = 0;
        while index < SESSION_ID_HEX_LENGTH {
            let shift = (SESSION_ID_HEX_LENGTH - 1 - index) * 4;
            digits[index] = HEX[((self.0 >> shift) & 0xf) as usize];
            index += 1;
        }
        digits
    }

    pub fn from_hex(text: &str) -> Option<Self> {
        if text.len() != SESSION_ID_HEX_LENGTH {
            return None;
        }
        u64::from_str_radix(text, 16).ok().map(Self)
    }
}

pub const fn session_id(key: &str) -> SessionId {
    let bytes = key.as_bytes();
    let mut hash = FNV_OFFSET;
    let mut index = 0;
    while index < bytes.len() {
        hash ^= bytes[index] as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
        index += 1;
    }
    SessionId(hash)
}

struct Writer<T: Copy + Default, const N: usize> {
    units: [T; N],
    length: usize,
}

impl<T: Copy + Default, const N: usize> Writer<T, N> {
    fn new() -> Self {
        Self {
            units: [T::default(); N],
            length: 0,
        }
    }

    fn push(&mut self, unit: T) {
        if self.length + 1 < N {
            self.units[self.length] = unit;
            self.length += 1;
        }
    }

    fn text(&mut self, text: &str, convert: impl Fn(u8) -> T) {
        for byte in text.bytes() {
            self.push(convert(byte));
        }
    }

    fn decimal(&mut self, value: u32, convert: impl Fn(u8) -> T) {
        let mut digits = [0u8; 10];
        let mut count = 0;
        let mut rest = value;
        loop {
            digits[count] = b'0' + (rest % 10) as u8;
            count += 1;
            rest /= 10;
            if rest == 0 {
                break;
            }
        }
        while count > 0 {
            count -= 1;
            self.push(convert(digits[count]));
        }
    }

    fn hex(&mut self, id: SessionId, convert: impl Fn(u8) -> T) {
        for digit in id.hex() {
            self.push(convert(digit));
        }
    }
}

fn wide(byte: u8) -> u16 {
    u16::from(byte)
}

fn narrow(byte: u8) -> u8 {
    byte
}

pub fn session_name(id: SessionId) -> [u16; WINDOWS_NAME_CAPACITY] {
    let mut name = Writer::<u16, WINDOWS_NAME_CAPACITY>::new();
    name.text(r"Local\HydraOverlay4-s-", wide);
    name.hex(id, wide);
    name.units
}

pub fn ticket_name(pid: u32) -> [u16; WINDOWS_NAME_CAPACITY] {
    let mut name = Writer::<u16, WINDOWS_NAME_CAPACITY>::new();
    name.text(r"Local\HydraOverlay4-p-", wide);
    name.decimal(pid, wide);
    name.units
}

pub fn instance_mutex_name(pid: u32) -> [u16; WINDOWS_NAME_CAPACITY] {
    let mut name = Writer::<u16, WINDOWS_NAME_CAPACITY>::new();
    name.text(r"Local\HydraOverlayHook3-", wide);
    name.decimal(pid, wide);
    name.units
}

pub fn posix_session_name(uid: u32, id: SessionId) -> [u8; POSIX_NAME_CAPACITY] {
    let mut name = Writer::<u8, POSIX_NAME_CAPACITY>::new();
    name.text("/hydra-overlay4-", narrow);
    name.decimal(uid, narrow);
    name.text("-s-", narrow);
    name.hex(id, narrow);
    name.units
}
