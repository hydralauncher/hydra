/// Decodes one LZ4 block (no frame header) into exactly `expected_len` bytes.
pub fn decompress_block(src: &[u8], expected_len: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(expected_len);
    let mut i = 0;
    loop {
        let token = *src.get(i)?;
        i += 1;

        let literal_len = read_length(src, &mut i, usize::from(token >> 4))?;
        let literal_end = i.checked_add(literal_len)?;
        out.extend_from_slice(src.get(i..literal_end)?);
        i = literal_end;
        if out.len() > expected_len {
            return None;
        }
        if i == src.len() {
            break;
        }

        let offset = usize::from(u16::from_le_bytes([*src.get(i)?, *src.get(i + 1)?]));
        i += 2;
        if offset == 0 || offset > out.len() {
            return None;
        }
        let match_len = read_length(src, &mut i, usize::from(token & 0x0f))?.checked_add(4)?;
        if out.len() + match_len > expected_len {
            return None;
        }
        let start = out.len() - offset;
        for k in 0..match_len {
            let byte = out[start + k];
            out.push(byte);
        }
    }
    (out.len() == expected_len).then_some(out)
}

fn read_length(src: &[u8], i: &mut usize, nibble: usize) -> Option<usize> {
    let mut len = nibble;
    if nibble == 15 {
        loop {
            let byte = *src.get(*i)?;
            *i += 1;
            len = len.checked_add(usize::from(byte))?;
            if byte != 255 {
                break;
            }
        }
    }
    Some(len)
}

/// Decodes one LZ4 frame (magic `04 22 4D 18`) into exactly `expected_len`
/// bytes. Blocks may be linked (a match can reach into earlier blocks), so all
/// blocks decode into one buffer; checksums are skipped, not verified.
pub fn decompress_frame(src: &[u8], expected_len: usize) -> Option<Vec<u8>> {
    if src.get(..4)? != [0x04, 0x22, 0x4d, 0x18] {
        return None;
    }
    let flags = *src.get(4)?;
    if flags >> 6 != 1 {
        return None;
    }
    let block_checksums = flags & 0x10 != 0;
    let content_size = flags & 0x08 != 0;
    let dictionary = flags & 0x01 != 0;
    // FLG, BD, the optional content size and dictionary id, then the header checksum.
    let mut i = 4 + 2 + if content_size { 8 } else { 0 } + if dictionary { 4 } else { 0 } + 1;
    let mut out = Vec::with_capacity(expected_len);
    loop {
        let word = u32::from_le_bytes(src.get(i..i + 4)?.try_into().ok()?);
        i += 4;
        if word == 0 {
            break;
        }
        let len = usize::try_from(word & 0x7fff_ffff).ok()?;
        let block = src.get(i..i.checked_add(len)?)?;
        i += len;
        if word & 0x8000_0000 != 0 {
            if out.len() + block.len() > expected_len {
                return None;
            }
            out.extend_from_slice(block);
        } else {
            decompress_block_append(block, &mut out, expected_len)?;
        }
        if block_checksums {
            i = i.checked_add(4)?;
        }
    }
    (out.len() == expected_len).then_some(out)
}

/// Decodes one LZ4 block onto the end of `out`, whose earlier bytes matches
/// may reference; fails rather than grow `out` past `max_len`.
pub fn decompress_block_append(src: &[u8], out: &mut Vec<u8>, max_len: usize) -> Option<()> {
    let mut i = 0;
    loop {
        let token = *src.get(i)?;
        i += 1;

        let literal_len = read_length(src, &mut i, usize::from(token >> 4))?;
        let literal_end = i.checked_add(literal_len)?;
        if out.len().checked_add(literal_len)? > max_len {
            return None;
        }
        out.extend_from_slice(src.get(i..literal_end)?);
        i = literal_end;
        if i == src.len() {
            return Some(());
        }

        let offset = usize::from(u16::from_le_bytes([*src.get(i)?, *src.get(i + 1)?]));
        i += 2;
        if offset == 0 || offset > out.len() {
            return None;
        }
        let match_len = read_length(src, &mut i, usize::from(token & 0x0f))?.checked_add(4)?;
        if out.len().checked_add(match_len)? > max_len {
            return None;
        }
        let start = out.len() - offset;
        for k in 0..match_len {
            let byte = out[start + k];
            out.push(byte);
        }
    }
}
