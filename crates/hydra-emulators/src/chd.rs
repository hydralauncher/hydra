//! A CHD reader based on libchdr (BSD-3-Clause, copyright Aaron Giles,
//! Romain Tisserand): the leading hunks of a V5 CHD, decoded so the serial
//! scan can read SYSTEM.CNF / PARAM.SFO off the disc.
//!
//! Codecs: zlib, LZMA and zstd, plain or in their CD-ROM wrappers (`cdzl`,
//! `cdlz`, `cdzs`: the sector data only, the subcode and the ECC are left
//! out). A hunk that can't be decoded (a `cdfl` FLAC audio hunk, a parent
//! reference, a broken one) is skipped, never aborting the scan.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const CD_FRAME_SIZE: usize = 2448;
const CD_MAX_SECTOR_DATA: usize = 2352;

const COMPRESSION_TYPE_0: u8 = 0;
const COMPRESSION_TYPE_3: u8 = 3;
const COMPRESSION_NONE: u8 = 4;
const COMPRESSION_SELF: u8 = 5;
const COMPRESSION_PARENT: u8 = 6;
const COMPRESSION_RLE_SMALL: u32 = 7;
const COMPRESSION_RLE_LARGE: u32 = 8;
const COMPRESSION_SELF_0: u8 = 9;
const COMPRESSION_SELF_1: u8 = 10;
const COMPRESSION_PARENT_SELF: u8 = 11;
const COMPRESSION_PARENT_0: u8 = 12;
const COMPRESSION_PARENT_1: u8 = 13;

const fn tag(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}

const CODEC_NONE: u32 = 0;
const CODEC_ZLIB: u32 = tag(b"zlib");
const CODEC_LZMA: u32 = tag(b"lzma");
const CODEC_ZSTD: u32 = tag(b"zstd");
const CODEC_CD_ZLIB: u32 = tag(b"cdzl");
const CODEC_CD_LZMA: u32 = tag(b"cdlz");
const CODEC_CD_ZSTD: u32 = tag(b"cdzs");

/// Decoded bytes the scan stops after.
const CHD_SCAN_LIMIT: usize = 16 * 1024 * 1024;
/// Upper bound on hunks examined. A full CD is ~40k hunks, but the data
/// track (with SYSTEM.CNF) sits at the start, so the whole disc is never
/// walked.
const MAX_HUNKS_SCANNED: usize = 24000;

/// A codec tag back to its FourCC ("none", "cdfl") for the log.
fn untag(n: u32) -> String {
    if n == 0 {
        return "none".into();
    }
    let s: String = n
        .to_be_bytes()
        .iter()
        .filter(|b| (0x20..=0x7e).contains(*b))
        .map(|&b| b as char)
        .collect();
    if s.is_empty() { "?".into() } else { s }
}

// ---- the bit reader and the map's Huffman decoder -----------------------------

struct Bitstream<'a> {
    data: &'a [u8],
    buffer: u32,
    bits: i32,
    doffset: usize,
}

impl<'a> Bitstream<'a> {
    fn new(data: &'a [u8]) -> Self {
        Bitstream {
            data,
            buffer: 0,
            bits: 0,
            doffset: 0,
        }
    }

    fn fill(&mut self) {
        while self.bits <= 24 {
            if let Some(&byte) = self.data.get(self.doffset) {
                self.buffer |= (byte as u32).wrapping_shl((24 - self.bits) as u32);
            }
            self.doffset += 1;
            self.bits += 8;
        }
    }

    fn peek(&mut self, numbits: u32) -> u32 {
        if numbits == 0 {
            return 0;
        }
        if numbits as i32 > self.bits {
            self.fill();
        }
        self.buffer >> (32 - numbits.min(32))
    }

    fn remove(&mut self, numbits: u32) {
        self.buffer = self.buffer.wrapping_shl(numbits);
        self.bits -= numbits as i32;
    }

    fn read(&mut self, numbits: u32) -> u32 {
        let r = self.peek(numbits);
        self.remove(numbits);
        r
    }

