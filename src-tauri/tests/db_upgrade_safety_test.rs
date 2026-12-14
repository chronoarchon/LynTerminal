use lynterminal_lib::commands::{
    check_app_update, create_database_backup_internal, download_update_binary,
    generate_and_save_invoice_pdf, restore_database_backup_conn, sanitize_invoice_filename,
};
use lynterminal_lib::db::{
    verify_offline_license_key, DatabaseManager, CURRENT_SCHEMA_VERSION,
};
use lynterminal_lib::models::{Invoice, InvoiceDetail, Settings};
use lynterminal_lib::printer::validate_serial_or_usb_target;
use rusqlite::Connection;
use std::fs;
use std::path::PathBuf;

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("{}_{}", prefix, uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("create temp test dir");
        Self(dir)
    }

    fn path(&self) -> &PathBuf {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn create_legacy_v15_database(db_path: &PathBuf) {
    let conn = Connection::open(db_path).expect("open legacy db");
    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA user_version = 0;

        CREATE TABLE settings (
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

        INSERT INTO settings (
            id, business_name, tagline, address, phone, email, tax_id,
            currency_symbol, currency_code, tax_name, default_tax_rate,
            invoice_prefix, enable_godowns, terms_and_conditions
        ) VALUES (
            1, 'Legacy Retail Store', 'Old Store', 'Main Rd', '9999999999', 'old@store.local',
            '', '₹', 'INR', 'GST', 18.0, 'INV-', 1, 'Thanks'
        );

        CREATE TABLE parties (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            party_type TEXT NOT NULL,
            phone TEXT NOT NULL,
            email TEXT NOT NULL,
            address TEXT NOT NULL,
            tax_number TEXT NOT NULL DEFAULT '',
            opening_balance REAL NOT NULL DEFAULT 0.0,
            current_balance REAL NOT NULL DEFAULT 0.0,
            created_at TEXT NOT NULL
        );

        INSERT INTO parties (
            id, name, party_type, phone, email, address, tax_number, opening_balance, current_balance, created_at
        ) VALUES (
            'VENDOR-LEGACY-1', 'Legacy Supplier', 'VENDOR', '8888888888', '', '', '', 1000.0, 2000.0, '2025-01-01T00:00:00Z'
        );

        CREATE TABLE items (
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
            godown TEXT NOT NULL DEFAULT 'Main Store',
            created_at TEXT NOT NULL
        );

        INSERT INTO items (
            id, name, sku, barcode, category, unit, purchase_price, sale_price, stock_quantity, min_stock_alert, godown, created_at
        ) VALUES (
            'ITEM-LEGACY-1', 'Legacy Rice 5kg', 'SKU-001', '890123456', 'Grocery', 'BAG', 200.0, 250.0, 40.0, 5.0, 'Main Store', '2025-01-01T00:00:00Z'
        );

        CREATE TABLE invoices (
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
            created_at TEXT NOT NULL
        );

        INSERT INTO invoices (
            id, invoice_number, invoice_type, party_id, party_name,
            invoice_date, due_date, subtotal, discount_amount, tax_amount,
            total_amount, paid_amount, status, payment_method, notes, created_at
        ) VALUES (
            'INV-LEG-1', 'INV-0001', 'SALE', NULL, 'Walk-in',
            '2025-05-01', '2025-05-01', 500.0, 0.0, 0.0,
            500.0, 500.0, 'UNPAID', 'CASH', '', '2025-05-01T10:00:00Z'
        );

        CREATE TABLE payments (
            id TEXT PRIMARY KEY,
            invoice_id TEXT,
            party_id TEXT,
            party_name TEXT NOT NULL,
            amount REAL NOT NULL,
            payment_type TEXT NOT NULL,
            payment_method TEXT NOT NULL,
            payment_date TEXT NOT NULL,
            reference TEXT NOT NULL,
            notes TEXT NOT NULL
        );

        INSERT INTO payments (
            id, invoice_id, party_id, party_name, amount, payment_type, payment_method, payment_date, reference, notes
        ) VALUES (
            'PAY-LEG-1', '', '', 'Walk-in', 500.0, 'IN', 'CASH', '2025-05-01', '', 'legacy empty fk'
        );

        CREATE TABLE bill_settlements (
            id TEXT PRIMARY KEY,
            payment_id TEXT,
            invoice_id TEXT NOT NULL,
            party_id TEXT NOT NULL,
            settled_amount REAL NOT NULL,
            settlement_date TEXT NOT NULL,
            notes TEXT DEFAULT ''
        );

        CREATE TABLE bank_accounts (
            id TEXT PRIMARY KEY,
            account_name TEXT NOT NULL,
            bank_name TEXT NOT NULL,
            account_number TEXT NOT NULL,
            current_balance REAL NOT NULL DEFAULT 0.0,
            is_primary INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL
        );

        CREATE TABLE expenses (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            category TEXT NOT NULL,
            amount REAL NOT NULL,
            expense_date TEXT NOT NULL,
            payment_method TEXT NOT NULL,
            notes TEXT NOT NULL
        );

        CREATE TABLE employees (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            role TEXT NOT NULL,
            phone TEXT NOT NULL,
            email TEXT NOT NULL DEFAULT '',
            monthly_salary REAL NOT NULL DEFAULT 0.0,
            salary_type TEXT NOT NULL DEFAULT 'MONTHLY',
            status TEXT NOT NULL DEFAULT 'ACTIVE',
            joining_date TEXT NOT NULL,
            notes TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL
        );

        CREATE TABLE salary_payments (
            id TEXT PRIMARY KEY,
            voucher_number TEXT NOT NULL UNIQUE,
            employee_id TEXT NOT NULL,
            employee_name TEXT NOT NULL,
            amount REAL NOT NULL,
            payment_date TEXT NOT NULL,
            payment_source TEXT NOT NULL,
            for_month TEXT NOT NULL,
            days_present INTEGER NOT NULL,
            bonus REAL NOT NULL DEFAULT 0.0,
            deductions REAL NOT NULL DEFAULT 0.0,
            reference TEXT NOT NULL DEFAULT '',
            notes TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL
        );
        "
    )
    .expect("seed legacy schema");
}

#[test]
fn test_legacy_v15_v170_db_upgrade_creates_verified_snapshot_and_migrates() {
    let dir = TempDirGuard::new("lyn_legacy_upgrade");
    let db_path = dir.path().join("lynterminal.db");
    create_legacy_v15_database(&db_path);

    let mgr = DatabaseManager::open_path(db_path.clone()).expect("legacy DB must upgrade cleanly");
    let conn = mgr.lock_conn().expect("lock upgraded conn");

    // 1. user_version bumped to CURRENT_SCHEMA_VERSION
    let uv: i32 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .expect("query user_version");
    assert_eq!(uv, CURRENT_SCHEMA_VERSION);

    // 2. Checked ALTER TABLE columns added cleanly
    let printer_type: String = conn
        .query_row("SELECT printer_type FROM settings WHERE id = 1", [], |r| r.get(0))
        .expect("settings.printer_type must exist after upgrade");
    assert_eq!(printer_type, "BROWSER_DIALOG");

    // 3. Reconciled paid invoice status & normalized dirty empty-string FKs to NULL
    let status: String = conn
        .query_row("SELECT status FROM invoices WHERE id = 'INV-LEG-1'", [], |r| r.get(0))
        .expect("query legacy invoice status");
    assert_eq!(status, "PAID");

    let pay_party_is_null: bool = conn
        .query_row(
            "SELECT party_id IS NULL FROM payments WHERE id = 'PAY-LEG-1'",
            [],
            |r| r.get(0),
        )
        .expect("query normalized null FK");
    assert!(pay_party_is_null, "Dirty empty string party_id must normalize to NULL");

    // 4. Vendor opening balance legacy fix applied once
    let vendor_bal: f64 = conn
        .query_row("SELECT current_balance FROM parties WHERE id = 'VENDOR-LEGACY-1'", [], |r| r.get(0))
        .expect("query fixed vendor balance");
    assert!((vendor_bal - 0.0).abs() < 0.01);

    // 5. Verified automatic pre-upgrade VACUUM INTO snapshot exists in BOTH backups/ and vault/
    let backups_dir = dir.path().join("backups");
    let vault_dir = dir.path().join("vault");
    let find_snap = |folder: &PathBuf| -> PathBuf {
        fs::read_dir(folder)
            .expect("read snapshot folder")
            .filter_map(Result::ok)
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .and_then(|s| s.to_str())
                    .map(|n| n.starts_with("lynterminal_preupgrade_v0_to_") && n.ends_with(".db"))
                    .unwrap_or(false)
            })
            .expect("pre-upgrade snapshot must exist")
    };
    let snap_backup = find_snap(&backups_dir);
    let snap_vault = find_snap(&vault_dir);

    for snap in [&snap_backup, &snap_vault] {
        let snap_conn = Connection::open(snap).expect("open pre-upgrade snapshot");
        DatabaseManager::verify_sqlite_quick_check(&snap_conn).expect("snapshot must pass quick_check");
        let snap_uv: i32 = snap_conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("snapshot user_version");
        assert_eq!(snap_uv, 0, "Pre-upgrade snapshot must reflect pre-migration v0 state");
    }

    // 6. Re-opening already-upgraded DB must NOT create duplicate pre-upgrade snapshots
    drop(conn);
    drop(mgr);
    let _mgr2 = DatabaseManager::open_path(db_path).expect("reopen upgraded db");
    let snap_count = fs::read_dir(&backups_dir)
        .expect("read backups dir")
        .filter_map(Result::ok)
        .count();
    assert_eq!(snap_count, 1, "Idempotent boot must not spam pre-upgrade snapshots");
}

