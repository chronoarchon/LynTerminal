// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
fn configure_windows_webview2_fallback() {
    use std::path::{Path, PathBuf};

    let is_valid_webview2_dir = |dir: &Path| -> bool {
        dir.join("msedgewebview2.exe").is_file()
            && dir.join("EBWebView").join("x64").join("EmbeddedBrowserWebView.dll").is_file()
    };

    if let Some(existing) = std::env::var_os("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER") {
        if is_valid_webview2_dir(Path::new(&existing)) {
            return;
        }
        // Existing env var points to a stale/removed EdgeWebView version; clear it so discovery/fallback succeeds.
        unsafe {
            std::env::remove_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER");
        }
    }

    let find_latest_version_in = |base: &Path| -> Option<PathBuf> {
        let entries = std::fs::read_dir(base).ok()?;
        let mut candidates: Vec<(Vec<u32>, PathBuf)> = Vec::new();
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            let parts: Vec<u32> = name_str
                .split('.')
                .filter_map(|s| s.parse::<u32>().ok())
                .collect();
            if parts.len() >= 3 && is_valid_webview2_dir(&path) {
                candidates.push((parts, path));
            }
        }
        candidates.sort_by(|a, b| b.0.cmp(&a.0));
        candidates.into_iter().next().map(|(_, p)| p)
    };

    let has_valid_edgeupdate_registry = || -> bool {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;

        type Hkey = isize;
        const HKEY_LOCAL_MACHINE: Hkey = 0x80000002u32 as i32 as isize;
        const HKEY_CURRENT_USER: Hkey = 0x80000001u32 as i32 as isize;
        const KEY_READ: u32 = 0x20019;
        const RRF_RT_REG_SZ: u32 = 1;

        #[link(name = "advapi32")]
        unsafe extern "system" {
            fn RegOpenKeyExW(
                hkey: Hkey,
                lp_sub_key: *const u16,
                ul_options: u32,
                sam_desired: u32,
                phk_result: *mut Hkey,
            ) -> i32;
            fn RegQueryValueExW(
                hkey: Hkey,
                lp_value_name: *const u16,
                lp_reserved: *mut u32,
                lp_type: *mut u32,
                lp_data: *mut u8,
                lpcb_data: *mut u32,
            ) -> i32;
            fn RegCloseKey(hkey: Hkey) -> i32;
        }

        let to_wide = |s: &str| -> Vec<u16> {
            OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
        };

        let read_reg_sz = |hkey: Hkey, val_name: &str| -> Option<String> {
            let name_w = to_wide(val_name);
            let mut ty: u32 = 0;
            let mut size: u32 = 0;
            let rc = unsafe {
                RegQueryValueExW(
                    hkey,
                    name_w.as_ptr(),
                    std::ptr::null_mut(),
                    &mut ty,
                    std::ptr::null_mut(),
                    &mut size,
                )
            };
            if rc != 0 || ty != RRF_RT_REG_SZ || size < 2 {
                return None;
            }
            let mut buf = vec![0u16; (size as usize).div_ceil(2)];
            let mut actual = (buf.len() * 2) as u32;
            let rc2 = unsafe {
                RegQueryValueExW(
                    hkey,
                    name_w.as_ptr(),
                    std::ptr::null_mut(),
                    &mut ty,
                    buf.as_mut_ptr() as *mut u8,
                    &mut actual,
                )
            };
            if rc2 != 0 {
                return None;
            }
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let s = String::from_utf16_lossy(&buf[..len]).trim().to_string();
            if s.is_empty() { None } else { Some(s) }
        };

        let hives = [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER];
        let subkeys = [
            "SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
            "SOFTWARE\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        ];

        for hive in hives {
            for subkey in subkeys {
                let sub_w = to_wide(subkey);
                let mut hkey: Hkey = 0;
                if unsafe { RegOpenKeyExW(hive, sub_w.as_ptr(), 0, KEY_READ, &mut hkey) } == 0 {
                    let pv = read_reg_sz(hkey, "pv");
                    let loc = read_reg_sz(hkey, "location");
                    unsafe { RegCloseKey(hkey) };
                    if let Some(ver) = pv.filter(|v| v != "0.0.0.0") {
                        let mut dirs = Vec::new();
                        if let Some(l) = loc {
                            dirs.push(PathBuf::from(l));
                        }
                        for env_key in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
                            if let Ok(base) = std::env::var(env_key) {
                                dirs.push(PathBuf::from(base).join("Microsoft").join("EdgeWebView").join("Application"));
                            }
                        }
                        if dirs.into_iter().any(|d| is_valid_webview2_dir(&d.join(&ver))) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    };

    if has_valid_edgeupdate_registry() {
        return;
    }

    // Fallback when EdgeUpdate registry keys are missing or stale while Evergreen binaries remain on disk
    let mut bases = Vec::new();
    for env_var in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
        if let Ok(val) = std::env::var(env_var) {
            bases.push(PathBuf::from(val).join("Microsoft").join("EdgeWebView").join("Application"));
        }
    }
    for base in bases {
        if let Some(valid_dir) = find_latest_version_in(&base) {
            unsafe {
                std::env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", valid_dir);
            }
            break;
        }
    }
}

fn main() {
    #[cfg(target_os = "windows")]
    configure_windows_webview2_fallback();

    #[cfg(target_os = "linux")]
    {
        // Fix for Linux (Arch Linux, Ubuntu, Fedora, Debian) on Wayland and X11:
        // WebKitGTK 2.42+/2.54+ DMA-BUF renderer causes severe UI freezes, stuttering, and protocol hangs.
        // Disabling both the DMA-BUF renderer AND compositing mode forces smooth, rock-solid
        // software compositing (Cairo/pixman), eliminating all GPU driver deadlocks and Wayland freezes.
        if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
            unsafe {
                std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
            }
        }
        if std::env::var_os("WEBKIT_DISABLE_COMPOSITING_MODE").is_none() {
            unsafe {
                std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
            }
        }
        if std::env::var_os("WEBKIT_DMABUF_RENDERER_FORCE_SHM").is_none() {
            unsafe {
                std::env::set_var("WEBKIT_DMABUF_RENDERER_FORCE_SHM", "1");
            }
        }
    }

    lynterminal_lib::run()
}