    fn overflow(&self) -> bool {
        self.doffset as i64 - (self.bits / 8) as i64 > self.data.len() as i64
    }
}

fn rle_num_bits(maxbits: u32) -> u32 {
    if maxbits >= 16 {
        5
    } else if maxbits >= 8 {
        4
    } else {
        3
    }
}

struct HuffmanDecoder {
    numcodes: usize,
    maxbits: u32,
    numbits: Vec<u8>,
    codebits: Vec<u32>,
    lookup: Vec<u32>,
}

impl HuffmanDecoder {
    fn new(numcodes: usize, maxbits: u32) -> Self {
        HuffmanDecoder {
            numcodes,
            maxbits,
            numbits: vec![0; numcodes],
            codebits: vec![0; numcodes],
            lookup: vec![0; 1 << maxbits],
        }
    }

    fn decode_one(&self, bits: &mut Bitstream) -> u32 {
        let lookup = self.lookup[bits.peek(self.maxbits) as usize];
        bits.remove(lookup & 0x1f);
        lookup >> 5
    }

    fn import_tree_rle(&mut self, bits: &mut Bitstream) -> bool {
        let numbits = rle_num_bits(self.maxbits);
        let mut curnode = 0;
        while curnode < self.numcodes {
            let nodebits = bits.read(numbits);
            if nodebits != 1 {
                self.numbits[curnode] = nodebits as u8;
                curnode += 1;
                continue;
            }
            let repbits = bits.read(numbits);
            if repbits == 1 {
                self.numbits[curnode] = repbits as u8;
                curnode += 1;
                continue;
            }
            let repcount = bits.read(numbits) as usize + 3;
            if repcount + curnode > self.numcodes {
                return false;
            }
            for _ in 0..repcount {
                self.numbits[curnode] = repbits as u8;
                curnode += 1;
            }
        }
        curnode == self.numcodes && self.assign_canonical_codes() && self.build_lookup_table()
    }

    fn assign_canonical_codes(&mut self) -> bool {
        let mut bithisto = [0u32; 33];
        for &nb in &self.numbits {
            if nb as u32 > self.maxbits {
                return false;
            }
            if nb <= 32 {
                bithisto[nb as usize] += 1;
            }
        }
        let mut curstart = 0u32;
        for codelen in (1..=32).rev() {
            let nextstart = (curstart + bithisto[codelen]) >> 1;
            if codelen != 1 && nextstart * 2 != curstart + bithisto[codelen] {
                return false;
            }
            bithisto[codelen] = curstart;
            curstart = nextstart;
        }
        for c in 0..self.numcodes {
            let nb = self.numbits[c] as usize;
            if nb > 0 {
                self.codebits[c] = bithisto[nb];
                bithisto[nb] += 1;
            }
        }
        true
    }

    fn build_lookup_table(&mut self) -> bool {
        let end = 1u64 << self.maxbits;
        for c in 0..self.numcodes {
            let nb = self.numbits[c] as u32;
            if nb == 0 {
                continue;
            }
            let value = ((c as u32) << 5) | (nb & 0x1f);
            let shift = self.maxbits - nb;
            let dest = (self.codebits[c] as u64) << shift;
            let destend = (((self.codebits[c] as u64) + 1) << shift).wrapping_sub(1);
            if dest >= end || destend >= end || destend < dest {
                return false;
            }
            for i in dest..=destend {
                self.lookup[i as usize] = value;
            }
        }
        true
    }
}

// ---- LZMA (lc 3, lp 0, pb 2, no header, as chdman writes it) ----------------

const LZMA_LC: u32 = 3;
const LZMA_PB: u32 = 2;
const PROB_INIT: u16 = 1024;

struct RangeDecoder<'a> {
    src: &'a [u8],
    pos: usize,
    code: u32,
    range: u32,
}

