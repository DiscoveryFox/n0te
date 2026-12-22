//! A picture on the system clipboard from n0te-sync ("Senden" on a selection on another own
//! device): on Windows as a device-independent bitmap (what every app pastes) and as PNG, on
//! Linux through `wl-copy` or `xclip`, whichever runs. Elsewhere it isn't possible.

/// Puts the PNG picture `png` on the system clipboard; false where that didn't work.
pub fn put_png(png: &[u8]) -> bool {
    put(png, "")
}

/// Puts what was copied on another own device on the system clipboard (pkg G, "Kopieren hier,
/// einfügen dort"): the picture `png` (may be empty) and the text `text` (may be empty; e.g.
/// recognised handwriting). Windows offers both at once (a picture where pictures go, the text in
/// a text field); Linux's tools carry one kind: the picture, else the text. False where that
/// didn't work.
pub fn put(png: &[u8], text: &str) -> bool {
    #[cfg(windows)]
    {
        let bitmap = if png.is_empty() { None } else { rgba_of(png).map(|(w, h, rgba)| dib(w, h, &rgba)) };
        if bitmap.is_none() && text.is_empty() {
            return false;
        }
        win::put(if bitmap.is_some() { png } else { &[] }, bitmap.as_deref().unwrap_or(&[]), text)
    }
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "ios")))]
    {
        if !png.is_empty() { unix::put(png, "image/png") } else if !text.is_empty() { unix::put(text.as_bytes(), "text/plain;charset=utf-8") } else { false }
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        let _ = (png, text);
        false
    }
}

