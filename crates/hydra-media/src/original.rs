use std::borrow::Cow;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

const MAX_OPEN: usize = if cfg!(windows) { 4096 } else { 64 };
const SPILL_ABOVE: usize = 1024 * 1024;

static OPEN: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone)]
pub struct Original(Body);

#[derive(Clone)]
enum Body {
    File(Arc<OpenFile>),
    Memory(Arc<[u8]>),
    Embedded(&'static [u8]),
}

struct OpenFile {
    file: File,
    len: u64,
}

impl OpenFile {
    fn new(file: File) -> Option<Self> {
        if OPEN.fetch_add(1, Ordering::Relaxed) >= MAX_OPEN {
            OPEN.fetch_sub(1, Ordering::Relaxed);
            return None;
        }
        let mut open = OpenFile { file, len: 0 };
        open.len = open.file.metadata().ok()?.len();
        Some(open)
    }

    fn read_at(&self, buffer: &mut [u8], offset: u64) -> io::Result<usize> {
        #[cfg(windows)]
        return std::os::windows::fs::FileExt::seek_read(&self.file, buffer, offset);
        #[cfg(unix)]
        return std::os::unix::fs::FileExt::read_at(&self.file, buffer, offset);
    }
}

impl Drop for OpenFile {
    fn drop(&mut self) {
        OPEN.fetch_sub(1, Ordering::Relaxed);
    }
}

impl From<Vec<u8>> for Original {
    fn from(bytes: Vec<u8>) -> Self {
        Original(Body::Memory(bytes.into()))
    }
}

impl From<&'static [u8]> for Original {
    fn from(bytes: &'static [u8]) -> Self {
        Original(Body::Embedded(bytes))
    }
}

impl Original {
    pub(crate) fn open(path: &Path) -> Option<Self> {
        match OpenFile::new(File::open(path).ok()?) {
            Some(file) => Some(Original(Body::File(Arc::new(file)))),
            None => std::fs::read(path).ok().map(Original::from),
        }
    }

    pub fn is_rereadable(&self) -> bool {
        !matches!(self.0, Body::Memory(_))
    }

    pub fn bytes(&self) -> Option<Cow<'_, [u8]>> {
        match &self.0 {
            Body::File(open) => {
                let mut bytes = Vec::with_capacity(open.len as usize);
                self.file_reader(open).read_to_end(&mut bytes).ok()?;
                Some(Cow::Owned(bytes))
            }
            Body::Memory(bytes) => Some(Cow::Borrowed(bytes)),
            Body::Embedded(bytes) => Some(Cow::Borrowed(bytes)),
        }
    }

    pub fn reader(&self) -> Reader {
        match &self.0 {
            Body::File(open) => Reader::File(BufReader::new(self.file_reader(open))),
            Body::Memory(bytes) => Reader::Memory(Cursor::new(bytes.clone())),
            Body::Embedded(bytes) => Reader::Embedded(Cursor::new(bytes)),
        }
    }

    fn file_reader(&self, open: &Arc<OpenFile>) -> FileReader {
        FileReader {
            open: open.clone(),
            position: 0,
        }
    }
}

pub struct FileReader {
    open: Arc<OpenFile>,
    position: u64,
}

impl Read for FileReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.open.len {
            return Ok(0);
        }
        let read = self.open.read_at(buffer, self.position)?;
        self.position += read as u64;
        Ok(read)
    }
}

impl Seek for FileReader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let position = match to {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::End(offset) => self.open.len.checked_add_signed(offset),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
        };
        self.position = position.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.position)
    }
}

pub enum Reader {
    File(BufReader<FileReader>),
    Memory(Cursor<Arc<[u8]>>),
    Embedded(Cursor<&'static [u8]>),
}

macro_rules! each {
    ($reader:expr, $inner:ident => $call:expr) => {
        match $reader {
            Reader::File($inner) => $call,
            Reader::Memory($inner) => $call,
            Reader::Embedded($inner) => $call,
        }
    };
}

impl Read for Reader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        each!(self, inner => inner.read(buffer))
    }

    fn read_exact(&mut self, buffer: &mut [u8]) -> io::Result<()> {
        each!(self, inner => inner.read_exact(buffer))
    }
}

impl BufRead for Reader {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        each!(self, inner => inner.fill_buf())
    }

    fn consume(&mut self, amount: usize) {
        each!(self, inner => inner.consume(amount))
    }
}

impl Seek for Reader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        each!(self, inner => inner.seek(to))
    }
}

pub(crate) struct Download {
    cached: Option<PathBuf>,
    memory: Vec<u8>,
    spilled: Option<(PathBuf, File, usize)>,
}

