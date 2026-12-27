use lynterminal_lib::commands::create_invoice_internal;
use lynterminal_lib::db::DatabaseManager;
use lynterminal_lib::models::{InvoiceItemPayload, InvoicePayload, ReceiptPrintLine, ReceiptPrintPayload, Settings};
use lynterminal_lib::printer::format_escpos_receipt;
use rusqlite::params;

#[test]
fn charge_marker_is_saved_and_legacy_job_charge_is_migrated() {
    let db = DatabaseManager::in_memory().unwrap();
    let mut conn = db.conn.lock().unwrap();
    let detail = create_invoice_internal(&mut conn, InvoicePayload {
        invoice_type: "SALE".into(),
        party_id: None,
        party_name: "Walk-in".into(),
        invoice_date: "2026-12-13".into(),
        due_date: "2026-12-13".into(),
        subtotal: 140.0,
        discount_amount: 0.0,
        gross_discount_amount: 0.0,
        discount_percent: 0.0,
        tax_amount: 0.0,
        total_amount: 140.0,
        paid_amount: 140.0,
        payment_method: "Cash".into(),
        notes: String::new(),
        reference: None,
        bank_account_id: None,
        items: vec![
            InvoiceItemPayload {
                item_id: None, item_name: "Bulb".into(), quantity: 2.0, unit: "PCS".into(),
                unit_price: 60.0, discount_percent: 0.0, tax_rate: 0.0, line_total: 120.0,
                is_additional_charge: false,
            },
            InvoiceItemPayload {
                item_id: None, item_name: "Delivery Charge".into(), quantity: 1.0, unit: "Job".into(),
                unit_price: 20.0, discount_percent: 0.0, tax_rate: 0.0, line_total: 20.0,
                is_additional_charge: true,
            },
        ],
        idempotency_key: None,
    }).unwrap();
    assert!(!detail.items[0].is_additional_charge);
    assert!(detail.items[1].is_additional_charge);

    // Simulate a v1.7.13 database, where Job charges existed without the marker.
    conn.execute("UPDATE invoice_items SET is_additional_charge = 0 WHERE invoice_id = ?1", params![detail.invoice.id]).unwrap();
    conn.execute_batch("PRAGMA user_version = 178;").unwrap();
    DatabaseManager::init_schema_on_conn(&conn, None).unwrap();
    let marker: i64 = conn.query_row(
        "SELECT is_additional_charge FROM invoice_items WHERE invoice_id = ?1 AND item_name = 'Delivery Charge'",
        params![detail.invoice.id], |row| row.get(0),
    ).unwrap();
    assert_eq!(marker, 1);
    let product_marker: i64 = conn.query_row(
        "SELECT is_additional_charge FROM invoice_items WHERE invoice_id = ?1 AND item_name = 'Bulb'",
        params![detail.invoice.id], |row| row.get(0),
    ).unwrap();
    assert_eq!(product_marker, 0);
}

#[test]
fn thermal_receipt_lists_charges_below_items_total() {
    let settings = Settings {
        tax_mode: "INCLUSIVE".into(),
        currency_code: "INR".into(),
        currency_symbol: "₹".into(),
        ..Settings::default()
    };
    let payload = ReceiptPrintPayload {
        invoice_number: "INV-00016".into(), invoice_date: "2026-12-13".into(),
        invoice_type: "SALE".into(), party_name: "Walk-in".into(), payment_method: "Cash".into(),
        subtotal: 144.07, discount_amount: 16.95, gross_discount_amount: 20.0,
        discount_percent: 11.76, tax_amount: 22.88, round_off: 0.0,
        total_amount: 150.0, paid_amount: 150.0,
        items: vec![
            ReceiptPrintLine { name: "10W Led Bulb".into(), quantity: 2.0, unit_price: 60.0,
                line_total: 120.0, tax_rate: Some(18.0), is_additional_charge: false },
            ReceiptPrintLine { name: "Delivery Charge".into(), quantity: 1.0, unit_price: 20.0,
                line_total: 20.0, tax_rate: Some(18.0), is_additional_charge: true },
            ReceiptPrintLine { name: "Service Charge".into(), quantity: 1.0, unit_price: 30.0,
                line_total: 30.0, tax_rate: Some(18.0), is_additional_charge: true },
        ],
        gstin: None, notes: None, paper_width: Some("80mm".into()), open_drawer: Some(false), force_show_tax: false, tax_mode: None, tax_preset: None,
        cgst_amount: None, sgst_amount: None, igst_amount: None, cess_amount: None, is_reverse_charge: false,
    };
    let output = String::from_utf8_lossy(&format_escpos_receipt(&settings, &payload)).into_owned();
    let totals_start = output.find("Items Total:").unwrap();
    assert!(output[..totals_start].contains("10W Led Bulb"));
    assert!(!output[..totals_start].contains("Delivery Charge"));
    assert!(output[totals_start..].contains("Delivery Charge"));
    assert!(output[totals_start..].contains("Service Charge"));
    assert!(output[totals_start..].contains("Rs.150.00"));
}