/// The picture's pixels as straight RGBA (width, height, bytes), whatever kind of PNG it is.
pub fn rgba_of(png: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(png));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let px = &buf[..info.buffer_size()];
    let (w, h) = (info.width, info.height);
    let n = w as usize * h as usize;
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => px.to_vec(),
        png::ColorType::Rgb => px.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => px.as_chunks::<2>().0.iter().flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Grayscale => px.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        // Expanded to RGB(A) by the transformations above.
        png::ColorType::Indexed => return None,
    };
    (rgba.len() == n * 4).then_some((w, h, rgba))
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
        for px in rgba[y * w * 4..(y + 1) * w * 4].as_chunks::<4>().0 {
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

    /// The bitmap (`dib`, empty: none), the PNG (empty: none) and the text (empty: none).
    pub fn put(png: &[u8], dib: &[u8], text: &str) -> bool {
        let name: Vec<u16> = "PNG".encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: plain clipboard calls; the global blocks belong to the clipboard once set.
        unsafe {
            // Another program may hold the clipboard for a moment: a few tries.
            let mut open = false;
            for _ in 0..10 {
                if OpenClipboard(std::ptr::null_mut()) != 0 {
                    open = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            if !open {
                return false;
            }
            EmptyClipboard();
            let mut ok = false;
            if !dib.is_empty()
                && let Some(h) = global(dib)
            {
                ok |= !SetClipboardData(windows_sys::Win32::System::Ole::CF_DIB as u32, h).is_null();
            }
            let png_format = RegisterClipboardFormatW(name.as_ptr());
            if png_format != 0
                && !png.is_empty()
                && let Some(h) = global(png)
            {
                ok |= !SetClipboardData(png_format, h).is_null();
            }
            if !text.is_empty() {
                // UTF-16 with its closing zero.
                let wide: Vec<u8> = text.encode_utf16().chain(std::iter::once(0)).flat_map(u16::to_le_bytes).collect();
                if let Some(h) = global(&wide) {
                    ok |= !SetClipboardData(windows_sys::Win32::System::Ole::CF_UNICODETEXT as u32, h).is_null();
                }
            }
            CloseClipboard();
            ok
        }
    }
}

#[cfg(all(unix, not(target_os = "macos"), not(target_os = "ios")))]
mod unix {
    use std::io::Write;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    /// What reaches the desktop session's clipboard.
    const KEYS: [&str; 3] = ["WAYLAND_DISPLAY", "DISPLAY", "XAUTHORITY"];

    /// `data` of MIME type `mime` through `wl-copy` (Wayland) or `xclip` (X11), whichever gets
    /// through; they keep serving it.
    pub fn put(data: &[u8], mime: &str) -> bool {
        let env = session_env();
        let wayland = env.iter().any(|(k, _)| k == "WAYLAND_DISPLAY");
        // xclip names plain text by its X11 target.
        let target = if mime.starts_with("text/") { "UTF8_STRING" } else { mime };
        let wl = ["--type", mime];
        let x = ["-selection", "clipboard", "-t", target, "-i"];
        let tries: [(&str, &[&str]); 2] = if wayland { [("wl-copy", &wl), ("xclip", &x)] } else { [("xclip", &x), ("wl-copy", &wl)] };
        let png = data;
        for (cmd, args) in tries {
            let spawned = Command::new(cmd)
                .args(args)
                .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            let Ok(mut child) = spawned else { continue };
            // Dropping stdin after the write ends the input.
            let wrote = child.stdin.take().is_some_and(|mut i| i.write_all(png).is_ok());
            if served(child) && wrote {
                return true;
            }
        }
        false
    }

    /// Whether the clipboard tool got through. Both fork to serve the clipboard and the first
    /// process then exits 0; without a display they exit with an error at once (after the
    /// picture was already written into their pipe, so a good write alone proves nothing:
    /// n0te-sync logged "in der Zwischenablage" while nothing arrived). Still running after a
    /// moment counts as serving.
    fn served(mut child: Child) -> bool {
        let until = Instant::now() + Duration::from_secs(2);
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return status.success(),
                Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
                Ok(None) => {
                    let _ = std::thread::spawn(move || child.wait());
                    return true;
                }
                Err(_) => return false,
            }
        }
    }

    /// The display variables for the clipboard tools: our own, or, when we have none (n0te-sync
    /// as a service started at boot, before the desktop session), the systemd user manager's,
    /// which the session sets after login.
    fn session_env() -> Vec<(String, String)> {
        let own: Vec<(String, String)> =
            KEYS.iter().filter_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()).map(|v| (k.to_string(), v))).collect();
        if own.iter().any(|(k, _)| k != "XAUTHORITY") {
            return own;
        }
        Command::new("systemctl")
            .args(["--user", "show-environment"])
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| manager_env(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or(own)
    }

    /// The [KEYS] among `systemctl --user show-environment` lines (KEY=value).
    fn manager_env(text: &str) -> Vec<(String, String)> {
        text.lines()
            .filter_map(|l| l.split_once('='))
            .filter(|(k, v)| KEYS.contains(k) && !v.is_empty())
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_display_comes_from_the_user_managers_environment() {
            let text = "HOME=/home/u\nDISPLAY=:0\nWAYLAND_DISPLAY=wayland-1\nXDG_RUNTIME_DIR=/run/user/1000\nXAUTHORITY=\n";
            assert_eq!(manager_env(text), vec![("DISPLAY".into(), ":0".into()), ("WAYLAND_DISPLAY".into(), "wayland-1".into())]);
            assert!(manager_env("PATH=/usr/bin\n").is_empty());
        }

        #[test]
        fn a_tool_that_fails_at_once_did_not_serve() {
            assert!(!served(Command::new("false").spawn().unwrap()));
            assert!(served(Command::new("true").spawn().unwrap()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(w: u32, h: u32, color: png::ColorType, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(color);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(data).unwrap();
        out
    }

    #[test]
    fn every_kind_of_png_becomes_rgba_for_the_bitmap() {
        let rgba = encode(1, 2, png::ColorType::Rgba, &[255, 0, 0, 128, 0, 0, 255, 255]);
        assert_eq!(rgba_of(&rgba), Some((1, 2, vec![255, 0, 0, 128, 0, 0, 255, 255])));
        let rgb = encode(2, 1, png::ColorType::Rgb, &[1, 2, 3, 4, 5, 6]);
        assert_eq!(rgba_of(&rgb), Some((2, 1, vec![1, 2, 3, 255, 4, 5, 6, 255])));
        let gray = encode(1, 1, png::ColorType::Grayscale, &[77]);
        assert_eq!(rgba_of(&gray), Some((1, 1, vec![77, 77, 77, 255])));
        let ga = encode(1, 1, png::ColorType::GrayscaleAlpha, &[9, 99]);
        assert_eq!(rgba_of(&ga), Some((1, 1, vec![9, 9, 9, 99])));
        assert_eq!(rgba_of(b"not a png"), None);
    }

    #[test]
    fn a_dib_is_bottom_up_bgra_after_its_header() {
        // 1 × 2: red on top, blue below.
        let d = dib(1, 2, &[255, 0, 0, 255, 0, 0, 255, 255]);
        assert_eq!(d.len(), 40 + 8);
        assert_eq!(&d[40..44], &[255, 0, 0, 255], "the bottom row (blue) first, as BGRA");
        assert_eq!(&d[44..48], &[0, 0, 255, 255]);
    }
}
