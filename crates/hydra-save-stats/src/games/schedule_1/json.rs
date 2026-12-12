//! JSON accessors that treat a missing or mistyped field as absent, and the
//! item and stash helpers shared by every section.

use serde_json::Value;

/// Longest string copied into the document; longer ones are cut.
pub const MAX_TEXT: usize = 128;
/// Nested JSON strings (`BaseData`, item strings) go no deeper than this.
const MAX_NESTING: u32 = 8;

pub fn get<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.as_object()?.get(key)
}

pub fn bool_of(value: &Value, key: &str) -> Option<bool> {
    get(value, key)?.as_bool()
}

/// An integer field; a float that holds a whole number counts too.
pub fn int_of(value: &Value, key: &str) -> Option<i64> {
    let field = get(value, key)?;
    field.as_i64().or_else(|| {
        let float = field.as_f64()?;
        (float.fract() == 0.0 && float.abs() < 9.0e15).then_some(float as i64)
    })
}

pub fn float_of(value: &Value, key: &str) -> Option<f64> {
    get(value, key)?.as_f64().filter(|float| float.is_finite())
}

pub fn str_of<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    get(value, key)?.as_str()
}

pub fn array_of<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    get(value, key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Dollars (a float) to whole cents; out-of-range values saturate at
/// [`crate::MAX_SAFE_INTEGER`].
pub fn cents(dollars: f64) -> i64 {
    const CENTS_PER_DOLLAR: f64 = 100.0;
    const LIMIT: f64 = crate::MAX_SAFE_INTEGER as f64;
    if dollars.is_finite() {
        (dollars * CENTS_PER_DOLLAR).round().clamp(-LIMIT, LIMIT) as i64
    } else {
        0
    }
}

/// Copies at most [`MAX_TEXT`] characters.
pub fn text(value: &str) -> String {
    value.chars().take(MAX_TEXT).collect()
}

/// A JSON object stored as a string inside another file (`BaseData`,
/// `Contents`, item strings), or the object itself in older layouts.
pub fn nested(value: &Value) -> Option<Value> {
    match value {
        Value::String(raw) if raw.trim_start().starts_with('{') => {
            serde_json::from_str::<Value>(raw)
                .ok()
                .filter(Value::is_object)
        }
        Value::Object(_) => Some(value.clone()),
        _ => None,
    }
}

/// `TitleCase` or `Snake_Case` to `snake_case`.
pub fn snake(name: &str) -> String {
    let mut out = String::new();
    let mut previous_lower = false;
    for character in name.chars().take(MAX_TEXT) {
        if character.is_ascii_alphanumeric() {
            if character.is_ascii_uppercase() && previous_lower && !out.ends_with('_') {
                out.push('_');
            }
            previous_lower = character.is_ascii_lowercase() || character.is_ascii_digit();
            out.push(character.to_ascii_lowercase());
        } else {
            if !out.is_empty() && !out.ends_with('_') {
                out.push('_');
            }
            previous_lower = false;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

/// A title to an id: lower case words joined by `_`, apostrophes dropped.
pub fn slug(title: &str) -> String {
    let mut out = String::new();
    for character in title.chars().take(MAX_TEXT) {
        if character.is_ascii_alphanumeric() {
            out.push(character.to_ascii_lowercase());
        } else if character == '\'' || character == '\u{2019}' {
            continue;
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

pub const QUALITIES: [&str; 5] = ["trash", "poor", "standard", "premium", "heavenly"];

pub fn quality_name(raw: &str) -> Option<&'static str> {
    QUALITIES
        .iter()
        .find(|name| name.eq_ignore_ascii_case(raw))
        .copied()
}

/// One item from an `ItemSet` (`{"DataType":"WeedData","ID":...}` strings).
pub struct ItemInfo {
    pub data_type: String,
    pub id: String,
    pub quantity: i64,
    pub quality: Option<&'static str>,
    pub packaging: Option<String>,
    pub cash: Option<f64>,
    pub color: Option<i64>,
    /// `IntegerItemData.Value` (rounds loaded).
    pub value: Option<i64>,
    /// `WateringCanData.CurrentFillAmount`.
    pub fill: Option<f64>,
}

impl ItemInfo {
    pub fn is_product(&self) -> bool {
        matches!(
            self.data_type.as_str(),
            "WeedData" | "MethData" | "CocaineData" | "ShroomData" | "ProductItemData"
        ) || self.packaging.is_some()
    }

    /// Units of product: a baggie holds 1, a jar 5 and a brick 20.
    pub fn product_units(&self) -> i64 {
        if !self.is_product() {
            return 0;
        }
        let per_package = match self.packaging.as_deref() {
            Some("jar") => 5,
            Some("brick") => 20,
            _ => 1,
        };
        self.quantity.max(0).saturating_mul(per_package)
    }
}

/// Reads one item; empty slots (no id, no cash) give `None`.
pub fn parse_item(value: &Value) -> Option<ItemInfo> {
    let item = nested(value)?;
    let data_type = str_of(&item, "DataType").unwrap_or_default().to_owned();
    let id = str_of(&item, "ID").unwrap_or_default();
    let cash = float_of(&item, "CashBalance");
    if id.is_empty() && cash.is_none() {
        return None;
    }
    Some(ItemInfo {
        data_type,
        id: text(if id.is_empty() { "cash" } else { id }),
        quantity: int_of(&item, "Quantity").unwrap_or(0),
        quality: str_of(&item, "Quality").and_then(quality_name),
        packaging: str_of(&item, "PackagingID")
            .filter(|packaging| !packaging.is_empty())
            .map(text),
        cash,
        color: int_of(&item, "Color"),
        value: int_of(&item, "Value"),
        fill: float_of(&item, "CurrentFillAmount"),
    })
}

/// Cash, product units and item stacks found in every `ItemSet` under a value.
#[derive(Default)]
pub struct Stash {
    pub cash: f64,
    pub product_units: i64,
    pub items: i64,
}

impl Stash {
    pub fn add(&mut self, item: &ItemInfo) {
        if let Some(cash) = item.cash {
            self.cash += cash.max(0.0);
        } else {
            self.items += 1;
        }
        self.product_units = self.product_units.saturating_add(item.product_units());
    }

    pub fn merge(&mut self, other: &Stash) {
        self.cash += other.cash;
        self.product_units = self.product_units.saturating_add(other.product_units);
        self.items = self.items.saturating_add(other.items);
    }
}

/// Walks a value, nested JSON strings included, and adds every item of every
/// `Items` list. The placed object's own item (`ItemString`) and an
/// employee's carried template are not contents, so they are skipped.
pub fn walk_stash(value: &Value, stash: &mut Stash) {
    walk(value, stash, 0);
}

fn walk(value: &Value, stash: &mut Stash, depth: u32) {
    if depth > MAX_NESTING {
        return;
    }
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                match key.as_str() {
                    "Items" if child.is_array() => {
                        for entry in child.as_array().map_or(&[][..], Vec::as_slice) {
                            if let Some(item) = parse_item(entry) {
                                stash.add(&item);
                            }
                        }
                    }
                    "ItemString" | "TemplateItemJSON" => {}
                    _ => walk(child, stash, depth + 1),
                }
            }
        }
        Value::Array(list) => {
            for child in list {
                walk(child, stash, depth + 1);
            }
        }
        Value::String(raw) if raw.trim_start().starts_with('{') => {
            if let Ok(inner) = serde_json::from_str::<Value>(raw) {
                walk(&inner, stash, depth + 1);
            }
        }
        _ => {}
    }
}

/// `DateTimeData` (local wall clock, no zone) to milliseconds as if UTC.
pub fn local_ms(value: &Value) -> Option<i64> {
    let year = int_of(value, "Year")?;
    let month = int_of(value, "Month")?;
    let day = int_of(value, "Day")?;
    let hour = int_of(value, "Hour").unwrap_or(0);
    let minute = int_of(value, "Minute").unwrap_or(0);
    let second = int_of(value, "Second").unwrap_or(0);
    if !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
    {
        return None;
    }
    // Days from the civil date (Howard Hinnant's algorithm).
    let shifted = if month <= 2 { year - 1 } else { year };
    let era = shifted.div_euclid(400);
    let year_of_era = shifted - era * 400;
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    Some(((days * 24 + hour) * 60 + minute) * 60_000 + second * 1000)
}
