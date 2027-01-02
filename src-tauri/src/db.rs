use rusqlite::{params, Connection, OpenFlags, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use sha2::{Digest, Sha256};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use crate::models::LicenseStatus;

const LICENSE_SECRET_SALT: &str = "WINTERSHOGUN_LYNTERMINAL_SOVEREIGN_OFFLINE_SECRET_2026";
pub const CURRENT_SCHEMA_VERSION: i32 = 200;

fn move_missing_data(source: &Path, destination: &Path) -> std::io::Result<()> {
    if !source.exists() {
        return Ok(());
    }
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let from = entry.path();
        let to = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            move_missing_data(&from, &to)?;
            let _ = fs::remove_dir(&from);
        } else if !to.exists() {
            fs::rename(&from, &to)?;
        }
    }
    let _ = fs::remove_dir(source);
    Ok(())
}

// Authoritative Ed25519 Public Key for WinterShogun WSACT2 Activation Certificates (32 bytes, non-secret).
const LICENSE_CERT_PUBLIC_KEY: [u8; 32] = [
    0x18, 0x15, 0x71, 0xcd, 0x0e, 0x9f, 0x2f, 0x4f,
    0xb4, 0x08, 0x0a, 0xa8, 0x03, 0x00, 0xd6, 0xdd,
    0xd6, 0xe4, 0x8b, 0xd3, 0x22, 0xb6, 0xb1, 0x2b,
    0x27, 0x7a, 0xfe, 0x5a, 0xb5, 0xa1, 0xae, 0xcd,
];

#[cfg(debug_assertions)]
const TEST_CERT_PUBLIC_KEY: [u8; 32] = [
    0x21, 0x52, 0xf8, 0xd1, 0x9b, 0x79, 0x1d, 0x24,
    0x45, 0x32, 0x42, 0xe1, 0x5f, 0x2e, 0xab, 0x6c,
    0xb7, 0xcf, 0xfa, 0x7b, 0x6a, 0x5e, 0xd3, 0x00,
    0x97, 0x96, 0x0e, 0x06, 0x98, 0x81, 0xdb, 0x12,
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivationCertPayload {
    pub v: u32,
    pub product: String,
    pub key: String,
    pub email: String,
    pub machine_hash: String,
    pub tier: String,
    #[serde(default = "default_max_devices")]
    pub max_devices: u32,
    #[serde(default)]
    pub issued_at: String,
}

fn default_max_devices() -> u32 {
    1
}

fn decode_base64url(input: &str) -> std::result::Result<Vec<u8>, String> {
    let trimmed = input.trim_end_matches('=');
    if trimmed.len() % 4 == 1 {
        return Err("Malformed base64url length.".to_string());
    }
    let val_of = |c: u8| -> std::result::Result<u8, String> {
        match c {
            b'A'..=b'Z' => Ok(c - b'A'),
            b'a'..=b'z' => Ok(c - b'a' + 26),
            b'0'..=b'9' => Ok(c - b'0' + 52),
            b'-' => Ok(62),
            b'_' => Ok(63),
            _ => Err("Invalid base64url character.".to_string()),
        }
    };

    let bytes = trimmed.as_bytes();
    let mut out = Vec::with_capacity((bytes.len() * 3) / 4 + 2);
    let mut i = 0;
    while i < bytes.len() {
        let rem = bytes.len() - i;
        let v0 = val_of(bytes[i])?;
        let v1 = val_of(bytes[i + 1])?;
        if rem == 2 && (v1 & 0x0f) != 0 {
            return Err("Non-canonical base64url trailing bits.".to_string());
        }
        out.push((v0 << 2) | (v1 >> 4));
        if rem > 2 {
            let v2 = val_of(bytes[i + 2])?;
            if rem == 3 && (v2 & 0x03) != 0 {
                return Err("Non-canonical base64url trailing bits.".to_string());
            }
            out.push((v1 << 4) | (v2 >> 2));
            if rem > 3 {
                let v3 = val_of(bytes[i + 3])?;
                out.push((v2 << 6) | v3);
            }
        }
        i += 4;
    }
    Ok(out)
}

#[cfg(target_os = "windows")]
fn read_windows_machine_guid() -> Option<String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    type Hkey = isize;
    const HKEY_LOCAL_MACHINE: Hkey = 0x80000002u32 as isize;
    const KEY_READ: u32 = 0x20019;
    const KEY_WOW64_64KEY: u32 = 0x0100;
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

    let sub_w = to_wide("SOFTWARE\\Microsoft\\Cryptography");
    let mut hkey: Hkey = 0;
    let rc_open = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, sub_w.as_ptr(), 0, KEY_READ | KEY_WOW64_64KEY, &mut hkey) };
    if rc_open != 0 {
        return None;
    }

    let val_w = to_wide("MachineGuid");
    let mut ty: u32 = 0;
    let mut size: u32 = 0;
    let rc1 = unsafe {
        RegQueryValueExW(hkey, val_w.as_ptr(), std::ptr::null_mut(), &mut ty, std::ptr::null_mut(), &mut size)
    };
    if rc1 != 0 || ty != RRF_RT_REG_SZ || size < 2 {
        unsafe { RegCloseKey(hkey) };
        return None;
    }

    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    let mut actual = (buf.len() * 2) as u32;
    let rc2 = unsafe {
        RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null_mut(),
            &mut ty,
            buf.as_mut_ptr() as *mut u8,
            &mut actual,
        )
    };
    unsafe { RegCloseKey(hkey) };
    if rc2 != 0 {
        return None;
    }

    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let guid = String::from_utf16_lossy(&buf[..len]).trim().to_string();
    if guid.is_empty() { None } else { Some(guid) }
}

pub fn get_machine_fingerprint() -> (String, String) {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;

    let raw_name = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "Workstation".to_string());
    let device_name: String = raw_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == ' ')
        .collect::<String>()
        .trim()
        .chars()
        .take(48)
        .collect();
    let clean_name = if device_name.is_empty() { "Workstation".to_string() } else { device_name };

    #[cfg(target_os = "windows")]
    let raw_id = read_windows_machine_guid().unwrap_or_else(|| {
        let comp = std::env::var("COMPUTERNAME").unwrap_or_default();
        let proc_id = std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_default();
        let home = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());
        format!("fallback:{}:{}:{}", comp, proc_id, home)
    });

    #[cfg(not(target_os = "windows"))]
    let raw_id = fs::read_to_string("/etc/machine-id")
        .or_else(|_| fs::read_to_string("/var/lib/dbus/machine-id"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("unix-fallback:{}:{}", clean_name, arch));

    let material = format!("WS-MACHINE-V2:{}:{}:{}", os, raw_id, arch);
    let mut hasher = Sha256::new();
    hasher.update(material.as_bytes());
    let machine_hash = hex::encode(hasher.finalize()).to_lowercase();
    (machine_hash, clean_name)
}

fn normalize_license_key(raw: &str) -> String {
    let cleaned = raw.trim().to_uppercase().replace(' ', "-");
    if cleaned.starts_with("COMM-") {
        format!("LYN-{}", cleaned)
    } else {
        cleaned
    }
}

pub fn verify_activation_certificate(
    cert_str: &str,
    expected_key: &str,
    expected_email: &str,
    current_machine_hash: &str,
) -> std::result::Result<ActivationCertPayload, String> {
    let trimmed = cert_str.trim();
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() != 3 {
        return Err("Invalid workstation activation certificate format.".to_string());
    }

    let prefix = parts[0];
    let payload_b64 = parts[1];
    let sig_b64 = parts[2];

    let pub_key_bytes: [u8; 32] = if prefix == "WSACT2" {
        LICENSE_CERT_PUBLIC_KEY
    } else {
        #[cfg(debug_assertions)]
        if prefix == "WSACT2TEST" {
            TEST_CERT_PUBLIC_KEY
        } else {
            return Err("Unrecognized activation certificate version.".to_string());
        }
        #[cfg(not(debug_assertions))]
        {
            return Err("Unrecognized activation certificate version.".to_string());
        }
    };

    let verifying_key = VerifyingKey::from_bytes(&pub_key_bytes)
        .map_err(|_| "Invalid embedded verification key.".to_string())?;
    let sig_vec = decode_base64url(sig_b64)?;
    let sig_arr: [u8; 64] = sig_vec
        .try_into()
        .map_err(|_| "Malformed activation signature length.".to_string())?;
    let signature = Signature::from_bytes(&sig_arr);

    let signed_msg = format!("{}.{}", prefix, payload_b64);
    verifying_key
        .verify_strict(signed_msg.as_bytes(), &signature)
        .map_err(|_| "Activation certificate signature failed cryptographic verification.".to_string())?;

    let payload_bytes = decode_base64url(payload_b64)?;
    let payload: ActivationCertPayload = serde_json::from_slice(&payload_bytes)
        .map_err(|_| "Corrupt activation certificate payload.".to_string())?;

    if payload.v != 2 || payload.product.to_lowercase() != "lynterminal" {
        return Err("Activation certificate is not valid for LynTerminal.".to_string());
    }

    let cert_key = normalize_license_key(&payload.key);
    let target_key = normalize_license_key(expected_key);
    if cert_key != target_key {
        return Err("Activation certificate does not match this license key.".to_string());
    }

    if !expected_email.trim().is_empty() && !payload.email.trim().eq_ignore_ascii_case(expected_email.trim()) {
        return Err("Activation certificate does not belong to this account email.".to_string());
    }

    if !payload.machine_hash.eq_ignore_ascii_case(current_machine_hash) {
        return Err("This license certificate is bound to a different workstation hardware ID.".to_string());
    }

    Ok(payload)
}

/// Legacy symmetric salt-hashed license key format check.
/// NOTE: `WSACT2` Ed25519 certificate verification (`verify_activation_certificate`)
/// is authoritative and MUST pass in addition to this format/compatibility check.
pub fn verify_offline_license_key(key: &str) -> std::result::Result<(String, String), String> {
    let cleaned = key.trim().to_uppercase().replace(' ', "-");
    let parts: Vec<&str> = cleaned.split('-').collect();

    // Supports:
    // 1) LYN-COMM-XXXX-XXXX-XXXX-XXXX (6 parts)
    // 2) WS-COMM-XXXX-XXXX-XXXX-XXXX  (6 parts)
    // 3) COMM-XXXX-XXXX-XXXX-XXXX     (5 parts)
    let (_prefix, p1, p2, s1, s2) = if parts.len() == 6 && (parts[0] == "LYN" || parts[0] == "WS") && parts[1] == "COMM" {
        (format!("{}-{}", parts[0], parts[1]), parts[2], parts[3], parts[4], parts[5])
    } else if parts.len() == 5 && parts[0] == "COMM" {
        ("LYN-COMM".to_string(), parts[1], parts[2], parts[3], parts[4])
    } else {
        return Err("Invalid license key format. Expected format: LYN-COMM-XXXX-XXXX-XXXX-XXXX".to_string());
    };

    if p1.len() != 4 || p2.len() != 4 || s1.len() != 4 || s2.len() != 4 {
        return Err("Invalid license key segment lengths.".to_string());
    }

    if !p1.chars().all(|c| c.is_ascii_alphanumeric()) || !p2.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("License key payload contains invalid characters.".to_string());
    }

    let payload = format!("{}{}", p1, p2);
    let sign_data = format!("{}:{}:{}", LICENSE_SECRET_SALT, "LYN-COMM", payload);
    let mut hasher = Sha256::new();
    hasher.update(sign_data.as_bytes());
    let hash_result = hasher.finalize();
    let hash_hex = hex::encode(hash_result).to_uppercase();

    let expected_s1 = &hash_hex[0..4];
    let expected_s2 = &hash_hex[4..8];

    if s1 != expected_s1 || s2 != expected_s2 {
        return Err("Cryptographic signature verification failed. Invalid license key.".to_string());
    }

    let tier = if cfg!(target_os = "macos") {
        "Commercial macOS Lifetime"
    } else if cfg!(target_os = "windows") {
        "Commercial Windows Lifetime"
    } else {
        "Commercial Lifetime"
    };

    Ok((tier.to_string(), cleaned))
}

#[cfg(test)]
pub fn generate_offline_license_key(p1: &str, p2: &str) -> String {
    let p1_clean = p1.trim().to_uppercase();
    let p2_clean = p2.trim().to_uppercase();
    let payload = format!("{}{}", p1_clean, p2_clean);
    let sign_data = format!("{}:{}:{}", LICENSE_SECRET_SALT, "LYN-COMM", payload);
    let mut hasher = Sha256::new();
    hasher.update(sign_data.as_bytes());
    let hash_result = hasher.finalize();
    let hash_hex = hex::encode(hash_result).to_uppercase();
    let s1 = &hash_hex[0..4];
    let s2 = &hash_hex[4..8];
    format!("LYN-COMM-{}-{}-{}-{}", p1_clean, p2_clean, s1, s2)
}

pub struct DatabaseManager {
    pub conn: Mutex<Connection>,
    pub db_path: PathBuf,
}

impl DatabaseManager {
    pub fn new() -> Result<Self> {
        let db_path = Self::get_db_path();
        Self::open_path(db_path)
    }

