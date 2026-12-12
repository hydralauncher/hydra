//! Error codes to translation keys: the approval errors, the sync error
//! toasts, the panel's error message and the file browser's custom path
//! selection and removal toasts. `message` is always the error's message or
//! code string; every check is a substring match. The keys are in the
//! `game_details` namespace.

use crate::presentation::{sync_error_kind, SyncErrorKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalError {
    Generic,
    MappedOverlap,
    CustomOverlap,
    RemoteTargetOverlap,
    EnvironmentUnavailable,
    ForeignEnvironment,
    Unreadable,
}

pub fn approval_error(message: &str) -> ApprovalError {
    if message.contains("cloud_save_custom_path_custom_location_overlap") {
        ApprovalError::CustomOverlap
    } else if message.contains("cloud_save_custom_path_mapped_location_overlap") {
        ApprovalError::MappedOverlap
    } else if message.contains("cloud_save_custom_path_remote_target_overlap") {
        ApprovalError::RemoteTargetOverlap
    } else if message.contains("cloud_save_custom_path_environment_unavailable") {
        ApprovalError::EnvironmentUnavailable
    } else if message.contains("cloud_save_custom_path_foreign_environment") {
        ApprovalError::ForeignEnvironment
    } else if message.contains("cloud_save_custom_path_unreadable") {
        ApprovalError::Unreadable
    } else {
        ApprovalError::Generic
    }
}

/// The field error under the approval modal's destination. `purpose` is the
/// approval's ("pre-launch" | "manual-sync" | "custom-path-rebind").
pub fn approval_error_key(
    error: Option<ApprovalError>,
    purpose: Option<&str>,
) -> Option<&'static str> {
    Some(match error? {
        ApprovalError::MappedOverlap => {
            "cloud_save_v2_custom_path_mapped_overlap_error_description"
        }
        ApprovalError::CustomOverlap => {
            "cloud_save_v2_custom_path_custom_overlap_error_description"
        }
        ApprovalError::RemoteTargetOverlap => {
            "cloud_save_v2_custom_path_remote_target_overlap_error_description"
        }
        ApprovalError::EnvironmentUnavailable => {
            "cloud_save_v2_custom_path_environment_error_description"
        }
        ApprovalError::ForeignEnvironment => {
            "cloud_save_v2_custom_path_wine_environment_error_description"
        }
        ApprovalError::Unreadable => "cloud_save_v2_custom_path_read_error_description",
        ApprovalError::Generic => match purpose {
            Some("manual-sync") => "cloud_save_v2_path_approval_manual_sync_error_description",
            Some("custom-path-rebind") => "cloud_save_v2_custom_path_rebind_error_description",
            _ => "cloud_save_v2_path_approval_error_description",
        },
    })
}

/// A toast's title and description keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToastKeys {
    pub title: &'static str,
    pub description: &'static str,
}

const fn keys(title: &'static str, description: &'static str) -> ToastKeys {
    ToastKeys { title, description }
}

/// The toasts for known sync errors (RetroArch's own errors have no toast
/// yet): `None` for an unknown (generic) error, which the caller reports
/// through the panel's error message instead.
pub fn known_sync_error_toast(message: &str) -> Option<ToastKeys> {
    match sync_error_kind(message) {
        SyncErrorKind::Generic => None,
        SyncErrorKind::RestoreMetadata => Some(keys(
            "cloud_save_v2_restore_metadata_failed_title",
            "cloud_save_v2_restore_metadata_failed_description",
        )),
        SyncErrorKind::SnapshotTooLarge => Some(keys(
            "cloud_save_v2_snapshot_too_large_title",
            "cloud_save_v2_snapshot_too_large_description",
        )),
        SyncErrorKind::TooManyFiles => Some(keys(
            "cloud_save_v2_too_many_files_title",
            "cloud_save_v2_too_many_files_description",
        )),
    }
}

/// The toasts for failed automatic syncs and for a failed game-page sync,
/// when the error isn't a known one.
pub const AUTO_SYNC_FAILED: ToastKeys = keys(
    "cloud_save_v2_auto_sync_failed_title",
    "cloud_save_v2_auto_sync_failed_description",
);

/// The warning toast for an automatic sync that stopped on a conflict
/// (except before launch).
pub const AUTO_SYNC_CONFLICT: ToastKeys = keys(
    "cloud_save_v2_auto_sync_conflict_title",
    "cloud_save_v2_auto_sync_conflict_description",
);

/// A sync the environment cancelled shows no error at all.
pub fn is_sync_cancelled(message: &str) -> bool {
    message.contains("cloud_save_environment_changed_during_sync")
        || message.contains("cloud_save_executable_missing")
}

/// The panel's error message key (emulator overrides aside).
pub fn panel_error_key(has_sync_error: bool, has_refresh_error: bool) -> Option<&'static str> {
    if has_sync_error {
        Some("cloud_save_v2_sync_error")
    } else if has_refresh_error {
        Some("cloud_save_v2_load_error")
    } else {
        None
    }
}

