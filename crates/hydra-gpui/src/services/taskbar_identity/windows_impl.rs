use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use gpui::{App, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, PROPERTYKEY, WPARAM};
use windows::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};
use windows::Win32::Storage::EnhancedStorage::{
    PKEY_AppUserModel_ID, PKEY_AppUserModel_RelaunchCommand,
    PKEY_AppUserModel_RelaunchDisplayNameResource, PKEY_AppUserModel_RelaunchIconResource,
};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PVCHF_DEFAULT, PropVariantChangeType,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM, STGM_READ, STGM_READWRITE,
};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    DefSubclassProc, IShellLinkW, RemoveWindowSubclass, SHCNE_UPDATEITEM, SHCNF_PATHW,
    SHChangeNotify, SetWindowSubclass, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GCLP_HICON, GCLP_HICONSM, GetClassLongPtrW, ICON_BIG, ICON_SMALL, SendMessageW, WM_NCDESTROY,
    WM_SETICON,
};
use windows::core::{HSTRING, Interface};

const APP_ID: &str = "gg.hydralauncher.neo";
const APP_NAME: &str = "Hydra";
const WINDOW_SUBCLASS: usize = 1;
const LONG_PATH_CAPACITY: usize = 32_768;
const PROPERTIES: [PROPERTYKEY; 4] = [
    PKEY_AppUserModel_RelaunchCommand,
    PKEY_AppUserModel_RelaunchIconResource,
    PKEY_AppUserModel_RelaunchDisplayNameResource,
    PKEY_AppUserModel_ID,
];

pub(crate) fn initialize(cx: &App) {
    cx.set_app_identity(APP_ID, APP_NAME);

    let (Ok(exe), Some(app_data)) = (std::env::current_exe(), std::env::var_os("APPDATA")) else {
        return;
    };
    let pins =
        Path::new(&app_data).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let Ok(entries) = std::fs::read_dir(pins) else {
        return;
    };
    let target: Vec<u16> = exe.as_os_str().encode_wide().collect();
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
            && let Err(error) = update_pin(&path, &target)
        {
            log::debug!("Could not update a Hydra taskbar shortcut: {error}");
        }
    }
}

fn load_shortcut(path: &HSTRING, mode: STGM) -> windows::core::Result<IShellLinkW> {
    unsafe {
        let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shortcut.cast::<IPersistFile>()?.Load(path, mode)?;
        Ok(shortcut)
    }
}

/// Gives the pinned shortcut to `exe` Hydra's AppUserModel ID. Every pin is
/// read with `STGM_READ`; only Hydra's own pin, when it lacks the ID, is
/// opened again to write it. With every pin opened read-write, Kaspersky's
/// rollback listed the Chrome and Explorer pins as changed by Hydra
/// (LBX-1723).
fn update_pin(path: &Path, exe: &[u16]) -> windows::core::Result<()> {
    let path = HSTRING::from(path.as_os_str());
    unsafe {
        let shortcut = load_shortcut(&path, STGM_READ)?;

        let mut arguments = [0u16; 2];
        shortcut.GetArguments(&mut arguments)?;
        if arguments[0] != 0 {
            return Ok(());
        }

        let mut target = vec![0u16; LONG_PATH_CAPACITY];
        shortcut.GetPath(&mut target, std::ptr::null_mut(), 0)?;
        let target = target.split(|&unit| unit == 0).next().unwrap_or_default();
        if CompareStringOrdinal(target, exe, true) != CSTR_EQUAL {
            return Ok(());
        }

        let store: IPropertyStore = shortcut.cast()?;
        if !store.GetValue(&PKEY_AppUserModel_ID)?.is_empty() {
            return Ok(());
        }
        let shortcut = load_shortcut(&path, STGM_READWRITE)?;
        write_string(&shortcut.cast()?, &PKEY_AppUserModel_ID, APP_ID)?;
        shortcut.cast::<IPersistFile>()?.Save(&path, true)?;
        SHChangeNotify(
            SHCNE_UPDATEITEM,
            SHCNF_PATHW,
            Some(path.as_ptr().cast()),
            None,
        );
    }
    Ok(())
}

