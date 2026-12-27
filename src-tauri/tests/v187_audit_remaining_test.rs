use lynterminal_lib::commands::{
    create_invoice_internal, pay_salary_internal, record_payment_internal,
};
use lynterminal_lib::db::DatabaseManager;
use lynterminal_lib::models::{
    InvoiceItemPayload, InvoicePayload, PaySalaryPayload, Payment, ReceiptPrintLine,
    ReceiptPrintPayload,
};
use lynterminal_lib::printer::{contains_unsupported_script, format_escpos_receipt};

fn make_db() -> DatabaseManager {
    DatabaseManager::in_memory().unwrap()
}

#[test]
fn h7_idempotent_invoice_and_salary_replay_once() {
    let db = make_db();
    let mut conn = db.conn.lock().unwrap();
    conn.execute(
        "INSERT INTO items (id, name, sku, barcode, category, unit, purchase_price, sale_price, tax_rate, stock_quantity, min_stock_alert, godown, created_at)
         VALUES ('it-1', 'Cable', 'CBL-1', 'CBL-1', 'Electrical', 'MTR', 80.0, 150.0, 0.0, 10.0, 1.0, 'Main', '2026-12-26T00:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO employees (id, name, role, phone, email, monthly_salary, salary_type, status, joining_date, notes, created_at)
         VALUES ('emp-1', 'Raju', 'Electrician', '9999999999', '', 15000.0, 'MONTHLY', 'ACTIVE', '2026-01-01', '', '2026-01-01T00:00:00Z')",
        [],
    )
    .unwrap();

    // Replay same invoice idempotency_key twice
    let inv_payload = InvoicePayload {
        invoice_type: "SALE".into(),
        party_id: None,
        party_name: "Walk-in".into(),
        invoice_date: "2026-12-26".into(),
        due_date: "2026-12-26".into(),
        subtotal: 300.0,
        discount_amount: 0.0,
        gross_discount_amount: 0.0,
        discount_percent: 0.0,
        tax_amount: 0.0,
        total_amount: 300.0,
        paid_amount: 300.0,
        payment_method: "CASH".into(),
        notes: "".into(),
        reference: None,
        bank_account_id: None,
        idempotency_key: Some("inv-replay-key-001".into()),
        items: vec![InvoiceItemPayload {
            item_id: Some("it-1".into()),
            item_name: "Cable".into(),
            quantity: 2.0,
            unit: "MTR".into(),
            unit_price: 150.0,
            discount_percent: 0.0,
            tax_rate: 0.0,
            line_total: 300.0,
            is_additional_charge: false,
        }],
    };
    let first_inv = create_invoice_internal(&mut conn, inv_payload.clone()).unwrap();
    let replay_inv = create_invoice_internal(&mut conn, inv_payload).unwrap();
    assert_eq!(first_inv.invoice.id, replay_inv.invoice.id);
    let inv_count: i64 = conn.query_row("SELECT COUNT(*) FROM invoices", [], |r| r.get(0)).unwrap();
    let stock: f64 = conn.query_row("SELECT stock_quantity FROM items WHERE id='it-1'", [], |r| r.get(0)).unwrap();
    assert_eq!(inv_count, 1);
    assert!((stock - 8.0).abs() < 0.001);

    // Replay same salary idempotency_key twice
    let sal_payload = PaySalaryPayload {
        employee_id: "emp-1".into(),
        amount: 5000.0,
        payment_source: "CASH".into(),
        bank_account_id: None,
        payment_date: "2026-12-26".into(),
        for_month: "2026-12".into(),
        days_present: 26.0,
        bonus: 0.0,
        deductions: 0.0,
        reference: "".into(),
        notes: "Dec salary".into(),
        idempotency_key: Some("sal-replay-key-001".into()),
    };
    let first_sal = pay_salary_internal(&mut conn, sal_payload.clone()).unwrap();
    let replay_sal = pay_salary_internal(&mut conn, sal_payload).unwrap();
    assert_eq!(first_sal.id, replay_sal.id);
    let sal_count: i64 = conn.query_row("SELECT COUNT(*) FROM salary_payments", [], |r| r.get(0)).unwrap();
    assert_eq!(sal_count, 1);
}

#[test]
fn h3_purchase_updates_cost_and_h6_rolls_back_failed_settlement() {
    let db = make_db();
    let mut conn = db.conn.lock().unwrap();
    conn.execute(
        "INSERT INTO items (id, name, sku, barcode, category, unit, purchase_price, sale_price, tax_rate, stock_quantity, min_stock_alert, godown, created_at)
         VALUES ('it-w', 'Wire', 'WR-1', 'WR-1', 'Electrical', 'COIL', 80.0, 150.0, 0.0, 0.0, 1.0, 'Main', '2026-12-26T00:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO parties (id, name, phone, email, address, party_type, tax_number, opening_balance, current_balance, created_at)
         VALUES ('p-1', 'Buyer', '8888888888', '', '', 'CUSTOMER', '', 0.0, 100.0, '2026-12-26T00:00:00Z')",
        [],
    )
    .unwrap();

    // H3: receive 10 units at Rs. 120 when catalog cost was Rs. 80 and stock was 0
    create_invoice_internal(
        &mut conn,
        InvoicePayload {
            invoice_type: "PURCHASE".into(),
            party_id: None,
            party_name: "Supplier".into(),
            invoice_date: "2026-12-26".into(),
            due_date: "2026-12-26".into(),
            subtotal: 1200.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            tax_amount: 0.0,
            total_amount: 1200.0,
            paid_amount: 1200.0,
            payment_method: "CASH".into(),
            notes: "".into(),
            reference: None,
            bank_account_id: None,
            idempotency_key: None,
            items: vec![InvoiceItemPayload {
                item_id: Some("it-w".into()),
                item_name: "Wire".into(),
                quantity: 10.0,
                unit: "COIL".into(),
                unit_price: 120.0,
                discount_percent: 0.0,
                tax_rate: 0.0,
                line_total: 1200.0,
                is_additional_charge: false,
            }],
        },
    )
    .unwrap();
    let (qty, cost): (f64, f64) = conn
        .query_row("SELECT stock_quantity, purchase_price FROM items WHERE id='it-w'", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert!((qty - 10.0).abs() < 0.001);
    assert!((cost - 120.0).abs() < 0.001);

    // H6: trigger blocks settlement insert; entire payment MUST roll back
    conn.execute(
        "INSERT INTO invoices (id, invoice_number, invoice_type, party_id, party_name, invoice_date, due_date, subtotal, discount_amount, tax_amount, total_amount, paid_amount, status, payment_method, notes, created_at)
         VALUES ('inv-h6', 'INV-00999', 'SALE', 'p-1', 'Buyer', '2026-12-26', '2026-12-26', 100.0, 0.0, 0.0, 100.0, 0.0, 'PENDING', 'CREDIT', '', '2026-12-26T00:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute_batch(
        "CREATE TRIGGER block_settlement BEFORE INSERT ON bill_settlements
         BEGIN SELECT RAISE(ABORT, 'simulated failure'); END;"
    )
    .unwrap();
    let res = record_payment_internal(
        &mut conn,
        Payment {
            id: "pay-h6".into(),
            invoice_id: None,
            party_id: "p-1".into(),
            party_name: "Buyer".into(),
            amount: 100.0,
            payment_type: "IN".into(),
            payment_method: "CASH".into(),
            payment_date: "2026-12-26".into(),
            reference: "".into(),
            notes: "".into(),
            bank_account_id: None,
        },
    );
    assert!(res.is_err());
    let pay_count: i64 = conn.query_row("SELECT COUNT(*) FROM payments WHERE id='pay-h6'", [], |r| r.get(0)).unwrap();
    let paid_amt: f64 = conn.query_row("SELECT paid_amount FROM invoices WHERE id='inv-h6'", [], |r| r.get(0)).unwrap();
    assert_eq!(pay_count, 0);
    assert!((paid_amt - 0.0).abs() < 0.001);
}

#[test]
fn m4_unicode_detection_and_m5_gst_thermal_heads() {
    assert!(!contains_unsupported_script("Wire 2.5mm ₹120 — Copper"));
    assert!(contains_unsupported_script("தமிழ் கேபிள்"));
    assert!(contains_unsupported_script("ಕನ್ನಡ ವೈರ್"));
    assert!(contains_unsupported_script("तांबे का तार"));

    let db = make_db();
    let conn = db.conn.lock().unwrap();
    let settings = lynterminal_lib::commands::get_settings_internal(&conn).unwrap();

    let intra = String::from_utf8_lossy(&format_escpos_receipt(
        &settings,
        &ReceiptPrintPayload {
            invoice_number: "GST-001".into(),
            invoice_date: "2026-12-26".into(),
            invoice_type: "SALE".into(),
            party_name: "Buyer".into(),
            payment_method: "CASH".into(),
            subtotal: 1000.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            tax_amount: 180.0,
            round_off: 0.0,
            total_amount: 1180.0,
            paid_amount: 1180.0,
            gstin: Some("29ABCDE1234F1Z5".into()),
            notes: None,
            paper_width: Some("80mm".into()),
            open_drawer: Some(false),
            force_show_tax: true,
            tax_mode: Some("EXCLUSIVE".into()),
            tax_preset: Some("INDIA_GST".into()),
            cgst_amount: Some(90.0),
            sgst_amount: Some(90.0),
            igst_amount: Some(0.0),
            cess_amount: Some(0.0),
            is_reverse_charge: false,
            items: vec![ReceiptPrintLine {
                name: "Wire".into(),
                quantity: 1.0,
                unit_price: 1000.0,
                line_total: 1000.0,
                tax_rate: Some(18.0),
                is_additional_charge: false,
            }],
        },
    ))
    .to_string();
    assert!(intra.contains("CGST:"));
    assert!(intra.contains("SGST:"));
    assert!(!intra.contains("IGST:"));

    let inter = String::from_utf8_lossy(&format_escpos_receipt(
        &settings,
        &ReceiptPrintPayload {
            invoice_number: "GST-002".into(),
            invoice_date: "2026-12-26".into(),
            invoice_type: "SALE".into(),
            party_name: "Interstate Buyer".into(),
            payment_method: "CASH".into(),
            subtotal: 1000.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            tax_amount: 180.0,
            round_off: 0.0,
            total_amount: 1180.0,
            paid_amount: 1180.0,
            gstin: Some("29ABCDE1234F1Z5".into()),
            notes: None,
            paper_width: Some("58mm".into()),
            open_drawer: Some(false),
            force_show_tax: true,
            tax_mode: Some("EXCLUSIVE".into()),
            tax_preset: Some("INDIA_GST".into()),
            cgst_amount: Some(0.0),
            sgst_amount: Some(0.0),
            igst_amount: Some(180.0),
            cess_amount: Some(0.0),
            is_reverse_charge: true,
            items: vec![ReceiptPrintLine {
                name: "Wire".into(),
                quantity: 1.0,
                unit_price: 1000.0,
                line_total: 1000.0,
                tax_rate: Some(18.0),
                is_additional_charge: false,
            }],
        },
    ))
    .to_string();
    assert!(inter.contains("IGST:"));
    assert!(inter.contains("Reverse Charge:"));
    assert!(!inter.contains("CGST:"));
}
