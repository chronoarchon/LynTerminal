use lynterminal_lib::commands::{
    change_password_internal, complete_setup_internal, compute_password_hash, constant_time_eq,
    create_invoice_internal, delete_item_internal, disable_password_internal,
    get_auth_state_internal, get_dashboard_summary_internal, get_recovery_code_internal,
    get_staff_stats_internal, list_database_backups_from_dir, list_payments_internal,
    pay_salary_internal, pay_supplier_bill_internal, pbkdf2_hmac_sha256,
    record_payment_internal, reset_password_with_recovery_code_internal, set_app_locked_internal,
    switch_currency_and_reset_data_internal, transfer_godown_stock_internal,
    verify_password_hash, verify_unlock_password_internal, void_or_delete_invoice_internal,
};
use lynterminal_lib::db::DatabaseManager;
use lynterminal_lib::gst::{
    create_gst_invoice_and_backup_internal, get_gstr1_report_internal, save_gst_settings_internal,
    settle_bill_by_bill_internal, BillSettlementPayload, CreateGstInvoicePayload,
    CreateGstItemPayload, GstSettings,
};
use lynterminal_lib::models::{
    InvoiceItemPayload, InvoicePayload, PaySalaryPayload, Payment, SetupPayload,
    StockTransferPayload, SupplierPaymentPayload, SwitchCurrencyPayload,
};
use lynterminal_lib::printer::{validate_cups_printer_target, validate_windows_device_target};
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;
use uuid::Uuid;

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("{}_{}", prefix, Uuid::new_v4()));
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

#[test]
fn test_fractional_days_present_migration_and_salary_payout() {
    let dir = TempDirGuard::new("lyn_r2_salary_real");
    let db_path = dir.path().join("legacy_int_days.db");

    {
        let conn = Connection::open(&db_path).expect("open legacy db");
        conn.execute_batch(
            "
            PRAGMA user_version = 175;
            CREATE TABLE settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                business_name TEXT NOT NULL, tagline TEXT NOT NULL, address TEXT NOT NULL,
                phone TEXT NOT NULL, email TEXT NOT NULL, tax_id TEXT NOT NULL,
                currency_symbol TEXT NOT NULL, currency_code TEXT NOT NULL, tax_name TEXT NOT NULL,
                default_tax_rate REAL NOT NULL, invoice_prefix TEXT NOT NULL,
                enable_godowns INTEGER NOT NULL, terms_and_conditions TEXT NOT NULL
            );
            INSERT INTO settings VALUES (1, 'Salon', '', '', '', '', '', '$', 'USD', 'Tax', 0.0, 'INV-', 0, '');
            CREATE TABLE employees (
                id TEXT PRIMARY KEY, name TEXT NOT NULL, role TEXT NOT NULL, phone TEXT NOT NULL,
                email TEXT NOT NULL DEFAULT '', monthly_salary REAL NOT NULL DEFAULT 0.0,
                salary_type TEXT NOT NULL DEFAULT 'MONTHLY', status TEXT NOT NULL DEFAULT 'ACTIVE',
                joining_date TEXT NOT NULL, notes TEXT NOT NULL DEFAULT '', created_at TEXT NOT NULL
            );
            INSERT INTO employees VALUES ('EMP-1', 'Maya', 'CASHIER', '123', '', 2000.0, 'MONTHLY', 'ACTIVE', '2026-01-01', '', '2026-01-01');
            CREATE TABLE salary_payments (
                id TEXT PRIMARY KEY, voucher_number TEXT NOT NULL UNIQUE, employee_id TEXT NOT NULL,
                employee_name TEXT NOT NULL, amount REAL NOT NULL, payment_date TEXT NOT NULL,
                payment_source TEXT NOT NULL, for_month TEXT NOT NULL, days_present INTEGER NOT NULL,
                bonus REAL NOT NULL DEFAULT 0.0, deductions REAL NOT NULL DEFAULT 0.0,
                reference TEXT NOT NULL DEFAULT '', notes TEXT NOT NULL DEFAULT '', created_at TEXT NOT NULL
            );
            INSERT INTO salary_payments VALUES ('SAL-OLD', 'SAL-0001', 'EMP-1', 'Maya', 1000.0, '2026-11-01', 'CASH', '2026-11', 15, 0.0, 0.0, '', '', '2026-11-01');
            ",
        )
        .expect("seed legacy INTEGER days_present");
    }

    let mgr = DatabaseManager::open_path(db_path).expect("migrate legacy db");
    let mut conn = mgr.lock_conn().expect("lock db");

    let col_type: String = conn
        .query_row(
            "SELECT UPPER(type) FROM pragma_table_info('salary_payments') WHERE LOWER(name) = 'days_present'",
            [],
            |r| r.get(0),
        )
        .expect("query days_present column type");
    assert_eq!(col_type, "REAL");

    // Reject negative / non-finite days_present
    assert!(pay_salary_internal(
        &mut conn,
        PaySalaryPayload {
            employee_id: "EMP-1".into(),
            amount: 500.0,
            payment_source: "CASH".into(),
            bank_account_id: None,
            payment_date: "2026-11-15".into(),
            for_month: "2026-11".into(),
            days_present: -1.0,
            bonus: 0.0,
            deductions: 0.0,
            reference: "".into(),
            notes: "".into(),
            idempotency_key: None,
        },
    )
    .is_err());

    let payout = pay_salary_internal(
        &mut conn,
        PaySalaryPayload {
            employee_id: "EMP-1".into(),
            amount: 750.0,
            payment_source: "CASH".into(),
            bank_account_id: None,
            payment_date: "2026-11-15".into(),
            for_month: "2026-11".into(),
            days_present: 22.5,
            bonus: 0.0,
            deductions: 0.0,
            reference: "HALF-DAY".into(),
            notes: "".into(),
            idempotency_key: None,
        },
    )
    .expect("fractional days_present payment must succeed");

    assert!((payout.days_present - 22.5).abs() < 1e-6);

    let stored_days: f64 = conn
        .query_row(
            "SELECT days_present FROM salary_payments WHERE id = ?1",
            params![payout.id],
            |r| r.get(0),
        )
        .expect("read fractional days_present");
    assert!((stored_days - 22.5).abs() < 1e-6);
}

