use gpui::App;

pub fn write(image: &gpui::Image, cx: &mut App) {
    cx.write_to_clipboard(gpui::ClipboardItem::new_image(image));
    #[cfg(windows)]
    windows_dib::add(image.bytes());
}

#[cfg(windows)]
mod windows_dib {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
    };
    use windows_sys::Win32::System::Ole::CF_DIB;

    pub fn add(bytes: &[u8]) {
        let Some(dib) = encode(bytes) else {
            return;
        };
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return;
            }
            let handle = GlobalAlloc(GMEM_MOVEABLE, dib.len());
            if !handle.is_null() {
                let ptr = GlobalLock(handle);
                if ptr.is_null() {
                    GlobalFree(handle);
                } else {
                    std::ptr::copy_nonoverlapping(dib.as_ptr(), ptr as *mut u8, dib.len());
                    GlobalUnlock(handle);
                    if SetClipboardData(CF_DIB as u32, handle).is_null() {
                        GlobalFree(handle);
                    }
                }
            }
            CloseClipboard();
        }
    }

    fn encode(bytes: &[u8]) -> Option<Vec<u8>> {
        let rgba = image::load_from_memory(bytes).ok()?.to_rgba8();
        let (width, height) = rgba.dimensions();
        let stride = (width as usize * 3).div_ceil(4) * 4;
        let size = stride * height as usize;
        let mut out = Vec::with_capacity(40 + size);
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(width as i32).to_le_bytes());
        out.extend_from_slice(&(height as i32).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&24u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(size as u32).to_le_bytes());
        out.extend_from_slice(&[0u8; 16]);
        for y in (0..height).rev() {
            let start = out.len();
            for x in 0..width {
                let [r, g, b, a] = rgba.get_pixel(x, y).0;
                let a = a as u32;
                let blend = |c: u8| ((c as u32 * a + 255 * (255 - a)) / 255) as u8;
                out.extend_from_slice(&[blend(b), blend(g), blend(r)]);
            }
            out.resize(start + stride, 0);
        }
        Some(out)
    }
}
