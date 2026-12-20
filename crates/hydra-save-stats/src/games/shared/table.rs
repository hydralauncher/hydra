use std::sync::OnceLock;

use crate::table_data;

pub trait Field: Sized {
    fn parse(text: &'static str) -> Option<Self>;
}

impl Field for &'static str {
    fn parse(text: &'static str) -> Option<Self> {
        Some(text)
    }
}

impl Field for u8 {
    fn parse(text: &'static str) -> Option<Self> {
        text.parse().ok()
    }
}

impl Field for u16 {
    fn parse(text: &'static str) -> Option<Self> {
        text.parse().ok()
    }
}

impl Field for u32 {
    fn parse(text: &'static str) -> Option<Self> {
        text.parse().ok()
    }
}

pub trait Row: Sized {
    fn parse(line: &'static str) -> Option<Self>;
}

fn single<A: Field>(fields: &mut std::str::Split<'static, char>) -> Option<A> {
    A::parse(fields.next()?)
}

impl<A: Field> Row for A {
    fn parse(line: &'static str) -> Option<Self> {
        let mut fields = line.split('\t');
        let a = single(&mut fields)?;
        fields.next().is_none().then_some(a)
    }
}

macro_rules! tuple_row {
    ($($field:ident),+) => {
        impl<$($field: Field),+> Row for ($($field,)+) {
            fn parse(line: &'static str) -> Option<Self> {
                let mut fields = line.split('\t');
                let row = ($(single::<$field>(&mut fields)?,)+);
                fields.next().is_none().then_some(row)
            }
        }
    };
}

tuple_row!(A, B);
tuple_row!(A, B, C);
tuple_row!(A, B, C, D);
tuple_row!(A, B, C, D, E, F, G);

pub struct Table<T: 'static> {
    raw: &'static str,
    rows: OnceLock<Vec<T>>,
}

impl<T: Row> Table<T> {
    pub const fn new(raw: &'static str) -> Self {
        Self {
            raw,
            rows: OnceLock::new(),
        }
    }

    pub fn rows(&'static self) -> &'static [T] {
        self.rows.get_or_init(|| {
            table_data::lines(self.raw)
                .into_iter()
                .filter_map(T::parse)
                .collect()
        })
    }

    #[cfg(test)]
    pub fn is_complete(&'static self) -> bool {
        self.rows().len() == table_data::lines(self.raw).len()
    }
}
