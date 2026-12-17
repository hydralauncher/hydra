//! A file's 32px icon. Image files (.ico, .png) are read and scaled;
//! anything else gets the shell's large icon (SHGetFileInfo on Windows).
//! Kept per path and modification time, 200 at most. Call it off the UI
//! thread.
//!
//! Not supported yet: a `.lnk`'s own icon or target (the shell's icon of
//! the shortcut shows), and the desktop theme's file-type icons on Linux
//! and macOS (the caller's glyph shows).

use std::path::Path;
use std::sync::Mutex;

use image::RgbaImage;

const ICON_SIZE: u32 = 32;
#[cfg(windows)]
const EXECUTABLE_ICON_SIZE: i32 = 256;
const MAX_CACHED_ICONS: usize = 200;

/// (path:mtime, icon), oldest first.
static CACHE: Mutex<Vec<(String, RgbaImage)>> = Mutex::new(Vec::new());

/// The icon of an absolute path that exists, or None.
pub fn file_icon(path: &Path) -> Option<RgbaImage> {
    if !path.is_absolute() {
        return None;
    }
    let modified = std::fs::metadata(path).ok()?.modified().ok();
    let key = format!("{}:{modified:?}", path.display());
    if let Some((_, icon)) = CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|(k, _)| *k == key)
    {
        return Some(icon.clone());
    }
    let icon = load(path)?;
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() >= MAX_CACHED_ICONS {
        cache.remove(0);
    }
    cache.push((key, icon.clone()));
    Some(icon)
}

pub fn executable_icon(path: &Path) -> Option<RgbaImage> {
    if !path.is_absolute() {
        return None;
    }
    extract_large(path).or_else(|| load(path))
}

#[cfg(not(windows))]
fn extract_large(_path: &Path) -> Option<RgbaImage> {
    None
}

#[cfg(windows)]
fn extract_large(path: &Path) -> Option<RgbaImage> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON, PrivateExtractIconsW};

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut icon: HICON = std::ptr::null_mut();
    unsafe {
        let found = PrivateExtractIconsW(
            wide.as_ptr(),
            0,
            EXECUTABLE_ICON_SIZE,
            EXECUTABLE_ICON_SIZE,
            &mut icon,
            std::ptr::null_mut(),
            1,
            0,
        );
        if found == 0 || found == u32::MAX || icon.is_null() {
            return None;
        }
        let rgba = icon_rgba(icon);
        DestroyIcon(icon);
        rgba
    }
}

fn load(path: &Path) -> Option<RgbaImage> {
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if (extension == "ico" || extension == "png")
        && let Ok(image) = image::open(path)
    {
        return Some(image::imageops::resize(
            &image.to_rgba8(),
            ICON_SIZE,
            ICON_SIZE,
            image::imageops::FilterType::Lanczos3,
        ));
    }
    shell_icon(path)
}

#[cfg(not(windows))]
fn shell_icon(_path: &Path) -> Option<RgbaImage> {
    None
}

/// SHGetFileInfo's large icon, read back as RGBA.
#[cfg(windows)]
fn shell_icon(path: &Path) -> Option<RgbaImage> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
    use windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon;

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: plain Win32 calls on owned buffers; the icon is destroyed and
    // COM uninitialized (when this call initialized it) before returning.
    unsafe {
        let com = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let mut info: SHFILEINFOW = std::mem::zeroed();
        let found = SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut info,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        let icon = if found != 0 && !info.hIcon.is_null() {
            let rgba = icon_rgba(info.hIcon);
            DestroyIcon(info.hIcon);
            rgba
        } else {
            None
        };
        if com >= 0 {
            CoUninitialize();
        }
        icon
    }
}

/// An HICON's colour bitmap as RGBA (the mask gives the alpha of icons
/// without one).
///
/// # Safety
/// `icon` must be a valid icon handle.
#[cfg(windows)]
unsafe fn icon_rgba(icon: windows_sys::Win32::UI::WindowsAndMessaging::HICON) -> Option<RgbaImage> {
    use std::ffi::c_void;
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC,
        GetDIBits, GetObjectW, HBITMAP, ReleaseDC,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO};

    // SAFETY (for the block): the caller's handle; the bitmaps GetIconInfo
    // makes are ours and deleted below.
    unsafe {
        let mut info: ICONINFO = std::mem::zeroed();
        if GetIconInfo(icon, &mut info) == 0 {
            return None;
        }
        let read = |bitmap: HBITMAP| -> Option<(u32, u32, Vec<u8>)> {
            if bitmap.is_null() {
                return None;
            }
            let mut bm: BITMAP = std::mem::zeroed();
            if GetObjectW(
                bitmap,
                std::mem::size_of::<BITMAP>() as i32,
                &mut bm as *mut BITMAP as *mut c_void,
            ) == 0
            {
                return None;
            }
            let (width, height) = (bm.bmWidth, bm.bmHeight);
            if width <= 0 || height <= 0 {
                return None;
            }
            let mut header: BITMAPINFO = std::mem::zeroed();
            header.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            header.bmiHeader.biWidth = width;
            // top-down rows
            header.bmiHeader.biHeight = -height;
            header.bmiHeader.biPlanes = 1;
            header.bmiHeader.biBitCount = 32;
            header.bmiHeader.biCompression = BI_RGB;
            let mut pixels = vec![0u8; (width * height * 4) as usize];
            let dc = GetDC(std::ptr::null_mut());
            let lines = GetDIBits(
                dc,
                bitmap,
                0,
                height as u32,
                pixels.as_mut_ptr() as *mut c_void,
                &mut header,
                DIB_RGB_COLORS,
            );
            ReleaseDC(std::ptr::null_mut(), dc);
            (lines > 0).then_some((width as u32, height as u32, pixels))
        };
        let color = read(info.hbmColor);
        let mask = read(info.hbmMask);
        if !info.hbmColor.is_null() {
            DeleteObject(info.hbmColor);
        }
        if !info.hbmMask.is_null() {
            DeleteObject(info.hbmMask);
        }
        let (width, height, mut pixels) = color?;
        let has_alpha = pixels.chunks_exact(4).any(|p| p[3] != 0);
        for (i, px) in pixels.chunks_exact_mut(4).enumerate() {
            // BGRA to RGBA
            px.swap(0, 2);
            if !has_alpha {
                // the AND mask: black keeps the pixel
                let opaque = mask
                    .as_ref()
                    .and_then(|(_, _, m)| m.get(i * 4))
                    .is_none_or(|v| *v == 0);
                px[3] = if opaque { 255 } else { 0 };
            }
        }
        RgbaImage::from_raw(width, height, pixels)
    }
}
