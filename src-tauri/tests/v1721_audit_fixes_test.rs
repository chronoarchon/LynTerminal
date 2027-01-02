use lynterminal_lib::commands::{
    complete_setup_internal, create_business_loan_with_drawdown_internal, create_invoice_internal,
    ensure_app_unlocked, get_dashboard_summary_internal,
};
use lynterminal_lib::db::DatabaseManager;
use lynterminal_lib::gst::{
    create_gst_invoice_internal, get_gstr1_report_internal, get_gstr3b_report_internal,
    save_gst_settings_internal, CreateGstInvoicePayload, CreateGstItemPayload, GstSettings,
};
use lynterminal_lib::models::{
    CreateBusinessLoanPayload, InvoiceItemPayload, InvoicePayload, SetupPayload,
};

fn paisa(v: f64) -> i64 {
    (v * 100.0).round() as i64
}

#[test]
fn pnl_strips_collected_tax_from_net_profit() {
    let db = DatabaseManager::in_memory().expect("in_memory");
    let mut conn = db.conn.lock().unwrap();
    conn.execute(
        "UPDATE settings SET tax_mode = 'INCLUSIVE', tax_preset = 'INDIA_GST', default_tax_rate = 18.0 WHERE id = 1",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO items (id, name, sku, barcode, category, unit, purchase_price, sale_price, stock_quantity, min_stock_alert, godown, tax_rate, created_at)
         VALUES ('item-1', 'Espresso Beans', 'ESP-1', '', 'Coffee', 'bag', 60.0, 118.0, 20.0, 2.0, 'Main Store', 18.0, '2026-12-01T00:00:00Z')",
        [],
    )
    .unwrap();

    // Sell 2 units: total ₹236 (base ₹200 + GST ₹36), COGS = 2 * 60 = ₹120
    create_invoice_internal(
        &mut conn,
        InvoicePayload {
            invoice_type: "SALE".into(),
            party_id: None,
            party_name: "Walk-in".into(),
            invoice_date: "2026-12-01".into(),
            due_date: "2026-12-01".into(),
            items: vec![InvoiceItemPayload {
                item_id: Some("item-1".into()),
                item_name: "Espresso Beans".into(),
                quantity: 2.0,
                unit: "bag".into(),
                unit_price: 118.0,
                discount_percent: 0.0,
                tax_rate: 18.0,
                line_total: 236.0,
                is_additional_charge: false,
            }],
            subtotal: 200.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            tax_amount: 36.0,
            total_amount: 236.0,
            paid_amount: 236.0,
            payment_method: "CASH".into(),
            bank_account_id: None,
            notes: "".into(),
            reference: None,
            idempotency_key: None,
        },
    )
    .unwrap();

    conn.execute(
        "INSERT INTO expenses (id, title, category, amount, expense_date, payment_method, notes)
         VALUES ('exp-1', 'Shop Rent', 'Rent', 30.0, '2026-12-01', 'CASH', '')",
        [],
    )
    .unwrap();

    let summary = get_dashboard_summary_internal(&conn).unwrap();
    assert_eq!(paisa(summary.total_sales), 23600);
    assert_eq!(paisa(summary.total_tax_collected), 3600);
    assert_eq!(paisa(summary.net_sales_ex_tax), 20000);
    // Net Profit must exclude ₹36 GST: 200 (ex tax) - 120 (COGS) - 30 (expense) = ₹50
    assert_eq!(paisa(summary.net_profit), 5000);
}

