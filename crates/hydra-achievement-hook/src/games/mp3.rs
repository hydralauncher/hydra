use std::sync::atomic::{AtomicUsize, Ordering};

use super::passed::{self, PassedList};
use super::{found, hook};
use crate::memory::{Scanner, read, read_bytes};

mod retro;

const GIVE_REGISTRATION: &str = "68 ? ? ? ? 68 92 C9 2B 82 E8";
const PASSED_REGISTRATION: &str = "68 ? ? ? ? 68 E9 5B 6A 13 E8";
const HANDLER: [u8; 12] = [
    0x56, 0x8B, 0x74, 0x24, 0x08, 0x8B, 0x46, 0x0C, 0x8B, 0x00, 0x50, 0xE8,
];
const WRAPPER: [u8; 6] = [0x8B, 0x44, 0x24, 0x04, 0x50, 0xB9];
const PASSED_HEAD: [u8; 3] = [0x56, 0x8B, 0xB1];
const PASSED_LIST: [u8; 2] = [0x81, 0xC1];
const PASSED_LIST_AT: usize = 20;
const REGISTRATION_WINDOW: usize = 48;
const HIGHEST: i32 = 114;
const NAMES: [(i32, &str); 67] = [
    (6, "SP_FEEL_THE_PAYNE"),
    (7, "SP_SERIOUS_PAYNE"),
    (8, "SP_MAXIMUM_PAYNE"),
    (9, "SP_FEELS_NO_PAYNE"),
    (12, "SP_PART_I_COMPLETE"),
    (13, "SP_PART_II_COMPLETE"),
    (19, "SP_PART_III_COMPLETE"),
    (22, "NEW_YORK_MINUTE"),
    (23, "SP_HARDCORE_NEW_YORK_MINUTE"),
    (25, "SP_OUT_THE_WINDOW"),
    (26, "SP_THE_ONE_EYED_MAN_IS_KING"),
    (27, "SP_ONE_BULLET_AT_A_TIME"),
    (28, "SP_THAT_OLD_FAMILIAR_FEELING"),
    (29, "SP_AMIDST_THE_WRECKAGE"),
    (30, "SP_SO_MUCH_FOR_BEING_SUBTLE"),
    (31, "SP_DEATH_IS_INEVITABLE"),
    (33, "SP_TROUBLE_HAD_COME_TO_ME"),
    (34, "SP_ALONG_FOR_THE_RIDE"),
    (36, "SP_SOMETIMES_YOU_GET_LUCKY"),
    (37, "SP_IT_WAS_CHAOS_AND_LUCK"),
    (38, "SP_THE_ROAD_KILL_BEHIND_ME"),
    (39, "AM_I_NOT_MERCYFUL"),
    (40, "SP_OLD_PAINLESS"),
    (41, "SP_THERE_IS_NO_SPOON"),
    (55, "SP_PINEAPPLE_EXPRESS"),
    (56, "SP_A_BULLET_ALWAYS_TELLS_THE_TRUTH"),
    (57, "SPMP_DODGE_THIS"),
    (67, "SPMP_IM_TOO_OLD_FOR_THIS"),
    (68, "SP_THE_GUNSHOT_HOLDS_NO_FEAR"),
    (69, "SP_GUNS_LOTS_OF_GUNS"),
    (70, "SP_ADDICTION"),
    (71, "COP_WORK"),
    (73, "SP_THE_PRIVATE_AND_THE_DICK"),
    (75, "GOLDTRIGGER"),
    (76, "ALL_GRINDS_COMPLETE"),
    (77, "FULL_MONTY"),
    (78, "PAYNE_BRINGER"),
    (79, "MAX_PAYNE_INVITATIONAL"),
    (81, "MAN_OF_MANY_WEAPONS"),
    (82, "MAN_OF_MANY_FACES"),
    (83, "DEATHMATCH_CHALLENGE"),
    (84, "GRAVE_ROBBER"),
    (85, "THE_GAMBLER"),
    (86, "SWEEP"),
    (87, "TRAINING_COMPLETE"),
    (89, "DEAREST_OF_ALL_MY_FRIENDS"),
    (90, "DLC2_AIR_ACE"),
    (91, "DLC2_EXPRESS_CHECKOUT"),
    (92, "DLC2_LONG_ARM_LAW"),
    (93, "DLC2_M4_MURDER"),
    (94, "DLC2_NOSE_CLEAN"),
    (95, "DLC5_OLD_SCHOOL_MOVES"),
    (97, "DLC4_EARLY_ADOPTER"),
    (99, "DLC4_WMD"),
    (100, "DLC4_60_SECONDS_OF_INTIMIDATION"),
    (103, "DLC5_LONG_ARM_LAWLESS"),
    (104, "DLC5_BAR_BRAWLER"),
    (105, "DLC5_OUCH_MY_HEAD"),
    (106, "DLC5_WELCOME_ABOARD"),
    (107, "DLC5_DRINKERS_REVENGE"),
    (108, "DL6_3_BLIND_MICE"),
    (109, "DLC6_SWEATY_BETTY"),
    (110, "DLC6_BETTY_CONFETTI"),
    (111, "DLC6_RESISTING_ARREST"),
    (112, "DLC6_BREAKING_AND_ENTERING"),
    (113, "DLC6_IT_LOOKED_EASY_ENOUGH"),
    (114, "DLC6_BREAKING_THE_4TH"),
];

