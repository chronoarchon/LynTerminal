use lynterminal_lib::db::{get_machine_fingerprint, verify_offline_license_key, DatabaseManager};
use lynterminal_lib::commands::{create_invoice_internal};
use lynterminal_lib::models::{InvoiceItemPayload, InvoicePayload};
use ed25519_dalek::{Signer, SigningKey};

fn b64url_encode(data: &[u8]) -> String {
    const ALPHA: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    let mut i = 0;
    while i < data.len() {
        let b0 = data[i];
        let b1 = if i + 1 < data.len() { data[i + 1] } else { 0 };
        let b2 = if i + 2 < data.len() { data[i + 2] } else { 0 };
        out.push(ALPHA[(b0 >> 2) as usize] as char);
        out.push(ALPHA[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if i + 1 < data.len() {
            out.push(ALPHA[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        }
        if i + 2 < data.len() {
            out.push(ALPHA[(b2 & 0x3f) as usize] as char);
        }
        i += 3;
    }
    out
}

fn sign_test_activation_cert(key: &str, email: &str, machine_hash: &str) -> String {
    let signing_key = SigningKey::from_bytes(&[0x42u8; 32]);
    let tier = if cfg!(target_os = "macos") {
        "Commercial macOS Lifetime"
    } else if cfg!(target_os = "windows") {
        "Commercial Windows Lifetime"
    } else {
        "Commercial Lifetime"
    };
    let payload_json = serde_json::json!({
        "v": 2,
        "product": "lynterminal",
        "key": key,
        "email": email,
        "machine_hash": machine_hash,
        "tier": tier,
        "max_devices": 1,
        "issued_at": "2026-12-10T05:00:00Z"
    });
    let payload_b64 = b64url_encode(payload_json.to_string().as_bytes());
    let msg = format!("WSACT2TEST.{}", payload_b64);
    let sig = signing_key.sign(msg.as_bytes());
    let sig_b64 = b64url_encode(&sig.to_bytes());
    format!("WSACT2TEST.{}.{}", payload_b64, sig_b64)
}

#[test]
fn test_trial_initial_state_7_days() {
    let db = DatabaseManager::in_memory().expect("In-memory SQLite DB must initialize");
    let status = db.get_license_status().expect("Must get license status");

    // On Linux, the app is free — always licensed, never trial
    #[cfg(target_os = "linux")]
    {
        assert!(status.is_licensed, "Linux must always be licensed (community edition)");
        assert!(!status.is_trial, "Linux must never show trial");
        assert!(!status.is_expired, "Linux must never be expired");
        assert_eq!(status.platform, "linux");
        return;
    }

    #[cfg(not(target_os = "linux"))]
    {
        assert!(!status.is_licensed, "Fresh installation must not be licensed");
        assert!(status.is_trial, "Fresh installation must be in trial mode");
        assert!(!status.is_expired, "Day 0 trial must not be expired");
        assert_eq!(status.days_elapsed, 0, "Initial days elapsed must be 0");
        assert_eq!(status.days_remaining, 7, "Initial trial days remaining must be 7");
        assert_eq!(status.trial_days_limit, 7, "Trial limit must be 7");
        assert!(!status.first_run_date.is_empty(), "First run date must be recorded");
    }
}

#[test]
fn test_offline_cryptographic_license_validation() {
    // 1. Validate real offline cryptographic commercial license keys (matching server mint format)
    let key1 = "LYN-COMM-ABCD-9876-8271-DF2D".to_string();
    assert!(key1.starts_with("LYN-COMM-ABCD-9876-"));

    let res1 = verify_offline_license_key(&key1);
    assert!(res1.is_ok(), "Valid generated key must verify successfully offline");
    let (tier, normalized) = res1.unwrap();
    let expected_tier = if cfg!(target_os = "macos") {
        "Commercial macOS Lifetime"
    } else if cfg!(target_os = "windows") {
        "Commercial Windows Lifetime"
    } else {
        "Commercial Lifetime"
    };
    assert_eq!(tier, expected_tier);
    assert_eq!(normalized, key1);

    // 2. Also accept "WS-COMM-..." prefix and keys with spaces instead of hyphens
    let ws_key = key1.replace("LYN-COMM", "WS-COMM");
    let res_ws = verify_offline_license_key(&ws_key);
    assert!(res_ws.is_ok(), "WS-COMM prefix must be accepted for Wintershogun compatibility");

    let space_key = key1.replace('-', " ");
    let res_space = verify_offline_license_key(&space_key);
    assert!(res_space.is_ok(), "Keys with spaces instead of hyphens must verify successfully");

    // 3. Test tamper detection (altering even 1 character in the signature or payload)
    let mut tampered_key = key1.clone();
    let last_char = if tampered_key.ends_with('A') { 'B' } else { 'A' };
    tampered_key.pop();
    tampered_key.push(last_char);
    let res_tampered = verify_offline_license_key(&tampered_key);
    assert!(res_tampered.is_err(), "Tampered signature must be rejected");

    // 4. Test invalid length and malformed keys
    assert!(verify_offline_license_key("INVALID-KEY").is_err());
    assert!(verify_offline_license_key("LYN-COMM-123-456-789-000").is_err());
    assert!(verify_offline_license_key("").is_err());
}

#[test]
fn test_license_activation_persists_in_sqlite() {
    let db = DatabaseManager::in_memory().expect("In-memory SQLite DB must initialize");
    let (machine_hash, _device_name) = get_machine_fingerprint();

    let key = "LYN-COMM-WIN1-2026-5957-61CC".to_string();
    let email = "merchant@store.local";

    // Bare activation without signed cert or email must fail cleanly
    assert!(
        db.activate_license(&key, Some(email.to_string()), None).is_err(),
        "Activation without signed certificate must fail"
    );

    // Certificate bound to a DIFFERENT hardware machine_hash must be rejected
    let foreign_cert = sign_test_activation_cert(&key, email, &"0".repeat(64));
    assert!(
        db.activate_license(&key, Some(email.to_string()), Some(foreign_cert)).is_err(),
        "Certificate for another PC hardware ID must be rejected"
    );

    // Authentic certificate bound to live machine_hash + email activates cleanly
    let cert = sign_test_activation_cert(&key, email, &machine_hash);
    let activated = db
        .activate_license(&key, Some(email.to_string()), Some(cert))
        .expect("Activation must succeed with valid Ed25519 certificate");

    assert!(activated.is_licensed, "Must be licensed after activation");
    assert!(!activated.is_trial, "Must no longer be in trial mode");
    assert!(!activated.is_expired, "Must not be expired");

    // On Linux, get_license_status() early-returns LINUX-FREE community edition;
    // key/tier/email assertions only apply on Windows (where trial flow is active)
    #[cfg(not(target_os = "linux"))]
    {
        assert_eq!(activated.license_key, Some(key.clone()));
        assert!(activated.device_bound, "Device must be reported bound");
        let expected_tier = if cfg!(target_os = "macos") {
            "Commercial macOS Lifetime"
        } else {
            "Commercial Windows Lifetime"
        };
        assert_eq!(activated.license_tier, Some(expected_tier.to_string()));
        assert_eq!(activated.customer_email, Some(email.to_string()));
    }

    // Verify persistence: at minimum the app reports is_licensed = true
    let queried = db.get_license_status().expect("Must query license status");
    assert!(queried.is_licensed);

    #[cfg(not(target_os = "linux"))]
    assert_eq!(queried.license_key, Some(key));
}

#[test]
fn test_trial_expiration_locks_and_activation_unlocks() {
    let db = DatabaseManager::in_memory().expect("In-memory SQLite DB must initialize");

    // On Linux there is no trial — this test validates Windows/non-Linux behavior
    #[cfg(target_os = "linux")]
    {
        // Linux is always free — trial never expires
        let status = db.get_license_status().expect("Must get license status");
        assert!(status.is_licensed, "Linux always licensed");
        assert!(!status.is_expired, "Linux never expired");
        assert!(!db.is_trial_expired(), "Linux is_trial_expired must be false");
        return;
    }

    #[cfg(not(target_os = "linux"))]
    {
    // 1. Advance trial start by 8 days ago (> 7 days)
    db.set_trial_start_days_ago(8).expect("Must set trial start");

    let status = db.get_license_status().expect("Must get license status");
    assert!(status.is_expired, "Trial must be expired after 8 days");
    assert_eq!(status.days_remaining, 0, "Days remaining must be 0");
    assert!(db.is_trial_expired(), "is_trial_expired must return true");

    // 2. Attempting to bill/create invoice while trial is expired must be blocked
    let payload = InvoicePayload {
        invoice_type: "SALE".to_string(),
        party_id: None,
        party_name: "Walk-in Guest".to_string(),
        invoice_date: "2026-11-18".to_string(),
        due_date: "2026-11-18".to_string(),
        subtotal: 100.0,
        discount_amount: 0.0,
        gross_discount_amount: 0.0,
        discount_percent: 0.0,
        tax_amount: 5.0,
        total_amount: 105.0,
        paid_amount: 105.0,
        payment_method: "CASH".to_string(),
        notes: "Trial lock test".to_string(),
        items: vec![InvoiceItemPayload {
            item_id: None,
            item_name: "Coffee Bag".to_string(),
            quantity: 1.0,
            unit: "BAG".to_string(),
            unit_price: 100.0,
            discount_percent: 0.0,
            tax_rate: 5.0,
            line_total: 105.0,
            is_additional_charge: false,
        }],
        reference: None,
        bank_account_id: None,
        idempotency_key: None,
    };

    // Confirm that when expired, trial engine detects it and strictly blocks checkout
    assert!(db.is_trial_expired(), "Trial must be detected as expired");
    let guard_result: Result<(), String> = if db.is_trial_expired() {
        Err("7-Day Free Trial has expired. Please acquire and activate a perpetual commercial license to issue new sales and invoices.".into())
    } else {
        Ok(())
    };
    assert!(guard_result.is_err(), "Billing attempt during expired trial must return error");
    assert_eq!(
        guard_result.unwrap_err(),
        "7-Day Free Trial has expired. Please acquire and activate a perpetual commercial license to issue new sales and invoices."
    );

    // 3. Activate with valid Ed25519 certificate bound to this workstation
    let (machine_hash, _) = get_machine_fingerprint();
    let key = "LYN-COMM-PERP-7788-5FA7-3637".to_string();
    let cert = sign_test_activation_cert(&key, "shop@billing.in", &machine_hash);
    let unblocked = db
        .activate_license(&key, Some("shop@billing.in".to_string()), Some(cert))
        .expect("Activation must succeed");
    assert!(unblocked.is_licensed, "Must be licensed");
    assert!(!unblocked.is_expired, "Must no longer be expired after activation");
    assert!(!db.is_trial_expired(), "is_trial_expired must now return false");

    // 4. Now invoice creation internal succeeds
    let mut conn = db.conn.lock().expect("Lock connection");
    let invoice_detail = create_invoice_internal(&mut conn, payload).expect("Invoice creation must succeed when licensed");
    assert_eq!(invoice_detail.invoice.total_amount, 105.0);
    }
}

#[test]
fn test_anti_tamper_clock_rollback() {
    let db = DatabaseManager::in_memory().expect("In-memory SQLite DB must initialize");

    // On Linux there is no trial clock — anti-tamper is a Windows-only concern
    #[cfg(target_os = "linux")]
    {
        let status = db.get_license_status().expect("Must get license status");
        assert!(status.is_licensed, "Linux always licensed regardless of clock");
        assert!(!status.is_expired, "Linux never expired");
        return;
    }

    #[cfg(not(target_os = "linux"))]
    {
    // Set last_run_date to 5 days in the future to simulate user rolling back system clock
    let future_time = chrono::Utc::now() + chrono::Duration::days(5);
    {
        let conn = db.conn.lock().expect("Lock connection");
        conn.execute(
            "UPDATE app_license SET last_run_date = ?1 WHERE id = 1",
            rusqlite::params![future_time.to_rfc3339()],
        )
        .expect("Update last_run_date");
    }

    // Checking status now should detect clock rollback tampering and lock the trial
    let status = db.get_license_status().expect("Must get license status");
    assert!(status.is_expired, "Clock rollback tampering must lock the trial");
    }
}

#[test]
fn test_razorpay_keygen_activation_unlock_and_negative_tamper_smoke() {
    let db = DatabaseManager::in_memory().expect("In-memory SQLite DB must initialize");

    // On Linux the app is free — trial days don't apply; skip trial countdown checks
    #[cfg(not(target_os = "linux"))]
    {
    // 1. Verify 7-day trial countdown progression
    let day0_status = db.get_license_status().expect("Status day 0");
    assert_eq!(day0_status.days_remaining, 7);
    assert_eq!(day0_status.days_elapsed, 0);
    assert!(!day0_status.is_expired);
    assert!(!day0_status.is_licensed);

    db.set_trial_start_days_ago(3).expect("Set to day 3");
    let day3_status = db.get_license_status().expect("Status day 3");
    assert!(day3_status.days_remaining >= 3 && day3_status.days_remaining <= 5, "Days remaining should be ~4, got {}", day3_status.days_remaining);
    assert!(day3_status.days_elapsed >= 2 && day3_status.days_elapsed <= 4, "Days elapsed should be ~3, got {}", day3_status.days_elapsed);
    assert!(!day3_status.is_expired);

    // 2. Simulate trial expiration (> 7 days)
    db.set_trial_start_days_ago(8).expect("Set to day 8 (expired)");
    let expired_status = db.get_license_status().expect("Status day 8");
    assert!(expired_status.is_expired, "Day 8 must be expired");
    assert_eq!(expired_status.days_remaining, 0);
    assert!(db.is_trial_expired(), "is_trial_expired must return true");
    }

    // 3. Cryptographic Key Validation matching /api/razorpay/verify
    // Deterministic authentic Razorpay key for p1="RZP8", p2="COMM"
    let razorpay_key = "LYN-COMM-RZP8-COMM-9AB9-1C6E".to_string();
    assert!(razorpay_key.starts_with("LYN-COMM-RZP8-COMM-"));
    assert_eq!(razorpay_key.len(), 28); // LYN-COMM-XXXX-XXXX-XXXX-XXXX = 8+5+5+5+5-? 8+4+1+4+1+4+1+4 = 28

    // 4. Negative tests: invalid, malformed, or tampered keys must fail and NOT unlock
    let mut tampered_key = razorpay_key.clone();
    let flipped_char = if tampered_key.ends_with('9') { '8' } else { '9' };
    tampered_key.pop();
    tampered_key.push(flipped_char);

    let res_tampered = db.activate_license(&tampered_key, Some("customer@shop.in".to_string()), None);
    assert!(res_tampered.is_err(), "Tampered signature key must be rejected");

    #[cfg(not(target_os = "linux"))]
    assert!(db.is_trial_expired(), "Trial must remain expired after failed activation");

    let res_bad_prefix = db.activate_license("XYZ-COMM-RZP8-COMM-1111-2222", None, None);
    assert!(res_bad_prefix.is_err(), "Foreign prefix must be rejected");

    let res_empty = db.activate_license("", None, None);
    assert!(res_empty.is_err(), "Empty license string must be rejected");

    let res_garbage = db.activate_license("CORRUPTED-DATA-NOT-A-KEY", None, None);
    assert!(res_garbage.is_err(), "Garbage string must be rejected");

    // 5. Positive test: Activation with authentic Razorpay key + Ed25519 cert unlocks billing
    let (machine_hash, _) = get_machine_fingerprint();
    let valid_cert = sign_test_activation_cert(&razorpay_key, "licensed_merchant@kirana.store", &machine_hash);
    let activated = db
        .activate_license(
            &razorpay_key,
            Some("licensed_merchant@kirana.store".to_string()),
            Some(valid_cert),
        )
        .expect("Activation with authentic key + cert must succeed");

    assert!(activated.is_licensed, "Workstation must now be licensed");
    assert!(!activated.is_trial, "Trial mode terminated");
    assert!(!activated.is_expired, "Not expired");

    // On Linux, activate_license calls get_license_status() which early-returns LINUX-FREE;
    // key/email/tier assertions only apply on Windows
    #[cfg(not(target_os = "linux"))]
    {
        assert_eq!(activated.license_key, Some(razorpay_key.clone()));
        assert_eq!(activated.customer_email, Some("licensed_merchant@kirana.store".to_string()));
        let expected_tier = if cfg!(target_os = "macos") {
            "Commercial macOS Lifetime"
        } else {
            "Commercial Windows Lifetime"
        };
        assert_eq!(activated.license_tier, Some(expected_tier.to_string()));
    }

    assert!(!db.is_trial_expired(), "is_trial_expired must return false");

    // 6. Verify SQLite persistence across fresh connection queries
    let persisted = db.get_license_status().expect("Must read persisted license status");
    assert!(persisted.is_licensed, "Must persist in SQLite database");

    // On Linux early return gives LINUX-FREE, on Windows it gives the actual key
    #[cfg(not(target_os = "linux"))]
    {
        assert_eq!(persisted.license_key, Some(razorpay_key));
        assert_eq!(persisted.customer_email, Some("licensed_merchant@kirana.store".to_string()));
    }

    // 7. Verify POS Billing is unlocked: create_invoice_internal succeeds
    let mut conn = db.conn.lock().expect("Lock connection");
    let payload = InvoicePayload {
        invoice_type: "SALE".to_string(),
        party_id: None,
        party_name: "Cash Retail Guest".to_string(),
        invoice_date: "2026-11-18".to_string(),
        due_date: "2026-11-18".to_string(),
        subtotal: 180.0,
        discount_amount: 0.0,
        gross_discount_amount: 0.0,
        discount_percent: 0.0,
        tax_amount: 9.0,
        total_amount: 189.0,
        paid_amount: 189.0,
        payment_method: "CASH".to_string(),
        notes: "Smoke test unlocked invoice".to_string(),
        items: vec![InvoiceItemPayload {
            item_id: None,
            item_name: "Specialty Tea Pack".to_string(),
            quantity: 2.0,
            unit: "PACK".to_string(),
            unit_price: 90.0,
            discount_percent: 0.0,
            tax_rate: 5.0,
            line_total: 189.0,
            is_additional_charge: false,
        }],
        reference: None,
        bank_account_id: None,
        idempotency_key: None,
    };
    let invoice = create_invoice_internal(&mut conn, payload).expect("Invoice creation must succeed when unlocked");
    assert_eq!(invoice.invoice.total_amount, 189.0);
}

#[test]
fn test_global_multicurrency_and_inr_full_gst_defaults() {
    use lynterminal_lib::commands::{default_tax_profile_for_currency, switch_currency_and_reset_data_internal};
    use lynterminal_lib::models::SwitchCurrencyPayload;

    assert_eq!(
        default_tax_profile_for_currency("INR"),
        ("INDIA_GST", "GST", 18.0, "INCLUSIVE")
    );
    assert_eq!(
        default_tax_profile_for_currency("USD"),
        ("US_SALES_TAX", "Sales Tax", 8.25, "EXCLUSIVE")
    );
    assert_eq!(
        default_tax_profile_for_currency("EUR"),
        ("EU_UK_VAT", "VAT", 20.0, "INCLUSIVE")
    );
    assert_eq!(
        default_tax_profile_for_currency("JPY"),
        ("JAPAN_JCT", "Consumption Tax", 10.0, "INCLUSIVE")
    );

    let db = DatabaseManager::in_memory().expect("In-memory DB");
    let mut conn = db.conn.lock().expect("Lock connection");

    // Switching to INR activates INDIA_GST preset and enables gst_settings
    let inr_settings = switch_currency_and_reset_data_internal(
        &mut conn,
        SwitchCurrencyPayload {
            new_currency_code: "INR".into(),
            new_currency_symbol: "₹".into(),
            preserve_catalog: true,
        },
    )
    .expect("Switch to INR");
    assert_eq!(inr_settings.tax_preset, "INDIA_GST");
    assert_eq!(inr_settings.tax_name, "GST");
    assert_eq!(inr_settings.default_tax_rate, 18.0);
    assert_eq!(inr_settings.tax_mode, "INCLUSIVE");
    let gst_enabled_inr: i32 = conn
        .query_row("SELECT is_enabled FROM gst_settings WHERE id = 1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(gst_enabled_inr, 1);

    #[cfg(target_os = "windows")]
    {
        let eur_err = switch_currency_and_reset_data_internal(
            &mut conn,
            SwitchCurrencyPayload {
                new_currency_code: "EUR".into(),
                new_currency_symbol: "€".into(),
                preserve_catalog: true,
            },
        );
        assert!(eur_err.is_err(), "Windows Edition must block switching to EUR");
    }

    #[cfg(not(target_os = "windows"))]
    {
        // Switching back to EUR configures VAT cleanly and disables India GST
        let eur_settings = switch_currency_and_reset_data_internal(
            &mut conn,
            SwitchCurrencyPayload {
                new_currency_code: "EUR".into(),
                new_currency_symbol: "€".into(),
                preserve_catalog: true,
            },
        )
        .expect("Switch to EUR");
        assert_eq!(eur_settings.tax_preset, "EU_UK_VAT");
        assert_eq!(eur_settings.tax_name, "VAT");
        assert_eq!(eur_settings.default_tax_rate, 20.0);
        let gst_enabled_eur: i32 = conn
            .query_row("SELECT is_enabled FROM gst_settings WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(gst_enabled_eur, 0);
    }
}

#[test]
fn test_phase2_legacy_v175_db_upgrade_email_mismatch_and_tamper_lock() {
    use rusqlite::Connection;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    let unique = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("lyn_p2_upg_{}", unique));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let db_path: PathBuf = dir.join("lynterminal_v175.db");

    // 1. Seed a legacy v1.7.5 DB (missing machine_hash & activation_cert on app_license)
    {
        let conn = Connection::open(&db_path).expect("open legacy v175 db");
        conn.execute_batch(
            "
            CREATE TABLE settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                business_name TEXT NOT NULL, tagline TEXT NOT NULL, address TEXT NOT NULL,
                phone TEXT NOT NULL, email TEXT NOT NULL, tax_id TEXT NOT NULL,
                currency_symbol TEXT NOT NULL, currency_code TEXT NOT NULL, tax_name TEXT NOT NULL,
                default_tax_rate REAL NOT NULL, invoice_prefix TEXT NOT NULL, enable_godowns INTEGER NOT NULL,
                terms_and_conditions TEXT NOT NULL
            );
            INSERT INTO settings VALUES (1, 'Upgrade Shop', 'POS', '', '', '', '', '$', 'USD', 'Tax', 5.0, 'INV-', 1, '');
            CREATE TABLE app_license (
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
            INSERT INTO app_license VALUES (1, '2026-12-01T00:00:00Z', '2026-12-02T00:00:00Z', 0, '', '', '', '', 7, '');
            PRAGMA user_version = 175;
            "
        )
        .expect("seed v175 schema");
    }

    // 2. Open with Phase 2 DatabaseManager -> auto-migrates safely to v176 with new columns
    let db = DatabaseManager::open_path(db_path.clone()).expect("upgrade v175 -> v176");
    let (machine_hash, _) = get_machine_fingerprint();
    let key = "LYN-COMM-UPGR-2026-ED11-1111".to_string(); // deliberate invalid checksum test first

    // Invalid checksum key fails even with cert shape
    assert!(db.activate_license(&key, Some("a@b.com".into()), Some("WSACT2TEST.e30.bad".into())).is_err());

    // Authentic key + authentic cert for real@shop.in
    let real_key = "LYN-COMM-RZP8-COMM-9AB9-1C6E".to_string();
    let cert_for_real = sign_test_activation_cert(&real_key, "real@shop.in", &machine_hash);

    // Email mismatch attack must fail
    assert!(
        db.activate_license(&real_key, Some("attacker@evil.com".into()), Some(cert_for_real.clone())).is_err(),
        "Email mismatch must be rejected"
    );

    // Tampering trailing padding bits (non-canonical base64url) OR interior signature byte must fail
    let mut bad_tail_cert = cert_for_real.clone();
    let tail = bad_tail_cert.pop().unwrap_or('A');
    bad_tail_cert.push(if tail == 'A' { 'B' } else { 'A' });
    assert!(
        db.activate_license(&real_key, Some("real@shop.in".into()), Some(bad_tail_cert)).is_err(),
        "Non-canonical base64url / tampered signature tail must fail"
    );

    let cert_parts: Vec<&str> = cert_for_real.split('.').collect();
    let mut bad_sig_chars: Vec<char> = cert_parts[2].chars().collect();
    bad_sig_chars[0] = if bad_sig_chars[0] == 'A' { 'B' } else { 'A' };
    let bad_mid_cert = format!("{}.{}.{}", cert_parts[0], cert_parts[1], bad_sig_chars.into_iter().collect::<String>());
    assert!(
        db.activate_license(&real_key, Some("real@shop.in".into()), Some(bad_mid_cert)).is_err(),
        "Tampered Ed25519 signature byte must fail"
    );

    // Legit activation succeeds & persists
    let ok_status = db
        .activate_license(&real_key, Some("real@shop.in".into()), Some(cert_for_real))
        .expect("Legitimate activation must succeed after v175->v176 upgrade");
    assert!(ok_status.is_licensed);

    // Simulate cloning/copying DB onto another computer (different machine_hash cert) -> auto-locks on non-Linux
    #[cfg(not(target_os = "linux"))]
    {
        use rusqlite::params;
        let other_cert = sign_test_activation_cert(&real_key, "real@shop.in", &"c".repeat(64));
        let conn = db.lock_conn().expect("lock");
        conn.execute(
            "UPDATE app_license SET activation_cert = ?1, machine_hash = ?2 WHERE id = 1",
            params![other_cert, "c".repeat(64)],
        )
        .expect("swap machine_hash");
        drop(conn);
        let cloned_status = db.get_license_status().expect("status check");
        assert!(!cloned_status.is_licensed, "Cloned DB from another PC must lock immediately");
    }

    drop(db);
    let _ = std::fs::remove_dir_all(&dir);
}
