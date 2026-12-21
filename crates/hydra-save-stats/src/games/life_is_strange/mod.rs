pub const MAX_COUNT: u32 = 1_000_000;
pub const MAX_ID_LEN: usize = 96;
#[cfg(feature = "schemas")]
pub const MAX_TEXT_LEN: usize = 96;
#[cfg(feature = "schemas")]
pub const DATE_LEN: usize = 10;
#[cfg(feature = "schemas")]
pub const MAX_NAME_LEN: usize = MAX_ID_LEN * 2;

const SCENE_PART_MAX: usize = 3;
const DAYS_PER_ERA: i64 = 146_097;
const DAYS_BEFORE_EPOCH: i64 = 719_468;
const YEARS_PER_ERA: i64 = 400;
const MAX_YEAR: i64 = 9999;
const MAX_MONTH: i64 = 12;
const MAX_MONTH_DAY: i64 = 31;

pub fn count(value: i64) -> u32 {
    value.clamp(0, i64::from(MAX_COUNT)) as u32
}

pub fn add_capped(total: &mut u32, value: u32, max: u32) {
    *total = total.saturating_add(value).min(max);
}

pub fn count_len(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(MAX_COUNT).min(MAX_COUNT)
}

pub fn is_id(text: &str) -> bool {
    !text.is_empty() && text.len() <= MAX_ID_LEN && text.bytes().all(|byte| byte.is_ascii_graphic())
}

pub fn episode_of(name: &str, episodes: usize) -> Option<u32> {
    let digit = name
        .strip_prefix(['E', 'e'])?
        .chars()
        .next()?
        .to_digit(10)?;
    (1..=episodes as u32).contains(&digit).then_some(digit)
}

pub fn date(year: i64, month: i64, day: i64) -> Option<String> {
    ((1..=MAX_YEAR).contains(&year)
        && (1..=MAX_MONTH).contains(&month)
        && (1..=MAX_MONTH_DAY).contains(&day))
    .then(|| format!("{year:04}-{month:02}-{day:02}"))
}

pub fn date_of_days(days: i64) -> Option<String> {
    let days = days.checked_add(DAYS_BEFORE_EPOCH)?;
    let era = days.div_euclid(DAYS_PER_ERA);
    let of_era = days.rem_euclid(DAYS_PER_ERA);
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * YEARS_PER_ERA + i64::from(month <= 2);
    date(year, month, day)
}

fn is_scene_part(part: &str) -> bool {
    part.len() <= SCENE_PART_MAX
        && part.starts_with(|ch: char| ch == 'E' || ch.is_ascii_digit())
        && part.bytes().any(|byte| byte.is_ascii_digit())
}

fn push_words(out: &mut String, part: &str) {
    let letters: Vec<char> = part.chars().collect();
    for (at, &letter) in letters.iter().enumerate() {
        let before = at.checked_sub(1).map(|at| letters[at]);
        let starts_word = match before {
            Some(before) if before.is_lowercase() => true,
            Some(before) if before.is_uppercase() => {
                letters.get(at + 1).is_some_and(|next| next.is_lowercase())
            }
            _ => false,
        };
        if letter.is_uppercase() && starts_word {
            out.push(' ');
        }
        out.push(letter);
    }
}

pub fn words(id: &str) -> String {
    let mut out = String::with_capacity(id.len());
    for part in id.split('_').skip_while(|part| is_scene_part(part)) {
        if !out.is_empty() {
            out.push(' ');
        }
        push_words(&mut out, part);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPISODES: usize = 5;

    #[test]
    fn reads_episode_numbers() {
        assert_eq!(episode_of("E3_2A_Camp", EPISODES), Some(3));
        assert_eq!(episode_of("e1_s04a_scificlub", EPISODES), Some(1));
        assert_eq!(episode_of("E6_1A", EPISODES), None);
        assert_eq!(episode_of("SP_NeighborNote", EPISODES), None);
    }

    #[test]
    fn turns_ids_into_words() {
        assert_eq!(words("E5_2A_HDMComics"), "HDM Comics");
        assert_eq!(
            words("E4_9A_LisbethHouse_FanMail"),
            "Lisbeth House Fan Mail"
        );
        assert_eq!(words("Arms_Tattoo"), "Arms Tattoo");
        assert_eq!(words("E5_4A"), "");
    }

    #[test]
    fn turns_day_numbers_into_dates() {
        assert_eq!(date_of_days(0).as_deref(), Some("1970-01-01"));
        assert_eq!(date_of_days(19_782).as_deref(), Some("2024-02-29"));
        assert_eq!(date_of_days(i64::MAX), None);
    }

    #[test]
    fn rejects_impossible_dates() {
        assert_eq!(date(2025, 8, 24).as_deref(), Some("2025-08-24"));
        assert_eq!(date(0, 1, 1), None);
        assert_eq!(date(2025, 13, 1), None);
    }
}
