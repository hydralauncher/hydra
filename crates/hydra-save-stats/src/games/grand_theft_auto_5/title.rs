//! The load-menu title the game writes into the header:
//! `[(Autosave) ]<last mission> (<percent>%) - MM/DD/YY HH:MM:SS`. The mission name and the
//! autosave word are in the game's language; the date is always month/day/year in the PC's
//! local time (checked against file times on the corpus: day/month never fits better).

pub struct Title {
    pub mission: Option<String>,
    pub percent: Option<f64>,
    /// `YYYY-MM-DDTHH:MM:SS`, local time without a zone.
    pub saved_at_local: Option<String>,
}

pub fn parse(title: &str) -> Title {
    let (head, saved_at_local) = match title.rsplit_once(" - ") {
        Some((head, date)) => match date_time(date.trim()) {
            Some(stamp) => (head, Some(stamp)),
            None => (title, None),
        },
        None => (title, None),
    };
    let head = head.trim();
    let (head, percent) = match head
        .strip_suffix("%)")
        .and_then(|rest| rest.rsplit_once('('))
    {
        Some((rest, number)) => match number.trim().replace(',', ".").parse::<f64>() {
            Ok(value) if (0.0..=100.0).contains(&value) => (rest.trim_end(), Some(value)),
            _ => (head, None),
        },
        None => (head, None),
    };
    // Autosave titles start with a bracketed word in the game's language.
    let mission = match head
        .strip_prefix('(')
        .and_then(|rest| rest.split_once(") "))
    {
        Some((_, rest)) => rest.trim(),
        None => head,
    };
    Title {
        mission: (!mission.is_empty() && mission.chars().count() <= 128)
            .then(|| mission.to_owned()),
        percent,
        saved_at_local,
    }
}

/// `MM/DD/YY HH:MM:SS` to an ISO local date-time in 2000-2099.
fn date_time(text: &str) -> Option<String> {
    let (date, time) = text.split_once(' ')?;
    let mut date = date.split('/').map(|part| part.parse::<u32>().ok());
    let (month, day, year) = (date.next()??, date.next()??, date.next()??);
    let mut time = time.split(':').map(|part| part.parse::<u32>().ok());
    let (hour, minute, second) = (time.next()??, time.next()??, time.next()??);
    if date.next().is_some() || time.next().is_some() {
        return None;
    }
    let valid = (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && year < 100
        && hour < 24
        && minute < 60
        && second < 60;
    valid.then(|| {
        format!(
            "{:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}",
            2000 + year
        )
    })
}