#[test]
fn test_corrupted_db_auto_recovers_from_verified_backup_and_quarantines() {
    let dir = TempDirGuard::new("lyn_corrupt_recover");
    let db_path = dir.path().join("lynterminal.db");

    {
        let mgr = DatabaseManager::open_path(db_path.clone()).expect("init clean db");
        let conn = mgr.lock_conn().expect("lock");
        conn.execute(
            "INSERT INTO items (id, name, sku, barcode, category, unit, purchase_price, sale_price, stock_quantity, min_stock_alert, godown, created_at)
             VALUES ('ITEM-SENTINEL', 'Survivor Item', 'SNT-1', '890999', 'General', 'PCS', 10.0, 20.0, 5.0, 1.0, 'Main Store', '2026-01-01')",
            [],
        )
        .expect("insert sentinel");
        create_database_backup_internal(&conn).expect("create healthy backup");
    }

    // Corrupt main SQLite file header & pages
    fs::write(&db_path, vec![0xDEu8; 8192]).expect("corrupt db file");

    let recovered = DatabaseManager::open_path(db_path.clone())
        .expect("corrupted DB with valid backup must auto-recover");
    let conn = recovered.lock_conn().expect("lock recovered");
    DatabaseManager::verify_sqlite_quick_check(&conn).expect("recovered DB quick_check");

    let item_name: String = conn
        .query_row("SELECT name FROM items WHERE id = 'ITEM-SENTINEL'", [], |r| r.get(0))
        .expect("recovered DB must retain sentinel data");
    assert_eq!(item_name, "Survivor Item");

    let has_quarantine = fs::read_dir(dir.path())
        .expect("list test dir")
        .filter_map(Result::ok)
        .any(|e| {
            e.file_name()
                .to_str()
                .map(|n| n.starts_with("corrupt_quarantine_"))
                .unwrap_or(false)
        });
    assert!(has_quarantine, "Damaged DB must be preserved in corrupt_quarantine folder");
}

