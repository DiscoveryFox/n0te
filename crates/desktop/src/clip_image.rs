//! A picture on the system clipboard (a cut-out, to paste into other apps): on Windows as a
//! device-independent bitmap and as PNG, on Linux through `wl-copy` or `xclip` when one is
//! installed. Elsewhere (macOS, the iPad) only n0te's own paste has it.

/// Puts the picture (straight RGBA, `width` × `height`, and the same as PNG bytes) on the
/// system clipboard; false where that isn't possible.
pub fn put(png: &[u8], width: u32, height: u32, rgba: &[u8]) -> bool {
    #[cfg(windows)]
    {
        win::put(png, width, height, rgba)
    }
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "ios")))]
    {
        let _ = (width, height, rgba);
        unix::put(png)
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        let _ = (png, width, height, rgba);
        false
    }
}

/// A 32-bit bottom-up DIB (BITMAPINFOHEADER and BGRA rows) of straight RGBA pixels: what
/// Windows' CF_DIB holds.
pub fn dib(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let mut out = Vec::with_capacity(40 + w * h * 4);
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes()); // positive: rows bottom to top
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&((w * h * 4) as u32).to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes()); // 72 dpi
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..h).rev() {
        for px in rgba[y * w * 4..(y + 1) * w * 4].chunks_exact(4) {
            out.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
        }
    }
    out
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};

    /// `bytes` in a moveable global block (the clipboard owns it once set).
    unsafe fn global(bytes: &[u8]) -> Option<*mut core::ffi::c_void> {
        unsafe {
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            if h.is_null() {
                return None;
            }
            let p = GlobalLock(h) as *mut u8;
            if p.is_null() {
                windows_sys::Win32::Foundation::GlobalFree(h);
                return None;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
            GlobalUnlock(h);
            Some(h)
        }
    }

    pub fn put(png: &[u8], width: u32, height: u32, rgba: &[u8]) -> bool {
        let dib = super::dib(width, height, rgba);
        let name: Vec<u16> = "PNG".encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return false;
            }
            EmptyClipboard();
            let mut ok = false;
            if let Some(h) = global(&dib) {
                ok |= !SetClipboardData(windows_sys::Win32::System::Ole::CF_DIB as u32, h).is_null();
            }
            let png_format = RegisterClipboardFormatW(name.as_ptr());
            if png_format != 0
                && let Some(h) = global(png)
            {
                ok |= !SetClipboardData(png_format, h).is_null();
            }
            CloseClipboard();
            ok
        }
    }
}

#[cfg(all(unix, not(target_os = "macos"), not(target_os = "ios")))]
mod unix {
    use std::io::Write;
    use std::process::{Command, Stdio};

    /// Through `wl-copy` (Wayland) or `xclip` (X11), whichever runs; they keep serving it.
    pub fn put(png: &[u8]) -> bool {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let tries: [(&str, &[&str]); 2] = if wayland {
            [("wl-copy", &["--type", "image/png"]), ("xclip", &["-selection", "clipboard", "-t", "image/png", "-i"])]
        } else {
            [("xclip", &["-selection", "clipboard", "-t", "image/png", "-i"]), ("wl-copy", &["--type", "image/png"])]
        };
        for (cmd, args) in tries {
            let Ok(mut child) = Command::new(cmd).args(args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { continue };
            let wrote = child.stdin.take().is_some_and(|mut i| i.write_all(png).is_ok());
            // They fork to serve the clipboard: the first process is done once it read the picture.
            let _ = std::thread::spawn(move || child.wait());
            if wrote {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_dib_is_bottom_up_bgra_after_its_header() {
        // 1 × 2: red on top, blue below.
        let rgba = [255, 0, 0, 255, 0, 0, 255, 255];
        let d = super::dib(1, 2, &rgba);
        assert_eq!(d.len(), 40 + 8);
        assert_eq!(&d[0..4], &40u32.to_le_bytes());
        assert_eq!(&d[40..44], &[255, 0, 0, 255], "the bottom row (blue) first, as BGRA");
        assert_eq!(&d[44..48], &[0, 0, 255, 255]);
    }
}
