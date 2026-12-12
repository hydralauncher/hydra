//! The facts database: the `SS` stream of the top-level `facts` block.
//!
//! ```text
//! "SXAP" 3 x u32, "SBDF" u32 count
//! per fact: packed-string id, u16 timed-record count, u16 n,
//!           n x (u16 value, f32 time, f32 expiry)
//! "EBDF"
//! ```
//!
//! The scripts read a fact as the sum of its values (`FactsQuerySum`);
//! values are read as i16 because scripts add -1 records.

use super::payload::packed_string;
use crate::bytes::{u16_le, u32_le};

pub struct Fact {
    pub name: String,
    pub sum: i64,
    pub records: u32,
}

pub struct FactTable {
    pub facts: Vec<Fact>,
    pub complete: bool,
}

impl FactTable {
    pub fn get(&self, name: &str) -> Option<i64> {
        self.facts
            .iter()
            .find(|fact| fact.name == name)
            .map(|fact| fact.sum)
    }
}

/// `body` is the stream body after the 16-byte `SXAP` header.
pub fn parse(body: &[u8]) -> Option<FactTable> {
    if body.get(..4)? != b"SBDF" {
        return None;
    }
    let count = usize::try_from(u32_le(body, 4)?).ok()?;
    // A fact takes at least 5 bytes.
    let mut facts = Vec::with_capacity(count.min(body.len() / 5));
    let mut at = 8usize;
    for _ in 0..count {
        let Some(fact) = read_fact(body, &mut at) else {
            return Some(FactTable {
                facts,
                complete: false,
            });
        };
        facts.push(fact);
    }
    let complete = body.get(at..at + 4) == Some(b"EBDF");
    Some(FactTable { facts, complete })
}

fn read_fact(body: &[u8], at: &mut usize) -> Option<Fact> {
    let name = packed_string(body, at)?;
    let records = usize::from(u16_le(body, *at + 2)?);
    *at += 4;
    let mut sum = 0i64;
    for index in 0..records {
        sum += i64::from(u16_le(body, *at + index * 10)? as i16);
    }
    *at += records * 10;
    if *at > body.len() {
        return None;
    }
    Some(Fact {
        name,
        sum,
        records: records as u32,
    })
}