impl RangeDecoder<'_> {
    fn byte(&mut self) -> u32 {
        let b = self.src.get(self.pos).copied().unwrap_or(0);
        self.pos += 1;
        b as u32
    }

    fn normalize(&mut self) {
        if self.range < 1 << 24 {
            self.range <<= 8;
            self.code = (self.code << 8) | self.byte();
        }
    }

    fn bit(&mut self, probs: &mut [u16], idx: usize) -> u32 {
        let Some(v) = probs.get(idx).copied() else {
            return 0;
        };
        let bound = (self.range >> 11).wrapping_mul(v as u32);
        let bit = if self.code < bound {
            self.range = bound;
            probs[idx] = v + ((2048 - v) >> 5);
            0
        } else {
            self.code = self.code.wrapping_sub(bound);
            self.range = self.range.wrapping_sub(bound);
            probs[idx] = v - (v >> 5);
            1
        };
        self.normalize();
        bit
    }

    fn direct(&mut self, mut num_bits: u32) -> u32 {
        let mut res = 0u32;
        loop {
            self.range >>= 1;
            self.code = self.code.wrapping_sub(self.range);
            let t = 0u32.wrapping_sub(self.code >> 31);
            self.code = self.code.wrapping_add(self.range & t);
            self.normalize();
            res = (res << 1).wrapping_add(t.wrapping_add(1));
            num_bits -= 1;
            if num_bits == 0 {
                break;
            }
        }
        res
    }

    fn bit_tree(&mut self, probs: &mut [u16], off: usize, num_bits: u32) -> u32 {
        let mut m = 1usize;
        for _ in 0..num_bits {
            m = (m << 1) + self.bit(probs, off + m) as usize;
        }
        (m - (1 << num_bits)) as u32
    }

    fn bit_tree_reverse(&mut self, probs: &mut [u16], off: usize, num_bits: u32) -> u32 {
        let mut m = 1usize;
        let mut sym = 0u32;
        for i in 0..num_bits {
            let b = self.bit(probs, off + m);
            m = (m << 1) + b as usize;
            sym |= b << i;
        }
        sym
    }
}

struct LenDecoder {
    choice: Vec<u16>,
    choice2: Vec<u16>,
    low: Vec<u16>,
    mid: Vec<u16>,
    high: Vec<u16>,
}

fn probs(n: usize) -> Vec<u16> {
    vec![PROB_INIT; n]
}

impl LenDecoder {
    fn new() -> Self {
        LenDecoder {
            choice: probs(1),
            choice2: probs(1),
            low: probs(16 * 8),
            mid: probs(16 * 8),
            high: probs(256),
        }
    }

    fn decode(&mut self, rc: &mut RangeDecoder, pos_state: usize) -> u32 {
        if rc.bit(&mut self.choice, 0) == 0 {
            return rc.bit_tree(&mut self.low, pos_state * 8, 3);
        }
        if rc.bit(&mut self.choice2, 0) == 0 {
            return 8 + rc.bit_tree(&mut self.mid, pos_state * 8, 3);
        }
        16 + rc.bit_tree(&mut self.high, 0, 8)
    }
}

fn next_literal_state(state: usize) -> usize {
    if state < 4 {
        0
    } else if state < 10 {
        state - 3
    } else {
        state - 6
    }
}