#[test]
fn test_corrupted_db_without_backups_fails_cleanly_without_panic() {
    let dir = TempDirGuard::new("lyn_unrecoverable");
    let db_path = dir.path().join("broken.db");
    fs::write(&db_path, b"NOT_A_VALID_SQLITE_DATABASE_AT_ALL_0123456789").expect("write garbage");

    let res = DatabaseManager::open_path(db_path);
    assert!(res.is_err(), "Unrecoverable corrupt DB must return clean Err without panicking");
}

#[test]
fn test_migration_failure_triggers_rollback_and_preserves_data() {
    let dir = TempDirGuard::new("lyn_rollback");
    let db_path = dir.path().join("rollback.db");

    // Seed legacy DB where salary_payments allows NULL days_present so v1_7_1_nullable_fk_integrity
    // fails midway AFTER rebuilding payments & bill_settlements, testing explicit ROLLBACK.
    create_legacy_v15_database(&db_path);
    let conn = Connection::open(&db_path).expect("open db");
    conn.execute_batch("PRAGMA foreign_keys = ON;").expect("enable fk");
    conn.execute_batch(
        "
        DROP TABLE salary_payments;
        CREATE TABLE salary_payments (
            id TEXT PRIMARY KEY,
            voucher_number TEXT NOT NULL UNIQUE,
            employee_id TEXT NOT NULL,
            employee_name TEXT NOT NULL,
            amount REAL NOT NULL,
            payment_date TEXT NOT NULL,
            payment_source TEXT NOT NULL,
            for_month TEXT NOT NULL,
            days_present INTEGER,
            bonus REAL NOT NULL DEFAULT 0.0,
            deductions REAL NOT NULL DEFAULT 0.0,
            reference TEXT NOT NULL DEFAULT '',
            notes TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL
        );
        INSERT INTO salary_payments VALUES (
            'SAL-BAD', 'VCH-1', 'EMP-1', 'Alice', 5000.0, '2025-01-01', 'CASH', '2025-01',
            NULL, 0.0, 0.0, '', '', '2025-01-01'
        );
        INSERT INTO payments VALUES (
            'PAY-SENTINEL-KEEP', NULL, NULL, 'Customer', 250.0, 'IN', 'CASH', '2025-01-02', '', 'keep'
        );
        "
    )
    .expect("seed failing migration state");

    let res = DatabaseManager::init_schema_on_conn(&conn, None);
    assert!(res.is_err(), "Failing FK rebuild must propagate error loudly");

    // Verify full atomic rollback: original payments rows intact, temp *_new tables gone, FK ON!
    let count_keep: i64 = conn
        .query_row("SELECT COUNT(*) FROM payments WHERE id = 'PAY-SENTINEL-KEEP'", [], |r| r.get(0))
        .expect("payments table must remain intact after rollback");
    assert_eq!(count_keep, 1);

    let temp_tbl_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name IN ('payments_new', 'bill_settlements_new', 'salary_payments_new')",
            [],
            |r| r.get(0),
        )
        .expect("query leftover temp tables");
    assert_eq!(temp_tbl_count, 0, "ROLLBACK must remove all intermediate rebuild tables");

    let fk_enabled: i64 = conn
        .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
        .expect("query foreign_keys");
    assert_eq!(fk_enabled, 1, "PRAGMA foreign_keys must be restored ON after failed migration");

    let mig_marked: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM schema_migrations WHERE name = 'v1_7_1_nullable_fk_integrity'",
            [],
            |r| r.get(0),
        )
        .expect("check schema_migrations");
    assert_eq!(mig_marked, 0, "Failed migration must not be marked as applied");
}

