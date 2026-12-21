use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;

use crate::bytes::Reader;
use crate::formats::gvas::{self, PropertyList};

pub const MAGIC: &[u8] = b"GEVASEND";
pub const SAVE_CLASS: &[u8] = b"LIS2GameSaveData\0";
pub const CONTENT_MAGIC: &[u8] = b"_2S_SIL_";
pub const CONTENT_VERSION_BYTES: usize = 4;
pub const ENGINE_BYTES: usize = 10;
const MAX_HEADER_TEXT: usize = 256;
const MAX_INFLATED_BYTES: usize = 96 << 20;

fn text<'a>(reader: &mut Reader<'a>) -> Option<&'a [u8]> {
    let len = reader.u32()? as usize;
    (len <= MAX_HEADER_TEXT).then(|| reader.take(len)).flatten()
}

pub fn open(bytes: &[u8], budget: &mut usize) -> Option<PropertyList> {
    let mut reader = Reader::new(bytes);
    if reader.take(MAGIC.len())? != MAGIC {
        return None;
    }
    reader.u32()?;
    let object_version = reader.u32()?;
    reader.skip(ENGINE_BYTES)?;
    text(&mut reader)?;
    if text(&mut reader)? != SAVE_CLASS {
        return None;
    }
    let size = reader.u32()? as usize;
    if size > MAX_INFLATED_BYTES || size > *budget {
        return None;
    }
    let content = decompress_to_vec_zlib_with_limit(bytes.get(reader.pos()..)?, size).ok()?;
    *budget -= content.len();
    let properties = content
        .strip_prefix(CONTENT_MAGIC)?
        .get(CONTENT_VERSION_BYTES..)?;
    let save = gvas::parse_properties(properties, object_version, 0, false)?;
    (content.len() == size && save.complete).then_some(save)
}