    pub fn lock_conn(&self) -> Result<MutexGuard<'_, Connection>> {
        self.conn.lock().map_err(|e| {
            rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
                Some(format!("Database mutex poisoned: {}", e)),
            )
        })
    }

    pub fn verify_sqlite_quick_check(conn: &Connection) -> Result<()> {
        let mut stmt = conn.prepare("PRAGMA quick_check")?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<String>, _>>()?;
        if rows.len() == 1 && rows[0].eq_ignore_ascii_case("ok") {
            Ok(())
        } else {
            let detail = if rows.is_empty() {
                "empty quick_check output".to_string()
            } else {
                rows.join("; ")
            };
            Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
                Some(format!("Database integrity check failed: {}", detail)),
            ))
        }
    }

    pub fn vacuum_into_verified(conn: &Connection, target_path: &Path) -> std::result::Result<(), String> {
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed creating snapshot dir: {}", e))?;
        }
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");

        let tmp_name = format!(
            ".{}.tmp.{}",
            target_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("snapshot.db"),
            uuid::Uuid::new_v4()
        );
        let tmp_path = target_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(tmp_name);
        if tmp_path.exists() {
            let _ = fs::remove_file(&tmp_path);
        }

        let safe_tmp = tmp_path.to_string_lossy().replace('\\', "/").replace('\'', "''");
        let sql = format!("VACUUM INTO '{}'", safe_tmp);
        if let Err(e) = conn.execute_batch(&sql) {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("VACUUM INTO error: {}", e));
        }

        {
            let verify_conn = match Connection::open_with_flags(&tmp_path, OpenFlags::SQLITE_OPEN_READ_ONLY) {
                Ok(c) => c,
                Err(e) => {
                    let _ = fs::remove_file(&tmp_path);
                    return Err(format!("Snapshot verification open failed: {}", e));
                }
            };
            if let Err(e) = verify_conn.execute_batch("PRAGMA trusted_schema = OFF;") {
                drop(verify_conn);
                let _ = fs::remove_file(&tmp_path);
                return Err(format!("Snapshot security pragma failed: {}", e));
            }
            if let Err(e) = Self::verify_sqlite_quick_check(&verify_conn) {
                drop(verify_conn);
                let _ = fs::remove_file(&tmp_path);
                return Err(format!("Snapshot quick_check failed: {}", e));
            }
        }

        let prev_backup = target_path.with_extension("bak.tmp");
        let had_existing = target_path.exists();
        if had_existing {
            let _ = fs::remove_file(&prev_backup);
            if let Err(e) = fs::rename(target_path, &prev_backup) {
                let _ = fs::remove_file(&tmp_path);
                return Err(format!("Failed preserving previous snapshot before replace: {}", e));
            }
        }
        if let Err(e) = fs::rename(&tmp_path, target_path) {
            if had_existing {
                let _ = fs::rename(&prev_backup, target_path);
            }
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("Failed finalizing snapshot file: {}", e));
        }
        if had_existing {
            let _ = fs::remove_file(&prev_backup);
        }
        Ok(())
    }

    pub fn get_app_backups_and_vault_dirs() -> (PathBuf, PathBuf) {
        #[cfg(target_os = "windows")]
        {
            let appdata = std::env::var("APPDATA")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from)
                .or_else(|| {
                    std::env::var("USERPROFILE")
                        .ok()
                        .filter(|s| !s.trim().is_empty())
                        .map(|p| PathBuf::from(p).join("AppData").join("Roaming"))
                })
                .unwrap_or_else(|| std::env::temp_dir().join("lynterminal_appdata"));
            // Keep persistent state under the Tauri bundle ID so its native
            // Windows uninstall purge option removes the whole data set.
            let root = appdata.join("com.lynterminal.app");
            (root.join("backups"), root.join("vault"))
        }
        #[cfg(target_os = "macos")]
        {
            let home = std::env::var("HOME")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir);
            let root = home
                .join("Library")
                .join("Application Support")
                .join("com.lynterminal.app");
            (root.join("backups"), root.join("vault"))
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            let data_base = std::env::var("XDG_DATA_HOME")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    let home = std::env::var("HOME")
                        .ok()
                        .filter(|s| !s.trim().is_empty())
                        .map(PathBuf::from)
                        .unwrap_or_else(std::env::temp_dir);
                    home.join(".local").join("share")
                });
            let config_base = std::env::var("XDG_CONFIG_HOME")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    let home = std::env::var("HOME")
                        .ok()
                        .filter(|s| !s.trim().is_empty())
                        .map(PathBuf::from)
                        .unwrap_or_else(std::env::temp_dir);
                    home.join(".config")
                });
            (
                data_base.join("com.lynterminal.app").join("backups"),
                config_base.join("lynterminal").join("vault"),
            )
        }
    }

    fn nonempty_env_path(key: &str) -> Option<PathBuf> {
        std::env::var(key)
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
    }

    fn paths_equivalent(a: &Path, b: &Path) -> bool {
        if a == b {
            return true;
        }
        if let (Ok(ca), Ok(cb)) = (fs::canonicalize(a), fs::canonicalize(b)) {
            return ca == cb;
        }
        let norm = |p: &Path| -> String {
            let s = p.to_string_lossy().replace('/', "\\");
            let trimmed = s.strip_prefix("\\\\?\\").unwrap_or(&s).to_string();
            if cfg!(windows) {
                trimmed.to_lowercase()
            } else {
                p.to_string_lossy().to_string()
            }
        };
        norm(a) == norm(b)
    }

    pub fn canonical_db_path() -> PathBuf {
        #[cfg(target_os = "macos")]
        {
            if let Some(home) = Self::nonempty_env_path("HOME") {
                return home
                    .join("Library")
                    .join("Application Support")
                    .join("com.lynterminal.app")
                    .join("lynterminal.db");
            }
        }
        if let Some(app_data) = Self::nonempty_env_path("APPDATA") {
            app_data.join("com.lynterminal.app").join("lynterminal.db")
        } else if let Some(xdg) = Self::nonempty_env_path("XDG_DATA_HOME") {
            xdg.join("com.lynterminal.app").join("lynterminal.db")
        } else if let Some(home) = Self::nonempty_env_path("HOME") {
            home
                .join(".local")
                .join("share")
                .join("com.lynterminal.app")
                .join("lynterminal.db")
        } else {
            PathBuf::from("lynterminal.db")
        }
    }

    pub fn backup_dirs_for_path(db_path: &Path) -> (PathBuf, PathBuf) {
        if db_path.as_os_str().is_empty() || db_path == Path::new(":memory:") {
            let base = std::env::temp_dir().join("lynterminal_test_backups");
            return (base.join("backups"), base.join("vault"));
        }
        if Self::paths_equivalent(db_path, Self::canonical_db_path().as_path()) {
            return Self::get_app_backups_and_vault_dirs();
        }
        let parent = db_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        (parent.join("backups"), parent.join("vault"))
    }

    /// Mirror only a just-created, closed VACUUM INTO snapshot. Live or imported
    /// databases still need copy_file_verified to incorporate WAL sidecars.
    pub(crate) fn mirror_snapshot(src: &Path, dst: &Path) -> std::result::Result<(), String> {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let staged = dst.with_extension(format!("tmp.{}", uuid::Uuid::new_v4()));
        let copied = (|| -> std::result::Result<(), String> {
            let bytes = fs::copy(src, &staged).map_err(|e| e.to_string())?;
            if bytes == 0 || bytes != fs::metadata(src).map_err(|e| e.to_string())?.len() {
                return Err("Incomplete vault snapshot".into());
            }
            let verify = Connection::open_with_flags(&staged, OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(|e| e.to_string())?;
            verify
                .execute_batch("PRAGMA trusted_schema = OFF;")
                .map_err(|e| e.to_string())?;
            Self::verify_sqlite_quick_check(&verify).map_err(|e| e.to_string())?;
            drop(verify);
            fs::rename(&staged, dst).map_err(|e| e.to_string())
        })();
        if copied.is_err() {
            let _ = fs::remove_file(staged);
        }
        copied
    }

    pub fn copy_file_verified(src: &Path, dst: &Path) -> std::result::Result<(), String> {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Create dir failed: {}", e))?;
        }
        let tmp_dir = std::env::temp_dir().join(format!("lynterminal_copy_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&tmp_dir).map_err(|e| format!("Create temp dir failed: {}", e))?;
        let tmp_src = tmp_dir.join("source.db");
        if let Err(e) = fs::copy(src, &tmp_src) {
            let _ = fs::remove_dir_all(&tmp_dir);
            return Err(format!("Copy to temp failed: {}", e));
        }
        for suffix in ["-wal", "-shm"] {
            let sidecar = PathBuf::from(format!("{}{}", src.display(), suffix));
            if sidecar.exists() {
                let tmp_sidecar = PathBuf::from(format!("{}{}", tmp_src.display(), suffix));
                if let Err(e) = fs::copy(&sidecar, &tmp_sidecar) {
                    let _ = fs::remove_dir_all(&tmp_dir);
                    return Err(format!("Copy sidecar {} to temp failed: {}", suffix, e));
                }
            }
        }
        let res = (|| -> std::result::Result<(), String> {
            let src_conn = Connection::open(&tmp_src)
                .map_err(|e| format!("Vault verification open failed: {}", e))?;
            src_conn
                .execute_batch("PRAGMA trusted_schema = OFF;")
                .map_err(|e| format!("Vault security pragma failed: {}", e))?;
            Self::verify_sqlite_quick_check(&src_conn)
                .map_err(|e| format!("Vault verification quick_check failed: {}", e))?;
            Self::vacuum_into_verified(&src_conn, dst)
        })();
        let _ = fs::remove_dir_all(&tmp_dir);
        res
    }

    fn create_pre_upgrade_snapshot(conn: &Connection, db_path: &Path, from_version: i32) -> Result<()> {
        let (backup_dir, vault_dir) = Self::backup_dirs_for_path(db_path);
        let now_str = chrono::Local::now().format("%Y%m%d_%H%M%S_%3f").to_string();
        let rand_suffix = &uuid::Uuid::new_v4().to_string()[..8];
        let filename = format!(
            "lynterminal_preupgrade_v{}_to_v{}_{}_{}.db",
            from_version, CURRENT_SCHEMA_VERSION, now_str, rand_suffix
        );
        let target_path = backup_dir.join(&filename);
        let vault_path = vault_dir.join(&filename);

        Self::vacuum_into_verified(conn, &target_path).map_err(|msg| {
            rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_ERROR),
                Some(format!("Pre-upgrade snapshot failed: {}", msg)),
            )
        })?;

        if let Err(e) = Self::mirror_snapshot(&target_path, &vault_path) {
            eprintln!("[LynTerminal Upgrade] Warning: Could not mirror pre-upgrade snapshot to vault: {}", e);
        }
        Ok(())
    }

    fn is_recoverable_corruption_error(err: &rusqlite::Error) -> bool {
        match err {
            rusqlite::Error::SqliteFailure(ffi_err, _) => {
                matches!(
                    ffi_err.code,
                    rusqlite::ErrorCode::DatabaseCorrupt
                        | rusqlite::ErrorCode::NotADatabase
                )
            }
            _ => false,
        }
    }

    fn quarantine_database(db_path: &Path, quarantine_dir: &Path) -> std::io::Result<()> {
        Self::quarantine_database_with(db_path, quarantine_dir, |src, dst| {
            let copied = fs::copy(src, dst)?;
            let file = fs::OpenOptions::new().write(true).open(dst)?;
            file.sync_all()?;
            if copied != fs::metadata(src)?.len() || copied != file.metadata()?.len() {
                return Err(std::io::Error::other("Incomplete quarantine copy"));
            }
            Ok(())
        })
    }

    fn quarantine_database_with(
        db_path: &Path,
        quarantine_dir: &Path,
        mut copy: impl FnMut(&Path, &Path) -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        fs::create_dir_all(quarantine_dir)?;
        let mut sources = Vec::new();
        // Copy every existing component before deleting any of them. A WAL copy
        // failure must leave the original database and its committed writes intact.
        for suffix in ["", "-wal", "-shm"] {
            let src = PathBuf::from(format!("{}{}", db_path.to_string_lossy(), suffix));
            match fs::metadata(&src) {
                Ok(_) => {
                    let dst = quarantine_dir.join(src.file_name().ok_or_else(|| std::io::Error::other("Invalid database path"))?);
                    copy(&src, &dst)?;
                    sources.push(src);
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        for src in sources {
            fs::remove_file(src)?;
        }
        Ok(())
    }

    fn try_recover_corrupt_db(db_path: &Path) -> Option<PathBuf> {
        let (backup_dir, vault_dir) = Self::backup_dirs_for_path(db_path);
        let mut candidates: Vec<(PathBuf, std::time::SystemTime)> = Vec::new();
        for dir in [&backup_dir, &vault_dir] {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.filter_map(Result::ok) {
                    let path = entry.path();
                    if path.extension().and_then(|s| s.to_str()) == Some("db")
                        && let Ok(meta) = path.metadata()
                            && meta.len() > 0 {
                                let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                                candidates.push((path, modified));
                            }
                }
            }
        }
        candidates.sort_by_key(|a| std::cmp::Reverse(a.1));

        for (candidate, _) in candidates {
            let Ok(check_conn) = Connection::open_with_flags(&candidate, OpenFlags::SQLITE_OPEN_READ_ONLY) else {
                continue;
            };
            if check_conn.execute_batch("PRAGMA trusted_schema = OFF;").is_err() {
                continue;
            }
            if Self::verify_sqlite_quick_check(&check_conn).is_err() {
                continue;
            }
            let has_settings: bool = check_conn
                .query_row(
                    "SELECT COUNT(*) > 0 FROM settings",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(false);
            if !has_settings {
                continue;
            }
            drop(check_conn);

            let ts = chrono::Local::now().format("%Y%m%d_%H%M%S_%3f").to_string();
            let quarantine_dir = db_path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(format!("corrupt_quarantine_{}_{}", ts, uuid::Uuid::new_v4()));
            let staged = db_path.with_extension(format!("recovery.{}", uuid::Uuid::new_v4()));
            if Self::copy_file_verified(&candidate, &staged).is_err() {
                continue;
            }
            if let Err(e) = Self::quarantine_database(db_path, &quarantine_dir) {
                let _ = fs::remove_file(&staged);
                eprintln!("[LynTerminal Recovery] Quarantine failed; recovery stopped: {}", e);
                return None;
            }

            if fs::rename(&staged, db_path).is_ok() {
                eprintln!(
                    "[LynTerminal Recovery] Recovered database from verified snapshot {:?}",
                    candidate
                );
                return Some(candidate);
            }
            return None;
        }
        None
    }

    fn open_and_init_path(db_path: &PathBuf) -> Result<Self> {
        let conn = Connection::open(db_path)?;

        // Optimizations & safety pragmas
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = FULL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;
             PRAGMA trusted_schema = OFF;",
        )?;

        // Fail loudly on database corruption instead of silently masking quick_check failures
        Self::verify_sqlite_quick_check(&conn)?;

        Self::init_schema_on_conn(&conn, Some(db_path.as_path()))?;

        Ok(Self {
            conn: Mutex::new(conn),
            db_path: db_path.clone(),
        })
    }

    pub fn open_path(db_path: PathBuf) -> Result<Self> {
        if let Some(parent) = db_path.parent()
            && !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| {
                    rusqlite::Error::SqliteFailure(
                        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CANTOPEN),
                        Some(format!("Failed to create database directory {:?}: {}", parent, e)),
                    )
                })?;
            }

        let is_zero_byte_existing = db_path.exists()
            && fs::metadata(&db_path).map(|m| m.len() == 0).unwrap_or(false);
        if is_zero_byte_existing {
            eprintln!(
                "[LynTerminal Security] Detected 0-byte database file at {:?}; checking verified backups...",
                db_path
            );
            if Self::try_recover_corrupt_db(&db_path).is_none() {
                eprintln!(
                    "[LynTerminal Security] ERROR: No valid backup available to recover 0-byte database {:?}",
                    db_path
                );
            }
        }

        let had_existing_nonempty = db_path.exists()
            && fs::metadata(&db_path).map(|m| m.len() > 0).unwrap_or(false);

        match Self::open_and_init_path(&db_path) {
            Ok(mgr) => Ok(mgr),
            Err(err) => {
                if had_existing_nonempty && Self::is_recoverable_corruption_error(&err) {
                    eprintln!(
                        "[LynTerminal Security] Database startup check failed ({}); searching verified backups...",
                        err
                    );
                    if Self::try_recover_corrupt_db(&db_path).is_some() {
                        return Self::open_and_init_path(&db_path);
                    }
                }
                Err(err)
            }
        }
    }

    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA trusted_schema = OFF;"
        )?;

        let mgr = Self {
            conn: Mutex::new(conn),
            db_path: PathBuf::from(":memory:"),
        };

        mgr.init_schema()?;
        Ok(mgr)
    }

    fn get_db_path() -> PathBuf {
        #[cfg(target_os = "macos")]
        {
            if let Ok(home) = std::env::var("HOME") {
                let app_support = PathBuf::from(&home).join("Library").join("Application Support");
                let target_db = app_support.join("com.lynterminal.app").join("lynterminal.db");
                let legacy_mac_db = app_support.join("com.lyndesk.app").join("lyndesk.db");
                let legacy_xdg_db = PathBuf::from(&home)
                    .join(".local")
                    .join("share")
                    .join("com.lynterminal.app")
                    .join("lynterminal.db");

                if !target_db.exists() {
                    let source = if legacy_xdg_db.exists() {
                        Some(legacy_xdg_db)
                    } else if legacy_mac_db.exists() {
                        Some(legacy_mac_db)
                    } else {
                        None
                    };
                    if let Some(old_db) = source {
                        if let Some(parent) = target_db.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        if let Err(e) = std::fs::copy(&old_db, &target_db) {
                            eprintln!("[LynTerminal Migration] Notice: Failed to migrate macOS database: {}", e);
                        } else {
                            for suffix in ["-wal", "-shm"] {
                                let sidecar_src = PathBuf::from(format!("{}{}", old_db.display(), suffix));
                                if sidecar_src.exists() {
                                    let sidecar_dst = PathBuf::from(format!("{}{}", target_db.display(), suffix));
                                    let _ = std::fs::copy(&sidecar_src, &sidecar_dst);
                                }
                            }
                            eprintln!("[LynTerminal Migration] Migrated database to {:?}", target_db);
                        }
                    }
                }
                return target_db;
            }
        }

        let (target_db, old_db) = if let Some(app_data) = Self::nonempty_env_path("APPDATA") {
            // Windows: use Tauri's bundle-ID folder so the NSIS purge option
            // removes the database, backups, and vault together.
            let app_dir = app_data.join("com.lynterminal.app");
            let target = app_dir.join("lynterminal.db");
            let previous_lynterminal_dir = app_data.join("lynterminal");
            let legacy_lyndesk_dir = app_data.join("lyndesk");

            let previous_lynterminal_db = previous_lynterminal_dir.join("lynterminal.db");
            if !target.exists() && previous_lynterminal_dir.exists() {
                if let Some(parent) = target.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                if previous_lynterminal_db.exists() {
                    // Snapshot source DB + WAL atomically before publishing so a crash
                    // can never strand a committed sale in the old WAL file.
                    let tmp_target = app_dir.join("lynterminal.db.migrating");
                    let _ = fs::remove_file(&tmp_target);
                    match Self::copy_file_verified(&previous_lynterminal_db, &tmp_target) {
                        Ok(()) => {
                            if let Err(error) = fs::rename(&tmp_target, &target) {
                                let _ = fs::remove_file(&tmp_target);
                                eprintln!(
                                    "[LynTerminal Migration] Could not publish migrated database {:?}: {}",
                                    target, error
                                );
                                return previous_lynterminal_db;
                            }
                            for suffix in ["", "-wal", "-shm"] {
                                let prev_file =
                                    previous_lynterminal_dir.join(format!("lynterminal.db{}", suffix));
                                if prev_file.exists() {
                                    let _ = fs::remove_file(&prev_file);
                                }
                            }
                            if let Err(error) =
                                move_missing_data(&previous_lynterminal_dir, &app_dir)
                            {
                                eprintln!(
                                    "[LynTerminal Migration] Could not move remaining legacy assets into {:?}: {}",
                                    app_dir, error
                                );
                            }
                        }
                        Err(error) => {
                            let _ = fs::remove_file(&tmp_target);
                            eprintln!(
                                "[LynTerminal Migration] Could not snapshot {:?}: {}",
                                previous_lynterminal_db, error
                            );
                            return previous_lynterminal_db;
                        }
                    }
                } else if let Err(error) = move_missing_data(&previous_lynterminal_dir, &app_dir) {
                    eprintln!(
                        "[LynTerminal Migration] Could not move {:?} to {:?}: {}",
                        previous_lynterminal_dir, app_dir, error
                    );
                }
            }

            if !target.exists() && previous_lynterminal_db.exists() {
                // Do not silently start an empty database if migration failed.
                eprintln!(
                    "[LynTerminal Migration] Keeping the existing database at {:?} because it could not be moved.",
                    previous_lynterminal_db
                );
                return previous_lynterminal_db;
            }

            let old_db = legacy_lyndesk_dir.join("lyndesk.db");
            if !target.exists() && old_db.exists() {
                if let Some(parent) = target.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let tmp_target = app_dir.join("lynterminal.db.migrating");
                let _ = fs::remove_file(&tmp_target);
                match Self::copy_file_verified(&old_db, &tmp_target) {
                    Ok(()) => {
                        if let Err(error) = fs::rename(&tmp_target, &target) {
                            let _ = fs::remove_file(&tmp_target);
                            eprintln!(
                                "[LynTerminal Migration] Could not publish migrated database {:?}: {}",
                                target, error
                            );
                            return old_db;
                        }
                        for suffix in ["", "-wal", "-shm"] {
                            let legacy_file = legacy_lyndesk_dir.join(format!("lyndesk.db{}", suffix));
                            if legacy_file.exists() {
                                let _ = fs::remove_file(&legacy_file);
                            }
                        }
                        if let Err(error) = move_missing_data(&legacy_lyndesk_dir, &app_dir) {
                            eprintln!(
                                "[LynTerminal Migration] Could not move remaining legacy assets into {:?}: {}",
                                app_dir, error
                            );
                        }
                        eprintln!(
                            "[LynTerminal Migration] Migrated legacy Lyndesk data into the Tauri purgeable folder: {:?}",
                            app_dir
                        );
                    }
                    Err(error) => {
                        let _ = fs::remove_file(&tmp_target);
                        eprintln!(
                            "[LynTerminal Migration] Could not snapshot legacy database {:?}: {}",
                            old_db, error
                        );
                        return old_db;
                    }
                }
            }
            (target, old_db)
        } else if let Some(xdg) = Self::nonempty_env_path("XDG_DATA_HOME") {
            // Linux XDG standard
            (
                xdg.join("com.lynterminal.app").join("lynterminal.db"),
                xdg.join("com.lyndesk.app").join("lyndesk.db"),
            )
        } else if let Some(home) = Self::nonempty_env_path("HOME") {
            // Unix / macOS / Linux default
            (
                home.join(".local")
                    .join("share")
                    .join("com.lynterminal.app")
                    .join("lynterminal.db"),
                home.join(".local")
                    .join("share")
                    .join("com.lyndesk.app")
                    .join("lyndesk.db"),
            )
        } else {
            // Portable / Fallback
            (
                PathBuf::from("lynterminal.db"),
                PathBuf::from("lyndesk.db"),
            )
        };

        // Non-destructive automated data migration:
        // If legacy Lyndesk database exists and new LynTerminal database does not, copy it over.
        if !target_db.exists() && old_db.exists() {
            if let Some(parent) = target_db.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Err(e) = std::fs::copy(&old_db, &target_db) {
                eprintln!("[LynTerminal Migration] Notice: Failed to migrate legacy lyndesk.db: {}", e);
            } else {
                eprintln!("[LynTerminal Migration] Successfully migrated legacy Lyndesk database to LynTerminal at {:?}", target_db);
            }
        }

        target_db
    }

    pub fn init_schema(&self) -> Result<()> {
        let conn = self.lock_conn()?;
        let backup_target = if self.db_path.as_os_str().is_empty()
            || self.db_path == Path::new(":memory:")
        {
            None
        } else {
            Some(self.db_path.as_path())
        };
        Self::init_schema_on_conn(&conn, backup_target)
    }

    fn table_has_column(conn: &Connection, table: &str, column: &str) -> Result<bool> {
        let sql = format!("PRAGMA table_info(\"{}\")", table.replace('"', "\"\""));
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let name: String = row.get(1)?;
            if name.eq_ignore_ascii_case(column) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn add_column_if_missing(
        conn: &Connection,
        table: &str,
        column: &str,
        col_def: &str,
    ) -> Result<()> {
        if !Self::table_has_column(conn, table, column)? {
            let sql = format!(
                "ALTER TABLE \"{}\" ADD COLUMN {} {}",
                table.replace('"', "\"\""),
                column,
                col_def
            );
            conn.execute(&sql, [])?;
        }
        Ok(())
    }

    pub fn init_schema_on_conn(conn: &Connection, backup_db_path: Option<&Path>) -> Result<()> {
        let settings_existed_before: bool = conn.query_row(
            "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = 'settings'",
            [],
            |r| r.get(0),
        )?;
        let old_user_version: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;

        if settings_existed_before && old_user_version < CURRENT_SCHEMA_VERSION
            && let Some(db_path) = backup_db_path {
                Self::create_pre_upgrade_snapshot(conn, db_path, old_user_version)?;
            }

        // If upgrading a legacy pre-barcode items table, ensure barcode exists before idx_items_barcode creation
        let items_existed: bool = conn.query_row(
            "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = 'items'",
            [],
            |r| r.get(0),
        )?;
        if items_existed {
            Self::add_column_if_missing(conn, "items", "barcode", "TEXT NOT NULL DEFAULT ''")?;
        }

        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                business_name TEXT NOT NULL,
                tagline TEXT NOT NULL,
                address TEXT NOT NULL,
                phone TEXT NOT NULL,
                email TEXT NOT NULL,
                tax_id TEXT NOT NULL,
                currency_symbol TEXT NOT NULL,
                currency_code TEXT NOT NULL,
                tax_name TEXT NOT NULL,
                default_tax_rate REAL NOT NULL,
                invoice_prefix TEXT NOT NULL,
                enable_godowns INTEGER NOT NULL,
                terms_and_conditions TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS app_auth (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                username TEXT NOT NULL DEFAULT 'admin',
                password_hash TEXT NOT NULL DEFAULT '',
                password_salt TEXT NOT NULL DEFAULT '',
                recovery_code TEXT NOT NULL DEFAULT '',
                is_setup_completed INTEGER NOT NULL DEFAULT 0,
                is_locked INTEGER NOT NULL DEFAULT 0,
                failed_attempts INTEGER NOT NULL DEFAULT 0,
                lockout_until TEXT NOT NULL DEFAULT '',
                rec_failed_attempts INTEGER NOT NULL DEFAULT 0,
                rec_lockout_until TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL DEFAULT '',
                last_login_at TEXT NOT NULL DEFAULT ''
            );

            CREATE TABLE IF NOT EXISTS items (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                sku TEXT NOT NULL,
                barcode TEXT NOT NULL DEFAULT '',
                category TEXT NOT NULL,
                unit TEXT NOT NULL,
                purchase_price REAL NOT NULL,
                sale_price REAL NOT NULL,
                stock_quantity REAL NOT NULL,
                min_stock_alert REAL NOT NULL,
                godown TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_items_barcode ON items(barcode);
            CREATE INDEX IF NOT EXISTS idx_items_name ON items(name);
            CREATE INDEX IF NOT EXISTS idx_items_category ON items(category);

            CREATE TABLE IF NOT EXISTS parties (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                party_type TEXT NOT NULL,
                phone TEXT NOT NULL,
                email TEXT NOT NULL,
                address TEXT NOT NULL,
                tax_number TEXT NOT NULL,
                opening_balance REAL NOT NULL,
                current_balance REAL NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_parties_name ON parties(name);
            CREATE INDEX IF NOT EXISTS idx_parties_type ON parties(party_type);

            CREATE TABLE IF NOT EXISTS invoices (
                id TEXT PRIMARY KEY,
                invoice_number TEXT NOT NULL UNIQUE,
                invoice_type TEXT NOT NULL,
                party_id TEXT,
                party_name TEXT NOT NULL,
                invoice_date TEXT NOT NULL,
                due_date TEXT NOT NULL,
                subtotal REAL NOT NULL,
                discount_amount REAL NOT NULL,
                tax_amount REAL NOT NULL,
                total_amount REAL NOT NULL,
                paid_amount REAL NOT NULL,
                status TEXT NOT NULL,
                payment_method TEXT NOT NULL,
                notes TEXT NOT NULL,
                created_at TEXT NOT NULL,
                bank_account_id TEXT DEFAULT '',
                FOREIGN KEY(party_id) REFERENCES parties(id) ON DELETE SET NULL
            );

            CREATE INDEX IF NOT EXISTS idx_invoices_date ON invoices(invoice_date);
            CREATE INDEX IF NOT EXISTS idx_invoices_date_created_id ON invoices(invoice_date, created_at, id);
            CREATE INDEX IF NOT EXISTS idx_invoices_type ON invoices(invoice_type);
            CREATE INDEX IF NOT EXISTS idx_invoices_party ON invoices(party_id);
            CREATE INDEX IF NOT EXISTS idx_invoices_created_at ON invoices(created_at);
            CREATE INDEX IF NOT EXISTS idx_invoices_status ON invoices(status);
            CREATE INDEX IF NOT EXISTS idx_invoices_status_type_date ON invoices(status, invoice_type, invoice_date);
            CREATE INDEX IF NOT EXISTS idx_invoices_party_date ON invoices(party_id, invoice_date);

            CREATE TABLE IF NOT EXISTS invoice_items (
                id TEXT PRIMARY KEY,
                invoice_id TEXT NOT NULL,
                item_id TEXT,
                item_name TEXT NOT NULL,
                quantity REAL NOT NULL,
                unit TEXT NOT NULL,
                unit_price REAL NOT NULL,
                discount_percent REAL NOT NULL,
                tax_rate REAL NOT NULL,
                line_total REAL NOT NULL,
                is_additional_charge INTEGER NOT NULL DEFAULT 0,
                FOREIGN KEY(invoice_id) REFERENCES invoices(id) ON DELETE CASCADE,
                FOREIGN KEY(item_id) REFERENCES items(id) ON DELETE SET NULL
            );

            CREATE INDEX IF NOT EXISTS idx_inv_items_invoice ON invoice_items(invoice_id);

            CREATE TABLE IF NOT EXISTS payments (
                id TEXT PRIMARY KEY,
                invoice_id TEXT,
                party_id TEXT,
                party_name TEXT NOT NULL,
                amount REAL NOT NULL,
                payment_type TEXT NOT NULL,
                payment_method TEXT NOT NULL,
                payment_date TEXT NOT NULL,
                reference TEXT NOT NULL,
                notes TEXT NOT NULL,
                bank_account_id TEXT DEFAULT '',
                FOREIGN KEY(invoice_id) REFERENCES invoices(id) ON DELETE SET NULL,
                FOREIGN KEY(party_id) REFERENCES parties(id) ON DELETE RESTRICT
            );

            CREATE INDEX IF NOT EXISTS idx_payments_date ON payments(payment_date);
            CREATE INDEX IF NOT EXISTS idx_payments_party ON payments(party_id);
            CREATE INDEX IF NOT EXISTS idx_payments_type ON payments(payment_type);
            CREATE INDEX IF NOT EXISTS idx_payments_party_date ON payments(party_id, payment_date);

            CREATE TABLE IF NOT EXISTS expenses (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                category TEXT NOT NULL,
                amount REAL NOT NULL,
                expense_date TEXT NOT NULL,
                payment_method TEXT NOT NULL,
                notes TEXT NOT NULL,
                party_id TEXT,
                is_paid INTEGER NOT NULL DEFAULT 1,
                gst_amount REAL NOT NULL DEFAULT 0.0,
                supplier_gstin TEXT,
                created_at TEXT DEFAULT ''
            );

            CREATE INDEX IF NOT EXISTS idx_expenses_date ON expenses(expense_date);
            CREATE INDEX IF NOT EXISTS idx_expenses_category ON expenses(category);
            CREATE INDEX IF NOT EXISTS idx_expenses_date_cat ON expenses(expense_date, category);

            CREATE TABLE IF NOT EXISTS stock_movements (
                id TEXT PRIMARY KEY,
                item_id TEXT NOT NULL,
                item_name TEXT NOT NULL,
                change_quantity REAL NOT NULL,
                quantity_after REAL NOT NULL,
                movement_type TEXT NOT NULL,
                reference_id TEXT NOT NULL,
                timestamp TEXT NOT NULL,
                notes TEXT NOT NULL,
                FOREIGN KEY(item_id) REFERENCES items(id) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS idx_stock_mov_item ON stock_movements(item_id);

            CREATE TABLE IF NOT EXISTS audit_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                action TEXT NOT NULL,
                entity TEXT NOT NULL,
                entity_id TEXT NOT NULL,
                details TEXT NOT NULL,
                timestamp TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_audit_logs_timestamp ON audit_logs(timestamp);

            CREATE TABLE IF NOT EXISTS cash_closings (
                id TEXT PRIMARY KEY,
                shift_date TEXT NOT NULL,
                opening_cash REAL NOT NULL,
                sales_cash REAL NOT NULL,
                expected_cash REAL NOT NULL,
                actual_cash REAL NOT NULL,
                variance REAL NOT NULL,
                notes TEXT NOT NULL,
                closed_at TEXT NOT NULL
            );

            CREATE TRIGGER IF NOT EXISTS trg_cash_closings_one_per_shift
            BEFORE INSERT ON cash_closings
            WHEN EXISTS (SELECT 1 FROM cash_closings WHERE shift_date = NEW.shift_date)
            BEGIN
                SELECT RAISE(ABORT, 'Shift cash closing already recorded');
            END;

            CREATE TABLE IF NOT EXISTS purchase_orders (
                id TEXT PRIMARY KEY,
                po_number TEXT NOT NULL UNIQUE,
                vendor_name TEXT NOT NULL,
                total_cost REAL NOT NULL,
                status TEXT NOT NULL,
                items_count INTEGER NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS estimates (
                id TEXT PRIMARY KEY,
                estimate_number TEXT NOT NULL UNIQUE,
                party_id TEXT,
                party_name TEXT NOT NULL,
                estimate_date TEXT NOT NULL,
                expiry_date TEXT NOT NULL,
                subtotal REAL NOT NULL,
                tax_amount REAL NOT NULL,
                total_amount REAL NOT NULL,
                status TEXT NOT NULL,
                notes TEXT NOT NULL,
                created_at TEXT NOT NULL,
                FOREIGN KEY(party_id) REFERENCES parties(id) ON DELETE SET NULL
            );

            CREATE TABLE IF NOT EXISTS estimate_items (
                id TEXT PRIMARY KEY,
                estimate_id TEXT NOT NULL,
                item_id TEXT,
                item_name TEXT NOT NULL,
                quantity REAL NOT NULL,
                unit TEXT NOT NULL,
                unit_price REAL NOT NULL,
                discount_percent REAL NOT NULL,
                tax_rate REAL NOT NULL,
                line_total REAL NOT NULL,
                FOREIGN KEY(estimate_id) REFERENCES estimates(id) ON DELETE CASCADE,
                FOREIGN KEY(item_id) REFERENCES items(id) ON DELETE SET NULL
            );

            CREATE TABLE IF NOT EXISTS purchase_returns (
                id TEXT PRIMARY KEY,
                return_number TEXT NOT NULL UNIQUE,
                party_id TEXT,
                party_name TEXT NOT NULL,
                return_date TEXT NOT NULL,
                total_amount REAL NOT NULL,
                reason TEXT NOT NULL,
                notes TEXT NOT NULL,
                created_at TEXT NOT NULL,
                FOREIGN KEY(party_id) REFERENCES parties(id) ON DELETE SET NULL
            );

            CREATE TABLE IF NOT EXISTS purchase_return_items (
                id TEXT PRIMARY KEY,
                return_id TEXT NOT NULL,
                item_id TEXT,
                item_name TEXT NOT NULL,
                quantity REAL NOT NULL,
                unit TEXT NOT NULL,
                unit_price REAL NOT NULL,
                line_total REAL NOT NULL,
                cess_amount REAL NOT NULL DEFAULT 0.0,
                FOREIGN KEY(return_id) REFERENCES purchase_returns(id) ON DELETE CASCADE,
                FOREIGN KEY(item_id) REFERENCES items(id) ON DELETE SET NULL
            );

            CREATE TABLE IF NOT EXISTS bank_accounts (
                id TEXT PRIMARY KEY,
                account_name TEXT NOT NULL,
                bank_name TEXT NOT NULL,
                account_number TEXT NOT NULL,
                account_type TEXT NOT NULL DEFAULT 'Current Account',
                current_balance REAL NOT NULL,
                is_primary INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS business_loans (
                id TEXT PRIMARY KEY,
                loan_name TEXT NOT NULL,
                lender_name TEXT NOT NULL,
                principal_amount REAL NOT NULL,
                interest_rate REAL NOT NULL,
                current_balance REAL NOT NULL,
                monthly_emi REAL NOT NULL,
                disbursed_date TEXT NOT NULL,
                due_date TEXT NOT NULL,
                status TEXT NOT NULL,
                notes TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS recurring_bills (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                category TEXT NOT NULL,
                due_day INTEGER NOT NULL,
                estimated_amount REAL,
                status TEXT NOT NULL DEFAULT 'DUE',
                last_paid_date TEXT,
                last_paid_amount REAL,
                payment_method TEXT,
                notes TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS employees (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                role TEXT NOT NULL,
                phone TEXT NOT NULL,
                email TEXT NOT NULL,
                monthly_salary REAL NOT NULL,
                salary_type TEXT NOT NULL DEFAULT 'MONTHLY',
                status TEXT NOT NULL DEFAULT 'ACTIVE',
                joining_date TEXT NOT NULL,
                notes TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS employee_attendance (
                id TEXT PRIMARY KEY,
                employee_id TEXT NOT NULL,
                attendance_date TEXT NOT NULL,
                status TEXT NOT NULL,
                check_in TEXT,
                check_out TEXT,
                notes TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL,
                FOREIGN KEY(employee_id) REFERENCES employees(id) ON DELETE CASCADE
            );
            CREATE UNIQUE INDEX IF NOT EXISTS idx_emp_att ON employee_attendance(employee_id, attendance_date);

            CREATE TABLE IF NOT EXISTS salary_payments (
                id TEXT PRIMARY KEY,
                voucher_number TEXT NOT NULL UNIQUE,
                employee_id TEXT NOT NULL,
                employee_name TEXT NOT NULL,
                amount REAL NOT NULL,
                payment_date TEXT NOT NULL,
                payment_source TEXT NOT NULL,
                for_month TEXT NOT NULL,
                days_present REAL NOT NULL,
                bonus REAL NOT NULL DEFAULT 0.0,
                deductions REAL NOT NULL DEFAULT 0.0,
                reference TEXT NOT NULL DEFAULT '',
                notes TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL,
                FOREIGN KEY(employee_id) REFERENCES employees(id) ON DELETE RESTRICT
            );

            CREATE TABLE IF NOT EXISTS gst_settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                is_enabled INTEGER NOT NULL DEFAULT 1,
                gstin TEXT NOT NULL DEFAULT '',
                legal_name TEXT NOT NULL DEFAULT '',
                trade_name TEXT NOT NULL DEFAULT '',
                state_code TEXT NOT NULL DEFAULT '27',
                state_name TEXT NOT NULL DEFAULT 'Maharashtra',
                pan TEXT NOT NULL DEFAULT '',
                gst_composition INTEGER NOT NULL DEFAULT 0,
                einvoice_enabled INTEGER NOT NULL DEFAULT 0,
                eway_bill_threshold REAL NOT NULL DEFAULT 50000.0,
                lut_number TEXT NOT NULL DEFAULT '',
                bank_name TEXT NOT NULL DEFAULT '',
                bank_account_no TEXT NOT NULL DEFAULT '',
                bank_ifsc TEXT NOT NULL DEFAULT '',
                bank_branch TEXT NOT NULL DEFAULT '',
                upi_id TEXT NOT NULL DEFAULT '',
                updated_at TEXT NOT NULL DEFAULT ''
            );

            CREATE TABLE IF NOT EXISTS gst_parties (
                party_id TEXT PRIMARY KEY,
                gstin TEXT NOT NULL DEFAULT '',
                state_code TEXT NOT NULL DEFAULT '27',
                state_name TEXT NOT NULL DEFAULT 'Maharashtra',
                pan TEXT NOT NULL DEFAULT '',
                gst_type TEXT NOT NULL DEFAULT 'UNREGISTERED',
                credit_limit REAL NOT NULL DEFAULT 0.0,
                credit_period_days INTEGER NOT NULL DEFAULT 30,
                tally_ledger_group TEXT NOT NULL DEFAULT 'Sundry Debtors',
                FOREIGN KEY(party_id) REFERENCES parties(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS gst_items (
                item_id TEXT PRIMARY KEY,
                hsn_code TEXT NOT NULL DEFAULT '8471',
                description TEXT NOT NULL DEFAULT '',
                is_service INTEGER NOT NULL DEFAULT 0,
                cess_rate REAL NOT NULL DEFAULT 0.0,
                FOREIGN KEY(item_id) REFERENCES items(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS gst_invoices (
                invoice_id TEXT PRIMARY KEY,
                place_of_supply TEXT NOT NULL DEFAULT '27-Maharashtra',
                pos_state_code TEXT NOT NULL DEFAULT '27',
                pos_state_name TEXT NOT NULL DEFAULT 'Maharashtra',
                supplier_gstin TEXT NOT NULL DEFAULT '',
                customer_gstin TEXT NOT NULL DEFAULT '',
                is_interstate INTEGER NOT NULL DEFAULT 0,
                is_reverse_charge INTEGER NOT NULL DEFAULT 0,
                cgst_amount REAL NOT NULL DEFAULT 0.0,
                sgst_amount REAL NOT NULL DEFAULT 0.0,
                igst_amount REAL NOT NULL DEFAULT 0.0,
                cess_amount REAL NOT NULL DEFAULT 0.0,
                round_off REAL NOT NULL DEFAULT 0.0,
                eway_bill_no TEXT DEFAULT '',
                vehicle_no TEXT DEFAULT '',
                transporter_name TEXT DEFAULT '',
                bill_reference_type TEXT DEFAULT 'New Ref',
                rcm_paid_date TEXT,
                FOREIGN KEY(invoice_id) REFERENCES invoices(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS gst_invoice_items (
                id TEXT PRIMARY KEY,
                invoice_id TEXT NOT NULL,
                item_id TEXT,
                hsn_code TEXT NOT NULL DEFAULT '',
                quantity REAL NOT NULL DEFAULT 1.0,
                unit TEXT NOT NULL DEFAULT 'PCS',
                rate REAL NOT NULL DEFAULT 0.0,
                discount_amount REAL NOT NULL DEFAULT 0.0,
                taxable_amount REAL NOT NULL DEFAULT 0.0,
                tax_rate REAL NOT NULL DEFAULT 18.0,
                cgst_rate REAL NOT NULL DEFAULT 0.0,
                cgst_amount REAL NOT NULL DEFAULT 0.0,
                sgst_rate REAL NOT NULL DEFAULT 0.0,
                sgst_amount REAL NOT NULL DEFAULT 0.0,
                igst_rate REAL NOT NULL DEFAULT 0.0,
                igst_amount REAL NOT NULL DEFAULT 0.0,
                cess_rate REAL NOT NULL DEFAULT 0.0,
                cess_amount REAL NOT NULL DEFAULT 0.0,
                line_total REAL NOT NULL DEFAULT 0.0,
                FOREIGN KEY(invoice_id) REFERENCES invoices(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS bill_settlements (
                id TEXT PRIMARY KEY,
                payment_id TEXT,
                invoice_id TEXT NOT NULL,
                party_id TEXT NOT NULL,
                settled_amount REAL NOT NULL,
                settlement_date TEXT NOT NULL,
                notes TEXT DEFAULT '',
                FOREIGN KEY(payment_id) REFERENCES payments(id) ON DELETE CASCADE,
                FOREIGN KEY(invoice_id) REFERENCES invoices(id) ON DELETE CASCADE,
                FOREIGN KEY(party_id) REFERENCES parties(id) ON DELETE RESTRICT
            );

            CREATE TABLE IF NOT EXISTS deposits (
                id TEXT PRIMARY KEY,
                deposit_type TEXT NOT NULL,
                account_type TEXT NOT NULL,
                bank_account_id TEXT DEFAULT '',
                cash_amount REAL NOT NULL DEFAULT 0.0,
                bank_amount REAL NOT NULL DEFAULT 0.0,
                notes TEXT NOT NULL DEFAULT '',
                deposit_date TEXT NOT NULL,
                timestamp TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_deposits_date ON deposits(deposit_date);
            CREATE INDEX IF NOT EXISTS idx_deposits_ts ON deposits(timestamp);

            CREATE TABLE IF NOT EXISTS app_license (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                first_run_date TEXT NOT NULL,
                last_run_date TEXT NOT NULL,
                is_licensed INTEGER NOT NULL DEFAULT 0,
                license_key TEXT NOT NULL DEFAULT '',
                license_tier TEXT NOT NULL DEFAULT '',
                customer_email TEXT NOT NULL DEFAULT '',
                activated_at TEXT NOT NULL DEFAULT '',
                trial_days_limit INTEGER NOT NULL DEFAULT 7,
                anti_tamper_hash TEXT NOT NULL DEFAULT ''
            );

            "
        )?;

        // Checked schema column additions for existing installations (fails loudly on real SQLite errors)
        Self::add_column_if_missing(conn, "settings", "tax_mode", "TEXT DEFAULT 'EXCLUSIVE'")?;
        Self::add_column_if_missing(conn, "settings", "tax_preset", "TEXT DEFAULT 'CUSTOM'")?;
        Self::add_column_if_missing(conn, "settings", "preview_after_sale", "INTEGER DEFAULT 0")?;
        Self::add_column_if_missing(conn, "settings", "auto_print", "INTEGER DEFAULT 0")?;
        Self::add_column_if_missing(conn, "settings", "opening_cash", "REAL DEFAULT 0.0")?;
        Self::add_column_if_missing(conn, "settings", "opening_bank", "REAL DEFAULT 0.0")?;
        Self::add_column_if_missing(conn, "settings", "opening_balance_mode", "TEXT DEFAULT 'CASH'")?;
        Self::add_column_if_missing(conn, "settings", "capital_cash", "REAL DEFAULT 0.0")?;
        Self::add_column_if_missing(conn, "settings", "capital_bank", "REAL DEFAULT 0.0")?;
        Self::add_column_if_missing(conn, "settings", "capital_mode", "TEXT DEFAULT 'CASH'")?;
        Self::add_column_if_missing(conn, "settings", "custom_payment_1_name", "TEXT DEFAULT 'UPI'")?;
        Self::add_column_if_missing(conn, "settings", "custom_payment_1_enabled", "INTEGER DEFAULT 0")?;
        Self::add_column_if_missing(conn, "settings", "custom_payment_2_name", "TEXT DEFAULT 'Bank Transfer'")?;
        Self::add_column_if_missing(conn, "settings", "custom_payment_2_enabled", "INTEGER DEFAULT 0")?;
        Self::add_column_if_missing(conn, "settings", "enable_delivery_charge", "INTEGER DEFAULT 1")?;
        Self::add_column_if_missing(conn, "settings", "delivery_charge_label", "TEXT DEFAULT 'Delivery Charge'")?;
        Self::add_column_if_missing(conn, "settings", "delivery_charge_tax_rate", "REAL DEFAULT 18.0")?;
        Self::add_column_if_missing(conn, "settings", "delivery_charge_sac", "TEXT DEFAULT ''")?;
        Self::add_column_if_missing(conn, "settings", "enable_custom_charge", "INTEGER DEFAULT 1")?;
        Self::add_column_if_missing(conn, "settings", "custom_charge_label", "TEXT DEFAULT 'Service Charge'")?;
        Self::add_column_if_missing(conn, "settings", "custom_charge_tax_rate", "REAL DEFAULT 18.0")?;
        Self::add_column_if_missing(conn, "settings", "custom_charge_sac", "TEXT DEFAULT ''")?;
        Self::add_column_if_missing(conn, "invoices", "gross_discount_amount", "REAL NOT NULL DEFAULT 0.0")?;
        Self::add_column_if_missing(conn, "settings", "show_tax_on_invoice", "INTEGER NOT NULL DEFAULT 1")?;
        Self::add_column_if_missing(conn, "invoices", "discount_percent", "REAL NOT NULL DEFAULT 0.0")?;
        Self::add_column_if_missing(conn, "invoices", "tax_mode", "TEXT NOT NULL DEFAULT ''")?;
        Self::add_column_if_missing(conn, "invoices", "tax_preset", "TEXT NOT NULL DEFAULT ''")?;
        Self::add_column_if_missing(conn, "invoice_items", "is_additional_charge", "INTEGER NOT NULL DEFAULT 0")?;
        Self::add_column_if_missing(conn, "invoice_items", "cost_price", "REAL NOT NULL DEFAULT 0.0")?;
        Self::add_column_if_missing(conn, "gst_invoice_items", "cost_price", "REAL NOT NULL DEFAULT 0.0")?;
        Self::add_column_if_missing(conn, "invoice_items", "cost_price_known", "INTEGER NOT NULL DEFAULT 0")?;
        Self::add_column_if_missing(conn, "expenses", "bank_id", "TEXT NOT NULL DEFAULT ''")?;
        Self::add_column_if_missing(conn, "expenses", "party_id", "TEXT")?;
        Self::add_column_if_missing(conn, "expenses", "is_paid", "INTEGER NOT NULL DEFAULT 1")?;
        Self::add_column_if_missing(conn, "expenses", "gst_amount", "REAL NOT NULL DEFAULT 0.0")?;
        Self::add_column_if_missing(conn, "expenses", "supplier_gstin", "TEXT")?;
        Self::add_column_if_missing(conn, "purchase_return_items", "tax_rate", "REAL")?;
        Self::add_column_if_missing(conn, "purchase_return_items", "tax_amount", "REAL")?;
        Self::add_column_if_missing(conn, "purchase_return_items", "discount_percent", "REAL")?;
        Self::add_column_if_missing(conn, "purchase_return_items", "tax_mode", "TEXT")?;
        Self::add_column_if_missing(conn, "purchase_return_items", "cess_amount", "REAL NOT NULL DEFAULT 0.0")?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS document_sequences (
                table_name TEXT NOT NULL, column_name TEXT NOT NULL, prefix TEXT NOT NULL,
                last_number INTEGER NOT NULL,
                PRIMARY KEY (table_name, column_name, prefix)
             );
             CREATE TABLE IF NOT EXISTS operation_idempotency (
                operation_id TEXT PRIMARY KEY,
                operation_type TEXT NOT NULL,
                entity_id TEXT NOT NULL,
                created_at TEXT NOT NULL
             );"
        )?;
        conn.execute(
            "UPDATE invoices
             SET tax_mode = COALESCE(NULLIF(TRIM(tax_mode), ''), (SELECT COALESCE(tax_mode, 'EXCLUSIVE') FROM settings WHERE id = 1)),
                 tax_preset = COALESCE(NULLIF(TRIM(tax_preset), ''), CASE
                    WHEN EXISTS (SELECT 1 FROM gst_invoices g WHERE g.invoice_id = invoices.id) OR ABS(COALESCE(tax_amount, 0.0)) > 0.001
                        THEN (SELECT CASE WHEN UPPER(COALESCE(tax_preset, '')) = 'NO_TAX' THEN 'INDIA_GST' ELSE COALESCE(tax_preset, 'CUSTOM') END FROM settings WHERE id = 1)
                    ELSE (SELECT COALESCE(tax_preset, 'CUSTOM') FROM settings WHERE id = 1)
                 END)
             WHERE TRIM(COALESCE(tax_mode, '')) = '' OR TRIM(COALESCE(tax_preset, '')) = ''",
            [],
        )?;
        if old_user_version < 179 {
            // v1.7.13 stored POS charges as uncatalogued Job lines. Preserve their display type.
            conn.execute(
                "UPDATE invoice_items SET is_additional_charge = 1
                 WHERE item_id IS NULL AND lower(trim(unit)) = 'job' AND quantity = 1
                   AND EXISTS (SELECT 1 FROM invoices i WHERE i.id = invoice_items.invoice_id AND i.invoice_type = 'SALE')",
                [],
            )?;
        }

        // Safe backward-compatible mode backfill for existing databases
        conn.execute(
            "UPDATE settings SET opening_balance_mode = CASE
                WHEN (opening_cash > 0 AND opening_bank > 0) THEN 'SPLIT'
                WHEN (opening_bank > 0 AND (opening_cash IS NULL OR opening_cash = 0)) THEN 'BANK'
                ELSE 'CASH'
             END
             WHERE opening_balance_mode IS NULL OR opening_balance_mode = ''",
            [],
        )?;
        conn.execute(
            "UPDATE settings SET capital_mode = CASE
                WHEN (capital_cash > 0 AND capital_bank > 0) THEN 'SPLIT'
                WHEN (capital_bank > 0 AND (capital_cash IS NULL OR capital_cash = 0)) THEN 'BANK'
                ELSE 'CASH'
             END
             WHERE capital_mode IS NULL OR capital_mode = ''",
            [],
        )?;

        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS cash_bank_transfers (
                id TEXT PRIMARY KEY,
                direction TEXT NOT NULL,
                bank_account_id TEXT NOT NULL,
                amount REAL NOT NULL,
                notes TEXT NOT NULL,
                timestamp TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_transfers_ts ON cash_bank_transfers(timestamp);

            CREATE TABLE IF NOT EXISTS loan_transactions (
                id TEXT PRIMARY KEY,
                loan_id TEXT NOT NULL,
                transaction_type TEXT NOT NULL,
                account_type TEXT NOT NULL,
                bank_account_id TEXT,
                amount REAL NOT NULL,
                notes TEXT NOT NULL,
                timestamp TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_loan_tx_ts ON loan_transactions(timestamp);
            "
        )?;

        Self::add_column_if_missing(conn, "loan_transactions", "principal_amount", "REAL NOT NULL DEFAULT 0")?;
        Self::add_column_if_missing(conn, "loan_transactions", "interest_amount", "REAL NOT NULL DEFAULT 0")?;
        conn.execute("UPDATE loan_transactions SET principal_amount = MAX(0, amount - interest_amount) WHERE principal_amount = 0", [])?;

        Self::add_column_if_missing(conn, "items", "size", "TEXT DEFAULT ''")?;
        Self::add_column_if_missing(conn, "items", "brand", "TEXT DEFAULT ''")?;
        Self::add_column_if_missing(conn, "invoice_items", "brand", "TEXT")?;
        Self::add_column_if_missing(conn, "invoice_items", "size", "TEXT")?;
        if old_user_version < 184 {
            // Older bills only stored an item ID. Capture the best available details once.
            conn.execute(
                "UPDATE invoice_items SET (brand, size) =
                    (SELECT brand, size FROM items WHERE id = invoice_items.item_id)
                 WHERE item_id IS NOT NULL AND brand IS NULL AND size IS NULL",
                [],
            )?;
        }
        Self::add_column_if_missing(conn, "items", "tax_rate", "REAL DEFAULT NULL")?;

        Self::add_column_if_missing(conn, "invoices", "reference", "TEXT DEFAULT ''")?;
        Self::add_column_if_missing(conn, "invoices", "bank_account_id", "TEXT DEFAULT ''")?;
        Self::add_column_if_missing(conn, "invoices", "return_of_invoice_id", "TEXT")?;
        Self::add_column_if_missing(conn, "expenses", "created_at", "TEXT DEFAULT ''")?;
        Self::add_column_if_missing(conn, "payments", "bank_account_id", "TEXT DEFAULT ''")?;
        Self::add_column_if_missing(conn, "bank_accounts", "account_type", "TEXT NOT NULL DEFAULT 'Current Account'")?;
        Self::add_column_if_missing(conn, "app_auth", "failed_attempts", "INTEGER NOT NULL DEFAULT 0")?;
        Self::add_column_if_missing(conn, "app_auth", "lockout_until", "TEXT NOT NULL DEFAULT ''")?;
        Self::add_column_if_missing(conn, "app_auth", "rec_failed_attempts", "INTEGER NOT NULL DEFAULT 0")?;
        Self::add_column_if_missing(conn, "app_auth", "rec_lockout_until", "TEXT NOT NULL DEFAULT ''")?;

        // Hardware / Printer configuration columns on settings
        Self::add_column_if_missing(conn, "settings", "printer_type", "TEXT NOT NULL DEFAULT 'BROWSER_DIALOG'")?;
        Self::add_column_if_missing(conn, "settings", "printer_target", "TEXT NOT NULL DEFAULT ''")?;
        Self::add_column_if_missing(conn, "settings", "paper_width", "TEXT NOT NULL DEFAULT '80mm'")?;
        Self::add_column_if_missing(conn, "settings", "auto_cut", "INTEGER NOT NULL DEFAULT 1")?;
        Self::add_column_if_missing(conn, "settings", "open_cash_drawer", "INTEGER NOT NULL DEFAULT 0")?;
        Self::add_column_if_missing(conn, "app_license", "machine_hash", "TEXT NOT NULL DEFAULT ''")?;
        Self::add_column_if_missing(conn, "app_license", "activation_cert", "TEXT NOT NULL DEFAULT ''")?;
        Self::add_column_if_missing(conn, "purchase_returns", "return_of_invoice_id", "TEXT DEFAULT NULL")?;
        Self::add_column_if_missing(conn, "purchase_returns", "source_gstin", "TEXT DEFAULT ''")?;
        Self::add_column_if_missing(conn, "purchase_returns", "cess_amount", "REAL NOT NULL DEFAULT 0.0")?;
        Self::add_column_if_missing(conn, "purchase_returns", "is_reverse_charge", "INTEGER NOT NULL DEFAULT 0")?;
        Self::add_column_if_missing(conn, "gst_invoices", "vendor_gst_type", "TEXT NOT NULL DEFAULT ''")?;
        Self::add_column_if_missing(conn, "gst_invoices", "rcm_tax_paid", "INTEGER NOT NULL DEFAULT 0")?;
        Self::add_column_if_missing(conn, "gst_invoices", "rcm_paid_date", "TEXT")?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS recurring_bill_payments (
                bill_id TEXT NOT NULL,
                billing_period TEXT NOT NULL,
                expense_id TEXT NOT NULL,
                created_at TEXT NOT NULL,
                PRIMARY KEY (bill_id, billing_period)
            );"
        )?;

        // Idempotent v1.7.0 data & status reconciliation (integer minor-unit / paise precision)
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS schema_migrations (
                name TEXT PRIMARY KEY,
                applied_at TEXT NOT NULL
            );

            UPDATE invoices
            SET status = 'PAID'
            WHERE status NOT IN ('CANCELLED', 'RETURNED', 'PAID')
              AND total_amount > 0
              AND ROUND(paid_amount * 100) >= ROUND(total_amount * 100);

            UPDATE invoices
            SET status = 'PARTIAL'
            WHERE status NOT IN ('CANCELLED', 'RETURNED', 'PARTIAL', 'PAID')
              AND total_amount > 0
              AND ROUND(paid_amount * 100) > 0
              AND ROUND(paid_amount * 100) < ROUND(total_amount * 100);
            "
        )?;

        let vendor_fix_applied: bool = conn.query_row(
            "SELECT COUNT(*) > 0 FROM schema_migrations WHERE name = 'v1_7_0_vendor_open_bal_fix'",
            [],
            |r| r.get(0),
        )?;

        if !vendor_fix_applied {
            let now = chrono::Local::now().to_rfc3339();
            conn.execute_batch("BEGIN IMMEDIATE;")?;
            let vendor_res: Result<()> = (|| {
                conn.execute(
                    "UPDATE parties
                     SET current_balance = current_balance - (2.0 * opening_balance)
                     WHERE party_type = 'VENDOR'
                       AND opening_balance > 0.01
                       AND current_balance > 0.01
                       AND NOT EXISTS (SELECT 1 FROM payments p WHERE p.party_id = parties.id)
                       AND NOT EXISTS (SELECT 1 FROM purchase_returns pr WHERE pr.party_id = parties.id)
                       AND NOT EXISTS (SELECT 1 FROM invoices i WHERE i.party_id = parties.id AND i.status = 'RETURNED')",
                    [],
                )?;
                conn.execute(
                    "INSERT OR IGNORE INTO schema_migrations (name, applied_at) VALUES ('v1_7_0_vendor_open_bal_fix', ?1)",
                    params![now],
                )?;
                conn.execute_batch("COMMIT;")?;
                Ok(())
            })();
            if vendor_res.is_err() {
                let _ = conn.execute_batch("ROLLBACK;");
            }
            vendor_res?;
        }

        let fk_integrity_applied: bool = conn.query_row(
            "SELECT COUNT(*) > 0 FROM schema_migrations WHERE name = 'v1_7_1_nullable_fk_integrity'",
            [],
            |r| r.get(0),
        )?;

        if !fk_integrity_applied {
            let now = chrono::Local::now().to_rfc3339();
            conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
            let rebuild_res: Result<()> = (|| {
                conn.execute_batch("BEGIN IMMEDIATE;")?;
                conn.execute_batch(
                    "
                    CREATE TABLE payments_new (
                        id TEXT PRIMARY KEY,
                        invoice_id TEXT,
                        party_id TEXT,
                        party_name TEXT NOT NULL,
                        amount REAL NOT NULL,
                        payment_type TEXT NOT NULL,
                        payment_method TEXT NOT NULL,
                        payment_date TEXT NOT NULL,
                        reference TEXT NOT NULL,
                        notes TEXT NOT NULL,
                        bank_account_id TEXT DEFAULT '',
                        FOREIGN KEY(invoice_id) REFERENCES invoices(id) ON DELETE SET NULL,
                        FOREIGN KEY(party_id) REFERENCES parties(id) ON DELETE RESTRICT
                    );
                    INSERT INTO payments_new (
                        id, invoice_id, party_id, party_name, amount, payment_type,
                        payment_method, payment_date, reference, notes, bank_account_id
                    )
                    SELECT
                        id, NULLIF(TRIM(invoice_id), ''), NULLIF(TRIM(party_id), ''), party_name, amount, payment_type,
                        payment_method, payment_date, reference, notes, COALESCE(bank_account_id, '')
                    FROM payments;
                    DROP TABLE payments;
                    ALTER TABLE payments_new RENAME TO payments;
                    CREATE INDEX IF NOT EXISTS idx_payments_date ON payments(payment_date);
                    CREATE INDEX IF NOT EXISTS idx_payments_party ON payments(party_id);
                    CREATE INDEX IF NOT EXISTS idx_payments_invoice ON payments(invoice_id);
                    CREATE INDEX IF NOT EXISTS idx_payments_type ON payments(payment_type);
                    CREATE INDEX IF NOT EXISTS idx_payments_party_date ON payments(party_id, payment_date);

                    CREATE TABLE bill_settlements_new (
                        id TEXT PRIMARY KEY,
                        payment_id TEXT,
                        invoice_id TEXT NOT NULL,
                        party_id TEXT NOT NULL,
                        settled_amount REAL NOT NULL,
                        settlement_date TEXT NOT NULL,
                        notes TEXT DEFAULT '',
                        FOREIGN KEY(payment_id) REFERENCES payments(id) ON DELETE CASCADE,
                        FOREIGN KEY(invoice_id) REFERENCES invoices(id) ON DELETE CASCADE,
                        FOREIGN KEY(party_id) REFERENCES parties(id) ON DELETE RESTRICT
                    );
                    INSERT INTO bill_settlements_new (
                        id, payment_id, invoice_id, party_id, settled_amount, settlement_date, notes
                    )
                    SELECT
                        id, NULLIF(TRIM(payment_id), ''), invoice_id, party_id, settled_amount, settlement_date, COALESCE(notes, '')
                    FROM bill_settlements;
                    DROP TABLE bill_settlements;
                    ALTER TABLE bill_settlements_new RENAME TO bill_settlements;

                    CREATE TABLE salary_payments_new (
                        id TEXT PRIMARY KEY,
                        voucher_number TEXT NOT NULL UNIQUE,
                        employee_id TEXT NOT NULL,
                        employee_name TEXT NOT NULL,
                        amount REAL NOT NULL,
                        payment_date TEXT NOT NULL,
                        payment_source TEXT NOT NULL,
                        for_month TEXT NOT NULL,
                        days_present REAL NOT NULL,
                        bonus REAL NOT NULL DEFAULT 0.0,
                        deductions REAL NOT NULL DEFAULT 0.0,
                        reference TEXT NOT NULL DEFAULT '',
                        notes TEXT NOT NULL DEFAULT '',
                        created_at TEXT NOT NULL,
                        FOREIGN KEY(employee_id) REFERENCES employees(id) ON DELETE RESTRICT
                    );
                    INSERT INTO salary_payments_new
                    SELECT
                        id, voucher_number, employee_id, employee_name, amount, payment_date,
                        payment_source, for_month, CAST(days_present AS REAL),
                        COALESCE(bonus, 0.0), COALESCE(deductions, 0.0),
                        COALESCE(reference, ''), COALESCE(notes, ''), created_at
                    FROM salary_payments;
                    DROP TABLE salary_payments;
                    ALTER TABLE salary_payments_new RENAME TO salary_payments;
                    "
                )?;
                conn.execute(
                    "INSERT OR IGNORE INTO schema_migrations (name, applied_at) VALUES ('v1_7_1_nullable_fk_integrity', ?1)",
                    params![now],
                )?;
                conn.execute_batch("COMMIT;")?;
                Ok(())
            })();
            if rebuild_res.is_err() {
                let _ = conn.execute_batch("ROLLBACK;");
            }
            let fk_res = conn.execute_batch("PRAGMA foreign_keys = ON;");
            rebuild_res?;
            fk_res?;
        }

        // Idempotent v1.7.5 migration: ensure salary_payments.days_present uses REAL (supports fractional 0.5 days)
        let days_present_is_int: bool = conn
            .query_row(
                "SELECT COUNT(*) > 0 FROM pragma_table_info('salary_payments')
                 WHERE LOWER(name) = 'days_present' AND UPPER(type) != 'REAL'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(false);
        let salary_real_applied: bool = conn
            .query_row(
                "SELECT COUNT(*) > 0 FROM schema_migrations WHERE name = 'v1_7_5_salary_days_present_real'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if days_present_is_int || !salary_real_applied {
            let now = chrono::Local::now().to_rfc3339();
            if days_present_is_int {
                conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
                let sal_rebuild_res: Result<(), rusqlite::Error> = (|| {
                    conn.execute_batch(
                        "
                        BEGIN IMMEDIATE;
                        DROP TABLE IF EXISTS salary_payments_new;
                        CREATE TABLE salary_payments_new (
                            id TEXT PRIMARY KEY,
                            voucher_number TEXT NOT NULL UNIQUE,
                            employee_id TEXT NOT NULL,
                            employee_name TEXT NOT NULL,
                            amount REAL NOT NULL,
                            payment_date TEXT NOT NULL,
                            payment_source TEXT NOT NULL,
                            for_month TEXT NOT NULL,
                            days_present REAL NOT NULL,
                            bonus REAL NOT NULL DEFAULT 0.0,
                            deductions REAL NOT NULL DEFAULT 0.0,
                            reference TEXT NOT NULL DEFAULT '',
                            notes TEXT NOT NULL DEFAULT '',
                            created_at TEXT NOT NULL,
                            FOREIGN KEY(employee_id) REFERENCES employees(id) ON DELETE RESTRICT
                        );
                        INSERT INTO salary_payments_new
                        SELECT
                            id, voucher_number, employee_id, employee_name, amount, payment_date,
                            payment_source, for_month, CAST(COALESCE(days_present, 0.0) AS REAL),
                            COALESCE(bonus, 0.0), COALESCE(deductions, 0.0),
                            COALESCE(reference, ''), COALESCE(notes, ''), created_at
                        FROM salary_payments;
                        DROP TABLE salary_payments;
                        ALTER TABLE salary_payments_new RENAME TO salary_payments;
                        COMMIT;
                        ",
                    )?;
                    Ok(())
                })();
                if sal_rebuild_res.is_err() {
                    let _ = conn.execute_batch("ROLLBACK;");
                }
                let fk_res = conn.execute_batch("PRAGMA foreign_keys = ON;");
                sal_rebuild_res?;
                fk_res?;
            }
            conn.execute(
                "INSERT OR IGNORE INTO schema_migrations (name, applied_at) VALUES ('v1_7_5_salary_days_present_real', ?1)",
                params![now],
            )?;
        }

        // Normalize blank FK strings and legacy multi-bill parent payments (v1.8.3 upgrades)
        conn.execute(
            "UPDATE payments SET party_id = NULL WHERE TRIM(COALESCE(party_id, '')) = '' AND party_id IS NOT NULL",
            [],
        )?;
        conn.execute(
            "UPDATE payments SET invoice_id = NULL WHERE TRIM(COALESCE(invoice_id, '')) = '' AND invoice_id IS NOT NULL",
            [],
        )?;
        conn.execute(
            "UPDATE payments
             SET invoice_id = NULL
             WHERE invoice_id IS NOT NULL
               AND id IN (
                 SELECT bs.payment_id
                 FROM bill_settlements bs
                 JOIN payments p2 ON p2.id = bs.payment_id
                 WHERE bs.payment_id IS NOT NULL
                 GROUP BY bs.payment_id
                 HAVING COUNT(DISTINCT bs.invoice_id) > 1
                     OR MAX(CASE WHEN bs.invoice_id != p2.invoice_id THEN 1 ELSE 0 END) = 1
               )",
            [],
        )?;

        // Ensure default recurring bills exist
        let bill_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM recurring_bills",
            [],
            |r| r.get(0),
        ).unwrap_or(0);

        if bill_count == 0 {
            let now = chrono::Local::now().to_rfc3339();
            let _ = conn.execute(
                "INSERT INTO recurring_bills (id, title, category, due_day, estimated_amount, status, notes, created_at)
                 VALUES ('REC-01', 'Store / Shop Rent', 'RENT', 1, 1200.00, 'DUE', 'Monthly shop premises lease', ?1)",
                params![now],
            );
            let _ = conn.execute(
                "INSERT INTO recurring_bills (id, title, category, due_day, estimated_amount, status, notes, created_at)
                 VALUES ('REC-02', 'Commercial Electricity & Power', 'ELECTRICITY', 10, NULL, 'DUE', 'Monthly utility variable bill', ?1)",
                params![now],
            );
            let _ = conn.execute(
                "INSERT INTO recurring_bills (id, title, category, due_day, estimated_amount, status, notes, created_at)
                 VALUES ('REC-03', 'Fiber Internet & POS Network', 'INTERNET', 15, 65.00, 'DUE', 'Store Wi-Fi and terminal connection', ?1)",
                params![now],
            );
            let _ = conn.execute(
                "INSERT INTO recurring_bills (id, title, category, due_day, estimated_amount, status, notes, created_at)
                 VALUES ('REC-04', 'Store Sanitation & Maintenance', 'MAINTENANCE', 20, 150.00, 'DUE', 'Monthly deep clean & HVAC service', ?1)",
                params![now],
            );
        }

        // Ensure default primary bank account exists
        let bank_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM bank_accounts",
            [],
            |r| r.get(0),
        )?;

        if bank_count == 0 {
            let now = chrono::Local::now().to_rfc3339();
            conn.execute(
                "INSERT INTO bank_accounts (id, account_name, bank_name, account_number, current_balance, is_primary, created_at)
                 VALUES ('BANK-PRIMARY', 'Primary Operating Account', 'Commercial Bank', '0001', 0.0, 1, ?1)",
                params![now],
            )?;
        }

        // Ensure default settings exist with clean zero opening balances
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM settings WHERE id = 1",
            [],
            |r| r.get(0),
        )?;

        if count == 0 {
            #[cfg(target_os = "windows")]
            let (def_sym, def_code, def_tax, def_rate, def_mode, def_preset) =
                ("₹", "INR", "GST", 18.0_f64, "INCLUSIVE", "INDIA_GST");
            #[cfg(not(target_os = "windows"))]
            let (def_sym, def_code, def_tax, def_rate, def_mode, def_preset) =
                ("$", "USD", "Sales Tax", 5.0_f64, "EXCLUSIVE", "CUSTOM");

            conn.execute(
                "INSERT INTO settings (
                    id, business_name, tagline, address, phone, email, tax_id,
                    currency_symbol, currency_code, tax_name, default_tax_rate,
                    invoice_prefix, enable_godowns, terms_and_conditions,
                    tax_mode, tax_preset, preview_after_sale, auto_print,
                    opening_cash, opening_bank, opening_balance_mode,
                    capital_cash, capital_bank, capital_mode
                ) VALUES (
                    1, 'LynTerminal Store', 'Point of Sale & Business OS',
                    '', '', '', '',
                    ?1, ?2, ?3, ?4, 'INV-', 1,
                    'Thank you for your business!',
                    ?5, ?6, 0, 0,
                    0.0, 0.0, 'CASH',
                    0.0, 0.0, 'CASH'
                )",
                params![def_sym, def_code, def_tax, def_rate, def_mode, def_preset],
            )?;
        }

        // Windows Edition (v1.7.7+): Strictly lock settings to INR (₹) & India GST ledgers
        #[cfg(target_os = "windows")]
        {
            conn.execute(
                "UPDATE settings
                 SET currency_symbol = '₹',
                     currency_code = 'INR',
                     tax_preset = CASE WHEN tax_preset = 'NO_TAX' THEN 'NO_TAX' ELSE 'INDIA_GST' END,
                     tax_name = CASE WHEN UPPER(TRIM(COALESCE(tax_name, ''))) IN ('', 'SALES TAX', 'VAT', 'CONSUMPTION TAX', 'GST / HST') THEN 'GST' ELSE tax_name END
                 WHERE id = 1 AND (
                     UPPER(TRIM(currency_code)) != 'INR'
                     OR TRIM(currency_symbol) != '₹'
                     OR tax_preset NOT IN ('INDIA_GST', 'NO_TAX')
                 )",
                [],
            )?;
        }

        let auth_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM app_auth WHERE id = 1",
            [],
            |r| r.get(0),
        )?;

        if auth_count == 0 {
            conn.execute(
                "INSERT INTO app_auth (id, username, password_hash, password_salt, recovery_code, is_setup_completed, is_locked, created_at, last_login_at)
                 VALUES (1, 'admin', '', '', '', 0, 0, '', '')",
                [],
            )?;
        }

        let gst_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM gst_settings WHERE id = 1",
            [],
            |r| r.get(0),
        )?;

        if gst_count == 0 {
            let now = chrono::Local::now().to_rfc3339();
            conn.execute(
                "INSERT INTO gst_settings (
                    id, is_enabled, gstin, legal_name, trade_name, state_code, state_name,
                    pan, gst_composition, einvoice_enabled, eway_bill_threshold,
                    lut_number, bank_name, bank_account_no, bank_ifsc, bank_branch, upi_id, updated_at
                ) VALUES (
                    1, 0, '', '',
                    '', '', '', '',
                    0, 0, 50000.0, '', '', '', '',
                    '', '', ?1
                )",
                params![now],
            )?;
        }

        let lic_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM app_license WHERE id = 1",
            [],
            |r| r.get(0),
        )?;

        if lic_count == 0 {
            let now = chrono::Utc::now().to_rfc3339();
            #[cfg(target_os = "linux")]
            let (is_lic_init, key_init, tier_init) = (1, "LINUX-FREE", "community");
            #[cfg(not(target_os = "linux"))]
            let (is_lic_init, key_init, tier_init) = (0, "", "");

            conn.execute(
                "INSERT INTO app_license (
                    id, first_run_date, last_run_date, is_licensed,
                    license_key, license_tier, customer_email, activated_at,
                    trial_days_limit, anti_tamper_hash
                ) VALUES (
                    1, ?1, ?1, ?2,
                    ?3, ?4, '', '',
                    7, ''
                )",
                params![now, is_lic_init, key_init, tier_init],
            )?;
        }

        // Migrate unlicensed installations from legacy 14-day limit to 7-day trial
        #[cfg(not(target_os = "linux"))]
        {
            conn.execute(
                "UPDATE app_license SET trial_days_limit = 7 WHERE id = 1 AND is_licensed = 0 AND trial_days_limit = 14",
                [],
            )?;
        }

        // On Linux, ensure existing installations are permanently unlocked community edition
        #[cfg(target_os = "linux")]
        {
            conn.execute(
                "UPDATE app_license SET is_licensed = 1, license_key = 'LINUX-FREE', license_tier = 'community' WHERE id = 1 AND is_licensed = 0",
                [],
            )?;
        }

        // Apply v200 after legacy migrations that rebuild bill_settlements.
        for (column, definition) in [
            ("supplier_bill_no", "TEXT"),
            ("revision", "INTEGER NOT NULL DEFAULT 1"),
            ("updated_at", "TEXT"),
            ("party_snapshot_json", "TEXT"),
            ("previous_due_paise", "INTEGER NOT NULL DEFAULT 0"),
        ] {
            Self::add_column_if_missing(conn, "invoices", column, definition)?;
        }
        Self::add_column_if_missing(conn, "items", "track_stock", "INTEGER NOT NULL DEFAULT 1")?;
        Self::add_column_if_missing(conn, "invoice_items", "source_invoice_item_id", "TEXT")?;
        Self::add_column_if_missing(conn, "bill_settlements", "settlement_kind", "TEXT NOT NULL DEFAULT 'PAYMENT'")?;
        Self::add_column_if_missing(conn, "bill_settlements", "source_credit_note_id", "TEXT")?;
        if conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_index_list('invoices') WHERE name='idx_invoices_return_source' AND [unique]=1)",
            [], |r| r.get::<_, bool>(0),
        )? {
            conn.execute("DROP INDEX IF EXISTS idx_invoices_return_source", [])?;
        }
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_invoices_return_source ON invoices(return_of_invoice_id)
                WHERE return_of_invoice_id IS NOT NULL;
             CREATE INDEX IF NOT EXISTS idx_return_item_source ON invoice_items(source_invoice_item_id);
             CREATE INDEX IF NOT EXISTS idx_bill_settlements_payment ON bill_settlements(payment_id);
             CREATE INDEX IF NOT EXISTS idx_settlement_kind ON bill_settlements(invoice_id, settlement_kind);
             CREATE INDEX IF NOT EXISTS idx_credit_note_source ON bill_settlements(source_credit_note_id);
             CREATE INDEX IF NOT EXISTS idx_items_track_stock ON items(track_stock, stock_quantity);
             CREATE INDEX IF NOT EXISTS idx_invoices_open_sales ON invoices(invoice_type, status, due_date)
                WHERE status NOT IN ('CANCELLED','RETURNED') AND round(total_amount - paid_amount, 2) > 0;

             CREATE TABLE IF NOT EXISTS supplier_credit_schedules (
                id TEXT PRIMARY KEY,
                invoice_id TEXT NOT NULL UNIQUE REFERENCES invoices(id) ON DELETE CASCADE,
                party_id TEXT NOT NULL REFERENCES parties(id),
                frequency TEXT NOT NULL CHECK (frequency IN ('DAILY','EVERY_3_DAYS','WEEKLY','MONTHLY','CUSTOM','ONCE')),
                interval_days INTEGER, anchor_day INTEGER, first_due_date TEXT NOT NULL,
                next_due_date TEXT NOT NULL, installment_paise INTEGER,
                status TEXT NOT NULL DEFAULT 'ACTIVE', created_at TEXT NOT NULL, updated_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_supplier_due ON supplier_credit_schedules(status,next_due_date);
             CREATE INDEX IF NOT EXISTS idx_supplier_schedules_party ON supplier_credit_schedules(party_id,next_due_date);

             -- All payment entry points (direct, FIFO and GST) update paid_amount.
             -- Advance by the exact number of full installments paid in a single update
             -- (or close on full settlement), preserving anchor_day across short months.
             DROP TRIGGER IF EXISTS supplier_payment_schedule;
             CREATE TRIGGER supplier_payment_schedule
             AFTER UPDATE OF paid_amount,status ON invoices WHEN NEW.invoice_type='PURCHASE'
               AND (NEW.paid_amount>OLD.paid_amount OR NEW.status IN ('CANCELLED','RETURNED'))
             BEGIN
               UPDATE supplier_credit_schedules SET
                 status=CASE WHEN NEW.status IN ('CANCELLED','RETURNED') THEN 'CANCELLED'
                    WHEN round(NEW.total_amount-NEW.paid_amount,2)<=0 THEN 'PAID' ELSE 'ACTIVE' END,
                 next_due_date=CASE
                    WHEN NEW.status IN ('CANCELLED','RETURNED') OR round(NEW.total_amount-NEW.paid_amount,2)<=0 THEN next_due_date
                    WHEN installment_paise IS NULL OR installment_paise <= 0 THEN next_due_date
                    WHEN CAST((round((NEW.paid_amount-OLD.paid_amount)*100.0) / installment_paise) AS INTEGER) < 1 THEN next_due_date
                    WHEN frequency='MONTHLY' THEN min(
                        date(next_due_date,'start of month',printf('+%d months',CAST((round((NEW.paid_amount-OLD.paid_amount)*100.0) / installment_paise) AS INTEGER)+1),'-1 day'),
                        date(next_due_date,'start of month',printf('+%d months',CAST((round((NEW.paid_amount-OLD.paid_amount)*100.0) / installment_paise) AS INTEGER)),printf('+%d days',anchor_day-1)))
                    WHEN frequency='ONCE' THEN next_due_date
                    ELSE date(next_due_date,printf('+%d days',interval_days * CAST((round((NEW.paid_amount-OLD.paid_amount)*100.0) / installment_paise) AS INTEGER))) END,
                 updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')
               WHERE invoice_id=NEW.id AND status='ACTIVE';
             END;
             CREATE TRIGGER IF NOT EXISTS supplier_payment_schedule_reopen
             AFTER UPDATE OF paid_amount,status ON invoices WHEN NEW.invoice_type='PURCHASE'
               AND NEW.paid_amount<OLD.paid_amount
               AND NEW.status NOT IN ('CANCELLED','RETURNED')
               AND round(NEW.total_amount-NEW.paid_amount,2)>0
             BEGIN
               UPDATE supplier_credit_schedules SET
                 status='ACTIVE',
                 updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')
               WHERE invoice_id=NEW.id AND status='PAID';
             END;

             CREATE TABLE IF NOT EXISTS inventory_cost_events (
                id TEXT PRIMARY KEY, item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
                invoice_id TEXT NOT NULL REFERENCES invoices(id) ON DELETE CASCADE,
                revision INTEGER NOT NULL, event_type TEXT NOT NULL, quantity_delta REAL NOT NULL,
                stock_before REAL NOT NULL, stock_after REAL NOT NULL,
                cost_before_paise INTEGER NOT NULL, cost_after_paise INTEGER NOT NULL,
                sale_before_paise INTEGER NOT NULL, sale_after_paise INTEGER NOT NULL,
                received_value_paise INTEGER NOT NULL, created_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_inventory_cost_item ON inventory_cost_events(item_id,invoice_id);
             CREATE TABLE IF NOT EXISTS notification_events (
                event_key TEXT PRIMARY KEY, event_type TEXT NOT NULL, entity_id TEXT NOT NULL,
                occurrence_date TEXT NOT NULL, delivery_status TEXT NOT NULL,
                notified_at TEXT, read_at TEXT, resolved_at TEXT, windows_tag TEXT
             );
             CREATE INDEX IF NOT EXISTS idx_notification_unresolved ON notification_events(resolved_at) WHERE resolved_at IS NULL;",
        )?;

        // Stamp schema version and validate database integrity at end of migration
        conn.execute(&format!("PRAGMA user_version = {};", CURRENT_SCHEMA_VERSION), [])?;
        Self::verify_sqlite_quick_check(conn)?;

        Ok(())
    }

    pub fn get_license_status(&self) -> std::result::Result<LicenseStatus, String> {
        let conn = self.lock_conn().map_err(|e| e.to_string())?;
        let row = conn.query_row(
            "SELECT first_run_date, last_run_date, is_licensed, license_key, license_tier, customer_email, activated_at, trial_days_limit, machine_hash, activation_cert, anti_tamper_hash
             FROM app_license WHERE id = 1",
            [],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, String>(8).unwrap_or_default(),
                    r.get::<_, String>(9).unwrap_or_default(),
                    r.get::<_, String>(10).unwrap_or_default(),
                ))
            },
        ).map_err(|e| e.to_string())?;

        #[allow(unused_variables)]
        let (first_run_str, last_run_str, is_lic_num, key_str, tier_str, email_str, act_at_str, trial_limit, stored_machine_hash, cert_str, stored_tamper_hash) = row;
        
        let (current_machine_hash, device_name) = get_machine_fingerprint();
        let now = chrono::Utc::now();
        let parse_dt = |s: &str| -> Option<chrono::DateTime<chrono::Utc>> {
            chrono::DateTime::parse_from_rfc3339(s)
                .map(|dt| dt.with_timezone(&chrono::Utc))
                .ok()
                .or_else(|| {
                    chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
                        .ok()
                        .map(|dt| chrono::DateTime::from_naive_utc_and_offset(dt, chrono::Utc))
                })
        };
        let parsed_first = parse_dt(&first_run_str);
        let parsed_last = parse_dt(&last_run_str);
        let dates_corrupt = cfg!(target_os = "windows") && (parsed_first.is_none() || parsed_last.is_none());
        let first_run = parsed_first.unwrap_or(now);
        let last_run = parsed_last.unwrap_or(first_run);

        // Anti-tamper clock rollback check: if system clock is moved backwards by more than 1 hour
        let is_clock_tampered = dates_corrupt || now < (last_run - chrono::Duration::hours(1));

        // Monotonic forward clock update
        if now > last_run {
            let _ = conn.execute(
                "UPDATE app_license SET last_run_date = ?1 WHERE id = 1",
                params![now.to_rfc3339()],
            );
        }

        let tamper_hash_valid = if stored_tamper_hash.trim().is_empty() {
            // Preserve valid legacy activated licenses that predate anti_tamper_hash.
            true
        } else {
            let mut tamper_hasher = Sha256::new();
            tamper_hasher.update(format!("{}:{}:{}", key_str, current_machine_hash, cert_str).as_bytes());
            let expected_tamper_hash = hex::encode(tamper_hasher.finalize());
            let stored_lower = stored_tamper_hash.trim().to_ascii_lowercase();
            let a = stored_lower.as_bytes();
            let b = expected_tamper_hash.as_bytes();
            let matches = a.len() == b.len() && a.iter().zip(b.iter()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0;
            if !matches {
                eprintln!("[LynTerminal License] Warning: anti_tamper_hash mismatch; downgrading license status.");
            }
            matches
        };

        #[allow(unused_variables)]
        let is_licensed = if is_lic_num == 1 && !key_str.is_empty() && !cert_str.is_empty() {
            // WSACT2 Ed25519 certificate verification is authoritative over the legacy
            // symmetric salt-hashed license key format.
            verify_offline_license_key(&key_str).is_ok()
                && verify_activation_certificate(&cert_str, &key_str, &email_str, &current_machine_hash).is_ok()
                && (stored_machine_hash.is_empty() || stored_machine_hash.eq_ignore_ascii_case(&current_machine_hash))
                && tamper_hash_valid
        } else {
            false
        };

        let trial_deadline = first_run + chrono::Duration::days(trial_limit);
        #[allow(unused_variables)]
        let days_elapsed = if now <= first_run {
            0
        } else {
            let elapsed_diff = now - first_run;
            ((elapsed_diff.num_seconds() + 43200) / 86400).max(0).min(trial_limit + 30)
        };
        #[allow(unused_variables)]
        let days_remaining = if now >= trial_deadline {
            0
        } else {
            let diff = trial_deadline - now;
            let rem = (diff.num_seconds() + 86399) / 86400;
            rem.clamp(0, trial_limit)
        };
        #[allow(unused_variables)]
        let is_expired = !is_licensed && (now >= trial_deadline || is_clock_tampered);

        #[allow(unused_variables)]
        let platform = if cfg!(target_os = "windows") || std::env::consts::OS == "windows" {
            "windows".to_string()
        } else if cfg!(target_os = "macos") || std::env::consts::OS == "macos" {
            "macos".to_string()
        } else {
            "linux".to_string()
        };

        // ── Linux Community Edition ─────────────────────────────────────────
        // Linux is FREE. No trial enforcement, no license UI, no expiry.
        // Windows & macOS keep the full 7-day commercial trial / license flow.
        #[cfg(target_os = "linux")]
        {
            return Ok(LicenseStatus {
                is_licensed: true,
                is_trial: false,
                is_expired: false,
                days_elapsed: 0,
                days_remaining: 9999,
                trial_days_limit: 9999,
                first_run_date: first_run_str,
                license_key: Some("LINUX-FREE".to_string()),
                license_tier: Some("community".to_string()),
                customer_email: None,
                activated_at: None,
                platform: "linux".to_string(),
                machine_hash: current_machine_hash,
                device_name,
                device_bound: false,
            });
        }

        #[allow(unreachable_code)]
        Ok(LicenseStatus {
            is_licensed,
            is_trial: !is_licensed,
            is_expired,
            days_elapsed,
            days_remaining,
            trial_days_limit: trial_limit,
            first_run_date: first_run_str,
            license_key: if is_licensed { Some(key_str) } else { None },
            license_tier: if is_licensed { Some(tier_str) } else { None },
            customer_email: if !email_str.is_empty() { Some(email_str) } else { None },
            activated_at: if !act_at_str.is_empty() { Some(act_at_str) } else { None },
            platform,
            machine_hash: current_machine_hash,
            device_name,
            device_bound: is_licensed,
        })
    }

    pub fn activate_license(
        &self,
        key: &str,
        email: Option<String>,
        activation_cert: Option<String>,
    ) -> std::result::Result<LicenseStatus, String> {
        let (_fallback_tier, valid_key) = verify_offline_license_key(key)?;
        let customer_email = email.unwrap_or_default().trim().to_lowercase();
        if customer_email.is_empty() || !customer_email.contains('@') {
            return Err("Buyer account email is required to bind this license key.".to_string());
        }

        let cert = activation_cert.unwrap_or_default().trim().to_string();
        if cert.is_empty() {
            return Err("Signed workstation certificate is missing. Online account activation is required on first setup.".to_string());
        }

        let (current_machine_hash, _device_name) = get_machine_fingerprint();
        let cert_payload = verify_activation_certificate(&cert, &valid_key, &customer_email, &current_machine_hash)?;
        let now_str = chrono::Utc::now().to_rfc3339();
        let bound_tier = if cert_payload.tier.trim().is_empty() {
            _fallback_tier
        } else {
            cert_payload.tier
        };

        let mut tamper_hasher = Sha256::new();
        tamper_hasher.update(format!("{}:{}:{}", valid_key, current_machine_hash, cert).as_bytes());
        let anti_tamper_hash = hex::encode(tamper_hasher.finalize());

        let conn = self.lock_conn().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE app_license SET is_licensed = 1, license_key = ?1, license_tier = ?2, customer_email = ?3, activated_at = ?4, machine_hash = ?5, activation_cert = ?6, anti_tamper_hash = ?7 WHERE id = 1",
            params![valid_key, bound_tier, customer_email, now_str, current_machine_hash, cert, anti_tamper_hash],
        ).map_err(|e| format!("Failed to record license in local database: {}", e))?;

        let _ = conn.execute(
            "INSERT INTO audit_logs (action, entity, entity_id, details, timestamp) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                "LICENSE_ACTIVATED",
                "LICENSE",
                "1",
                format!("Hardware-bound commercial license activated ({}) for {}", valid_key, customer_email),
                now_str
            ],
        );

        drop(conn);
        self.get_license_status()
    }

    pub fn check_trial_expired(&self) -> std::result::Result<bool, String> {
        self.get_license_status().map(|status| status.is_expired)
    }

    pub fn is_trial_expired(&self) -> bool {
        match self.get_license_status() {
            Ok(status) => status.is_expired,
            Err(_) => cfg!(target_os = "windows"),
        }
    }

    pub fn set_trial_start_days_ago(&self, days_ago: i64) -> std::result::Result<(), String> {
        let target = chrono::Utc::now() - chrono::Duration::days(days_ago) - chrono::Duration::seconds(5);
        let conn = self.lock_conn().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE app_license SET first_run_date = ?1, last_run_date = ?1 WHERE id = 1",
            params![target.to_rfc3339()],
        ).map_err(|e| e.to_string())?;
        Ok(())
    }


    pub fn log_audit(
        conn: &Connection,
        action: &str,
        entity: &str,
        entity_id: &str,
        details: &str,
    ) -> Result<()> {
        let now = chrono::Local::now().to_rfc3339();
        conn.execute(
            "INSERT INTO audit_logs (action, entity, entity_id, details, timestamp)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![action, entity, entity_id, details, now],
        )?;
        Ok(())
    }
}