impl Download {
    pub(crate) fn new(cached: Option<PathBuf>) -> Self {
        Download {
            cached,
            memory: Vec::new(),
            spilled: None,
        }
    }

    fn temporary(path: &Path) -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        path.with_extension(format!("{}-{n}.tmp", std::process::id()))
    }

    fn create(&mut self) -> Option<(PathBuf, File)> {
        let path = Self::temporary(self.cached.as_ref()?);
        let mut file = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .ok()?;
        if file.write_all(&self.memory).is_err() {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return None;
        }
        Some((path, file))
    }

    fn back_to_memory(&mut self) -> io::Result<()> {
        let Some((path, mut file, written)) = self.spilled.take() else {
            return Ok(());
        };
        self.cached = None;
        self.memory = vec![0; written];
        let read = file
            .rewind()
            .and_then(|()| file.read_exact(&mut self.memory));
        drop(file);
        let _ = std::fs::remove_file(path);
        read
    }

    pub(crate) fn finish(mut self) -> Original {
        let spilled = self.spilled.take().map(|(path, file, _)| (path, file));
        let Some((temporary, file)) = spilled.or_else(|| self.create()) else {
            return std::mem::take(&mut self.memory).into();
        };
        let cached = self
            .cached
            .take()
            .filter(|cached| std::fs::rename(&temporary, cached).is_ok());
        let original = match OpenFile::new(file) {
            Some(open) => Original(Body::File(Arc::new(open))),
            None if self.memory.is_empty() => {
                let path = cached.as_ref().unwrap_or(&temporary);
                std::fs::read(path).unwrap_or_default().into()
            }
            None => std::mem::take(&mut self.memory).into(),
        };
        if cached.is_none() {
            let _ = std::fs::remove_file(&temporary);
        }
        original
    }
}

impl Write for Download {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if let Some((_, file, written)) = &mut self.spilled {
            if file.write_all(bytes).is_ok() {
                *written += bytes.len();
                return Ok(bytes.len());
            }
            self.back_to_memory()?;
        }
        self.memory.extend_from_slice(bytes);
        if self.memory.len() > SPILL_ABOVE {
            match self.create() {
                Some((path, file)) => {
                    let written = std::mem::take(&mut self.memory).len();
                    self.spilled = Some((path, file, written));
                }
                None => self.cached = None,
            }
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for Download {
    fn drop(&mut self) {
        if let Some((path, file, _)) = self.spilled.take() {
            drop(file);
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("hydra-original-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i * 31 / 7) as u8).collect()
    }

    fn downloaded(path: &Path, bytes: &[u8]) -> Original {
        let mut download = Download::new(Some(path.to_path_buf()));
        for part in bytes.chunks(8000) {
            download.write_all(part).unwrap();
        }
        download.finish()
    }

    #[test]
    fn downloads_land_in_the_cache_whole() {
        let dir = folder("whole");
        for len in [0, 10, SPILL_ABOVE, SPILL_ABOVE * 3 + 17] {
            let path = dir.join(format!("{len}"));
            let bytes = sample(len);
            let original = downloaded(&path, &bytes);
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
            assert!(original.is_rereadable());
            assert_eq!(*original.bytes().unwrap(), bytes);
            let mut read = Vec::new();
            original.reader().read_to_end(&mut read).unwrap();
            assert_eq!(read, bytes);
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 4);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_open_original_outlives_its_cache_file() {
        let dir = folder("outlives");
        let path = dir.join("picture");
        let (first, second) = (sample(5000), vec![7; 9000]);
        let old = downloaded(&path, &first);
        let new = downloaded(&path, &second);
        assert_eq!(std::fs::read(&path).unwrap(), second);
        std::fs::remove_file(&path).unwrap();
        assert!(!path.exists());
        assert_eq!(*old.bytes().unwrap(), first);
        assert_eq!(*new.bytes().unwrap(), second);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_download_without_a_cache_stays_in_memory() {
        let bytes = sample(SPILL_ABOVE * 2);
        let missing = std::env::temp_dir()
            .join("hydra-no-such-folder")
            .join("picture");
        for cached in [None, Some(missing)] {
            let mut download = Download::new(cached);
            download.write_all(&bytes[..SPILL_ABOVE + 1]).unwrap();
            download.write_all(&bytes[SPILL_ABOVE + 1..]).unwrap();
            let original = download.finish();
            assert!(!original.is_rereadable());
            assert_eq!(*original.bytes().unwrap(), bytes);
        }
    }

    #[test]
    fn an_abandoned_download_leaves_no_file() {
        let dir = folder("abandoned");
        let mut download = Download::new(Some(dir.join("picture")));
        download.write_all(&sample(SPILL_ABOVE * 2)).unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        drop(download);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }
}
