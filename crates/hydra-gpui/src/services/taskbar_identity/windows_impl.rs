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
    CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READWRITE,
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

fn update_pin(path: &Path, exe: &[u16]) -> windows::core::Result<()> {
    let path = HSTRING::from(path.as_os_str());
    unsafe {
        let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = shortcut.cast()?;
        file.Load(&path, STGM_READWRITE)?;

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
        if store.GetValue(&PKEY_AppUserModel_ID)?.is_empty() {
            write_string(&store, &PKEY_AppUserModel_ID, APP_ID)?;
            file.Save(&path, true)?;
            SHChangeNotify(
                SHCNE_UPDATEITEM,
                SHCNF_PATHW,
                Some(path.as_ptr().cast()),
                None,
            );
        }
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
