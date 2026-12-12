//! What the file browser allows while an operation runs.

#[derive(Clone, Copy, Debug, Default)]
pub struct OperationState {
    pub is_adding_custom_path: bool,
    pub is_rebinding_custom_path: bool,
    pub is_removing_custom_path: bool,
    pub is_deleting_cloud_save: bool,
    pub is_loading: bool,
    pub is_game_running: bool,
    pub is_syncing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperationPolicy {
    pub actions_are_disabled: bool,
    pub close_is_blocked: bool,
}

pub fn operation_policy(state: OperationState) -> OperationPolicy {
    OperationPolicy {
        actions_are_disabled: state.is_adding_custom_path
            || state.is_rebinding_custom_path
            || state.is_removing_custom_path
            || state.is_deleting_cloud_save
            || state.is_loading
            || state.is_game_running
            || state.is_syncing,
        close_is_blocked: state.is_deleting_cloud_save,
    }
}
