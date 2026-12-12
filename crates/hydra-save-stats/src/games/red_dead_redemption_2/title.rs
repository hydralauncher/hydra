//! The header title the load menu shows, in the game's language:
//! "(Autosave) <last mission> (17.0%) - 11/18/24 02:07:14". Adapted from the save-insights
//! RDR2 parser, which was checked on real saves in many languages.

const OPEN_PARENS: [char; 2] = ['(', '（'];
const CLOSE_PARENS: [char; 2] = [')', '）'];
const PERCENT_SIGNS: [char; 2] = ['%', '％'];

/// Splits a title into the mission text and the completion percent it shows.
pub fn split(title: &str) -> (Option<String>, Option<f64>) {
    let body = strip_leading_group(title.trim());
    match find_completion(body) {
        Some((open, completion)) => (
            non_empty(body.get(..open).unwrap_or_default()),
            Some(completion),
        ),
        None => (non_empty(strip_date(body)), None),
    }
}

/// Drops a leading "(Autosave)" style group, but not a leading "(42.0%)".
fn strip_leading_group(text: &str) -> &str {
    let Some(inner) = text.strip_prefix(OPEN_PARENS) else {
        return text;
    };
    let Some((close, paren)) = inner.char_indices().find(|(_, c)| CLOSE_PARENS.contains(c)) else {
        return text;
    };
    let rest = inner
        .get(close + paren.len_utf8()..)
        .unwrap_or_default()
        .trim_start();
    if rest.is_empty() || parse_percent(inner.get(..close).unwrap_or_default()).is_some() {
        text
    } else {
        rest
    }
}

fn find_completion(text: &str) -> Option<(usize, f64)> {
    text.char_indices()
        .rev()
        .filter(|(_, c)| OPEN_PARENS.contains(c))
        .find_map(|(open, paren)| {
            let inner = text.get(open + paren.len_utf8()..)?;
            let close = inner.find(CLOSE_PARENS)?;
            parse_percent(inner.get(..close)?).map(|completion| (open, completion))
        })
}

fn parse_percent(text: &str) -> Option<f64> {
    let text = text.trim();
    let number = text
        .strip_suffix(PERCENT_SIGNS)
        .or_else(|| text.strip_prefix(PERCENT_SIGNS))?
        .trim();
    if number.is_empty()
        || !number
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.' || byte == b',')
    {
        return None;
    }
    let value: f64 = number.replace(',', ".").parse().ok()?;
    (0.0..=100.0).contains(&value).then_some(value)
}

fn strip_date(text: &str) -> &str {
    match text.rsplit_once(" - ") {
        Some((head, tail))
            if tail.bytes().any(|byte| byte.is_ascii_digit())
                && tail
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || b"/.:- ".contains(&byte)) =>
        {
            head.trim_end()
        }
        _ => text,
    }
}

fn non_empty(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}
