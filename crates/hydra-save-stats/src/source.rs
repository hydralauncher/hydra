use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::Arc;

/// Files bigger than this are never read whole; a parser that needs one must
/// ask for a prefix.
pub const MAX_READ_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone)]
pub enum FileContent {
    Path(PathBuf),
    Bytes(Arc<[u8]>),
}

/// One file of a cloud save snapshot, named the way the snapshot names it:
/// `raw_path` is the save location template (`<winAppData>/EldenRing/<storeUserId>`),
/// `relative_path` the file below it, with `/` separators.
#[derive(Debug, Clone)]
pub struct SaveFile {
    pub raw_path: String,
    pub relative_path: String,
    pub size: u64,
    pub modified_at_ms: Option<i64>,
    pub content: FileContent,
    /// The value that replaced `<storeUserId>` in `raw_path` for this file
    /// (the Steam `userdata` folder name, or the variant's SteamID64), when
    /// the snapshot knows it. Some games derive their save encryption key from
    /// it. It is a decryption input only: parsers never put it, or anything
    /// derived from it, into a document.
    pub store_user_id: Option<String>,
}

impl SaveFile {
    pub fn from_bytes(raw_path: &str, relative_path: &str, bytes: impl Into<Arc<[u8]>>) -> Self {
        let bytes = bytes.into();
        Self {
            raw_path: raw_path.to_owned(),
            relative_path: relative_path.to_owned(),
            size: bytes.len() as u64,
            modified_at_ms: None,
            content: FileContent::Bytes(bytes),
            store_user_id: None,
        }
    }

    pub fn file_name(&self) -> &str {
        self.relative_path
            .rsplit('/')
            .next()
            .unwrap_or(&self.relative_path)
    }

    pub fn parent_dir(&self) -> &str {
        self.relative_path
            .rsplit_once('/')
            .map_or("", |(dir, _)| dir)
    }

    pub fn read(&self) -> io::Result<Vec<u8>> {
        self.read_prefix(MAX_READ_BYTES)
    }

    /// Opens the file once for reads at fixed places
    /// ([`RangeReader::read_range`]), for formats whose stats sit at known
    /// offsets in a big file: a parser reads only the bytes it needs.
    pub fn ranges(&self) -> io::Result<RangeReader<'_>> {
        Ok(RangeReader {
            source: match &self.content {
                FileContent::Bytes(bytes) => RangeSource::Bytes(bytes),
                FileContent::Path(path) => RangeSource::File(std::fs::File::open(path)?),
            },
        })
    }

    pub fn read_prefix(&self, limit: u64) -> io::Result<Vec<u8>> {
        match &self.content {
            FileContent::Bytes(bytes) => {
                let end = bytes
                    .len()
                    .min(usize::try_from(limit).unwrap_or(usize::MAX));
                Ok(bytes[..end].to_vec())
            }
            FileContent::Path(path) => {
                let mut buffer = Vec::new();
                std::fs::File::open(path)?
                    .take(limit)
                    .read_to_end(&mut buffer)?;
                Ok(buffer)
            }
        }
    }
}

/// A save file opened once, for reads at fixed places ([`SaveFile::ranges`]).
pub struct RangeReader<'a> {
    source: RangeSource<'a>,
}

enum RangeSource<'a> {
    Bytes(&'a [u8]),
    File(std::fs::File),
}

impl RangeReader<'_> {
    /// Up to `len` bytes (at most [`MAX_READ_BYTES`]) starting at `offset`:
    /// fewer at the end of the file, none past it.
    pub fn read_range(&mut self, offset: u64, len: u64) -> io::Result<Vec<u8>> {
        let len = len.min(MAX_READ_BYTES);
        match &mut self.source {
            RangeSource::Bytes(bytes) => {
                let start = usize::try_from(offset)
                    .unwrap_or(usize::MAX)
                    .min(bytes.len());
                let end = start
                    .saturating_add(usize::try_from(len).unwrap_or(usize::MAX))
                    .min(bytes.len());
                Ok(bytes[start..end].to_vec())
            }
            RangeSource::File(file) => {
                file.seek(SeekFrom::Start(offset))?;
                let mut buffer = Vec::new();
                Read::by_ref(file).take(len).read_to_end(&mut buffer)?;
                Ok(buffer)
            }
        }
    }
}