#[test]
fn test_restore_rejects_corrupted_backup_and_upgrades_older_backup() {
    let dir = TempDirGuard::new("lyn_restore_safety");
    let live_path = dir.path().join("live.db");
    let bad_backup = dir.path().join("bad_backup.db");
    let old_backup = dir.path().join("old_v15_backup.db");

    fs::write(&bad_backup, b"CORRUPTED_BACKUP_PAYLOAD").expect("write bad backup");
    create_legacy_v15_database(&old_backup);

    let mgr = DatabaseManager::open_path(live_path).expect("open live db");
    let mut conn = mgr.lock_conn().expect("lock live");
    conn.execute(
        "INSERT INTO items (id, name, sku, barcode, category, unit, purchase_price, sale_price, stock_quantity, min_stock_alert, godown, created_at)
         VALUES ('LIVE-ITEM-KEEP', 'Live Item', 'LIVE-1', '890111', 'General', 'PCS', 5.0, 10.0, 1.0, 0.0, 'Main Store', '2026-01-01')",
        [],
    )
    .expect("insert live sentinel");

    // 1. Corrupted backup must fail BEFORE wiping live DB
    let bad_res = restore_database_backup_conn(&bad_backup.to_string_lossy(), &mut conn);
    assert!(bad_res.is_err(), "Corrupted backup must be rejected");
    let still_exists: i64 = conn
        .query_row("SELECT COUNT(*) FROM items WHERE id = 'LIVE-ITEM-KEEP'", [], |r| r.get(0))
        .expect("live sentinel remains");
    assert_eq!(still_exists, 1);

    // 2. Older v1.5 backup must restore cleanly AND normalize to CURRENT_SCHEMA_VERSION
    let ok_res = restore_database_backup_conn(&old_backup.to_string_lossy(), &mut conn)
        .expect("legacy backup restore must succeed");
    assert!(ok_res);

    let restored_item: String = conn
        .query_row("SELECT name FROM items WHERE id = 'ITEM-LEGACY-1'", [], |r| r.get(0))
        .expect("restored legacy item present");
    assert_eq!(restored_item, "Legacy Rice 5kg");

    let uv: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).expect("user_version");
    assert_eq!(uv, CURRENT_SCHEMA_VERSION);
    let pay_null: bool = conn
        .query_row("SELECT party_id IS NULL FROM payments WHERE id = 'PAY-LEG-1'", [], |r| r.get(0))
        .expect("post-restore migration normalized empty FK");
    assert!(pay_null);
    DatabaseManager::verify_sqlite_quick_check(&conn).expect("post-restore quick_check");
}