#[test]
fn invoice_and_gst_invoice_roll_back_atomically_on_invalid_bank() {
    let db = DatabaseManager::in_memory().expect("in_memory");
    let mut conn = db.conn.lock().unwrap();
    conn.execute(
        "INSERT INTO items (id, name, sku, barcode, category, unit, purchase_price, sale_price, stock_quantity, min_stock_alert, godown, tax_rate, created_at)
         VALUES ('it-rb', 'Filter Kit', 'FLT-1', '', 'Parts', 'pcs', 50.0, 100.0, 10.0, 1.0, 'Main', 18.0, '2026-12-01T00:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO parties (id, name, party_type, phone, email, address, tax_number, opening_balance, current_balance, created_at)
         VALUES ('p-rb', 'Buyer X', 'CUSTOMER', '9999999999', '', '', '', 0.0, 0.0, '2026-12-01T00:00:00Z')",
        [],
    )
    .unwrap();

    let err1 = create_invoice_internal(
        &mut conn,
        InvoicePayload {
            invoice_type: "SALE".into(),
            party_id: Some("p-rb".into()),
            party_name: "Buyer X".into(),
            invoice_date: "2026-12-01".into(),
            due_date: "2026-12-01".into(),
            items: vec![InvoiceItemPayload {
                item_id: Some("it-rb".into()),
                item_name: "Filter Kit".into(),
                quantity: 3.0,
                unit: "pcs".into(),
                unit_price: 100.0,
                discount_percent: 0.0,
                tax_rate: 18.0,
                line_total: 354.0,
                is_additional_charge: false,
            }],
            subtotal: 300.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            tax_amount: 54.0,
            total_amount: 354.0,
            paid_amount: 200.0,
            payment_method: "UPI".into(),
            bank_account_id: Some("NONEXISTENT-BANK".into()),
            notes: "".into(),
            reference: None,
            idempotency_key: None,
        },
    )
    .unwrap_err();
    assert!(err1.contains("bank account"));

    conn.execute(
        "UPDATE gst_settings SET is_enabled = 1, legal_name = 'Rollback Test Store', state_code = '27', state_name = 'Maharashtra' WHERE id = 1",
        [],
    )
    .unwrap();
    let err2 = create_gst_invoice_internal(
        &mut conn,
        CreateGstInvoicePayload {
            invoice_type: "SALE".into(),
            party_id: Some("p-rb".into()),
            party_name: "Buyer X".into(),
            customer_gstin: "".into(),
            place_of_supply: "27-Maharashtra".into(),
            pos_state_code: "27".into(),
            pos_state_name: "Maharashtra".into(),
            invoice_date: "2026-12-01".into(),
            due_date: "2026-12-01".into(),
            items: vec![CreateGstItemPayload {
                item_id: Some("it-rb".into()),
                item_name: "Filter Kit".into(),
                hsn_code: "8421".into(),
                quantity: 2.0,
                unit: "pcs".into(),
                rate: 100.0,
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
            subtotal: 200.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            cgst_amount: 18.0,
            sgst_amount: 18.0,
            igst_amount: 0.0,
            cess_amount: 0.0,
            round_off: 0.0,
            total_tax: 36.0,
            total_amount: 236.0,
            paid_amount: 100.0,
            payment_method: "UPI".into(),
            bank_account_id: Some("NONEXISTENT-BANK".into()),
            is_interstate: false,
            is_reverse_charge: false,
            eway_bill_no: None,
            vehicle_no: None,
            transporter_name: None,
            bill_reference_type: "New Ref".into(),
            notes: "".into(),
            reference: None,
            idempotency_key: None,
        },
    )
    .unwrap_err();
    assert!(err2.contains("bank account"));

    let inv_count: i64 = conn.query_row("SELECT COUNT(*) FROM invoices", [], |r| r.get(0)).unwrap();
    let stock: f64 = conn.query_row("SELECT stock_quantity FROM items WHERE id = 'it-rb'", [], |r| r.get(0)).unwrap();
    let bal: f64 = conn.query_row("SELECT current_balance FROM parties WHERE id = 'p-rb'", [], |r| r.get(0)).unwrap();
    assert_eq!(inv_count, 0);
    assert!((stock - 10.0).abs() < 1e-6);
    assert!(bal.abs() < 1e-6);
}

#[test]
fn atomic_loan_with_drawdown_and_lock_guard_work() {
    let db = DatabaseManager::in_memory().expect("in_memory");
    let mut conn = db.conn.lock().unwrap();

    // Locked session rejects privileged actions & complete_setup cannot be re-run to overwrite PIN
    complete_setup_internal(
        &conn,
        SetupPayload {
            username: "admin".into(),
            password: "4321".into(),
            recovery_code: "LYN-TEST-1234-5678".into(),
            business_name: "Demo Store".into(),
            tagline: None,
            currency_symbol: Some("₹".into()),
            currency_code: Some("INR".into()),
            gst_registered: true,
        },
    )
    .unwrap();
    let replay = complete_setup_internal(
        &conn,
        SetupPayload {
            username: "attacker".into(),
            password: "9999".into(),
            recovery_code: "LYN-EVIL-0000-0000".into(),
            business_name: "Evil".into(),
            tagline: None,
            currency_symbol: Some("₹".into()),
            currency_code: Some("INR".into()),
            gst_registered: true,
        },
    );
    assert!(replay.is_err());

    conn.execute("UPDATE app_auth SET is_locked = 1 WHERE id = 1", []).unwrap();
    assert!(ensure_app_unlocked(&conn).is_err());
    conn.execute("UPDATE app_auth SET is_locked = 0 WHERE id = 1", []).unwrap();
    assert!(ensure_app_unlocked(&conn).is_ok());

    // Bad bank account rolls back loan row too
    let fail = create_business_loan_with_drawdown_internal(
        &mut conn,
        CreateBusinessLoanPayload {
            loan_name: "Working Cap".into(),
            lender_name: "HDFC".into(),
            principal_amount: 50000.0,
            interest_rate: 11.0,
            monthly_emi: 2500.0,
            disbursed_date: "2026-12-01".into(),
            due_date: "2028-12-01".into(),
            notes: "".into(),
            account_type: "BANK".into(),
            bank_account_id: Some("MISSING-BANK".into()),
        },
    );
    assert!(fail.is_err());
    let loan_count: i64 = conn.query_row("SELECT COUNT(*) FROM business_loans", [], |r| r.get(0)).unwrap();
    assert_eq!(loan_count, 0);

    // Valid drawdown commits atomically
    let loan = create_business_loan_with_drawdown_internal(
        &mut conn,
        CreateBusinessLoanPayload {
            loan_name: "Working Cap".into(),
            lender_name: "HDFC".into(),
            principal_amount: 50000.0,
            interest_rate: 11.0,
            monthly_emi: 2500.0,
            disbursed_date: "2026-12-01".into(),
            due_date: "2028-12-01".into(),
            notes: "Initial test".into(),
            account_type: "CASH".into(),
            bank_account_id: None,
        },
    )
    .unwrap();
    assert_eq!(paisa(loan.current_balance), 5000000);
    let tx_count: i64 = conn.query_row("SELECT COUNT(*) FROM loan_transactions WHERE loan_id = ?1", [&loan.id], |r| r.get(0)).unwrap();
    assert_eq!(tx_count, 1);
}

#[test]
fn historical_tax_mode_and_no_tax_isolation_in_gst_reports() {
    let db = DatabaseManager::in_memory().expect("in_memory");
    let mut conn = db.conn.lock().unwrap();
    save_gst_settings_internal(
        &conn,
        GstSettings {
            is_enabled: true,
            gstin: "27AABCU9603R1ZN".into(),
            legal_name: "Store".into(),
            trade_name: "Store".into(),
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
        },
    )
    .unwrap();

    // 1. Create an EXCLUSIVE GST sale
    conn.execute(
        "UPDATE settings SET tax_mode = 'EXCLUSIVE', tax_preset = 'INDIA_GST', default_tax_rate = 18.0 WHERE id = 1",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO items (id, name, sku, barcode, category, unit, purchase_price, sale_price, stock_quantity, min_stock_alert, godown, tax_rate, created_at)
         VALUES ('it-hsn', 'Widget A', 'W-1', '', 'Goods', 'pcs', 50.0, 100.0, 20.0, 1.0, 'Main', 18.0, '2026-12-01T00:00:00Z')",
        [],
    )
    .unwrap();

    create_invoice_internal(
        &mut conn,
        InvoicePayload {
            invoice_type: "SALE".into(),
            party_id: None,
            party_name: "Walk-in".into(),
            invoice_date: "2026-12-01".into(),
            due_date: "2026-12-01".into(),
            items: vec![InvoiceItemPayload {
                item_id: Some("it-hsn".into()),
                item_name: "Widget A".into(),
                quantity: 1.0,
                unit: "pcs".into(),
                unit_price: 100.0,
                discount_percent: 0.0,
                tax_rate: 18.0,
                line_total: 100.0,
                is_additional_charge: false,
            }],
            subtotal: 100.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            tax_amount: 18.0,
            total_amount: 118.0,
            paid_amount: 118.0,
            payment_method: "CASH".into(),
            bank_account_id: None,
            notes: "".into(),
            reference: None,
            idempotency_key: None,
        },
    )
    .unwrap();

    // 2. Flip store settings to NO_TAX + INCLUSIVE and issue a zero-tax simple bill
    conn.execute(
        "UPDATE settings SET tax_mode = 'INCLUSIVE', tax_preset = 'NO_TAX', default_tax_rate = 0.0 WHERE id = 1",
        [],
    )
    .unwrap();
    create_invoice_internal(
        &mut conn,
        InvoicePayload {
            invoice_type: "SALE".into(),
            party_id: None,
            party_name: "Unregistered Cash Buyer".into(),
            invoice_date: "2026-12-02".into(),
            due_date: "2026-12-02".into(),
            items: vec![InvoiceItemPayload {
                item_id: Some("it-hsn".into()),
                item_name: "Widget A".into(),
                quantity: 1.0,
                unit: "pcs".into(),
                unit_price: 500.0,
                discount_percent: 0.0,
                tax_rate: 0.0,
                line_total: 500.0,
                is_additional_charge: false,
            }],
            subtotal: 500.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            tax_amount: 0.0,
            total_amount: 500.0,
            paid_amount: 500.0,
            payment_method: "CASH".into(),
            bank_account_id: None,
            notes: "".into(),
            reference: None,
            idempotency_key: None,
        },
    )
    .unwrap();

    let gstr1 = get_gstr1_report_internal(&conn, "2026-12-01", "2026-12-10").unwrap();
    let gstr3b = get_gstr3b_report_internal(&conn, "2026-12-01", "2026-12-10").unwrap();
    // Only the INR GST ₹100 + ₹18 invoice should be in GST Table 3.1(a); the NO_TAX ₹500 simple bill flows exclusively to Table 3.1(e)!
    assert_eq!(paisa(gstr1.total_taxable), 10000);
    assert_eq!(paisa(gstr1.ngsup_intrab2c), 50000);
    assert_eq!(paisa(gstr1.total_cgst + gstr1.total_sgst + gstr1.total_igst), 1800);
    assert_eq!(paisa(gstr3b.table31.outward_taxable_value), 10000);
    assert_eq!(paisa(gstr3b.table31.nil_exempt_taxable), 0);
    assert_eq!(paisa(gstr3b.table31.non_gst_taxable), 50000);
}
