//! Platform names to emulator systems and RetroArch platforms. The one copy:
//! `hydra-emulators::known` re-exports these.

/// `/\bword\b/` on a lowercased string (ASCII letters, digits and `_` are
/// word characters).
fn has_word(text: &str, word: &str) -> bool {
    let bytes = text.as_bytes();
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    text.match_indices(word).any(|(at, _)| {
        let end = at + word.len();
        (at == 0 || !is_word(bytes[at - 1])) && (end >= bytes.len() || !is_word(bytes[end]))
    })
}

/// `/a\s*b\s*c/`: the parts in order, any whitespace between them.
fn has_spaced(text: &str, parts: &[&str]) -> bool {
    let Some((first, rest)) = parts.split_first() else {
        return true;
    };
    text.match_indices(first).any(|(at, _)| {
        let mut tail = &text[at + first.len()..];
        rest.iter()
            .all(|part| match tail.trim_start().strip_prefix(part) {
                Some(after) => {
                    tail = after;
                    true
                }
                None => false,
            })
    })
}

/// `/playstation(?!\s*(?:[5-9]|vita))/`: a PlayStation that isn't the 5
/// and later or the Vita.
fn is_first_playstation(text: &str) -> bool {
    text.match_indices("playstation").any(|(at, word)| {
        let rest = text[at + word.len()..].trim_start();
        !(rest.starts_with(|c: char| ('5'..='9').contains(&c)) || rest.starts_with("vita"))
    })
}

/// The emulator system: "psp", "ps4", "ps3", "ps2", "ps1" or "dolphin".
pub fn platform_to_system(platform: Option<&str>) -> Option<&'static str> {
    let p = platform.filter(|p| !p.is_empty())?.to_lowercase();
    if has_spaced(&p, &["playstation", "portable"]) || has_word(&p, "psp") {
        return Some("psp");
    }
    if has_spaced(&p, &["playstation", "4"]) || has_word(&p, "ps4") {
        return Some("ps4");
    }
    if has_spaced(&p, &["playstation", "3"]) || has_word(&p, "ps3") {
        return Some("ps3");
    }
    if has_spaced(&p, &["playstation", "2"]) || has_word(&p, "ps2") {
        return Some("ps2");
    }
    if is_first_playstation(&p) || has_word(&p, "ps1") || has_word(&p, "psx") {
        return Some("ps1");
    }
    if has_spaced(&p, &["game", "cube"]) {
        return Some("dolphin");
    }
    // /^(nintendo\s+)?wii$/ on the trimmed name
    let trimmed = p.trim();
    let rest = trimmed
        .strip_prefix("nintendo")
        .filter(|r| r.starts_with(char::is_whitespace))
        .map(str::trim_start)
        .unwrap_or(trimmed);
    (rest == "wii").then_some("dolphin")
}

/// The RetroArch platform: "gba", "gbc", "gb", "n64", "snes" or "nes".
pub fn platform_to_retroarch_platform(platform: Option<&str>) -> Option<&'static str> {
    let p = platform.filter(|p| !p.is_empty())?.to_lowercase();
    if has_spaced(&p, &["game", "boy", "advance"]) || has_word(&p, "gba") {
        return Some("gba");
    }
    if has_spaced(&p, &["game", "boy", "color"]) || has_word(&p, "gbc") {
        return Some("gbc");
    }
    if has_spaced(&p, &["game", "boy"]) || has_word(&p, "gb") {
        return Some("gb");
    }
    if has_spaced(&p, &["nintendo", "64"]) || has_word(&p, "n64") {
        return Some("n64");
    }
    if has_spaced(&p, &["super", "nintendo"]) || has_word(&p, "snes") {
        return Some("snes");
    }
    if has_spaced(&p, &["nintendo", "entertainment", "system"])
        || has_word(&p, "nes")
        || has_word(&p, "famicom")
    {
        return Some("nes");
    }
    None
}