pub fn handle_fatal_startup_db_error(err: &rusqlite::Error) {
    let db_path = DatabaseManager::canonical_db_path();
    let (backup_dir, vault_dir) = DatabaseManager::backup_dirs_for_path(&db_path);
    let msg = format!(
        "LynTerminal failed to initialize its local database.\n\nError: {}\nDatabase path: {}\nBackups folder: {}\nVault folder: {}\n\nAny damaged files were preserved in a corrupt_quarantine folder if recovery was attempted.",
        err,
        db_path.display(),
        backup_dir.display(),
        vault_dir.display()
    );
    eprintln!("[LynTerminal Fatal Startup Error]\n{}", msg);

    let log_dir = db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let _ = fs::create_dir_all(&log_dir);
    let log_file = log_dir.join("lynterminal_startup_error.log");
    let basename = |p: &Path| -> String {
        p.file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("<unknown>")
            .to_string()
    };
    let sanitized_log_msg = format!(
        "LynTerminal failed to initialize its local database.\n\nError: {}\nDatabase file: {}\nBackups folder: {}\nVault folder: {}\n\nAny damaged files were preserved in a corrupt_quarantine folder if recovery was attempted.",
        err,
        basename(&db_path),
        basename(&backup_dir),
        basename(&vault_dir)
    );
    let _ = fs::write(
        &log_file,
        format!("[{}]\n{}\n", chrono::Local::now().to_rfc3339(), sanitized_log_msg),
    );

    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn MessageBoxW(
                hWnd: *mut core::ffi::c_void,
                lpText: *const u16,
                lpCaption: *const u16,
                uType: u32,
            ) -> i32;
        }
        let text_w: Vec<u16> = OsStr::new(&msg).encode_wide().chain(std::iter::once(0)).collect();
        let title_w: Vec<u16> = OsStr::new("LynTerminal Database Startup Error")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            // MB_OK (0x0) | MB_ICONERROR (0x10) | MB_SETFOREGROUND (0x10000)
            MessageBoxW(
                core::ptr::null_mut(),
                text_w.as_ptr(),
                title_w.as_ptr(),
                0x0001_0010,
            );
        }
    }
}

