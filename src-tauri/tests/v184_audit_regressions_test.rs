#![recursion_limit = "256"]

use lynterminal_lib::{commands::*, db::DatabaseManager, gst::*, models::*, printer::*};

fn setup_db() -> DatabaseManager {
    let db = DatabaseManager::in_memory().unwrap();
    db.conn
        .lock()
        .unwrap()
        .execute_batch(
            "UPDATE settings SET currency_code='INR', currency_symbol='₹', tax_mode='EXCLUSIVE', tax_preset='INDIA_GST', tax_name='GST' WHERE id=1;
             UPDATE gst_settings SET is_enabled=1, gstin='27AABCU9603R1ZM', legal_name='WinterShogun Demo', state_code='27', state_name='Maharashtra' WHERE id=1;
             INSERT INTO items (id,name,sku,category,unit,purchase_price,sale_price,stock_quantity,min_stock_alert,godown,size,brand,tax_rate,created_at)
             VALUES ('g1','Widget','','General','pcs',100,150,20,2,'Main','M','Acme',18,'2026-10-01'),
                    ('g2','Widget','','General','pcs',100,150,5,2,'Branch','L','Acme',18,'2026-10-01');
             INSERT INTO gst_items (item_id,hsn_code,is_service) VALUES ('g1','8471',0), ('g2','8471',0);
             INSERT INTO parties (id,name,party_type,phone,email,address,tax_number,opening_balance,current_balance,created_at)
             VALUES ('sup1','Vendor One','SUPPLIER','','','','27AABCU9603R1ZP',0,0,'2026-10-01'),
                    ('cust_b2c','Unreg Buyer','CUSTOMER','','','','',0,0,'2026-10-01'),
                    ('cust_b2b','Reg Buyer','CUSTOMER','','','','27AABCU9603R1ZQ',0,0,'2026-10-01');
             INSERT INTO gst_parties (party_id,gstin,state_code,state_name,credit_limit,credit_period_days,tally_ledger_group)
             VALUES ('sup1','27AABCU9603R1ZP','27','Maharashtra',0,30,'Sundry Creditors'),
                    ('cust_b2c','','27','Maharashtra',0,30,'Sundry Debtors'),
                    ('cust_b2b','27AABCU9603R1ZQ','27','Maharashtra',0,30,'Sundry Debtors');",
        )
        .unwrap();
    db
}

#[test]
fn multi_bill_supplier_payment_survives_first_bill_cancellation() {
    let db = setup_db();
    let mut conn = db.conn.lock().unwrap();

    let p1: InvoicePayload = serde_json::from_value(serde_json::json!({
        "invoice_type":"PURCHASE","party_id":"sup1","party_name":"Vendor One",
        "invoice_date":"2026-12-01","due_date":"2026-12-01",
        "subtotal":100,"discount_amount":0,"tax_amount":0,"total_amount":100,
        "paid_amount":0,"payment_method":"CREDIT","notes":"",
        "items":[{"item_id":"g1","item_name":"Widget","quantity":1,"unit":"pcs","unit_price":100,"discount_percent":0,"tax_rate":0,"line_total":100}]
    })).unwrap();
    let b1 = create_invoice_internal(&mut conn, p1).unwrap();

    let p2: InvoicePayload = serde_json::from_value(serde_json::json!({
        "invoice_type":"PURCHASE","party_id":"sup1","party_name":"Vendor One",
        "invoice_date":"2026-12-02","due_date":"2026-12-02",
        "subtotal":50,"discount_amount":0,"tax_amount":0,"total_amount":50,
        "paid_amount":0,"payment_method":"CREDIT","notes":"",
        "items":[{"item_id":"g1","item_name":"Widget","quantity":1,"unit":"pcs","unit_price":50,"discount_percent":0,"tax_rate":0,"line_total":50}]
    })).unwrap();
    let b2 = create_invoice_internal(&mut conn, p2).unwrap();

    pay_supplier_bill_internal(
        &mut conn,
        SupplierPaymentPayload {
            party_id: "sup1".into(),
            party_name: "Vendor One".into(),
            invoice_id: Some(b1.invoice.id.clone()),
            amount: 150.0,
            payment_method: "CASH".into(),
            payment_date: Some("2026-12-03".into()),
            reference: "SUP-150".into(),
            notes: "".into(),
            bank_account_id: None,
        },
    ).unwrap();

    void_or_delete_invoice_internal(&mut conn, b1.invoice.id, "CANCEL".into(), "Wrong bill".into()).unwrap();

    let b2_paid: f64 = conn.query_row("SELECT paid_amount FROM invoices WHERE id=?1", [&b2.invoice.id], |r| r.get(0)).unwrap();
    let b2_bs: i64 = conn.query_row("SELECT COUNT(*) FROM bill_settlements WHERE invoice_id=?1", [&b2.invoice.id], |r| r.get(0)).unwrap();
    assert!((b2_paid - 50.0).abs() < 0.01);
    assert_eq!(b2_bs, 1, "Bill B's settlement must not be cascade-deleted when Bill A is cancelled");
}

