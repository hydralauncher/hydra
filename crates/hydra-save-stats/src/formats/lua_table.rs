//! A bounded reader for Lua table literals, the save format of LÖVE games that
//! serialize their state as `return { ["key"]=value, ... }` (Balatro's `.jkr`
//! files, after inflating).
//!
//! It reads data, never code: tables, strings, numbers, booleans and `nil`.
//! Keys may be `[expr]=`, `name=` or positional. Lua prints non-finite numbers
//! as `inf`, `-inf` or `nan` (MSVC builds as `1.#INF`), which are identifiers
//! to a Lua loader; they are read back as the numbers they stand for. Any
//! other bare identifier reads as `nil`, the way an unset global would.
//! Nesting, the number of values and string sizes are capped, so hostile input
//! costs bounded time and memory and never panics.

/// Deeper nesting than this is not a save.
const MAX_DEPTH: usize = 64;
/// Every value parsed counts against this, tables included.
const MAX_VALUES: usize = 4_000_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Nil,
    Bool(bool),
    Number(f64),
    Str(String),
    Table(Table),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Key {
    Number(f64),
    Str(String),
    Bool(bool),
}

/// Entries in file order. Lua tables have no order; the file's order is kept
/// so output is stable.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Table {
    pub entries: Vec<(Key, Value)>,
}

impl Key {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Key::Str(text) => Some(text),
            _ => None,
        }
    }

    /// Integer keys only (`[3]=`); `[1.5]=` is not an index.
    pub fn as_index(&self) -> Option<i64> {
        match *self {
            Key::Number(number) if number.fract() == 0.0 && number.abs() < 9.0e15 => {
                Some(number as i64)
            }
            _ => None,
        }
    }
}

impl Value {
    pub fn as_table(&self) -> Option<&Table> {
        match self {
            Value::Table(table) => Some(table),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Value::Number(number) => Some(number),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match *self {
            Value::Bool(flag) => Some(flag),
            _ => None,
        }
    }

    /// A whole number that fits `i64` exactly; `None` for fractions,
    /// non-finite numbers and anything that is not a number.
    pub fn as_i64(&self) -> Option<i64> {
        let number = self.as_f64()?;
        (number.is_finite() && number.fract() == 0.0 && number.abs() < 9.0e15)
            .then_some(number as i64)
    }

    /// Lua truthiness: everything but `nil` and `false`.
    pub fn truthy(&self) -> bool {
        !matches!(self, Value::Nil | Value::Bool(false))
    }
}

impl Table {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries
            .iter()
            .find(|(entry_key, _)| entry_key.as_str() == Some(key))
            .map(|(_, value)| value)
    }

    pub fn index(&self, index: i64) -> Option<&Value> {
        self.entries
            .iter()
            .find(|(entry_key, _)| entry_key.as_index() == Some(index))
            .map(|(_, value)| value)
    }

    pub fn table(&self, key: &str) -> Option<&Table> {
        self.get(key)?.as_table()
    }

    pub fn str(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str()
    }

    pub fn f64(&self, key: &str) -> Option<f64> {
        self.get(key)?.as_f64()
    }

    pub fn i64(&self, key: &str) -> Option<i64> {
        self.get(key)?.as_i64()
    }

    pub fn bool(&self, key: &str) -> Option<bool> {
        self.get(key)?.as_bool()
    }

    /// Entries with string keys, in file order.
    pub fn named(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.entries
            .iter()
            .filter_map(|(key, value)| Some((key.as_str()?, value)))
    }

    /// Entries with integer keys, sorted by key.
    pub fn indexed(&self) -> Vec<(i64, &Value)> {
        let mut items: Vec<(i64, &Value)> = self
            .entries
            .iter()
            .filter_map(|(key, value)| Some((key.as_index()?, value)))
            .collect();
        items.sort_by_key(|(index, _)| *index);
        items
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Parses `return <value>` (or a bare value). `None` when the text is not a
/// complete literal or breaks a cap.
pub fn parse(text: &[u8]) -> Option<Value> {
    let mut parser = Parser {
        text,
        at: 0,
        values: 0,
    };
    parser.skip_space();
    if parser.rest().starts_with(b"return")
        && !parser
            .text
            .get(parser.at + 6)
            .is_some_and(|&byte| is_ident(byte))
    {
        parser.at += 6;
    }
    let value = parser.value(0)?;
    parser.skip_space();
    if parser.peek() == Some(b';') {
        parser.at += 1;
        parser.skip_space();
    }
    (parser.at == text.len()).then_some(value)
}

struct Parser<'a> {
    text: &'a [u8],
    at: usize,
    values: usize,
}

fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

impl Parser<'_> {
    fn rest(&self) -> &[u8] {
        self.text.get(self.at..).unwrap_or_default()
    }

    fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    fn skip_space(&mut self) {
        loop {
            match self.peek() {
                Some(byte) if byte.is_ascii_whitespace() => self.at += 1,
                Some(b'-') if self.rest().starts_with(b"--") => {
                    // A comment: long `--[[ ]]` or to the end of the line.
                    self.at += 2;
                    if let Some(level) = self.long_bracket_level() {
                        if self.long_string(level).is_none() {
                            self.at = self.text.len();
                        }
                    } else {
                        while let Some(byte) = self.peek() {
                            self.at += 1;
                            if byte == b'\n' {
                                break;
                            }
                        }
                    }
                }
                _ => return,
            }
        }
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        self.values += 1;
        if self.values > MAX_VALUES || depth > MAX_DEPTH {
            return None;
        }
        self.skip_space();
        match self.peek()? {
            b'{' => self.table(depth).map(Value::Table),
            b'"' | b'\'' => self.quoted().map(Value::Str),
            b'[' => {
                let level = self.long_bracket_level()?;
                self.long_string(level).map(Value::Str)
            }
            b'-' => {
                self.at += 1;
                self.skip_space();
                match self.value(depth + 1)? {
                    Value::Number(number) => Some(Value::Number(-number)),
                    _ => None,
                }
            }
            b'+' => None,
            byte if byte.is_ascii_digit() || byte == b'.' => self.number().map(Value::Number),
            byte if is_ident(byte) => Some(self.word()),
            _ => None,
        }
    }

    fn table(&mut self, depth: usize) -> Option<Table> {
        self.at += 1;
        let mut table = Table::default();
        let mut next_index = 1.0;
        loop {
            self.skip_space();
            match self.peek()? {
                b'}' => {
                    self.at += 1;
                    return Some(table);
                }
                b'[' if self.long_bracket_level().is_none() => {
                    self.at += 1;
                    let key = self.value(depth + 1)?;
                    self.skip_space();
                    self.expect(b']')?;
                    self.skip_space();
                    self.expect(b'=')?;
                    let value = self.value(depth + 1)?;
                    let key = match key {
                        Value::Str(text) => Key::Str(text),
                        Value::Number(number) if !number.is_nan() => Key::Number(number),
                        Value::Bool(flag) => Key::Bool(flag),
                        _ => return None,
                    };
                    table.entries.push((key, value));
                }
                byte if is_ident(byte) && !byte.is_ascii_digit() && self.is_name_key() => {
                    let start = self.at;
                    while self.peek().is_some_and(is_ident) {
                        self.at += 1;
                    }
                    let name = String::from_utf8_lossy(self.text.get(start..self.at)?).into_owned();
                    self.skip_space();
                    self.expect(b'=')?;
                    let value = self.value(depth + 1)?;
                    table.entries.push((Key::Str(name), value));
                }
                _ => {
                    let value = self.value(depth + 1)?;
                    table.entries.push((Key::Number(next_index), value));
                    next_index += 1.0;
                }
            }
            self.skip_space();
            match self.peek()? {
                b',' | b';' => self.at += 1,
                b'}' => {}
                _ => return None,
            }
        }
    }

