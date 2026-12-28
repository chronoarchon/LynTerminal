use lynterminal_lib::commands::{
    generate_native_invoice_pdf, get_invoice_detail_internal, update_invoice_details_internal,
};
use lynterminal_lib::db::DatabaseManager;
use lynterminal_lib::models::Settings;

#[test]
fn edits_and_reprints_preserve_the_original_sale() {
    let db = DatabaseManager::in_memory().unwrap();
    let mut conn = db.conn.lock().unwrap();
    conn.execute_batch(
        "INSERT INTO items (id, name, sku, category, unit, purchase_price, sale_price,
          stock_quantity, min_stock_alert, godown, created_at, brand, size)
         VALUES ('itm', 'Nut', 'N', 'Fasteners', 'pcs', 0, 10387, 9, 1, '', '', 'Atlas', '1 3/4');
         INSERT INTO invoices (id, invoice_number, invoice_type, party_name, invoice_date,
          due_date, subtotal, discount_amount, tax_amount, total_amount, paid_amount, status,
          payment_method, notes, created_at)
         VALUES ('i', 'INV-00001', 'SALE', 'Old', '2026-01-09', '2026-01-10', 10387, 0, 0,
                 10387, 10000, 'PARTIAL', 'Cash', '', '');
         INSERT INTO invoice_items (id, invoice_id, item_id, item_name, quantity, unit,
          unit_price, discount_percent, tax_rate, line_total)
         VALUES ('line', 'i', 'itm', 'Nut', 1, 'pcs', 10387, 0, 0, 10387);
         PRAGMA user_version = 183;",
    )
    .unwrap();
    DatabaseManager::init_schema_on_conn(&conn, None).unwrap();
    conn.execute("UPDATE items SET brand = 'Other' WHERE id = 'itm'", [])
        .unwrap();
    assert!(update_invoice_details_internal(&mut conn, "i", "Buyer", "2026-01-01", "").is_err());
    update_invoice_details_internal(&mut conn, "i", "Buyer", "2026-01-15", "Deliver").unwrap();
    let mut detail = get_invoice_detail_internal(&conn, "i").unwrap();
    assert_eq!(detail.invoice.party_name, "Buyer");
    assert_eq!(detail.invoice.due_date, "2026-01-15");
    assert_eq!(detail.invoice.notes, "Deliver");
    assert_eq!(detail.invoice.paid_amount, 10000.0);
    assert_eq!(detail.invoice.status, "PARTIAL");
    assert_eq!(detail.items[0].brand.as_deref(), Some("Atlas"));
    let settings = Settings {
        currency_symbol: "₹".into(),
        currency_code: "INR".into(),
        ..Settings::default()
    };
    detail.items.resize(34, detail.items[0].clone());
    let pdf = generate_native_invoice_pdf(&detail, &settings, "");
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("09/01/2026"));
    assert!(text.contains("Nut - Atlas - 1 3/4"));
    let totals = text
        .split("endstream")
        .find(|s| s.contains("Grand Total"))
        .unwrap();
    for expected in [
        "Rs.10,387.00",
        "Rs.10,000.00",
        "Balance Due:",
        "Rs.387.00",
        "AUTHORIZED SIGNATORY",
    ] {
        assert!(totals.contains(expected), "{expected}");
    }
    conn.execute(
        "UPDATE invoices SET status = 'CANCELLED' WHERE id = 'i'",
        [],
    )
    .unwrap();
    assert!(update_invoice_details_internal(&mut conn, "i", "Changed", "2026-01-16", "").is_err());
}