#[test]
fn purchase_return_with_debit_note_never_creates_fake_cash_refund() {
    let db = setup_db();
    let mut conn = db.conn.lock().unwrap();

    let pur: InvoicePayload = serde_json::from_value(serde_json::json!({
        "invoice_type":"PURCHASE","party_id":"sup1","party_name":"Vendor One",
        "invoice_date":"2026-12-01","due_date":"2026-12-01",
        "subtotal":100,"discount_amount":0,"tax_amount":0,"total_amount":100,
        "paid_amount":0,"payment_method":"CREDIT","notes":"",
        "items":[{"item_id":"g1","item_name":"Widget","quantity":2,"unit":"pcs","unit_price":50,"discount_percent":0,"tax_rate":0,"line_total":100}]
    })).unwrap();
    let inv = create_invoice_internal(&mut conn, pur).unwrap();

    let dn: PurchaseReturnPayload = serde_json::from_value(serde_json::json!({
        "party_id":"sup1","party_name":"Vendor One","return_date":"2026-12-02","reason":"Shortage","notes":"",
        "items":[{"item_id":"g1","item_name":"Widget","quantity":1,"unit":"pcs","unit_price":20,"discount_percent":0,"tax_rate":0,"line_total":20}]
    })).unwrap();
    create_purchase_return_internal(&mut conn, dn).unwrap();

    void_or_delete_invoice_internal(&mut conn, inv.invoice.id.clone(), "RETURN".into(), "Full return".into()).unwrap();

    let cash_refunds: i64 = conn.query_row(
        "SELECT COUNT(*) FROM payments WHERE invoice_id=?1 AND payment_type='IN'",
        [&inv.invoice.id],
        |r| r.get(0),
    ).unwrap();
    assert_eq!(cash_refunds, 0, "Debit note credit adjustment must not create a synthetic cash IN refund");
}

