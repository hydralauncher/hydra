//! How a folder's drive likes to be read.

use std::path::Path;

/// Whether `folder` is on a drive without moving parts, which reads several
/// places at once. False when the system doesn't say.
pub fn is_solid_state(folder: &Path) -> bool {
    folder
        .ancestors()
        .find(|path| path.exists())
        .and_then(reads_without_seeking)
        .unwrap_or(false)
}

#[cfg(windows)]
fn reads_without_seeking(path: &Path) -> Option<bool> {
    use std::fs::OpenOptions;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetVolumeNameForVolumeMountPointW, GetVolumePathNameW, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };
    use windows_sys::Win32::System::Ioctl::{
        PropertyStandardQuery, StorageDeviceSeekPenaltyProperty, DEVICE_SEEK_PENALTY_DESCRIPTOR,
        IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_PROPERTY_QUERY,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;

    /// The longest path Windows gives back
    const LONGEST_PATH: usize = 32_768;
    /// `\\?\Volume{GUID}\` and its end
    const VOLUME_NAME: usize = 50;

    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut mount = vec![0u16; LONGEST_PATH];
    let mut volume = [0u16; VOLUME_NAME];
    // SAFETY: the strings end with 0 and the lengths are those of the buffers.
    let found = unsafe {
        GetVolumePathNameW(path.as_ptr(), mount.as_mut_ptr(), LONGEST_PATH as u32) != 0
            && GetVolumeNameForVolumeMountPointW(
                mount.as_ptr(),
                volume.as_mut_ptr(),
                VOLUME_NAME as u32,
            ) != 0
    };
    if !found {
        return None;
    }
    let end = volume.iter().position(|c| *c == 0)?;
    let volume = String::from_utf16(&volume[..end]).ok()?;
    // no access rights: reading a property needs none, and no administrator
    let device = OpenOptions::new()
        .access_mode(0)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(volume.trim_end_matches('\\'))
        .ok()?;
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceSeekPenaltyProperty,
        QueryType: PropertyStandardQuery,
        AdditionalParameters: [0],
    };
    let mut answer = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
    let mut length = 0;
    // SAFETY: both structures outlive the call, which gets their sizes.
    let answered = unsafe {
        DeviceIoControl(
            device.as_raw_handle(),
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&raw const query).cast(),
            size_of_val(&query) as u32,
            (&raw mut answer).cast(),
            size_of_val(&answer) as u32,
            &mut length,
            std::ptr::null_mut(),
        ) != 0
    };
    (answered && length as usize >= size_of_val(&answer)).then_some(!answer.IncursSeekPenalty)
}

#[cfg(target_os = "linux")]
fn reads_without_seeking(path: &Path) -> Option<bool> {
    use std::os::linux::fs::MetadataExt;

    let device = path.metadata().ok()?.st_dev();
    let (major, minor) = (libc::major(device), libc::minor(device));
    let block = std::fs::canonicalize(format!("/sys/dev/block/{major}:{minor}")).ok()?;
    // a partition is a folder inside its disk's
    let rotational = [Some(block.as_path()), block.parent()]
        .into_iter()
        .flatten()
        .find_map(|disk| std::fs::read_to_string(disk.join("queue/rotational")).ok())?;
    Some(rotational.trim() == "0")
}

#[cfg(not(any(windows, target_os = "linux")))]
fn reads_without_seeking(_: &Path) -> Option<bool> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_folder_counts_as_its_parent() {
        let folder = std::env::temp_dir();
        assert_eq!(
            is_solid_state(&folder.join("not").join("there")),
            is_solid_state(&folder)
        );
        assert!(!is_solid_state(Path::new("")));
    }
}