/// `out_len` bytes of a raw LZMA stream (an end marker or the length stops
/// it; bytes past the input read as zero).
pub fn lzma_decode(src: &[u8], out_len: usize) -> Vec<u8> {
    let mut out = vec![0u8; out_len];
    let mut out_pos = 0usize;
    let mut rc = RangeDecoder {
        src,
        pos: 1,
        code: 0,
        range: 0xffff_ffff,
    };
    for _ in 0..4 {
        rc.code = (rc.code << 8) | rc.byte();
    }

    let mut is_match = probs(12 << 4);
    let mut is_rep = probs(12);
    let mut is_rep_g0 = probs(12);
    let mut is_rep_g1 = probs(12);
    let mut is_rep_g2 = probs(12);
    let mut is_rep0_long = probs(12 << 4);
    let mut pos_slot = probs(4 * 64);
    let mut spec_pos = probs(128);
    let mut align = probs(16);
    let mut literal = probs(0x300 << LZMA_LC);
    let mut len_dec = LenDecoder::new();
    let mut rep_len = LenDecoder::new();

    let mut state = 0usize;
    let (mut rep0, mut rep1, mut rep2, mut rep3) = (0u32, 0u32, 0u32, 0u32);
    let pb_mask = (1usize << LZMA_PB) - 1;
    // out[out_pos - rep0 - 1], zero before the start
    let back = |out: &[u8], out_pos: usize, rep0: u32| -> u8 {
        out_pos
            .checked_sub(rep0 as usize + 1)
            .and_then(|i| out.get(i).copied())
            .unwrap_or(0)
    };

    while out_pos < out_len {
        let pos_state = out_pos & pb_mask;
        if rc.bit(&mut is_match, (state << 4) + pos_state) == 0 {
            // a literal
            let prev = if out_pos > 0 { out[out_pos - 1] } else { 0 };
            let off = 0x300 * (prev as usize >> (8 - LZMA_LC));
            let mut symbol = 1usize;
            if state >= 7 {
                let mut match_byte = back(&out, out_pos, rep0) as usize;
                loop {
                    let match_bit = (match_byte >> 7) & 1;
                    match_byte = (match_byte << 1) & 0xff;
                    let bit = rc.bit(&mut literal, off + ((1 + match_bit) << 8) + symbol) as usize;
                    symbol = (symbol << 1) | bit;
                    if match_bit != bit || symbol >= 0x100 {
                        break;
                    }
                }
            }
            while symbol < 0x100 {
                symbol = (symbol << 1) | rc.bit(&mut literal, off + symbol) as usize;
            }
            out[out_pos] = (symbol & 0xff) as u8;
            out_pos += 1;
            state = next_literal_state(state);
            continue;
        }

        let len = if rc.bit(&mut is_rep, state) == 0 {
            // a new match
            rep3 = rep2;
            rep2 = rep1;
            rep1 = rep0;
            let len = len_dec.decode(&mut rc, pos_state);
            state = if state < 7 { 7 } else { 10 };
            let len_to_pos = len.min(3) as usize;
            let slot = rc.bit_tree(&mut pos_slot, len_to_pos * 64, 6);
            if slot < 4 {
                rep0 = slot;
            } else {
                let num_direct = (slot >> 1) - 1;
                rep0 = (2 | (slot & 1)) << num_direct;
                if slot < 14 {
                    let off = (rep0 - slot) as usize;
                    rep0 = rep0.wrapping_add(rc.bit_tree_reverse(&mut spec_pos, off, num_direct));
                } else {
                    rep0 = rep0.wrapping_add(rc.direct(num_direct - 4) << 4);
                    rep0 = rep0.wrapping_add(rc.bit_tree_reverse(&mut align, 0, 4));
                }
            }
            if rep0 == 0xffff_ffff {
                break;
            }
            len + 2
        } else {
            // a repeated match
            if rc.bit(&mut is_rep_g0, state) == 0 {
                if rc.bit(&mut is_rep0_long, (state << 4) + pos_state) == 0 {
                    state = if state < 7 { 9 } else { 11 };
                    out[out_pos] = back(&out, out_pos, rep0);
                    out_pos += 1;
                    continue;
                }
            } else {
                let dist;
                if rc.bit(&mut is_rep_g1, state) == 0 {
                    dist = rep1;
                } else {
                    if rc.bit(&mut is_rep_g2, state) == 0 {
                        dist = rep2;
                    } else {
                        dist = rep3;
                        rep3 = rep2;
                    }
                    rep2 = rep1;
                }
                rep1 = rep0;
                rep0 = dist;
            }
            let len = rep_len.decode(&mut rc, pos_state) + 2;
            state = if state < 7 { 8 } else { 11 };
            len
        };

        for _ in 0..len {
            if out_pos >= out_len {
                break;
            }
            out[out_pos] = back(&out, out_pos, rep0);
            out_pos += 1;
        }
    }
    out
}

