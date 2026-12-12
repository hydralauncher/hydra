use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;

use super::types::{BuiltLocalSaveFile, DiscoveredLocalSaveFile};
use crate::cloud_save::hashing::batch::format_modified_at;

pub const MAX_SNAPSHOT_FILE_COUNT: usize = 500;
pub const MAX_SNAPSHOT_TOTAL_SIZE_BYTES: u64 = 2_147_483_647;

#[derive(Debug, PartialEq)]
pub struct InitialFileMetadata {
    pub size_bytes: f64,
    pub last_modified_at: String,
}

pub struct PreparedSnapshotFiles {
    pub metadata_by_path: HashMap<String, InitialFileMetadata>,
    pub unavailable_paths: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub enum LocalSnapshotGuardError {
    TooManyFiles,
    SnapshotTooLarge,
    DuplicateFile,
    HashSizeMismatch,
}

impl fmt::Display for LocalSnapshotGuardError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::TooManyFiles => "cloud_save_too_many_files",
            Self::SnapshotTooLarge => "cloud_save_snapshot_too_large",
            Self::DuplicateFile => "cloud_save_duplicate_file",
            Self::HashSizeMismatch => "cloud_save_hash_size_mismatch",
        })
    }
}

fn validate_unique(files: &[DiscoveredLocalSaveFile]) -> Result<(), LocalSnapshotGuardError> {
    let mut identities = HashSet::with_capacity(files.len());
    for file in files {
        if !identities.insert((&file.variant_id, &file.raw_path, &file.relative_path)) {
            return Err(LocalSnapshotGuardError::DuplicateFile);
        }
    }
    Ok(())
}

pub fn prepare_snapshot_files_best_effort(
    files: &[DiscoveredLocalSaveFile],
) -> Result<PreparedSnapshotFiles, LocalSnapshotGuardError> {
    validate_unique(files)?;

    let mut metadata_by_path = HashMap::with_capacity(files.len());
    let mut unavailable_paths = Vec::new();
    for file in files {
        let Ok(metadata) = fs::metadata(&file.absolute_path) else {
            unavailable_paths.push(file.absolute_path.clone());
            continue;
        };
        if !metadata.is_file() {
            unavailable_paths.push(file.absolute_path.clone());
            continue;
        }
        let Ok(modified) = metadata.modified() else {
            unavailable_paths.push(file.absolute_path.clone());
            continue;
        };
        let Ok(last_modified_at) = format_modified_at(modified) else {
            unavailable_paths.push(file.absolute_path.clone());
            continue;
        };
        metadata_by_path.insert(
            file.absolute_path.clone(),
            InitialFileMetadata {
                size_bytes: metadata.len() as f64,
                last_modified_at,
            },
        );
    }
    Ok(PreparedSnapshotFiles {
        metadata_by_path,
        unavailable_paths,
    })
}

pub fn validate_built_files(files: &[BuiltLocalSaveFile]) -> Result<u64, LocalSnapshotGuardError> {
    let mut total_size_bytes = 0_u64;
    let mut size_by_hash = HashMap::new();
    for file in files {
        let size_bytes = file.size_bytes as u64;
        total_size_bytes = total_size_bytes
            .checked_add(size_bytes)
            .ok_or(LocalSnapshotGuardError::SnapshotTooLarge)?;
        if let Some(previous_size) = size_by_hash.insert(&file.hash, size_bytes) {
            if previous_size != size_bytes {
                return Err(LocalSnapshotGuardError::HashSizeMismatch);
            }
        }
    }
    Ok(total_size_bytes)
}
