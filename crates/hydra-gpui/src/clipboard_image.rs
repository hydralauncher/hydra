use gpui::App;

pub type Dib = Vec<u8>;

pub fn prepare(bytes: &[u8]) -> Option<Dib> {
    #[cfg(windows)]
    {
        windows_dib::encode(bytes)
    }
    #[cfg(not(windows))]
    {
        let _ = bytes;
        None
    }
}

pub fn write(image: &gpui::Image, dib: Option<Dib>, cx: &mut App) -> bool {
    cx.write_to_clipboard(gpui::ClipboardItem::new_image(image));
    #[cfg(windows)]
    {
        match dib {
            Some(dib) => windows_dib::add(&dib),
            None => true,
        }
    }
    #[cfg(not(windows))]
    {
        let _ = dib;
        true
    }
}

#[cfg(windows)]
mod windows_dib {
    use std::time::Duration;
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
    };
    use windows_sys::Win32::System::Ole::CF_DIB;

    const OPEN_ATTEMPTS: u32 = 5;
    const OPEN_RETRY: Duration = Duration::from_millis(10);

    pub fn add(dib: &[u8]) -> bool {
        unsafe {
            let mut opened = false;
            for attempt in 0..OPEN_ATTEMPTS {
                if OpenClipboard(std::ptr::null_mut()) != 0 {
                    opened = true;
                    break;
                }
                if attempt + 1 < OPEN_ATTEMPTS {
                    std::thread::sleep(OPEN_RETRY);
                }
            }
            if !opened {
                log::warn!(target: "renderer", "Could not open the clipboard to add the bitmap copy");
                return false;
            }
            let added = set_dib(dib);
            CloseClipboard();
            if !added {
                log::warn!(target: "renderer", "Could not add the bitmap copy to the clipboard");
            }
            added
        }
    }

    unsafe fn set_dib(dib: &[u8]) -> bool {
        unsafe {
            let handle = GlobalAlloc(GMEM_MOVEABLE, dib.len());
            if handle.is_null() {
                return false;
            }
            let ptr = GlobalLock(handle);
            if ptr.is_null() {
                GlobalFree(handle);
                return false;
            }
            std::ptr::copy_nonoverlapping(dib.as_ptr(), ptr as *mut u8, dib.len());
            GlobalUnlock(handle);
            if SetClipboardData(CF_DIB as u32, handle).is_null() {
                GlobalFree(handle);
                return false;
            }
            true
        }
    }

    pub fn encode(bytes: &[u8]) -> Option<Vec<u8>> {
        let rgba = match image::load_from_memory(bytes) {
            Ok(decoded) => decoded.to_rgba8(),
            Err(e) => {
                log::warn!(target: "renderer", "Could not decode the screenshot for the bitmap copy: {e}");
                return None;
            }
        };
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

    #[cfg(test)]
    mod tests {
        use super::encode;

        fn png(width: u32, height: u32, pixels: &[[u8; 4]]) -> Vec<u8> {
            let mut img = image::RgbaImage::new(width, height);
            for (i, p) in pixels.iter().enumerate() {
                img.put_pixel(i as u32 % width, i as u32 / width, image::Rgba(*p));
            }
            let mut out = Vec::new();
            img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
                .unwrap();
            out
        }

        #[test]
        fn header_stride_order_and_blending() {
            let source = png(
                3,
                2,
                &[
                    [255, 0, 0, 255],
                    [0, 255, 0, 255],
                    [0, 0, 255, 255],
                    [10, 20, 30, 255],
                    [0, 0, 0, 0],
                    [0, 0, 0, 255],
                ],
            );
            let dib = encode(&source).unwrap();
            assert_eq!(u32::from_le_bytes(dib[0..4].try_into().unwrap()), 40);
            assert_eq!(i32::from_le_bytes(dib[4..8].try_into().unwrap()), 3);
            assert_eq!(i32::from_le_bytes(dib[8..12].try_into().unwrap()), 2);
            assert_eq!(u16::from_le_bytes(dib[14..16].try_into().unwrap()), 24);
            assert_eq!(dib.len(), 40 + 12 * 2);
            let rows = &dib[40..];
            assert_eq!(&rows[0..3], &[30, 20, 10]);
            assert_eq!(&rows[3..6], &[255, 255, 255]);
            assert_eq!(&rows[6..9], &[0, 0, 0]);
            assert_eq!(&rows[9..12], &[0, 0, 0]);
            assert_eq!(&rows[12..15], &[0, 0, 255]);
            assert_eq!(&rows[15..18], &[0, 255, 0]);
            assert_eq!(&rows[18..21], &[255, 0, 0]);
        }
    }
}