#[test]
fn test_staff_stats_normalizes_monthly_daily_weekly_hourly() {
    let db = DatabaseManager::in_memory().expect("init db");
    let conn = db.lock_conn().expect("lock");
    let now = chrono::Local::now().to_rfc3339();
    let cur_month = chrono::Local::now().format("%Y-%m").to_string();

    conn.execute(
        "INSERT INTO employees VALUES ('E-M', 'Monthly', 'CASHIER', '1', '', 1000.0, 'MONTHLY', 'ACTIVE', '2026-01-01', '', ?1)",
        params![now],
    ).unwrap();
    conn.execute(
        "INSERT INTO employees VALUES ('E-D', 'Daily', 'CASHIER', '2', '', 100.0, 'DAILY', 'ACTIVE', '2026-01-01', '', ?1)",
        params![now],
    ).unwrap();
    conn.execute(
        "INSERT INTO employees VALUES ('E-W', 'Weekly', 'CASHIER', '3', '', 300.0, 'WEEKLY', 'ACTIVE', '2026-01-01', '', ?1)",
        params![now],
    ).unwrap();
    conn.execute(
        "INSERT INTO employees VALUES ('E-H', 'Hourly', 'CASHIER', '4', '', 10.0, 'HOURLY', 'ACTIVE', '2026-01-01', '', ?1)",
        params![now],
    ).unwrap();
    conn.execute(
        "INSERT INTO employees VALUES ('E-INACT', 'Inactive', 'CASHIER', '5', '', 9999.0, 'MONTHLY', 'INACTIVE', '2026-01-01', '', ?1)",
        params![now],
    ).unwrap();

    conn.execute(
        "INSERT INTO salary_payments (id, voucher_number, employee_id, employee_name, amount, payment_date, payment_source, for_month, days_present, bonus, deductions, reference, notes, created_at)
         VALUES ('S1', 'SAL-0001', 'E-M', 'Monthly', 500.0, '2026-11-10', 'CASH', ?1, 15.0, 0.0, 0.0, '', '', ?2)",
        params![cur_month, now],
    ).unwrap();

    // Expected gross = 1000 + (100*26) + (300*52/12) + (10*208) = 1000 + 2600 + 1300 + 2080 = 6980
    // Paid this month = 500 => Due = 6480.0
    let stats = get_staff_stats_internal(&conn).expect("get_staff_stats_internal");
    assert_eq!(stats.total_active_employees, 4);
    assert!((stats.total_payroll_paid_this_month - 500.0).abs() < 0.01);
    assert!((stats.total_monthly_payroll_due - 6480.0).abs() < 0.02);
}