/// Why the file browser's "Add new location" failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionError {
    Empty,
    Environment,
    WineEnvironment,
    Unreadable,
    Custom,
    Mapped,
    RemoteTarget,
}

pub fn selection_error(message: &str) -> Option<SelectionError> {
    if message.contains("cloud_save_custom_path_empty") {
        Some(SelectionError::Empty)
    } else if message.contains("cloud_save_custom_path_environment_unavailable") {
        Some(SelectionError::Environment)
    } else if message.contains("cloud_save_custom_path_foreign_environment") {
        Some(SelectionError::WineEnvironment)
    } else if message.contains("cloud_save_custom_path_unreadable") {
        Some(SelectionError::Unreadable)
    } else if message.contains("cloud_save_custom_path_custom_location_overlap") {
        Some(SelectionError::Custom)
    } else if message.contains("cloud_save_custom_path_mapped_location_overlap") {
        Some(SelectionError::Mapped)
    } else if message.contains("cloud_save_custom_path_remote_target_overlap") {
        Some(SelectionError::RemoteTarget)
    } else {
        None
    }
}

/// The error toast after adding a custom location (`was_added`: it was added
/// and the sync after it failed).
pub fn custom_path_error_keys(was_added: bool, selection: Option<SelectionError>) -> ToastKeys {
    if was_added {
        return keys(
            "cloud_save_v2_custom_path_sync_error_title",
            "cloud_save_v2_custom_path_sync_error_description",
        );
    }
    match selection {
        Some(SelectionError::Empty) => keys(
            "cloud_save_v2_custom_path_empty_error_title",
            "cloud_save_v2_custom_path_empty_error_description",
        ),
        Some(SelectionError::Mapped) => keys(
            "cloud_save_v2_custom_path_mapped_overlap_error_title",
            "cloud_save_v2_custom_path_mapped_overlap_error_description",
        ),
        Some(SelectionError::Environment) => keys(
            "cloud_save_v2_custom_path_environment_error_title",
            "cloud_save_v2_custom_path_environment_error_description",
        ),
        Some(SelectionError::WineEnvironment) => keys(
            "cloud_save_v2_custom_path_wine_environment_error_title",
            "cloud_save_v2_custom_path_wine_environment_error_description",
        ),
        Some(SelectionError::Unreadable) => keys(
            "cloud_save_v2_custom_path_read_error_title",
            "cloud_save_v2_custom_path_read_error_description",
        ),
        Some(SelectionError::Custom) => keys(
            "cloud_save_v2_custom_path_custom_overlap_error_title",
            "cloud_save_v2_custom_path_custom_overlap_error_description",
        ),
        Some(SelectionError::RemoteTarget) => keys(
            "cloud_save_v2_custom_path_remote_target_overlap_error_title",
            "cloud_save_v2_custom_path_remote_target_overlap_error_description",
        ),
        None => keys(
            "cloud_save_v2_custom_path_error_title",
            "cloud_save_v2_custom_path_error_description",
        ),
    }
}

/// The error toast when removing a custom location fails.
pub fn remove_custom_path_error_keys(message: &str) -> ToastKeys {
    if message.contains("cloud_save_custom_path_local_cleanup_failed") {
        keys(
            "cloud_save_v2_custom_path_remove_local_error_title",
            "cloud_save_v2_custom_path_remove_local_error_description",
        )
    } else {
        keys(
            "cloud_save_v2_custom_path_remove_error_title",
            "cloud_save_v2_custom_path_remove_error_description",
        )
    }
}

/// The error toast when the rebind approval could not be created.
pub const REBIND_ERROR: ToastKeys = keys(
    "cloud_save_v2_custom_path_rebind_error_title",
    "cloud_save_v2_custom_path_rebind_error_description",
);

/// The error toast when the sync after a rebind fails.
pub const REBIND_SYNC_ERROR: ToastKeys = keys(
    "cloud_save_v2_custom_path_rebind_sync_error_title",
    "cloud_save_v2_custom_path_rebind_sync_error_description",
);

/// The error toast when deleting the cloud save fails.
pub const DELETE_ERROR: ToastKeys = keys(
    "cloud_save_v2_delete_error_title",
    "cloud_save_v2_delete_error_description",
);

/// The error toast when turning automatic sync on or off fails.
pub const TOGGLE_ERROR: ToastKeys = keys(
    "cloud_save_v2_toggle_error_title",
    "cloud_save_v2_toggle_error_description",
);

/// The error toast when Open folder fails.
pub const PATH_UNAVAILABLE: ToastKeys = keys(
    "cloud_save_v2_path_unavailable_title",
    "cloud_save_v2_path_unavailable_description",
);

/// The error toast when the pending approval can't be loaded (the approval
/// deep link).
pub const APPROVAL_LOAD_ERROR: ToastKeys = keys(
    "cloud_save_v2_path_approval_error_title",
    "cloud_save_v2_path_approval_load_error_description",
);
