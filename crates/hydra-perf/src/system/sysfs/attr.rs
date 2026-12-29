use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// Longer than any number or status word sysfs gives.
const VALUE_BYTES: usize = 64;

pub fn with_text<T>(path: &Path, parse: impl FnOnce(&str) -> Option<T>) -> Option<T> {
    let mut buffer = [0; VALUE_BYTES];
    let length = File::open(path).ok()?.read(&mut buffer).ok()?;
    parse(std::str::from_utf8(&buffer[..length]).ok()?.trim())
}

pub fn number<T: FromStr>(path: &Path) -> Option<T> {
    with_text(path, |text| text.parse().ok())
}

/// The entries of `directory` called `prefix` followed by a number, in that
/// number's order.
pub fn numbered(directory: &Path, prefix: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut found: Vec<(u32, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name();
            let index = name.to_str()?.strip_prefix(prefix)?.parse().ok()?;
            Some((index, entry.path()))
        })
        .collect();
    found.sort_unstable_by_key(|(index, _)| *index);
    found.into_iter().map(|(_, path)| path).collect()
}
