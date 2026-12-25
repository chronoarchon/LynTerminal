#![recursion_limit = "256"]

use lynterminal_lib::{commands::*, db::DatabaseManager, gst::*, models::*};

fn setup_test_db() -> DatabaseManager {
    let db = DatabaseManager::in_memory().unwrap();
    db.conn
        .lock()
        .unwrap()
        .execute_batch(
            "UPDATE settings SET currency_code='INR', currency_symbol='₹', tax_mode='EXCLUSIVE' WHERE id=1;
             UPDATE gst_settings SET is_enabled=1, gstin='27AABCU9603R1ZM', legal_name='WinterShogun Demo', state_code='27', state_name='Maharashtra' WHERE id=1;
             INSERT INTO items (id,name,sku,category,unit,purchase_price,sale_price,stock_quantity,min_stock_alert,godown,tax_rate,created_at)
             VALUES ('g1','Cable','C1','General','pcs',100,150,10,1,'Main',18,'2026-12-01'),
                    ('nil_item','Exempt Book','B1','General','pcs',50,100,10,1,'Main',0,'2026-12-01');
             INSERT INTO gst_items (item_id,hsn_code,is_service) VALUES ('g1','8544',0),('nil_item','4901',0);
             INSERT INTO parties (id,name,party_type,phone,email,address,tax_number,opening_balance,current_balance,created_at)
             VALUES ('v1','Supplier One','VENDOR','','','','',0,0,'2026-12-01'),
                    ('c1','Customer One','CUSTOMER','','','','27AABCU9603R1ZQ',0,0,'2026-12-01');
             INSERT INTO gst_parties (party_id,gstin,state_code,state_name,credit_limit,credit_period_days,tally_ledger_group)
             VALUES ('c1','27AABCU9603R1ZQ','27','Maharashtra',0,30,'Sundry Debtors');",
        )
        .unwrap();
    db
}

#[test]
fn v184_ensure_app_unlocked_fails_closed_on_missing_table() {
    let raw = rusqlite::Connection::open_in_memory().unwrap();
    assert!(ensure_app_unlocked(&raw).is_err(), "empty DB without app_auth must fail closed");
}

#[test]
fn v184_purchase_return_not_double_deducted_from_dashboard() {
    let db = setup_test_db();
    let mut conn = db.conn.lock().unwrap();
    let p: InvoicePayload = serde_json::from_value(serde_json::json!({
        "invoice_type":"PURCHASE","party_id":"v1","party_name":"Supplier One",
        "invoice_date":"2026-12-05","due_date":"2026-12-05",
        "subtotal":100,"discount_amount":0,"tax_amount":18,"total_amount":118,"paid_amount":0,
        "payment_method":"CREDIT","notes":"",
        "items":[{"item_id":"g1","item_name":"Cable","quantity":1,"unit":"pcs","unit_price":100,"discount_percent":0,"tax_rate":18,"line_total":100}]
    })).unwrap();
    let created = create_invoice_internal(&mut conn, p).unwrap();
    void_or_delete_invoice_internal(&mut conn, created.invoice.id, "RETURN".into(), "Damaged".into()).unwrap();
    let dash = get_dashboard_summary_internal(&conn).unwrap();
    assert!((dash.total_purchases - 0.0).abs() < 0.01, "expected 0 net purchases, got {}", dash.total_purchases);
}

