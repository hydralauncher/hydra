use serde::Serialize;
use sha2::{Digest, Sha256};

use super::types::BuildSnapshotAggregateHashInput;
use crate::cloud_save::identity::{normalize_rule_path, normalize_text, SnapshotVariant};

const SNAPSHOT_HASH_VERSION: u32 = 1;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CanonicalSnapshotVariant<'a> {
    variant_id: &'a str,
    kind: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    steam_id64: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    concrete_folder_id: Option<&'a str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CanonicalSnapshotFile<'a> {
    variant_id: &'a str,
    raw_path: &'a str,
    relative_path: &'a str,
    hash: &'a str,
    size_bytes: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CanonicalSnapshot<'a> {
    snapshot_hash_version: u32,
    variants: Vec<CanonicalSnapshotVariant<'a>>,
    files: Vec<CanonicalSnapshotFile<'a>>,
}

fn canonical_size_bytes(size_bytes: f64) -> Result<u64, String> {
    if !size_bytes.is_finite()
        || size_bytes < 0.0
        || size_bytes.fract() != 0.0
        || size_bytes >= u64::MAX as f64
    {
        return Err("cloud_save_invalid_size_bytes".to_string());
    }

    Ok(size_bytes as u64)
}

fn validate_variant(variant: &SnapshotVariant) -> Result<(), String> {
    let valid = match variant.kind.as_str() {
        "default" => variant.steam_id64.is_none() && variant.concrete_folder_id.is_none(),
        "steam-account" => {
            variant.steam_id64.as_deref().is_some_and(|value| {
                value.len() == 17 && value.bytes().all(|byte| byte.is_ascii_digit())
            }) && variant.concrete_folder_id.is_none()
        }
        "opaque-folder" => {
            variant.steam_id64.is_none()
                && variant
                    .concrete_folder_id
                    .as_deref()
                    .is_some_and(crate::cloud_save::identity::is_safe_capture)
        }
        _ => false,
    };
    valid
        .then_some(())
        .ok_or_else(|| "cloud_save_invalid_snapshot_variant".to_string())
}

pub fn build_hash(mut input: BuildSnapshotAggregateHashInput) -> Result<String, String> {
    for file in &mut input.files {
        file.raw_path = normalize_rule_path(&file.raw_path);
        file.relative_path = normalize_text(&file.relative_path);
    }
    input
        .variants
        .sort_by(|left, right| left.variant_id.cmp(&right.variant_id));
    input.files.sort_by(|left, right| {
        left.variant_id
            .cmp(&right.variant_id)
            .then_with(|| left.raw_path.cmp(&right.raw_path))
            .then_with(|| left.relative_path.cmp(&right.relative_path))
            .then_with(|| left.hash.cmp(&right.hash))
            .then_with(|| left.size_bytes.total_cmp(&right.size_bytes))
    });

    for variant in &input.variants {
        validate_variant(variant)?;
    }

    let snapshot = CanonicalSnapshot {
        snapshot_hash_version: SNAPSHOT_HASH_VERSION,
        variants: input
            .variants
            .iter()
            .map(|variant| CanonicalSnapshotVariant {
                variant_id: &variant.variant_id,
                kind: &variant.kind,
                steam_id64: variant.steam_id64.as_deref(),
                concrete_folder_id: variant.concrete_folder_id.as_deref(),
            })
            .collect(),
        files: input
            .files
            .iter()
            .map(|file| {
                Ok(CanonicalSnapshotFile {
                    variant_id: &file.variant_id,
                    raw_path: &file.raw_path,
                    relative_path: &file.relative_path,
                    hash: &file.hash,
                    size_bytes: canonical_size_bytes(file.size_bytes)?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?,
    };
    let serialized = serde_json::to_vec(&snapshot).map_err(|error| error.to_string())?;
    Ok(format!("{:x}", Sha256::digest(serialized)))
}