#[cfg(test)]
mod db_unit_tests {
    use super::*;

    #[test]
    fn recovery_requires_a_sqlite_corruption_code() {
        for code in [rusqlite::ffi::SQLITE_CANTOPEN, rusqlite::ffi::SQLITE_FULL,
                     rusqlite::ffi::SQLITE_IOERR, rusqlite::ffi::SQLITE_BUSY] {
            let error = rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(code), Some("quick_check: malformed or corrupt".into()));
            assert!(!DatabaseManager::is_recoverable_corruption_error(&error));
        }
        for code in [rusqlite::ffi::SQLITE_CORRUPT, rusqlite::ffi::SQLITE_NOTADB] {
            let error = rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(code), None);
            assert!(DatabaseManager::is_recoverable_corruption_error(&error));
        }
    }

    #[test]
    fn quarantine_wal_copy_failure_preserves_all_sources() {
        let base = std::env::temp_dir().join(format!("lyn_quarantine_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&base).unwrap();
        let db = base.join("test.db");
        let wal = base.join("test.db-wal");
        fs::write(&db, b"original database").unwrap();
        fs::write(&wal, b"committed writes").unwrap();
        let result = DatabaseManager::quarantine_database_with(&db, &base.join("quarantine"), |src, dst| {
            if src == wal { return Err(std::io::Error::other("disk full")); }
            fs::copy(src, dst)?;
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&db).unwrap(), b"original database");
        assert_eq!(fs::read(&wal).unwrap(), b"committed writes");
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn windows_data_migration_preserves_database_sidecars_backups_and_vault() {
        let base = std::env::temp_dir().join(format!(
            "lynterminal_data_migration_{}",
            uuid::Uuid::new_v4()
        ));
        let source = base.join("Roaming").join("lynterminal");
        let destination = base.join("Roaming").join("com.lynterminal.app");
        fs::create_dir_all(source.join("backups")).unwrap();
        fs::create_dir_all(source.join("vault")).unwrap();
        fs::create_dir_all(destination.join("backups")).unwrap();
        fs::write(source.join("lynterminal.db"), b"database").unwrap();
        fs::write(source.join("lynterminal.db-wal"), b"wal").unwrap();
        fs::write(source.join("backups").join("snapshot.db"), b"backup").unwrap();
        fs::write(source.join("vault").join("license.dat"), b"vault").unwrap();
        fs::write(destination.join("backups").join("existing.db"), b"keep").unwrap();

        move_missing_data(&source, &destination).unwrap();

        assert!(!source.exists());
        assert_eq!(fs::read(destination.join("lynterminal.db")).unwrap(), b"database");
        assert_eq!(fs::read(destination.join("lynterminal.db-wal")).unwrap(), b"wal");
        assert_eq!(fs::read(destination.join("backups").join("snapshot.db")).unwrap(), b"backup");
        assert_eq!(fs::read(destination.join("backups").join("existing.db")).unwrap(), b"keep");
        assert_eq!(fs::read(destination.join("vault").join("license.dat")).unwrap(), b"vault");

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn test_release_test_keygen_roundtrip_and_verification() {
        let key = generate_offline_license_key("UNIT", "2026");
        assert!(key.starts_with("LYN-COMM-UNIT-2026-"));
        assert!(verify_offline_license_key(&key).is_ok());

        let mut tampered = key.clone();
        tampered.pop();
        tampered.push(if key.ends_with('Z') { 'Y' } else { 'Z' });
        assert!(verify_offline_license_key(&tampered).is_err());
    }

    #[test]
    fn test_schema_sets_user_version_to_current() {
        let db = DatabaseManager::in_memory().expect("in-memory init");
        let conn = db.lock_conn().expect("lock_conn");
        let uv: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("read user_version");
        assert_eq!(uv, CURRENT_SCHEMA_VERSION);
        DatabaseManager::verify_sqlite_quick_check(&conn).expect("quick_check ok");
    }

    #[test]
    fn test_phase2_machine_fingerprint_and_db_swap_protection() {
        let (h1, dev1) = get_machine_fingerprint();
        let (h2, _) = get_machine_fingerprint();
        assert_eq!(h1.len(), 64);
        assert!(h1.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));
        assert_eq!(h1, h2);
        assert!(!dev1.is_empty());

        // Malformed / uncertified certificates rejected cleanly
        assert!(verify_activation_certificate("INVALID", "LYN-COMM-1111-2222-3333-4444", "a@b.c", &h1).is_err());
        assert!(verify_activation_certificate("WSACT2.e30.AAAA", "LYN-COMM-1111-2222-3333-4444", "a@b.c", &h1).is_err());

        // Simulate DB copied from another PC (is_licensed=1 in SQLite but missing/foreign cert)
        #[cfg(not(target_os = "linux"))]
        {
            let db = DatabaseManager::in_memory().expect("in-memory init");
            let key = generate_offline_license_key("SWAP", "TEST");
            let conn = db.lock_conn().expect("lock_conn");
            conn.execute(
                "UPDATE app_license SET is_licensed = 1, license_key = ?1, customer_email = 'a@b.com', machine_hash = ?2, activation_cert = 'WSACT2.e30.bad' WHERE id = 1",
                params![key, "f".repeat(64)],
            ).expect("inject copied db row");
            drop(conn);
            let status = db.get_license_status().expect("status");
            assert!(!status.is_licensed, "Copied/forged SQLite license row must not unlock workstation");
        }
    }
}