    /// `name =` (but not `name ==`) starts a named field.
    fn is_name_key(&self) -> bool {
        let mut at = self.at;
        while self.text.get(at).copied().is_some_and(is_ident) {
            at += 1;
        }
        while self
            .text
            .get(at)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            at += 1;
        }
        self.text.get(at) == Some(&b'=') && self.text.get(at + 1) != Some(&b'=')
    }

    fn expect(&mut self, byte: u8) -> Option<()> {
        (self.peek()? == byte).then(|| self.at += 1)
    }

    fn word(&mut self) -> Value {
        let start = self.at;
        while self.peek().is_some_and(is_ident) {
            self.at += 1;
        }
        let word = self.text.get(start..self.at).unwrap_or_default();
        let value = match word {
            b"true" => Value::Bool(true),
            b"false" => Value::Bool(false),
            b"inf" | b"INF" | b"Infinity" => Value::Number(f64::INFINITY),
            b"nan" | b"NaN" | b"NAN" => Value::Number(f64::NAN),
            _ => Value::Nil,
        };
        // `-nan(ind)` and friends from some C runtimes.
        if matches!(value, Value::Number(_)) && self.peek() == Some(b'(') {
            let close = self.rest().iter().take(16).position(|&byte| byte == b')');
            if let Some(close) = close {
                self.at += close + 1;
            }
        }
        value
    }

    fn number(&mut self) -> Option<f64> {
        let start = self.at;
        let rest = self.rest();
        if rest.starts_with(b"0x") || rest.starts_with(b"0X") {
            self.at += 2;
            let digits = self.at;
            while self.peek().is_some_and(|byte| byte.is_ascii_hexdigit()) {
                self.at += 1;
            }
            let hex = std::str::from_utf8(self.text.get(digits..self.at)?).ok()?;
            return u64::from_str_radix(hex, 16)
                .ok()
                .map(|number| number as f64);
        }
        while let Some(byte) = self.peek() {
            let exponent_sign = (byte == b'+' || byte == b'-')
                && self.at > start
                && matches!(self.text.get(self.at - 1), Some(b'e' | b'E'));
            if byte.is_ascii_digit()
                || byte == b'.'
                || byte == b'e'
                || byte == b'E'
                || exponent_sign
            {
                self.at += 1;
            } else {
                break;
            }
        }
        let literal = std::str::from_utf8(self.text.get(start..self.at)?).ok()?;
        // MSVC prints infinities and NaNs as `1.#INF`, `1.#QNAN`, `1.#IND`.
        if self.peek() == Some(b'#') {
            self.at += 1;
            let word = self.word();
            return match word {
                Value::Nil => Some(f64::NAN),
                Value::Number(number) => Some(number),
                _ => None,
            };
        }
        literal.parse::<f64>().ok()
    }

    fn quoted(&mut self) -> Option<String> {
        let quote = self.peek()?;
        self.at += 1;
        let mut bytes = Vec::new();
        loop {
            let byte = self.peek()?;
            self.at += 1;
            match byte {
                _ if byte == quote => break,
                b'\\' => {
                    let escape = self.peek()?;
                    self.at += 1;
                    match escape {
                        b'n' | b'\n' => bytes.push(b'\n'),
                        b'r' => bytes.push(b'\r'),
                        b't' => bytes.push(b'\t'),
                        b'a' => bytes.push(0x07),
                        b'b' => bytes.push(0x08),
                        b'f' => bytes.push(0x0c),
                        b'v' => bytes.push(0x0b),
                        b'\r' => {
                            bytes.push(b'\n');
                            if self.peek() == Some(b'\n') {
                                self.at += 1;
                            }
                        }
                        b'x' => {
                            let hex =
                                std::str::from_utf8(self.text.get(self.at..self.at + 2)?).ok()?;
                            bytes.push(u8::from_str_radix(hex, 16).ok()?);
                            self.at += 2;
                        }
                        b'z' => {
                            while self.peek().is_some_and(|byte| byte.is_ascii_whitespace()) {
                                self.at += 1;
                            }
                        }
                        digit if digit.is_ascii_digit() => {
                            let mut code = u32::from(digit - b'0');
                            for _ in 0..2 {
                                match self.peek() {
                                    Some(next) if next.is_ascii_digit() => {
                                        code = code * 10 + u32::from(next - b'0');
                                        self.at += 1;
                                    }
                                    _ => break,
                                }
                            }
                            bytes.push(u8::try_from(code).ok()?);
                        }
                        other => bytes.push(other),
                    }
                }
                _ => bytes.push(byte),
            }
        }
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// At `[` followed by `=`* and `[`: the number of `=`.
    fn long_bracket_level(&self) -> Option<usize> {
        let rest = self.rest();
        if rest.first() != Some(&b'[') {
            return None;
        }
        let level = rest
            .iter()
            .skip(1)
            .take_while(|&&byte| byte == b'=')
            .count();
        (rest.get(level + 1) == Some(&b'[')).then_some(level)
    }

    fn long_string(&mut self, level: usize) -> Option<String> {
        self.at += level + 2;
        if self.rest().starts_with(b"\r\n") {
            self.at += 2;
        } else if self.peek() == Some(b'\n') {
            self.at += 1;
        }
        let start = self.at;
        let text = self.text;
        let rest = text.get(start..)?;
        let end = (0..rest.len()).find(|&at| {
            rest.get(at) == Some(&b']')
                && rest
                    .get(at + 1..at + 1 + level)
                    .is_some_and(|run| run.iter().all(|&byte| byte == b'='))
                && rest.get(at + 1 + level) == Some(&b']')
        })?;
        self.at = start + end + level + 2;
        Some(String::from_utf8_lossy(rest.get(..end)?).into_owned())
    }
}