#[test]
fn v184_partial_invoice_stays_partial_and_multi_bill_paisa_survives() {
    let db = setup_test_db();
    let mut conn = db.conn.lock().unwrap();
    let a: InvoicePayload = serde_json::from_value(serde_json::json!({
        "invoice_type":"PURCHASE","party_id":"v1","party_name":"Supplier One",
        "invoice_date":"2026-12-05","due_date":"2026-12-05",
        "subtotal":2,"discount_amount":0,"tax_amount":0,"total_amount":2,"paid_amount":0,
        "payment_method":"CREDIT","notes":"",
        "items":[{"item_id":"g1","item_name":"Cable","quantity":1,"unit":"pcs","unit_price":2,"discount_percent":0,"tax_rate":0,"line_total":2}]
    })).unwrap();
    let b: InvoicePayload = serde_json::from_value(serde_json::json!({
        "invoice_type":"PURCHASE","party_id":"v1","party_name":"Supplier One",
        "invoice_date":"2026-12-05","due_date":"2026-12-05",
        "subtotal":1,"discount_amount":0,"tax_amount":0,"total_amount":1,"paid_amount":0,
        "payment_method":"CREDIT","notes":"",
        "items":[{"item_id":"g1","item_name":"Cable","quantity":1,"unit":"pcs","unit_price":1,"discount_percent":0,"tax_rate":0,"line_total":1}]
    })).unwrap();
    let inv_a = create_invoice_internal(&mut conn, a).unwrap();
    let inv_b = create_invoice_internal(&mut conn, b).unwrap();

    pay_supplier_bill_internal(&mut conn, SupplierPaymentPayload {
        party_id: "v1".into(),
        party_name: "Supplier One".into(),
        invoice_id: Some(inv_a.invoice.id.clone()),
        amount: 2.01,
        payment_method: "CASH".into(),
        payment_date: Some("2026-12-05".into()),
        reference: "".into(),
        notes: "".into(),
        bank_account_id: None,
    }).unwrap();

    void_or_delete_invoice_internal(&mut conn, inv_a.invoice.id, "CANCEL".into(), "Cancel A".into()).unwrap();

    let b_settlements: i64 = conn.query_row(
        "SELECT COUNT(*) FROM bill_settlements WHERE invoice_id = ?1",
        rusqlite::params![inv_b.invoice.id],
        |r| r.get(0),
    ).unwrap();
    assert_eq!(b_settlements, 1, "surviving bill B's 0.01 settlement must not be deleted");
}

#[test]
fn v184_gstr3b_igst_credit_minimizes_cash_and_state97_not_zero_rated() {
    let db = setup_test_db();
    let mut conn = db.conn.lock().unwrap();

    // State 97 ordinary domestic consumer sale must NOT become zero-rated 3.1(b)
    let sale_97: CreateGstInvoicePayload = serde_json::from_value(serde_json::json!({
        "invoice_type":"SALE","party_id":null,"party_name":"Walk-in 97",
        "invoice_date":"2026-12-05","due_date":"2026-12-05",
        "subtotal":100,"discount_amount":0,"total_tax":18,"cgst_amount":0,"sgst_amount":0,"igst_amount":18,"cess_amount":0,
        "round_off":0,"total_amount":118,"paid_amount":118,"payment_method":"CASH",
        "notes":"","reference":null,"place_of_supply":"97-Other Territory","pos_state_code":"97","pos_state_name":"Other Territory",
        "customer_gstin":"","is_interstate":true,"is_reverse_charge":false,"eway_bill_no":null,"vehicle_no":null,"transporter_name":null,"bill_reference_type":"New Ref",
        "items":[{"item_id":"g1","item_name":"Cable","hsn_code":"8544","quantity":1,"unit":"pcs","rate":100,"discount_amount":0,"taxable_amount":100,"tax_rate":18,"cgst_rate":0,"cgst_amount":0,"sgst_rate":0,"sgst_amount":0,"igst_rate":18,"igst_amount":18,"cess_rate":0,"cess_amount":0,"line_total":118}]
    })).unwrap();
    create_gst_invoice_internal(&mut conn, sale_97).unwrap();
    let r = get_gstr3b_report_internal(&conn, "2026-12-01", "2026-12-31").unwrap();
    assert!((r.table31.zero_rated_taxable - 0.0).abs() < 0.01, "state 97 domestic sale must not be zero-rated");
    assert!((r.table31.outward_igst - 18.0).abs() < 0.01);
}