// ---- the header, the map and the hunks -------------------------------------

struct Header {
    compression: [u32; 4],
    mapoffset: u64,
    hunkbytes: u32,
    hunkcount: usize,
    compressed: bool,
}

#[derive(Clone, Copy)]
struct MapEntry {
    comp: u8,
    length: u64,
    offset: u64,
}

fn be_u32(b: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn be_u64(b: &[u8], o: usize) -> u64 {
    u64::from_be_bytes(b[o..o + 8].try_into().unwrap_or([0; 8]))
}

fn be_u48(b: &[u8], o: usize) -> u64 {
    b[o..o + 6]
        .iter()
        .fold(0u64, |acc, &x| (acc << 8) | x as u64)
}

/// Up to `len` bytes at `pos` (fewer at the end of the file).
fn read_at(file: &mut File, pos: u64, len: usize) -> std::io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(pos))?;
    let mut buf = Vec::with_capacity(len);
    file.by_ref().take(len as u64).read_to_end(&mut buf)?;
    Ok(buf)
}

fn parse_header(raw: &[u8]) -> Option<Header> {
    if raw.len() < 124 || &raw[..8] != b"MComprHD" || be_u32(raw, 12) != 5 {
        return None;
    }
    let compression = [
        be_u32(raw, 16),
        be_u32(raw, 20),
        be_u32(raw, 24),
        be_u32(raw, 28),
    ];
    let logicalbytes = be_u64(raw, 32);
    let mapoffset = be_u64(raw, 40);
    let hunkbytes = be_u32(raw, 56);
    if hunkbytes == 0 {
        return None;
    }
    Some(Header {
        compression,
        mapoffset,
        hunkbytes,
        hunkcount: logicalbytes.div_ceil(hunkbytes as u64) as usize,
        compressed: compression[0] != CODEC_NONE,
    })
}

struct MapMeta {
    lengthbits: u32,
    selfbits: u32,
    parentbits: u32,
}

struct MapState {
    curoffset: u64,
    last_self: u64,
    last_parent: u64,
}

fn decode_comp_list(
    bits: &mut Bitstream,
    decoder: &HuffmanDecoder,
    hunkcount: usize,
) -> Option<Vec<u8>> {
    let mut comps = vec![0u8; hunkcount];
    let mut lastcomp = 0u8;
    let mut repcount = 0u32;
    for comp in comps.iter_mut() {
        if repcount > 0 {
            *comp = lastcomp;
            repcount -= 1;
            continue;
        }
        if bits.overflow() {
            return None;
        }
        let val = decoder.decode_one(bits);
        if val == COMPRESSION_RLE_SMALL {
            *comp = lastcomp;
            repcount = 2 + decoder.decode_one(bits);
        } else if val == COMPRESSION_RLE_LARGE {
            *comp = lastcomp;
            repcount = 2 + 16 + (decoder.decode_one(bits) << 4);
            repcount += decoder.decode_one(bits);
        } else {
            lastcomp = val as u8;
            *comp = lastcomp;
        }
    }
    Some(comps)
}