static ORIGINAL_GIVE: AtomicUsize = AtomicUsize::new(0);

type Give = unsafe extern "C" fn(i32) -> bool;

fn name(id: i32) -> Option<&'static str> {
    NAMES
        .iter()
        .find(|(known, _)| *known == id)
        .map(|(_, name)| *name)
}

fn relative(at: usize) -> Option<usize> {
    let displacement: i32 = read(at)?;
    Some((at + 4).wrapping_add_signed(displacement as isize))
}

fn registered_handler(registration: usize) -> Option<usize> {
    let slot: u32 = read(registration + 1)?;
    let start = registration.checked_sub(REGISTRATION_WINDOW)?;
    let mut window = [0u8; REGISTRATION_WINDOW];
    if !read_bytes(start, &mut window) {
        return None;
    }
    let wanted = (slot + 4).to_le_bytes();
    window.windows(10).find_map(|bytes| {
        (bytes[0] == 0xC7 && bytes[1] == 0x05 && bytes[2..6] == wanted)
            .then(|| u32::from_le_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]) as usize)
    })
}

fn wrapper_behind(handler: usize) -> Option<usize> {
    let mut head = [0u8; HANDLER.len()];
    if !read_bytes(handler, &mut head) || head != HANDLER {
        return None;
    }
    let mut target = relative(handler + HANDLER.len())?;
    if read::<u8>(target)? == 0xE9 {
        target = relative(target + 1)?;
    }
    let mut start = [0u8; WRAPPER.len()];
    (read_bytes(target, &mut start) && start == WRAPPER).then_some(target)
}

fn manager_call(wrapper: usize) -> Option<(usize, usize)> {
    let manager: u32 = read(wrapper + WRAPPER.len())?;
    let call = wrapper + WRAPPER.len() + 4;
    if read::<u8>(call)? != 0xE8 {
        return None;
    }
    Some((manager as usize, relative(call + 1)?))
}

fn passed_list(scanner: &Scanner) -> Result<PassedList, String> {
    let registration = found(scanner, PASSED_REGISTRATION, "HAS_ACHIEVEMENT_BEEN_PASSED")?;
    let wrapper = registered_handler(registration)
        .and_then(wrapper_behind)
        .ok_or("HAS_ACHIEVEMENT_BEEN_PASSED has an unexpected shape")?;
    let (manager, check) = manager_call(wrapper).ok_or("the passed check is unreadable")?;
    let mut head = [0u8; PASSED_HEAD.len()];
    let mut list_op = [0u8; PASSED_LIST.len()];
    if !read_bytes(check, &mut head)
        || head != PASSED_HEAD
        || !read_bytes(check + PASSED_LIST_AT, &mut list_op)
        || list_op != PASSED_LIST
    {
        return Err("the passed check has an unexpected shape".into());
    }
    let count: u32 = read(check + PASSED_HEAD.len()).ok_or("the passed count is unreadable")?;
    let list: u32 =
        read(check + PASSED_LIST_AT + PASSED_LIST.len()).ok_or("the passed list is unreadable")?;
    if count <= list {
        return Err("the passed list has an unexpected layout".into());
    }
    Ok(PassedList {
        count: manager + count as usize,
        list: manager + list as usize,
        capacity: ((count - list) / 4) as usize,
        highest: HIGHEST,
    })
}

pub(super) fn install(scanner: &Scanner) -> Result<String, String> {
    let registration = found(scanner, GIVE_REGISTRATION, "GIVE_ACHIEVEMENT_TO_PLAYER")?;
    let give = registered_handler(registration)
        .and_then(wrapper_behind)
        .ok_or("GIVE_ACHIEVEMENT_TO_PLAYER has an unexpected shape")?;
    let passed = passed_list(scanner)?;
    hook(give, give_detour as *mut _, &ORIGINAL_GIVE)?;
    passed::watch(passed, name);
    let saved = retro::install(scanner);
    Ok(format!(
        "the award function at {give:#x} is hooked, earned list at {:#x} ({} slots), {saved}",
        passed.list, passed.capacity
    ))
}

unsafe extern "C" fn give_detour(id: i32) -> bool {
    let address = ORIGINAL_GIVE.load(Ordering::Acquire);
    let result = if address == 0 {
        false
    } else {
        let original = unsafe { std::mem::transmute::<usize, Give>(address) };
        unsafe { original(id) }
    };
    let _ = std::panic::catch_unwind(|| passed::award(id, name));
    result
}
