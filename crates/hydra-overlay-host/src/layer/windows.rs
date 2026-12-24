use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};

use super::{Entry, LayerError, write_if_changed};

const IMPLICIT_LAYERS: &str = r"Software\Khronos\Vulkan\ImplicitLayers";

pub(super) fn apply(entries: &[Entry]) -> Result<(), LayerError> {
    let (layers, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey_with_flags(IMPLICIT_LAYERS, KEY_READ | KEY_SET_VALUE)
        .map_err(LayerError::io("open the Vulkan layer registry key"))?;
    let wanted: Vec<_> = entries
        .iter()
        .filter_map(|entry| {
            let wanted = entry.wanted.as_ref()?;
            Some((wanted.library_folder.join(entry.file_name), wanted))
        })
        .collect();
    let stale: Vec<_> = layers
        .enum_values()
        .flatten()
        .map(|(name, _)| name)
        .filter(|name| {
            let ours = entries.iter().any(|entry| name.ends_with(entry.file_name));
            ours && !wanted
                .iter()
                .any(|(path, _)| path.as_os_str() == name.as_str())
        })
        .collect();
    for name in stale {
        layers
            .delete_value(name)
            .map_err(LayerError::io("remove the stale Vulkan layer"))?;
    }
    for (path, registration) in &wanted {
        write_if_changed(path, registration.contents.as_bytes())?;
        layers
            .set_value(path.as_os_str(), &0u32)
            .map_err(LayerError::io("register the Vulkan layer"))?;
    }
    Ok(())
}

pub(super) fn deactivate() -> Result<(), LayerError> {
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let layers = match root.open_subkey_with_flags(IMPLICIT_LAYERS, KEY_READ | KEY_SET_VALUE) {
        Ok(layers) => layers,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(LayerError::io("open the Vulkan layer registry key")(error)),
    };
    let names: Vec<_> = layers
        .enum_values()
        .flatten()
        .map(|(name, _)| name)
        .filter(|name| {
            super::manifest::FILES
                .iter()
                .any(|file| name.ends_with(file))
        })
        .collect();
    for name in names {
        layers
            .delete_value(name)
            .map_err(LayerError::io("remove the Vulkan layer"))?;
    }
    Ok(())
}