#[test]
fn gstr1_preserves_b2c_snapshot_and_b2b_b2c_hsn_split_and_series_ranges() {
    let db = setup_db();
    let mut conn = db.conn.lock().unwrap();

    let sale_b2c: CreateGstInvoicePayload = serde_json::from_value(serde_json::json!({
        "invoice_type":"SALE","party_id":"cust_b2c","party_name":"Unreg Buyer",
        "invoice_date":"2026-12-05","due_date":"2026-12-05",
        "subtotal":100,"discount_amount":0,"total_tax":18,"cgst_amount":9,"sgst_amount":9,"igst_amount":0,"cess_amount":0,"round_off":0,"total_amount":118,"paid_amount":118,
        "payment_method":"CASH","notes":"","reference":null,"place_of_supply":"27-Maharashtra","pos_state_code":"27","pos_state_name":"Maharashtra",
        "customer_gstin":"","is_interstate":false,"is_reverse_charge":false,"eway_bill_no":null,"vehicle_no":null,"transporter_name":null,"bill_reference_type":"New Ref",
        "items":[{"item_id":"g1","item_name":"Widget","hsn_code":"8471","quantity":1,"unit":"pcs","rate":100,"discount_amount":0,"taxable_amount":100,"tax_rate":18,"cgst_rate":9,"cgst_amount":9,"sgst_rate":9,"sgst_amount":9,"igst_rate":0,"igst_amount":0,"cess_rate":0,"cess_amount":0,"line_total":118}]
    })).unwrap();
    create_gst_invoice_internal(&mut conn, sale_b2c).unwrap();

    let sale_b2b: CreateGstInvoicePayload = serde_json::from_value(serde_json::json!({
        "invoice_type":"SALE","party_id":"cust_b2b","party_name":"Reg Buyer",
        "invoice_date":"2026-12-06","due_date":"2026-12-06",
        "subtotal":200,"discount_amount":0,"total_tax":36,"cgst_amount":18,"sgst_amount":18,"igst_amount":0,"cess_amount":0,"round_off":0,"total_amount":236,"paid_amount":236,
        "payment_method":"CASH","notes":"","reference":null,"place_of_supply":"27-Maharashtra","pos_state_code":"27","pos_state_name":"Maharashtra",
        "customer_gstin":"27AABCU9603R1ZQ","is_interstate":false,"is_reverse_charge":false,"eway_bill_no":null,"vehicle_no":null,"transporter_name":null,"bill_reference_type":"New Ref",
        "items":[{"item_id":"g1","item_name":"Widget","hsn_code":"8471","quantity":2,"unit":"pcs","rate":100,"discount_amount":0,"taxable_amount":200,"tax_rate":18,"cgst_rate":9,"cgst_amount":18,"sgst_rate":9,"sgst_amount":18,"igst_rate":0,"igst_amount":0,"cess_rate":0,"cess_amount":0,"line_total":236}]
    })).unwrap();
    create_gst_invoice_internal(&mut conn, sale_b2b).unwrap();

    // Edit cust_b2c GSTIN later -> already-issued B2C invoice must stay B2C!
    conn.execute("UPDATE gst_parties SET gstin='27AABCU9603R1ZZ' WHERE party_id='cust_b2c'", []).unwrap();

    let g1 = get_gstr1_report_internal(&conn, "2026-12-01", "2026-12-31").unwrap();
    assert_eq!(g1.b2b.len(), 1, "B2C snapshot must not become B2B after party edit");
    assert_eq!(g1.b2c_count(), 1);
    assert_eq!(g1.hsn_summary.len(), 2, "HSN summary must keep B2B and B2C separate");
}

trait Gstr1Helper { fn b2c_count(&self) -> usize; }
impl Gstr1Helper for Gstr1ReportData {
    fn b2c_count(&self) -> usize { self.b2cs.len() + self.b2cl.len() }
}

#[test]
fn godown_transfer_rejects_merging_different_sizes_and_credit_note_omits_due() {
    let db = setup_db();
    let mut conn = db.conn.lock().unwrap();

    transfer_godown_stock_internal(
        &mut conn,
        StockTransferPayload {
            item_id: "g1".into(),
            from_godown: "Main".into(),
            to_godown: "Branch".into(),
            quantity: 1.0,
            notes: "".into(),
        },
    ).unwrap();
    let branch_l_stock: f64 = conn.query_row("SELECT stock_quantity FROM items WHERE id='g2'", [], |r| r.get(0)).unwrap();
    assert!((branch_l_stock - 5.0).abs() < 0.001, "Size M transfer must not merge into Size L row");

    let settings = Settings { currency_symbol: "₹".into(), currency_code: "INR".into(), ..Settings::default() };
    let cn_payload = ReceiptPrintPayload {
        invoice_number: "CN-00001".into(), invoice_date: "2026-12-10".into(), invoice_type: "RETURN".into(),
        party_name: "Buyer".into(), payment_method: "CASH".into(),
        subtotal: 100.0, discount_amount: 0.0, gross_discount_amount: 0.0, discount_percent: 0.0,
        tax_amount: 18.0, round_off: 0.0, total_amount: 118.0, paid_amount: 0.0,
        items: vec![], gstin: None, notes: None, paper_width: Some("80mm".into()),
        open_drawer: Some(false), force_show_tax: false, tax_mode: None, tax_preset: None,
    };
    let receipt = String::from_utf8_lossy(&format_escpos_receipt(&settings, &cn_payload)).into_owned();
    assert!(receipt.contains("CREDIT NOTE / REFUND"));
    assert!(!receipt.contains("Balance Due:"));
}