#[test]
fn test_option_a_updater_filename_sanitization_license_and_lpt_validation() {
    // 1. Option A updater disabled
    let upd = check_app_update().expect("check_app_update returns Ok");
    assert!(!upd.has_update);
    assert_eq!(upd.current_version, env!("CARGO_PKG_VERSION"));
    assert_eq!(upd.latest_version, env!("CARGO_PKG_VERSION"));
    assert!(download_update_binary("https://example.com".into(), "9.9.9".into()).is_err());
    assert!(verify_offline_license_key("INVALID-KEY").is_err());

    // 2. Existing LYN-COMM-... offline keys stay valid in release builds
    assert!(verify_offline_license_key("LYN-COMM-ABCD-9876-8271-DF2D").is_ok());

    // 3. Invoice PDF filename traversal hardening
    assert_eq!(sanitize_invoice_filename("GST/2026/001").unwrap(), "GST-2026-001");
    let trav = sanitize_invoice_filename("../../evil&cmd").unwrap();
    assert!(!trav.contains("..") && !trav.contains('/') && !trav.contains('\\'));
    assert!(sanitize_invoice_filename("   ...  ").is_err());

    // 4. LPT & COM port validation
    #[cfg(target_os = "windows")]
    {
        assert!(validate_serial_or_usb_target("LPT").is_err());
        assert!(validate_serial_or_usb_target("LPT0").is_err());
        assert_eq!(validate_serial_or_usb_target("LPT1").unwrap(), "LPT1");
        assert!(validate_serial_or_usb_target("COM").is_err());
        assert_eq!(validate_serial_or_usb_target("com12").unwrap(), "\\\\.\\COM12");
    }
    #[cfg(not(target_os = "windows"))]
    {
        assert!(validate_serial_or_usb_target("/dev/usb/../lp0").is_err());
        assert_eq!(validate_serial_or_usb_target("/dev/usb/lp0").unwrap(), "/dev/usb/lp0");
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
#[test]
fn test_xdg_backup_and_vault_parity() {
    let prev_data = std::env::var_os("XDG_DATA_HOME");
    let prev_cfg = std::env::var_os("XDG_CONFIG_HOME");

    unsafe {
        std::env::set_var("XDG_DATA_HOME", "/tmp/lyn_xdg_data_test");
        std::env::set_var("XDG_CONFIG_HOME", "/tmp/lyn_xdg_cfg_test");
    }

    let (b_dir, v_dir) = DatabaseManager::get_app_backups_and_vault_dirs();
    assert_eq!(
        b_dir,
        PathBuf::from("/tmp/lyn_xdg_data_test/com.lynterminal.app/backups")
    );
    assert_eq!(v_dir, PathBuf::from("/tmp/lyn_xdg_cfg_test/lynterminal/vault"));

    unsafe {
        match prev_data {
            Some(v) => std::env::set_var("XDG_DATA_HOME", v),
            None => std::env::remove_var("XDG_DATA_HOME"),
        }
        match prev_cfg {
            Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
    }
}

#[test]
fn test_generate_and_save_invoice_pdf_sanitizes_slash_prefix() {
    let guard = TempDirGuard::new("lyn_pdf_sanitize");
    let prev_userprofile = std::env::var_os("USERPROFILE");
    let prev_home = std::env::var_os("HOME");

    unsafe {
        std::env::set_var("USERPROFILE", guard.path());
        std::env::set_var("HOME", guard.path());
    }

    let detail = InvoiceDetail {
        invoice: Invoice {
            id: "INV-TEST-SLASH".into(),
            invoice_number: "GST/26-27/00042".into(),
            invoice_type: "SALE".into(),
            party_id: None,
            party_name: "Walk-in Customer".into(),
            invoice_date: "2026-12-08".into(),
            due_date: "2026-12-08".into(),
            subtotal: 100.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            tax_amount: 18.0,
            total_amount: 118.0,
            paid_amount: 118.0,
            status: "PAID".into(),
            payment_method: "CASH".into(),
            notes: "".into(),
            created_at: "2026-12-08T00:00:00Z".into(),
            reference: None,
            tax_mode: "EXCLUSIVE".into(),
            tax_preset: "INDIA_GST".into(),
        },
        items: vec![],
    };

    let res = generate_and_save_invoice_pdf(&detail, &Settings::default(), "");

    unsafe {
        match prev_userprofile {
            Some(v) => std::env::set_var("USERPROFILE", v),
            None => std::env::remove_var("USERPROFILE"),
        }
        match prev_home {
            Some(v) => std::env::set_var("HOME", v),
            None => std::env::remove_var("HOME"),
        }
    }

    let saved = res.expect("generate_and_save_invoice_pdf should sanitize slashes and succeed");
    let saved_path = PathBuf::from(&saved);
    assert!(saved_path.is_file());
    assert_eq!(
        saved_path.file_name().and_then(|s| s.to_str()),
        Some("GST-26-27-00042.pdf")
    );
    let pdf_bytes = fs::read(&saved_path).expect("read generated PDF");
    assert!(pdf_bytes.starts_with(b"%PDF-"));
}

#[test]
fn test_restore_preserves_schema_migrations_and_handles_legacy_nulls() {
    let guard = TempDirGuard::new("lyn_restore_migrations");

    // 1. Create a v1.7+ DB with a vendor whose v1_7_0_vendor_open_bal_fix already adjusted opening_balance
    let src_path = guard.path().join("src_v175.db");
    let src_mgr = DatabaseManager::open_path(src_path).expect("open src v1.7.5 db");
    let backup_file = {
        let conn = src_mgr.lock_conn().expect("lock src");
        conn.execute(
            "INSERT INTO parties (id, name, party_type, phone, email, address, tax_number, opening_balance, current_balance, created_at)
             VALUES ('VND-1', 'Alpha Wholesale', 'VENDOR', '9000000001', '', '', '', 600.0, 1000.0, '2026-01-01T00:00:00Z')",
            [],
        )
        .expect("insert vendor");
        conn.execute(
            "INSERT INTO invoices (id, invoice_number, invoice_type, party_id, party_name, invoice_date, due_date, subtotal, discount_amount, tax_amount, total_amount, paid_amount, status, payment_method, notes, created_at)
             VALUES ('PUR-1', 'PUR-001', 'PURCHASE', 'VND-1', 'Alpha Wholesale', '2026-01-02', '2026-01-02', 400.0, 0.0, 0.0, 400.0, 0.0, 'UNPAID', 'CASH', '', '2026-01-02T00:00:00Z')",
            [],
        )
        .expect("insert purchase");
        create_database_backup_internal(&conn).expect("create v1.7.5 backup")
    };

    // Restore into a second live DB and ensure v1_7_0_vendor_open_bal_fix does NOT double-subtract 400.0
    let dst_path = guard.path().join("dst_live.db");
    let dst_mgr = DatabaseManager::open_path(dst_path).expect("open dst db");
    {
        let mut conn = dst_mgr.lock_conn().expect("lock dst");
        restore_database_backup_conn(&backup_file, &mut conn).expect("restore v1.7.5 backup");
        let open_bal: f64 = conn
            .query_row("SELECT opening_balance FROM parties WHERE id = 'VND-1'", [], |r| r.get(0))
            .expect("query restored vendor");
        assert!((open_bal - 600.0).abs() < 0.01, "expected 600.0 without double subtraction, got {}", open_bal);
    }

    // 2. Restore a minimal legacy backup missing items.barcode and containing NULLs in salary_payments optional cols
    let leg_backup = guard.path().join("legacy_null_backup.db");
    {
        let lconn = Connection::open(&leg_backup).expect("open leg backup");
        lconn
            .execute_batch(
                "
                CREATE TABLE settings (
                    id INTEGER PRIMARY KEY CHECK (id = 1),
                    business_name TEXT NOT NULL, tagline TEXT NOT NULL, address TEXT NOT NULL,
                    phone TEXT NOT NULL, email TEXT NOT NULL, tax_id TEXT NOT NULL,
                    currency_symbol TEXT NOT NULL, currency_code TEXT NOT NULL, tax_name TEXT NOT NULL,
                    default_tax_rate REAL NOT NULL, invoice_prefix TEXT NOT NULL, enable_godowns INTEGER NOT NULL,
                    terms_and_conditions TEXT NOT NULL
                );
                INSERT INTO settings VALUES (1, 'Legacy Null Test', 'POS', '', '', '', '', '$', 'USD', 'Tax', 5.0, 'INV-', 1, '');
                CREATE TABLE parties (
                    id TEXT PRIMARY KEY, name TEXT NOT NULL, party_type TEXT NOT NULL,
                    phone TEXT NOT NULL, email TEXT NOT NULL, address TEXT NOT NULL,
                    tax_number TEXT NOT NULL DEFAULT '', opening_balance REAL NOT NULL DEFAULT 0.0,
                    current_balance REAL NOT NULL DEFAULT 0.0, created_at TEXT NOT NULL
                );
                CREATE TABLE items (
                    id TEXT PRIMARY KEY, name TEXT NOT NULL, sku TEXT NOT NULL,
                    category TEXT NOT NULL, unit TEXT NOT NULL, purchase_price REAL NOT NULL,
                    sale_price REAL NOT NULL, stock_quantity REAL NOT NULL, min_stock_alert REAL NOT NULL,
                    godown TEXT NOT NULL, created_at TEXT NOT NULL
                );
                INSERT INTO items VALUES ('IT-LEG-NOBAR', 'No Barcode Item', 'NB-1', 'Gen', 'PCS', 10.0, 20.0, 5.0, 1.0, 'Main', '2025-01-01');
                CREATE TABLE invoices (
                    id TEXT PRIMARY KEY, invoice_number TEXT NOT NULL, invoice_type TEXT NOT NULL,
                    party_id TEXT, party_name TEXT NOT NULL, invoice_date TEXT NOT NULL, due_date TEXT NOT NULL,
                    subtotal REAL NOT NULL, discount_amount REAL NOT NULL, tax_amount REAL NOT NULL,
                    total_amount REAL NOT NULL, paid_amount REAL NOT NULL, status TEXT NOT NULL,
                    payment_method TEXT NOT NULL, notes TEXT NOT NULL, created_at TEXT NOT NULL
                );
                CREATE TABLE employees (
                    id TEXT PRIMARY KEY, name TEXT NOT NULL, role TEXT NOT NULL, phone TEXT NOT NULL,
                    email TEXT NOT NULL DEFAULT '', monthly_salary REAL NOT NULL DEFAULT 0.0, salary_type TEXT NOT NULL,
                    status TEXT NOT NULL, joining_date TEXT NOT NULL, notes TEXT NOT NULL DEFAULT '', created_at TEXT NOT NULL
                );
                INSERT INTO employees VALUES ('EMP-1', 'Alice', 'Cashier', '999', '', 1000.0, 'MONTHLY', 'ACTIVE', '2025-01-01', '', '2025-01-01');
                CREATE TABLE salary_payments (
                    id TEXT PRIMARY KEY, voucher_number TEXT NOT NULL, employee_id TEXT NOT NULL,
                    employee_name TEXT NOT NULL, amount REAL NOT NULL, payment_date TEXT NOT NULL,
                    payment_source TEXT NOT NULL, for_month TEXT NOT NULL, days_present INTEGER NOT NULL,
                    bonus REAL, deductions REAL, reference TEXT, notes TEXT, created_at TEXT NOT NULL
                );
                INSERT INTO salary_payments VALUES ('SAL-1', 'SAL-001', 'EMP-1', 'Alice', 1000.0, '2025-02-01', 'CASH', '2025-02', 26, NULL, NULL, NULL, NULL, '2025-02-01');
                ",
            )
            .expect("populate legacy null backup");
    }

    let mut conn = dst_mgr.lock_conn().expect("lock dst 2");
    restore_database_backup_conn(&leg_backup.to_string_lossy(), &mut conn)
        .expect("legacy backup with missing barcode & NULL salary cols should restore");
    let item_barcode: String = conn
        .query_row("SELECT barcode FROM items WHERE id = 'IT-LEG-NOBAR'", [], |r| r.get(0))
        .expect("query restored item barcode");
    assert_eq!(item_barcode, "");
    let bonus_val: f64 = conn
        .query_row("SELECT bonus FROM salary_payments WHERE id = 'SAL-1'", [], |r| r.get(0))
        .expect("query restored salary bonus");
    assert!((bonus_val - 0.0).abs() < 0.001);
}

#[test]
fn test_zero_byte_db_recovers_from_verified_backup_and_salary_null_migration() {
    let guard = TempDirGuard::new("lyn_zero_byte_recover");
    let db_path = guard.path().join("lynterminal.db");

    {
        let mgr = DatabaseManager::open_path(db_path.clone()).expect("init db");
        let conn = mgr.lock_conn().expect("lock");
        conn.execute(
            "UPDATE settings SET business_name = 'Zero-Byte Survived Store' WHERE id = 1",
            [],
        )
        .expect("set marker");
        create_database_backup_internal(&conn).expect("create verified backup");
    }

    // Truncate DB to 0 bytes (simulating power-loss truncation)
    fs::write(&db_path, b"").expect("truncate db to 0 bytes");

    let recovered = DatabaseManager::open_path(db_path).expect("recover from 0-byte db");
    let conn = recovered.lock_conn().expect("lock recovered");
    let bname: String = conn
        .query_row("SELECT business_name FROM settings WHERE id = 1", [], |r| r.get(0))
        .expect("query settings");
    assert_eq!(bname, "Zero-Byte Survived Store");

    // Also test direct upgrade of a pre-v1.7.1 DB containing NULLs in salary_payments
    let sal_db = guard.path().join("legacy_salary_null.db");
    create_legacy_v15_database(&sal_db);
    {
        let lconn = Connection::open(&sal_db).expect("open pre-v1.7.1 db");
        lconn
            .execute_batch(
                "
                DROP TABLE IF EXISTS salary_payments;
                DROP TABLE IF EXISTS employees;
                CREATE TABLE employees (
                    id TEXT PRIMARY KEY, name TEXT NOT NULL, role TEXT NOT NULL, phone TEXT NOT NULL,
                    email TEXT NOT NULL DEFAULT '', monthly_salary REAL NOT NULL DEFAULT 0.0, salary_type TEXT NOT NULL,
                    status TEXT NOT NULL, joining_date TEXT NOT NULL, notes TEXT NOT NULL DEFAULT '', created_at TEXT NOT NULL
                );
                INSERT INTO employees VALUES ('EMP-L1', 'Bob', 'Staff', '888', '', 500.0, 'MONTHLY', 'ACTIVE', '2025-01-01', '', '2025-01-01');
                CREATE TABLE salary_payments (
                    id TEXT PRIMARY KEY, voucher_number TEXT NOT NULL UNIQUE, employee_id TEXT NOT NULL,
                    employee_name TEXT NOT NULL, amount REAL NOT NULL, payment_date TEXT NOT NULL,
                    payment_source TEXT NOT NULL, for_month TEXT NOT NULL, days_present INTEGER NOT NULL,
                    bonus REAL, deductions REAL, reference TEXT, notes TEXT, created_at TEXT NOT NULL
                );
                INSERT INTO salary_payments VALUES ('SAL-L1', 'SAL-L01', 'EMP-L1', 'Bob', 500.0, '2025-01-31', 'CASH', '2025-01', 30, NULL, NULL, NULL, NULL, '2025-01-31');
                ",
            )
            .expect("seed legacy salary NULLs");
    }
    let upgraded_sal = DatabaseManager::open_path(sal_db).expect("upgrade salary NULL db");
    let sconn = upgraded_sal.lock_conn().expect("lock upgraded");
    let (b, r): (f64, String) = sconn
        .query_row("SELECT bonus, reference FROM salary_payments WHERE id = 'SAL-L1'", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .expect("query migrated salary row");
    assert!((b - 0.0).abs() < 0.001);
    assert_eq!(r, "");
}
