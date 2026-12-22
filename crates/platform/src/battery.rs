//! This device's battery (pkg G: the device page shows "Akku 82 %"): Linux from the kernel's
//! power supplies, Windows from GetSystemPowerStatus. None where there is none (a desktop PC)
//! or it can't be read (the iPad's app reads its own).

/// (percent, charging), or None: no battery here.
pub fn battery() -> Option<(u8, bool)> {
    #[cfg(target_os = "linux")]
    {
        linux::read(std::path::Path::new("/sys/class/power_supply"))
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut st: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        // SAFETY: a plain query into a struct of ours.
        if unsafe { GetSystemPowerStatus(&mut st) } == 0 {
            return None;
        }
        // 128: no battery; 255: unknown.
        if st.BatteryFlag & 128 != 0 || st.BatteryLifePercent > 100 {
            return None;
        }
        Some((st.BatteryLifePercent, st.ACLineStatus == 1 && st.BatteryFlag & 8 != 0))
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        None
    }
}

#[cfg(any(target_os = "linux", test))]
mod linux {
    use std::path::Path;

    /// The first battery (type "Battery", not a mouse's: scope "System" or none) under `dir`.
    pub fn read(dir: &Path) -> Option<(u8, bool)> {
        let mut entries: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            let get = |f: &str| std::fs::read_to_string(p.join(f)).ok().map(|s| s.trim().to_string());
            if get("type").as_deref() != Some("Battery") || get("scope").is_some_and(|s| s == "Device") {
                continue;
            }
            let Some(pct) = get("capacity").and_then(|c| c.parse::<u8>().ok()) else { continue };
            let charging = matches!(get("status").as_deref(), Some("Charging" | "Full"));
            return Some((pct.min(100), charging));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_system_battery_is_read_and_a_mouse_is_not() {
        let dir = std::env::temp_dir().join(format!("n0te-battery-{}", std::process::id()));
        let w = |sub: &str, f: &str, v: &str| {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
            std::fs::write(dir.join(sub).join(f), v).unwrap();
        };
        w("AC", "type", "Mains\n");
        w("hid-mouse", "type", "Battery\n");
        w("hid-mouse", "scope", "Device\n");
        w("hid-mouse", "capacity", "40\n");
        assert_eq!(super::linux::read(&dir), None);
        w("BAT0", "type", "Battery\n");
        w("BAT0", "capacity", "82\n");
        w("BAT0", "status", "Discharging\n");
        assert_eq!(super::linux::read(&dir), Some((82, false)));
        w("BAT0", "status", "Charging\n");
        assert_eq!(super::linux::read(&dir), Some((82, true)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