fn resolve_map_entry(
    bits: &mut Bitstream,
    comp: u8,
    h: usize,
    hunkbytes: u64,
    meta: &MapMeta,
    st: &mut MapState,
) -> MapEntry {
    // the unit size is taken as the hunk size
    let unitbytes = hunkbytes;
    let mut resolved = comp;
    let mut offset = st.curoffset;
    let mut length = 0;
    match comp {
        COMPRESSION_TYPE_0..=COMPRESSION_TYPE_3 => {
            length = bits.read(meta.lengthbits) as u64;
            st.curoffset += length;
            bits.read(16);
        }
        COMPRESSION_NONE => {
            length = hunkbytes;
            st.curoffset += length;
            bits.read(16);
        }
        COMPRESSION_SELF => {
            offset = bits.read(meta.selfbits) as u64;
            st.last_self = offset;
        }
        COMPRESSION_PARENT => {
            offset = bits.read(meta.parentbits) as u64;
            st.last_parent = offset;
        }
        COMPRESSION_SELF_0 | COMPRESSION_SELF_1 => {
            if comp == COMPRESSION_SELF_1 {
                st.last_self += 1;
            }
            resolved = COMPRESSION_SELF;
            offset = st.last_self;
        }
        COMPRESSION_PARENT_SELF => {
            resolved = COMPRESSION_PARENT;
            offset = (h as u64 * hunkbytes) / unitbytes;
            st.last_parent = offset;
        }
        COMPRESSION_PARENT_0 | COMPRESSION_PARENT_1 => {
            if comp == COMPRESSION_PARENT_1 {
                st.last_parent += hunkbytes / unitbytes;
            }
            resolved = COMPRESSION_PARENT;
            offset = st.last_parent;
        }
        _ => {}
    }
    MapEntry {
        comp: resolved,
        length,
        offset,
    }
}

fn decode_map(file: &mut File, header: &Header) -> Option<Vec<MapEntry>> {
    let Header {
        hunkcount,
        hunkbytes,
        mapoffset,
        ..
    } = *header;
    let hunkbytes = hunkbytes as u64;
    if !header.compressed {
        let raw = read_at(file, mapoffset, hunkcount * 4).ok()?;
        if raw.len() < hunkcount * 4 {
            return None;
        }
        return Some(
            (0..hunkcount)
                .map(|i| MapEntry {
                    comp: COMPRESSION_NONE,
                    length: hunkbytes,
                    offset: be_u32(&raw, i * 4) as u64 * hunkbytes,
                })
                .collect(),
        );
    }
    let map_header = read_at(file, mapoffset, 16).ok()?;
    if map_header.len() < 16 {
        return None;
    }
    let mapbytes = be_u32(&map_header, 0) as usize;
    let firstoffs = be_u48(&map_header, 4);
    let meta = MapMeta {
        lengthbits: map_header[12] as u32,
        selfbits: map_header[13] as u32,
        parentbits: map_header[14] as u32,
    };
    let compressed_map = read_at(file, mapoffset + 16, mapbytes).ok()?;
    if compressed_map.len() < mapbytes {
        return None;
    }
    let mut bits = Bitstream::new(&compressed_map);
    let mut decoder = HuffmanDecoder::new(16, 8);
    if !decoder.import_tree_rle(&mut bits) {
        return None;
    }
    let comps = decode_comp_list(&mut bits, &decoder, hunkcount)?;
    let mut st = MapState {
        curoffset: firstoffs,
        last_self: 0,
        last_parent: 0,
    };
    Some(
        comps
            .iter()
            .enumerate()
            .map(|(h, &comp)| resolve_map_entry(&mut bits, comp, h, hunkbytes, &meta, &mut st))
            .collect(),
    )
}

fn inflate_raw(src: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    flate2::read::DeflateDecoder::new(src)
        .read_to_end(&mut out)
        .ok()?;
    Some(out)
}

fn zstd_decode(src: &[u8]) -> Option<Vec<u8>> {
    zstd::stream::decode_all(src).ok()
}

/// A CD hunk: the base codec's sector data (ECC flags, then the base
/// stream's length, then the stream).
fn decode_cd_hunk(
    src: &[u8],
    hunkbytes: usize,
    base: impl FnOnce(&[u8], usize) -> Option<Vec<u8>>,
) -> Option<Vec<u8>> {
    let frames = hunkbytes / CD_FRAME_SIZE;
    let complen_bytes = if hunkbytes < 65536 { 2 } else { 3 };
    let ecc_bytes = (frames + 7) >> 3;
    let header_bytes = ecc_bytes + complen_bytes;
    let at = |i: usize| src.get(i).copied().unwrap_or(0) as usize;
    let mut complen_base = (at(ecc_bytes) << 8) | at(ecc_bytes + 1);
    if complen_bytes > 2 {
        complen_base = (complen_base << 8) | at(ecc_bytes + 2);
    }
    let start = header_bytes.min(src.len());
    let end = (header_bytes + complen_base).min(src.len());
    base(&src[start..end], frames * CD_MAX_SECTOR_DATA)
}