pub(super) fn configure(window: &Window) {
    let Ok(RawWindowHandle::Win32(handle)) =
        HasWindowHandle::window_handle(window).map(|handle| handle.as_raw())
    else {
        return;
    };
    let hwnd = HWND(handle.hwnd.get() as _);
    set_icon(hwnd);
    if let Err(error) = set_relaunch_properties(hwnd) {
        log::warn!("Could not configure the Hydra taskbar relaunch: {error}");
    }
}

fn set_icon(hwnd: HWND) {
    unsafe {
        let large = GetClassLongPtrW(hwnd, GCLP_HICON);
        if large == 0 {
            return;
        }
        let small = GetClassLongPtrW(hwnd, GCLP_HICONSM);
        let small = if small == 0 { large } else { small };
        SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_BIG as usize)),
            Some(LPARAM(large as isize)),
        );
        SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_SMALL as usize)),
            Some(LPARAM(small as isize)),
        );
    }
}

fn set_relaunch_properties(hwnd: HWND) -> anyhow::Result<()> {
    let path = std::env::current_exe()?;
    let exe = path
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("Invalid executable path"))?;
    let values = [
        format!("\"{exe}\""),
        format!("{exe},-1"),
        format!("@{exe},-2"),
        APP_ID.to_owned(),
    ];
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd)?;
        if !SetWindowSubclass(hwnd, Some(cleanup_window), WINDOW_SUBCLASS, 0).as_bool() {
            anyhow::bail!("Could not attach taskbar property cleanup");
        }
        for (key, value) in PROPERTIES.iter().zip(&values) {
            write_string(&store, key, value)?;
        }
    }
    Ok(())
}

fn write_string(
    store: &IPropertyStore,
    key: &PROPERTYKEY,
    value: &str,
) -> windows::core::Result<()> {
    let source = PROPVARIANT::from(value);
    let mut value = PROPVARIANT::default();
    unsafe {
        PropVariantChangeType(&mut value, &source, PVCHF_DEFAULT, VT_LPWSTR)?;
        store.SetValue(key, &value)
    }
}

unsafe extern "system" fn cleanup_window(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    subclass: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        if message == WM_NCDESTROY {
            if let Ok(store) = SHGetPropertyStoreForWindow::<IPropertyStore>(hwnd) {
                let empty = PROPVARIANT::default();
                for key in PROPERTIES.iter().rev() {
                    let _ = store.SetValue(key, &empty);
                }
            }
            let _ = RemoveWindowSubclass(hwnd, Some(cleanup_window), subclass);
        }
        DefSubclassProc(hwnd, message, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    fn shortcut(path: &Path, target: &Path) {
        unsafe {
            let shortcut: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            shortcut
                .SetPath(&HSTRING::from(target.as_os_str()))
                .unwrap();
            let file: IPersistFile = shortcut.cast().unwrap();
            file.Save(&HSTRING::from(path.as_os_str()), true).unwrap();
        }
    }

    fn app_id(path: &Path) -> String {
        let shortcut = load_shortcut(&HSTRING::from(path.as_os_str()), STGM_READ).unwrap();
        let store: IPropertyStore = shortcut.cast().unwrap();
        unsafe { store.GetValue(&PKEY_AppUserModel_ID).unwrap().to_string() }
    }

    #[test]
    fn only_the_pin_to_the_exe_is_written() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let dir = std::env::temp_dir().join(format!("hydra-pins-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let exe = std::env::current_exe().unwrap();
        let other = Path::new(r"C:\Windows\explorer.exe");
        let (own, foreign) = (dir.join("Hydra.lnk"), dir.join("Explorer.lnk"));
        shortcut(&own, &exe);
        shortcut(&foreign, other);
        let foreign_before = std::fs::read(&foreign).unwrap();
        let target: Vec<u16> = exe.as_os_str().encode_wide().collect();

        update_pin(&own, &target).unwrap();
        {
            // Another app's pin, held open with read sharing only: opening it
            // for writing fails, so `update_pin` succeeds only if it reads.
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_SHARE_READ: u32 = 1;
            let _held = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ)
                .open(&foreign)
                .unwrap();
            update_pin(&foreign, &target).unwrap();
        }

        assert_eq!(app_id(&own), APP_ID);
        assert_eq!(std::fs::read(&foreign).unwrap(), foreign_before);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