#[test]
fn test_switch_currency_clears_deposits_and_reseeds_bank_primary() {
    let db = DatabaseManager::in_memory().expect("init db");
    let mut conn = db.lock_conn().expect("lock");
    let now = chrono::Local::now().to_rfc3339();

    conn.execute(
        "INSERT INTO bank_accounts (id, account_name, bank_name, account_number, current_balance, is_primary, created_at)
         VALUES ('BANK-CUSTOM', 'Secondary Bank', 'Chase', '9999', 5000.0, 0, ?1)",
        params![now],
    ).unwrap();
    conn.execute(
        "INSERT INTO deposits (id, deposit_type, account_type, bank_account_id, cash_amount, bank_amount, notes, deposit_date, timestamp)
         VALUES ('DEP-1', 'OWNER_CAPITAL', 'BANK', 'BANK-PRIMARY', 0.0, 500.0, 'Test deposit', '2026-11-01', ?1)",
        params![now],
    ).unwrap();

    #[cfg(target_os = "windows")]
    let reset_currency = SwitchCurrencyPayload {
        new_currency_code: "INR".into(),
        new_currency_symbol: "₹".into(),
        preserve_catalog: true,
    };
    #[cfg(not(target_os = "windows"))]
    let reset_currency = SwitchCurrencyPayload {
        new_currency_code: "JPY".into(),
        new_currency_symbol: "¥".into(),
        preserve_catalog: true,
    };
    switch_currency_and_reset_data_internal(&mut conn, reset_currency)
        .expect("switch currency reset");

    let deposits_cnt: i64 = conn
        .query_row("SELECT COUNT(*) FROM deposits", [], |r| r.get(0))
        .unwrap();
    assert_eq!(deposits_cnt, 0);

    // Bank accounts cleared on currency switch (preserving v1.6.9 guarantee), and
    // immediately making a bank/card sale lazily provisions BANK-PRIMARY safely.
    let banks_right_after_switch: i64 = conn
        .query_row("SELECT COUNT(*) FROM bank_accounts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(banks_right_after_switch, 0);

    let post_switch_sale = create_invoice_internal(
        &mut conn,
        InvoicePayload {
            invoice_type: "SALE".into(),
            party_id: None,
            party_name: "Walk-in Card".into(),
            invoice_date: "2026-11-17".into(),
            due_date: "2026-11-17".into(),
            subtotal: 1200.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            tax_amount: 0.0,
            total_amount: 1200.0,
            paid_amount: 1200.0,
            payment_method: "Card".into(),
            notes: "".into(),
            items: vec![InvoiceItemPayload {
                item_id: None,
                item_name: "Card Test Item".into(),
                quantity: 1.0,
                unit: "PCS".into(),
                unit_price: 1200.0,
                discount_percent: 0.0,
                tax_rate: 0.0,
                line_total: 1200.0,
                is_additional_charge: false,
            }],
            reference: None,
            bank_account_id: None,
            idempotency_key: None,
        },
    )
    .expect("post-switch bank sale must lazily ensure BANK-PRIMARY");
    let _ = post_switch_sale;

    let (bank_id, is_primary, balance): (String, i32, f64) = conn
        .query_row(
            "SELECT id, is_primary, current_balance FROM bank_accounts",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .expect("BANK-PRIMARY must be lazily provisioned on first post-switch bank operation");
    assert_eq!(bank_id, "BANK-PRIMARY");
    assert_eq!(is_primary, 1);
    assert!((balance - 1200.0).abs() < 1e-6);
}

#[test]
fn test_bank_account_id_recorded_and_reversed_on_return_and_cancel() {
    let db = DatabaseManager::in_memory().expect("init db");
    let mut conn = db.lock_conn().expect("lock");
    let now = chrono::Local::now().to_rfc3339();

    conn.execute(
        "INSERT INTO bank_accounts (id, account_name, bank_name, account_number, current_balance, is_primary, created_at)
         VALUES ('BANK-2', 'HDFC Merchant', 'HDFC', '8888', 1000.0, 0, ?1)",
        params![now],
    ).unwrap();
    conn.execute(
        "INSERT INTO parties (id, name, party_type, phone, email, address, tax_number, opening_balance, current_balance, created_at)
         VALUES ('CUST-1', 'B2B Client', 'CUSTOMER', '9999999999', '', '', '27AABCU9603R1ZN', 0.0, 0.0, ?1)",
        params![now],
    ).unwrap();

    // 1. Registered party regular invoice into BANK-2 -> RETURN reverses BANK-2
    let inv1 = create_invoice_internal(
        &mut conn,
        InvoicePayload {
            invoice_type: "SALE".into(),
            party_id: Some("CUST-1".into()),
            party_name: "B2B Client".into(),
            invoice_date: "2026-11-17".into(),
            due_date: "2026-11-17".into(),
            subtotal: 500.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            tax_amount: 0.0,
            total_amount: 500.0,
            paid_amount: 500.0,
            payment_method: "UPI".into(),
            notes: "".into(),
            items: vec![InvoiceItemPayload {
                item_id: None,
                item_name: "Registered Bank Item".into(),
                quantity: 1.0,
                unit: "PCS".into(),
                unit_price: 500.0,
                discount_percent: 0.0,
                tax_rate: 0.0,
                line_total: 500.0,
                is_additional_charge: false,
            }],
            reference: None,
            bank_account_id: Some("BANK-2".into()),
            idempotency_key: None,
        },
    )
    .expect("create registered invoice");

    let pay_bank_id: String = conn
        .query_row(
            "SELECT bank_account_id FROM payments WHERE invoice_id = ?1",
            params![inv1.invoice.id],
            |r| r.get(0),
        )
        .expect("payments.bank_account_id stored");
    assert_eq!(pay_bank_id, "BANK-2");

    let bank2_after_sale: f64 = conn
        .query_row("SELECT current_balance FROM bank_accounts WHERE id = 'BANK-2'", [], |r| r.get(0))
        .unwrap();
    assert!((bank2_after_sale - 1500.0).abs() < 0.01);

    void_or_delete_invoice_internal(&mut conn, inv1.invoice.id.clone(), "RETURN".into(), "Damaged".into())
        .expect("return invoice");

    let bank2_after_return: f64 = conn
        .query_row("SELECT current_balance FROM bank_accounts WHERE id = 'BANK-2'", [], |r| r.get(0))
        .unwrap();
    assert!((bank2_after_return - 1000.0).abs() < 0.01);

    let bank_primary_bal: f64 = conn
        .query_row("SELECT current_balance FROM bank_accounts WHERE id = 'BANK-PRIMARY'", [], |r| r.get(0))
        .unwrap();
    assert!((bank_primary_bal - 0.0).abs() < 0.01);

    // 2. Walk-in GST invoice into BANK-2 -> CANCEL reverses BANK-2 (NOT BANK-PRIMARY)
    save_gst_settings_internal(&conn, GstSettings {
        is_enabled: true,
        gstin: "27AABCU9603R1ZN".into(),
        legal_name: "Round2 Audit Store Pvt Ltd".into(),
        trade_name: "Round2 Audit Store".into(),
        state_code: "27".into(),
        state_name: "Maharashtra".into(),
        pan: "AABCU9603R".into(),
        gst_composition: false,
        einvoice_enabled: false,
        eway_bill_threshold: 50000.0,
        lut_number: "".into(),
        bank_name: "".into(),
        bank_account_no: "".into(),
        bank_ifsc: "".into(),
        bank_branch: "".into(),
        upi_id: "".into(),
    }).unwrap();
    let gst_inv = lynterminal_lib::gst::create_gst_invoice_internal(
        &mut conn,
        CreateGstInvoicePayload {
            invoice_type: "SALE".into(),
            party_id: None,
            party_name: "Walk-in UPI".into(),
            customer_gstin: "".into(),
            place_of_supply: "27-Maharashtra".into(),
            pos_state_code: "27".into(),
            pos_state_name: "Maharashtra".into(),
            is_interstate: false,
            is_reverse_charge: false,
            invoice_date: "2026-11-17".into(),
            due_date: "2026-11-17".into(),
            subtotal: 200.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            total_tax: 36.0,
            cgst_amount: 18.0,
            sgst_amount: 18.0,
            igst_amount: 0.0,
            cess_amount: 0.0,
            round_off: 0.0,
            total_amount: 236.0,
            paid_amount: 236.0,
            payment_method: "UPI".into(),
            bank_account_id: Some("BANK-2".into()),
            notes: "".into(),
            reference: None,
            eway_bill_no: None,
            vehicle_no: None,
            transporter_name: None,
            bill_reference_type: "New Ref".into(),
            items: vec![CreateGstItemPayload {
                item_id: None,
                item_name: "Walk-in GST Service".into(),
                hsn_code: "9983".into(),
                quantity: 1.0,
                unit: "NOS".into(),
                rate: 200.0,
                discount_amount: 0.0,
                taxable_amount: 200.0,
                tax_rate: 18.0,
                cgst_rate: 9.0,
                cgst_amount: 18.0,
                sgst_rate: 9.0,
                sgst_amount: 18.0,
                igst_rate: 0.0,
                igst_amount: 0.0,
                cess_rate: 0.0,
                cess_amount: 0.0,
                line_total: 236.0,
                is_additional_charge: false,
            }],
            idempotency_key: None,
        },
    )
    .expect("create walk-in gst invoice");

    let bank2_after_gst: f64 = conn
        .query_row("SELECT current_balance FROM bank_accounts WHERE id = 'BANK-2'", [], |r| r.get(0))
        .unwrap();
    assert!((bank2_after_gst - 1236.0).abs() < 0.01);

    void_or_delete_invoice_internal(&mut conn, gst_inv.invoice.id, "CANCEL".into(), "Duplicate".into())
        .expect("cancel walk-in gst invoice");

    let bank2_after_cancel: f64 = conn
        .query_row("SELECT current_balance FROM bank_accounts WHERE id = 'BANK-2'", [], |r| r.get(0))
        .unwrap();
    assert!((bank2_after_cancel - 1000.0).abs() < 0.01);

    let bank_primary_final: f64 = conn
        .query_row("SELECT current_balance FROM bank_accounts WHERE id = 'BANK-PRIMARY'", [], |r| r.get(0))
        .unwrap();
    assert!((bank_primary_final - 0.0).abs() < 0.01);

    // 3. Registered GST SALE into BANK-2 stores bank_account_id in payments too
    let gst_reg = lynterminal_lib::gst::create_gst_invoice_internal(
        &mut conn,
        CreateGstInvoicePayload {
            invoice_type: "SALE".into(),
            party_id: Some("CUST-1".into()),
            party_name: "B2B Client".into(),
            customer_gstin: "27AABCU9603R1ZN".into(),
            place_of_supply: "27-Maharashtra".into(),
            pos_state_code: "27".into(),
            pos_state_name: "Maharashtra".into(),
            is_interstate: false,
            is_reverse_charge: false,
            invoice_date: "2026-11-17".into(),
            due_date: "2026-11-17".into(),
            subtotal: 100.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            total_tax: 18.0,
            cgst_amount: 9.0,
            sgst_amount: 9.0,
            igst_amount: 0.0,
            cess_amount: 0.0,
            round_off: 0.0,
            total_amount: 118.0,
            paid_amount: 118.0,
            payment_method: "Card".into(),
            bank_account_id: Some("BANK-2".into()),
            notes: "".into(),
            reference: None,
            eway_bill_no: None,
            vehicle_no: None,
            transporter_name: None,
            bill_reference_type: "New Ref".into(),
            items: vec![CreateGstItemPayload {
                item_id: None,
                item_name: "B2B GST Service".into(),
                hsn_code: "9983".into(),
                quantity: 1.0,
                unit: "NOS".into(),
                rate: 100.0,
                discount_amount: 0.0,
                taxable_amount: 100.0,
                tax_rate: 18.0,
                cgst_rate: 9.0,
                cgst_amount: 9.0,
                sgst_rate: 9.0,
                sgst_amount: 9.0,
                igst_rate: 0.0,
                igst_amount: 0.0,
                cess_rate: 0.0,
                cess_amount: 0.0,
                line_total: 118.0,
                is_additional_charge: false,
            }],
            idempotency_key: None,
        },
    )
    .expect("create reg gst invoice");
    let gst_pay_bid: String = conn
        .query_row(
            "SELECT bank_account_id FROM payments WHERE invoice_id = ?1",
            params![gst_reg.invoice.id],
            |r| r.get(0),
        )
        .expect("gst payments.bank_account_id");
    assert_eq!(gst_pay_bid, "BANK-2");
}

#[test]
fn test_transfer_godown_stock_delete_item_guard_dashboard_cols_and_backup_iso() {
    let dir = TempDirGuard::new("lyn_r2_misc");
    let db_path = dir.path().join("lynterminal.db");
    let mgr = DatabaseManager::open_path(db_path).expect("open db");
    let mut conn = mgr.lock_conn().expect("lock");
    let now = chrono::Local::now().to_rfc3339();

    conn.execute(
        "INSERT INTO items (id, name, sku, barcode, category, unit, purchase_price, sale_price, stock_quantity, min_stock_alert, godown, created_at, size, brand, tax_rate)
         VALUES ('IT-1', 'Laptop Pro', 'SKU-LP', 'BAR-LP', 'Electronics', 'PCS', 500.0, 700.0, 10.0, 15.0, 'Main Store', ?1, '16-inch', 'FruitCo', 18.0)",
        params![now],
    ).unwrap();
    conn.execute(
        "INSERT INTO gst_items (item_id, hsn_code, description, is_service, cess_rate)
         VALUES ('IT-1', '84713010', 'Portable Computer', 0, 1.5)",
        [],
    ).unwrap();
    conn.execute(
        "INSERT INTO items (id, name, sku, barcode, category, unit, purchase_price, sale_price, stock_quantity, min_stock_alert, godown, created_at)
         VALUES ('IT-UNUSED', 'Unused Pin', 'SKU-UN', '', 'Misc', 'PCS', 1.0, 2.0, 100.0, 5.0, 'Main Store', ?1)",
        params![now],
    ).unwrap();

    // 1. Transfer partial stock copies valid gst_items columns cleanly
    transfer_godown_stock_internal(
        &mut conn,
        StockTransferPayload {
            item_id: "IT-1".into(),
            from_godown: "Main Store".into(),
            to_godown: "Warehouse B".into(),
            quantity: 3.0,
            notes: "Split stock".into(),
        },
    )
    .expect("transfer godown stock must succeed with valid gst_items copy");

    let (dest_hsn, dest_desc, dest_cess): (String, String, f64) = conn
        .query_row(
            "SELECT g.hsn_code, g.description, g.cess_rate
             FROM gst_items g
             JOIN items i ON i.id = g.item_id
             WHERE i.godown = 'Warehouse B' AND i.sku = 'SKU-LP'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .expect("destination gst_items metadata must exist");
    assert_eq!(dest_hsn, "84713010");
    assert_eq!(dest_desc, "Portable Computer");
    assert!((dest_cess - 1.5).abs() < 0.001);

    // 2. delete_item blocked when item has stock_movements / invoice_items / gst_invoice_items
    assert!(delete_item_internal(&conn, "IT-1").is_err());

    // Reference only via invoice_items (without stock_movements) -> blocked
    conn.execute(
        "INSERT INTO items (id, name, sku, barcode, category, unit, purchase_price, sale_price, stock_quantity, min_stock_alert, godown, created_at)
         VALUES ('IT-INV-REF', 'Billed Item', 'SKU-IR', '', 'Misc', 'PCS', 10.0, 20.0, 10.0, 1.0, 'Main Store', ?1)",
        params![now],
    ).unwrap();
    let inv = create_invoice_internal(
        &mut conn,
        InvoicePayload {
            invoice_type: "SALE".into(),
            party_id: None,
            party_name: "Walk-in".into(),
            invoice_date: "2026-11-17".into(),
            due_date: "2026-11-17".into(),
            subtotal: 20.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            tax_amount: 0.0,
            total_amount: 20.0,
            paid_amount: 20.0,
            payment_method: "Cash".into(),
            notes: "".into(),
            items: vec![InvoiceItemPayload {
                item_id: Some("IT-INV-REF".into()),
                item_name: "Billed Item".into(),
                quantity: 1.0,
                unit: "PCS".into(),
                unit_price: 20.0,
                discount_percent: 0.0,
                tax_rate: 0.0,
                line_total: 20.0,
                is_additional_charge: false,
            }],
            reference: None,
            bank_account_id: None,
            idempotency_key: None,
        },
    )
    .unwrap();
    let _ = inv;
    assert!(delete_item_internal(&conn, "IT-INV-REF").is_err());

    // Reference only via gst_invoice_items -> blocked
    conn.execute(
        "INSERT INTO items (id, name, sku, barcode, category, unit, purchase_price, sale_price, stock_quantity, min_stock_alert, godown, created_at)
         VALUES ('IT-GST-REF', 'GST Only Item', 'SKU-GR', '', 'Misc', 'PCS', 10.0, 20.0, 10.0, 1.0, 'Main Store', ?1)",
        params![now],
    ).unwrap();
    conn.execute(
        "INSERT INTO gst_invoice_items (id, invoice_id, item_id, hsn_code, quantity, unit, rate, discount_amount, taxable_amount, tax_rate, cgst_rate, cgst_amount, sgst_rate, sgst_amount, igst_rate, igst_amount, cess_rate, cess_amount, line_total)
         VALUES ('GII-1', (SELECT id FROM invoices LIMIT 1), 'IT-GST-REF', '8471', 1.0, 'PCS', 20.0, 0.0, 20.0, 18.0, 9.0, 1.8, 9.0, 1.8, 0.0, 0.0, 0.0, 0.0, 23.6)",
        [],
    ).unwrap();
    assert!(delete_item_internal(&conn, "IT-GST-REF").is_err());

    // Unreferenced item deletes cleanly
    assert!(delete_item_internal(&conn, "IT-UNUSED").expect("unreferenced delete ok"));

    // 3. Dashboard low_stock_items exposes size, brand, tax_rate
    let summary = get_dashboard_summary_internal(&conn).expect("dashboard summary");
    let it1 = summary
        .low_stock_items
        .iter()
        .find(|i| i.id == "IT-1")
        .expect("IT-1 must appear in low_stock_items");
    assert_eq!(it1.size.as_deref(), Some("16-inch"));
    assert_eq!(it1.brand.as_deref(), Some("FruitCo"));
    assert_eq!(it1.tax_rate, Some(18.0));

    // 4. create_gst_invoice_and_backup_internal creates an ISO-8601 dated backup
    save_gst_settings_internal(&conn, GstSettings {
        is_enabled: true,
        gstin: "27AABCU9603R1ZN".into(),
        legal_name: "Walk-in Backup Store".into(),
        trade_name: "Walk-in Backup Store".into(),
        state_code: "27".into(),
        state_name: "Maharashtra".into(),
        pan: "AABCU9603R".into(),
        gst_composition: false,
        einvoice_enabled: false,
        eway_bill_threshold: 50000.0,
        lut_number: "".into(),
        bank_name: "".into(),
        bank_account_no: "".into(),
        bank_ifsc: "".into(),
        bank_branch: "".into(),
        upi_id: "".into(),
    }).unwrap();
    let _gst = create_gst_invoice_and_backup_internal(
        &mut conn,
        CreateGstInvoicePayload {
            invoice_type: "SALE".into(),
            party_id: None,
            party_name: "Walk-in Backup Check".into(),
            customer_gstin: "".into(),
            place_of_supply: "27-Maharashtra".into(),
            pos_state_code: "27".into(),
            pos_state_name: "Maharashtra".into(),
            is_interstate: false,
            is_reverse_charge: false,
            invoice_date: "2026-11-17".into(),
            due_date: "2026-11-17".into(),
            subtotal: 100.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            total_tax: 0.0,
            cgst_amount: 0.0,
            sgst_amount: 0.0,
            igst_amount: 0.0,
            cess_amount: 0.0,
            round_off: 0.0,
            total_amount: 100.0,
            paid_amount: 100.0,
            payment_method: "Cash".into(),
            bank_account_id: None,
            notes: "".into(),
            reference: None,
            eway_bill_no: None,
            vehicle_no: None,
            transporter_name: None,
            bill_reference_type: "New Ref".into(),
            items: vec![CreateGstItemPayload {
                item_id: None,
                item_name: "Service".into(),
                hsn_code: "9983".into(),
                quantity: 1.0,
                unit: "NOS".into(),
                rate: 100.0,
                discount_amount: 0.0,
                taxable_amount: 100.0,
                tax_rate: 0.0,
                cgst_rate: 0.0,
                cgst_amount: 0.0,
                sgst_rate: 0.0,
                sgst_amount: 0.0,
                igst_rate: 0.0,
                igst_amount: 0.0,
                cess_rate: 0.0,
                cess_amount: 0.0,
                line_total: 100.0,
                is_additional_charge: false,
            }],
            idempotency_key: None,
        },
    )
    .expect("create_gst_invoice_and_backup_internal");

    let backups = list_database_backups_from_dir(&dir.path().join("backups")).expect("list backups");
    assert!(!backups.is_empty(), "create_gst_invoice must trigger auto-backup");
    assert!(
        backups[0].created_at.contains('T') && backups[0].created_at.len() == 19,
        "backup created_at must be ISO-8601 YYYY-MM-DDTHH:MM:SS, got {}",
        backups[0].created_at
    );
}

#[test]
fn test_gstr1_classifies_regular_pos_b2b_invoices() {
    let db = DatabaseManager::in_memory().expect("init db");
    let mut conn = db.lock_conn().expect("lock");
    let now = chrono::Local::now().to_rfc3339();

    conn.execute(
        "UPDATE gst_settings SET state_code = '27', state_name = 'Maharashtra', gstin = '27AABCU9603R1ZN' WHERE id = 1",
        [],
    ).unwrap();
    conn.execute(
        "INSERT INTO parties (id, name, party_type, phone, email, address, tax_number, opening_balance, current_balance, created_at)
         VALUES ('B2B-PARTY', 'Bangalore Tech Pvt Ltd', 'CUSTOMER', '9876543210', '', '', '29AABCT1234D1ZQ', 0.0, 0.0, ?1)",
        params![now],
    ).unwrap();

    // Regular POS invoice (no gst_invoices metadata row) for a B2B party with 15-char GSTIN
    create_invoice_internal(
        &mut conn,
        InvoicePayload {
            invoice_type: "SALE".into(),
            party_id: Some("B2B-PARTY".into()),
            party_name: "Bangalore Tech Pvt Ltd".into(),
            invoice_date: "2026-11-10".into(),
            due_date: "2026-11-10".into(),
            subtotal: 1000.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            tax_amount: 180.0,
            total_amount: 1180.0,
            paid_amount: 1180.0,
            payment_method: "Cash".into(),
            notes: "".into(),
            items: vec![InvoiceItemPayload {
                item_id: None,
                item_name: "Router".into(),
                quantity: 1.0,
                unit: "PCS".into(),
                unit_price: 1000.0,
                discount_percent: 0.0,
                tax_rate: 18.0,
                line_total: 1180.0,
                is_additional_charge: false,
            }],
            reference: None,
            bank_account_id: None,
            idempotency_key: None,
        },
    )
    .expect("create regular B2B POS invoice");

    let report = get_gstr1_report_internal(&conn, "2026-11-01", "2026-11-30").expect("gstr1 report");
    assert_eq!(report.b2b.len(), 1, "Regular POS invoice with party GSTIN must appear in B2B");
    assert!(report.b2cs.is_empty(), "Regular POS B2B invoice must NOT leak into B2CS");
    assert_eq!(report.b2b[0].customer_gstin, "29AABCT1234D1ZQ");
    assert_eq!(report.b2b[0].place_of_supply, "29-Karnataka");
    assert!((report.b2b[0].igst_amount - 180.0).abs() < 0.01);
    assert!((report.b2b[0].cgst_amount - 0.0).abs() < 0.01);
}

#[test]
fn test_auth_pbkdf2_legacy_upgrade_throttling_and_pin_guards() {
    // 1. Verify RFC 6070 PBKDF2-HMAC-SHA256 test vectors
    assert_eq!(
        hex::encode(pbkdf2_hmac_sha256(b"password", b"salt", 1, 32)),
        "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
    );
    assert_eq!(
        hex::encode(pbkdf2_hmac_sha256(b"password", b"salt", 4096, 32)),
        "c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a"
    );
    assert!(constant_time_eq(b"abcdef", b"abcdef"));
    assert!(!constant_time_eq(b"abcdef", b"abcdeg"));
    assert!(!constant_time_eq(b"abc", b"abcd"));

    let db = DatabaseManager::in_memory().expect("init db");
    let conn = db.lock_conn().expect("lock");

    // 2. Unified 4-digit numeric PIN enforced on complete_setup (when non-empty)
    assert!(complete_setup_internal(
        &conn,
        SetupPayload {
            username: "admin".into(),
            password: "abc".into(),
            recovery_code: "LYN-1111-2222-3333-44".into(),
            business_name: "Test".into(),
            tagline: None,
            currency_symbol: None,
            currency_code: None,
            gst_registered: true,
        },
    )
    .is_err());
    // 5-7 digit PINs are now allowed (SEC-H3), while short/invalid strings are still rejected
    assert!(complete_setup_internal(
        &conn,
        SetupPayload {
            username: "admin".into(),
            password: "12".into(),
            recovery_code: "LYN-1111-2222-3333-44".into(),
            business_name: "Test".into(),
            tagline: None,
            currency_symbol: None,
            currency_code: None,
            gst_registered: true,
        },
    )
    .is_err());

    // 3. 1-click lock mode persists across get_auth_state_internal & unlocks without PIN
    assert!(complete_setup_internal(
        &conn,
        SetupPayload {
            username: "admin".into(),
            password: "".into(),
            recovery_code: "".into(),
            business_name: "Test".into(),
            tagline: None,
            currency_symbol: None,
            currency_code: None,
            gst_registered: true,
        },
    )
    .is_ok());
    set_app_locked_internal(&conn, true).expect("1-click lock");
    let st_one_click = get_auth_state_internal(&conn).expect("get auth");
    assert!(!st_one_click.has_account);
    assert!(st_one_click.is_locked, "1-click lock must persist in get_auth_state");
    set_app_locked_internal(&conn, false).expect("1-click unlock works when !has_account");

    // 4. Configure PBKDF2 PIN + verify hashed storage
    assert!(change_password_internal(&conn, "", "1357").expect("set 4-digit PIN"));
    let stored_hash: String = conn
        .query_row("SELECT password_hash FROM app_auth WHERE id = 1", [], |r| r.get(0))
        .unwrap();
    assert!(stored_hash.starts_with("$pbkdf2-sha256$100000$"));
    assert!(!verify_password_hash("1357", "unused", &stored_hash).0);

    // 5. Lock bypass blocked & recovery key requires PIN when has_account == true
    set_app_locked_internal(&conn, true).expect("lock with PIN");
    assert!(
        set_app_locked_internal(&conn, false).is_err(),
        "set_app_locked(false) must reject unauthenticated unlock when PIN is active"
    );
    assert!(
        get_recovery_code_internal(&conn, None).is_err(),
        "get_recovery_code must require PIN when PIN is active"
    );
    assert!(get_recovery_code_internal(&conn, Some("9999")).is_err());
    let rec_key = get_recovery_code_internal(&conn, Some("1357")).expect("recovery key with valid PIN");
    assert!(!rec_key.is_empty());

    // 6. Brute-force throttling after 5 failed attempts blocks even the right PIN during cooldown
    assert!(verify_unlock_password_internal(&conn, "0000").is_err());
    assert!(verify_unlock_password_internal(&conn, "0001").is_err());
    assert!(verify_unlock_password_internal(&conn, "0002").is_err());
    assert!(verify_unlock_password_internal(&conn, "0003").is_err());
    let fifth = verify_unlock_password_internal(&conn, "0004");
    assert!(fifth.is_err());
    assert!(fifth.unwrap_err().contains("throttled"));
    let during_lockout = verify_unlock_password_internal(&conn, "1357");
    assert!(during_lockout.is_err());
    assert!(during_lockout.unwrap_err().contains("Too many failed attempts"));

    // Reset via valid recovery code clears PIN throttling & sets new PBKDF2 PIN (and rejects non-4-digit reset)
    assert!(reset_password_with_recovery_code_internal(&conn, &rec_key, "12ab").is_err());
    assert!(reset_password_with_recovery_code_internal(&conn, &rec_key, "2468").is_ok());
    assert!(verify_unlock_password_internal(&conn, "2468").is_ok());

    // 5 wrong recovery key attempts trigger REC lockout blocking subsequent recovery attempts too
    for _ in 0..5 {
        assert!(reset_password_with_recovery_code_internal(&conn, "LYN-0000-0000-0000-00", "2468").is_err());
    }
    let rec_locked = reset_password_with_recovery_code_internal(&conn, &rec_key, "2468");
    assert!(rec_locked.is_err());
    assert!(rec_locked.unwrap_err().contains("Too many failed attempts"));

    // 7. Legacy unsalted-style single SHA256 auto-upgrades to PBKDF2 on successful login
    let leg_salt = "legacy-salt";
    let mut hasher = Sha256::new();
    hasher.update(b"4321");
    hasher.update(leg_salt.as_bytes());
    let leg_hash = hex::encode(hasher.finalize());
    conn.execute(
        "UPDATE app_auth SET password_hash = ?1, password_salt = ?2, is_locked = 1, failed_attempts = 0, lockout_until = '' WHERE id = 1",
        params![leg_hash, leg_salt],
    ).unwrap();

    assert!(verify_unlock_password_internal(&conn, "4321").expect("legacy PIN login succeeds"));
    let upgraded_hash: String = conn
        .query_row("SELECT password_hash FROM app_auth WHERE id = 1", [], |r| r.get(0))
        .unwrap();
    assert!(
        upgraded_hash.starts_with("$pbkdf2-sha256$100000$"),
        "legacy SHA-256 hash must auto-upgrade to PBKDF2 on login"
    );

    // Disable PIN checks current PIN & restores clean state
    assert!(disable_password_internal(&conn, "9999").is_err());
    assert!(disable_password_internal(&conn, "4321").is_ok());

    // Sanity check helper hash determinism
    let h1 = compute_password_hash("1234", "salt1");
    let h2 = compute_password_hash("1234", "salt1");
    assert_eq!(h1, h2);
}

#[test]
fn test_printer_windows_device_and_cups_target_hardening() {
    // Windows strict device path whitelist
    assert_eq!(validate_windows_device_target("com3").unwrap(), "COM3");
    assert_eq!(validate_windows_device_target("COM12").unwrap(), "\\\\.\\COM12");
    assert_eq!(validate_windows_device_target("\\\\.\\COM14").unwrap(), "\\\\.\\COM14");
    assert_eq!(validate_windows_device_target("\\\\.\\LPT2").unwrap(), "\\\\.\\LPT2");
    assert_eq!(validate_windows_device_target("\\\\.\\USB001").unwrap(), "\\\\.\\USB001");
    assert_eq!(validate_windows_device_target("\\\\.\\USBPRINT01").unwrap(), "\\\\.\\USBPRINT01");

    assert!(validate_windows_device_target("\\\\.\\PhysicalDrive0").is_err());
    assert!(validate_windows_device_target("\\\\.\\C:").is_err());
    assert!(validate_windows_device_target("\\\\.\\pipe\\evil").is_err());
    assert!(validate_windows_device_target("\\\\.\\GLOBALROOT\\Device\\Harddisk0").is_err());
    assert!(validate_windows_device_target("\\\\.\\COM0").is_err());
    assert!(validate_windows_device_target("LPT0").is_err());

    // CUPS printer target injection prevention
    assert_eq!(validate_cups_printer_target("Epson_TM-T82").unwrap(), "Epson_TM-T82");
    assert!(validate_cups_printer_target("-o").is_err());
    assert!(validate_cups_printer_target("-h127.0.0.1").is_err());
    assert!(validate_cups_printer_target("").is_err());
    assert!(validate_cups_printer_target("bad/queue").is_err());
    assert!(validate_cups_printer_target("bad\nqueue").is_err());
}

#[test]
fn test_list_payments_handles_null_party_id_and_post_reset_bank_seeding() {
    let db = DatabaseManager::in_memory().expect("in-memory db");
    let mut conn = db.lock_conn().expect("lock");

    // Currency reset clears bank_accounts; secondary mutations must lazily provision BANK-PRIMARY
    #[cfg(target_os = "windows")]
    let reset_payload = SwitchCurrencyPayload {
        new_currency_code: "INR".into(),
        new_currency_symbol: "₹".into(),
        preserve_catalog: true,
    };
    #[cfg(not(target_os = "windows"))]
    let reset_payload = SwitchCurrencyPayload {
        new_currency_code: "USD".into(),
        new_currency_symbol: "$".into(),
        preserve_catalog: true,
    };
    switch_currency_and_reset_data_internal(&mut conn, reset_payload)
        .expect("currency reset");

    // 1. Unattributed walk-in payment (empty party_id + no invoice_id) is now rejected (ACCT-M2)
    let err = record_payment_internal(
        &mut conn,
        Payment {
            id: "".into(),
            invoice_id: None,
            party_id: "".into(),
            party_name: "Walk-in Customer".into(),
            amount: 500.0,
            payment_type: "IN".into(),
            payment_method: "BANK".into(),
            payment_date: "2026-12-09".into(),
            reference: "WALKIN-BANK-1".into(),
            notes: "Bank receipt".into(),
            bank_account_id: None,
        },
    )
    .expect_err("unattributed payment without party_id or invoice_id must be rejected");
    assert!(!err.is_empty());

    // Direct SQL NULL party_id row verifies list_payments_internal reads NULL party_id cleanly without InvalidColumnType
    conn.execute(
        "INSERT INTO payments (id, invoice_id, party_id, party_name, amount, payment_type, payment_method, payment_date, reference, notes, bank_account_id)
         VALUES ('PMT-NULL-PARTY', NULL, NULL, 'Walk-in Customer', 500.0, 'IN', 'BANK', '2026-12-09', 'WALKIN-BANK-1', 'Bank receipt', 'BANK-PRIMARY')",
        [],
    )
    .expect("insert legacy NULL party_id payment");
    let listed = list_payments_internal(&conn, None).expect("list_payments_internal must handle NULL party_id");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].party_id, "");
    assert_eq!(listed[0].bank_account_id.as_deref(), Some("BANK-PRIMARY"));

    // 2. Supplier bill payout, salary payout, and bill-by-bill settlement cleanly reuse BANK-PRIMARY
    conn.execute(
        "INSERT INTO parties (id, name, party_type, phone, email, address, tax_number, opening_balance, current_balance, created_at)
         VALUES ('sup-b1', 'Test Vendor', 'SUPPLIER', '', '', '', '', 0.0, 0.0, '2026-12-09')",
        [],
    ).unwrap();
    conn.execute(
        "INSERT INTO parties (id, name, party_type, phone, email, address, tax_number, opening_balance, current_balance, created_at)
         VALUES ('cus-b1', 'Test Buyer', 'CUSTOMER', '', '', '', '', 0.0, 300.0, '2026-12-09')",
        [],
    ).unwrap();
    conn.execute(
        "INSERT INTO employees (id, name, role, phone, email, monthly_salary, salary_type, status, joining_date, notes, created_at)
         VALUES ('emp-b1', 'Staff Member', 'Cashier', '', '', 200.0, 'MONTHLY', 'ACTIVE', '2026-12-01', '', '2026-12-01')",
        [],
    ).unwrap();

    // Also wipe bank_accounts once more right before each secondary payout to verify lazy provisioning on every path
    conn.execute("DELETE FROM bank_accounts", []).unwrap();
    pay_supplier_bill_internal(
        &mut conn,
        SupplierPaymentPayload {
            invoice_id: None,
            party_id: "sup-b1".into(),
            party_name: "Test Vendor".into(),
            amount: 150.0,
            payment_method: "UPI".into(),
            bank_account_id: None,
            payment_date: Some("2026-12-09".into()),
            reference: "SUP-1".into(),
            notes: "".into(),
        },
    )
    .expect("supplier payment");
    let bal_after_sup: f64 = conn
        .query_row("SELECT current_balance FROM bank_accounts WHERE id = 'BANK-PRIMARY'", [], |r| r.get(0))
        .unwrap();
    assert!((bal_after_sup + 150.0).abs() < 0.01);

    conn.execute("DELETE FROM bank_accounts", []).unwrap();
    pay_salary_internal(
        &mut conn,
        PaySalaryPayload {
            employee_id: "emp-b1".into(),
            amount: 200.0,
            payment_source: "BANK".into(),
            bank_account_id: None,
            payment_date: "2026-12-09".into(),
            for_month: "2026-12".into(),
            days_present: 26.0,
            bonus: 0.0,
            deductions: 0.0,
            reference: "SAL-1".into(),
            notes: "".into(),
            idempotency_key: None,
        },
    )
    .expect("salary payment");
    let bal_after_sal: f64 = conn
        .query_row("SELECT current_balance FROM bank_accounts WHERE id = 'BANK-PRIMARY'", [], |r| r.get(0))
        .unwrap();
    assert!((bal_after_sal + 200.0).abs() < 0.01);

    conn.execute("DELETE FROM bank_accounts", []).unwrap();
    settle_bill_by_bill_internal(
        &mut conn,
        BillSettlementPayload {
            party_id: "cus-b1".into(),
            party_name: "Test Buyer".into(),
            total_amount: 300.0,
            payment_type: "IN".into(),
            payment_method: "BANK".into(),
            payment_date: "2026-12-09".into(),
            reference: "SET-1".into(),
            notes: "".into(),
            bank_account_id: None,
            allocations: vec![],
        },
    )
    .expect("bill settlement");
    let bal_after_settle: f64 = conn
        .query_row("SELECT current_balance FROM bank_accounts WHERE id = 'BANK-PRIMARY'", [], |r| r.get(0))
        .unwrap();
    assert!((bal_after_settle - 300.0).abs() < 0.01);
}

#[test]
fn test_auth_pin_lockout_does_not_poison_recovery_key_attempts() {
    let db = DatabaseManager::in_memory().expect("in-memory db");
    let conn = db.lock_conn().expect("lock");

    complete_setup_internal(
        &conn,
        SetupPayload {
            username: "admin".into(),
            password: "1357".into(),
            recovery_code: "LYN-ABCD-EFGH-IJKL-12".into(),
            business_name: "Store".into(),
            tagline: None,
            currency_code: Some("USD".into()),
            currency_symbol: Some("$".into()),
            gst_registered: true,
        },
    )
    .expect("setup");

    // Exhaust all 5 PIN attempts to trigger PIN lockout
    for p in ["0000", "0001", "0002", "0003", "0004"] {
        assert!(verify_unlock_password_internal(&conn, p).is_err());
    }
    let pin_locked = verify_unlock_password_internal(&conn, "1357");
    assert!(pin_locked.is_err());
    assert!(pin_locked.unwrap_err().contains("Too many failed attempts"));

    // First typo on recovery key must NOT inherit PIN's failed_attempts count and lock out immediately
    let rec_typo = reset_password_with_recovery_code_internal(&conn, "LYN-0000-0000-0000-00", "2468");
    let rec_typo_err = rec_typo.expect_err("wrong recovery key should fail cleanly");
    assert!(
        rec_typo_err.contains("Invalid recovery key"),
        "expected standard invalid key error on first recovery typo, got: {}",
        rec_typo_err
    );

    // Valid recovery key immediately afterwards succeeds and unlocks both scopes
    assert!(
        reset_password_with_recovery_code_internal(&conn, "LYN-ABCD-EFGH-IJKL-12", "2468")
            .expect("valid recovery key resets PIN even after 1 typo during PIN lockout")
    );
    assert!(verify_unlock_password_internal(&conn, "2468").is_ok());
}