fn decode_hunk(
    file: &mut File,
    header: &Header,
    entries: &[MapEntry],
    hunk: usize,
    depth: u32,
) -> Option<Vec<u8>> {
    if depth > 8 {
        return None;
    }
    let entry = *entries.get(hunk)?;
    let hunkbytes = header.hunkbytes as usize;
    if !header.compressed {
        if entry.offset == 0 {
            return Some(vec![0; hunkbytes]);
        }
        return read_at(file, entry.offset, hunkbytes).ok();
    }
    match entry.comp {
        COMPRESSION_NONE => return read_at(file, entry.offset, entry.length as usize).ok(),
        COMPRESSION_SELF => {
            return decode_hunk(file, header, entries, entry.offset as usize, depth + 1);
        }
        COMPRESSION_PARENT => return None,
        _ => {}
    }
    if entry.comp > COMPRESSION_TYPE_3 {
        return None;
    }
    let codec = header.compression[entry.comp as usize];
    let compressed = read_at(file, entry.offset, entry.length as usize).ok()?;
    match codec {
        CODEC_ZLIB => inflate_raw(&compressed),
        CODEC_LZMA => Some(lzma_decode(&compressed, hunkbytes)),
        CODEC_ZSTD => zstd_decode(&compressed),
        CODEC_CD_ZLIB => decode_cd_hunk(&compressed, hunkbytes, |input, _| inflate_raw(input)),
        CODEC_CD_LZMA => decode_cd_hunk(&compressed, hunkbytes, |input, len| {
            Some(lzma_decode(input, len))
        }),
        CODEC_CD_ZSTD => decode_cd_hunk(&compressed, hunkbytes, |input, _| zstd_decode(input)),
        _ => None,
    }
}

/// The first hunks a V5 CHD decodes to (up to 16 MiB, 24000 hunks), or
/// None when nothing could be read.
pub fn read_leading_data(path: &Path) -> Option<Vec<Vec<u8>>> {
    let mut file = File::open(path).ok()?;
    let raw = read_at(&mut file, 0, 124).ok()?;
    let Some(header) = parse_header(&raw) else {
        log::info!(
            "[chd] unsupported header {}: magic {:?}, version {}",
            path.display(),
            String::from_utf8_lossy(&raw[..raw.len().min(8)]),
            if raw.len() >= 16 {
                be_u32(&raw, 12) as i64
            } else {
                -1
            }
        );
        return None;
    };
    let codecs: Vec<String> = header.compression.iter().map(|&c| untag(c)).collect();
    let Some(entries) = decode_map(&mut file, &header) else {
        log::info!(
            "[chd] map decode failed {}: codecs {codecs:?}",
            path.display()
        );
        return None;
    };
    let mut chunks = Vec::new();
    let mut decoded = 0usize;
    let mut skipped = 0usize;
    let max_hunks = header.hunkcount.min(MAX_HUNKS_SCANNED);
    for h in 0..max_hunks {
        if decoded >= CHD_SCAN_LIMIT {
            break;
        }
        // a hunk that can't be decoded (a cdfl audio hunk) never stops the
        // scan: the serial is in the data hunks
        match decode_hunk(&mut file, &header, &entries, h, 0) {
            Some(chunk) => {
                decoded += chunk.len();
                chunks.push(chunk);
            }
            None => skipped += 1,
        }
    }
    log::info!(
        "[chd] leading-data scan {}: codecs {codecs:?}, {} hunks, {} decoded, {skipped} skipped, {decoded} bytes",
        path.display(),
        header.hunkcount,
        chunks.len(),
    );
    (!chunks.is_empty()).then_some(chunks)
}
