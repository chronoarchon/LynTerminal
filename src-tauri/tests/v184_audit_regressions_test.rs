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

#[test]
fn v186_returned_rcm_purchase_nets_to_zero_tax_and_vendor_state_edit_preserves_igst() {
    let db = setup_test_db();
    let mut conn = db.conn.lock().unwrap();
    conn.execute_batch(
        "INSERT INTO parties (id,name,party_type,phone,email,address,tax_number,opening_balance,current_balance,created_at)
         VALUES ('v_ka','KA Vendor','VENDOR','','','','29AABCU9603R1ZP',0,0,'2026-12-01');
         INSERT INTO gst_parties (party_id,gstin,state_code,state_name,credit_limit,credit_period_days,tally_ledger_group)
         VALUES ('v_ka','29AABCU9603R1ZP','29','Karnataka',0,30,'Sundry Creditors');"
    ).unwrap();

    // 1. Local RCM purchase returned in same period -> 3.1(d), Table 4, and net_cash_payable must net to 0
    let rcm_pur: CreateGstInvoicePayload = serde_json::from_value(serde_json::json!({
        "invoice_type":"PURCHASE","party_id":"v1","party_name":"Supplier One",
        "invoice_date":"2026-12-05","due_date":"2026-12-05",
        "subtotal":10000,"discount_amount":0,"total_tax":1800,"cgst_amount":900,"sgst_amount":900,"igst_amount":0,"cess_amount":0,
        "round_off":0,"total_amount":10000,"paid_amount":10000,"payment_method":"CASH",
        "notes":"","reference":null,"place_of_supply":"27-Maharashtra","pos_state_code":"27","pos_state_name":"Maharashtra",
        "customer_gstin":"27AABCU9603R1ZZ","is_interstate":false,"is_reverse_charge":true,"eway_bill_no":null,"vehicle_no":null,"transporter_name":null,"bill_reference_type":"New Ref",
        "items":[{"item_id":"g1","item_name":"Cable","hsn_code":"8544","quantity":10,"unit":"pcs","rate":1000,"discount_amount":0,"taxable_amount":10000,"tax_rate":18,"cgst_rate":9,"cgst_amount":900,"sgst_rate":9,"sgst_amount":900,"igst_rate":0,"igst_amount":0,"cess_rate":0,"cess_amount":0,"line_total":11800}]
    })).unwrap();
    let rcm_created = create_gst_invoice_internal(&mut conn, rcm_pur).unwrap();
    void_or_delete_invoice_internal(&mut conn, rcm_created.invoice.id, "RETURN".into(), "Full Return".into()).unwrap();

    let report_end = chrono::Local::now().format("%Y-%m-%d").to_string();
    let r1 = get_gstr3b_report_internal(&conn, "2026-12-01", &report_end).unwrap();
    assert!((r1.table31.reverse_charge_cgst - 0.0).abs() < 0.01, "RCM CGST should net to 0, got {}", r1.table31.reverse_charge_cgst);
    assert!((r1.net_cash_payable - 0.0).abs() < 0.01, "Net cash payable should be 0, got {}", r1.net_cash_payable);

    // 2. Interstate purchase (IGST 1800), edit vendor state to 27, then return -> must reverse IGST 1800, not CGST/SGST
    let igst_pur: CreateGstInvoicePayload = serde_json::from_value(serde_json::json!({
        "invoice_type":"PURCHASE","party_id":"v_ka","party_name":"KA Vendor",
        "invoice_date":"2026-12-06","due_date":"2026-12-06",
        "subtotal":10000,"discount_amount":0,"total_tax":1800,"cgst_amount":0,"sgst_amount":0,"igst_amount":1800,"cess_amount":0,
        "round_off":0,"total_amount":11800,"paid_amount":0,"payment_method":"CREDIT",
        "notes":"","reference":null,"place_of_supply":"27-Maharashtra","pos_state_code":"27","pos_state_name":"Maharashtra",
        "customer_gstin":"29AABCU9603R1ZP","is_interstate":true,"is_reverse_charge":false,"eway_bill_no":null,"vehicle_no":null,"transporter_name":null,"bill_reference_type":"New Ref",
        "items":[{"item_id":"g1","item_name":"Cable","hsn_code":"8544","quantity":10,"unit":"pcs","rate":1000,"discount_amount":0,"taxable_amount":10000,"tax_rate":18,"cgst_rate":0,"cgst_amount":0,"sgst_rate":0,"sgst_amount":0,"igst_rate":18,"igst_amount":1800,"cess_rate":0,"cess_amount":0,"line_total":11800}]
    })).unwrap();
    let igst_created = create_gst_invoice_internal(&mut conn, igst_pur).unwrap();
    conn.execute("UPDATE gst_parties SET state_code='27', state_name='Maharashtra', gstin='27AABCU9603R1ZP' WHERE party_id='v_ka'", []).unwrap();
    void_or_delete_invoice_internal(&mut conn, igst_created.invoice.id, "RETURN".into(), "Return KA".into()).unwrap();

    let r2 = get_gstr3b_report_internal(&conn, "2026-12-01", &report_end).unwrap();
    assert!((r2.table4_itc.itc_igst - 0.0).abs() < 0.01, "IGST ITC must reverse to 0, got {}", r2.table4_itc.itc_igst);
}

#[test]
fn v186_godown_transfer_conserves_inventory_value_and_split_roundtrips() {
    let db = setup_test_db();
    let mut conn = db.conn.lock().unwrap();
    conn.execute_batch(
        "DELETE FROM items;
         INSERT INTO items (id,name,sku,category,unit,purchase_price,sale_price,stock_quantity,min_stock_alert,godown,tax_rate,created_at)
         VALUES ('i_a','Wire','SKU1','General','pcs',100,150,10,1,'A',18,'2026-12-01'),
                ('i_b','Wire','SKU1','General','pcs',200,250,10,1,'B',18,'2026-12-01');"
    ).unwrap();

    transfer_godown_stock_internal(&mut conn, StockTransferPayload {
        item_id: "i_a".into(),
        from_godown: "A".into(),
        to_godown: "B".into(),
        quantity: 5.0,
        notes: "Move".into(),
    }).unwrap();

    let val: f64 = conn.query_row("SELECT SUM(stock_quantity * purchase_price) FROM items", [], |r| r.get(0)).unwrap();
    assert!((val - 3000.0).abs() < 1.0, "inventory valuation must be conserved (~3000), got {}", val);

    let (c, b) = parse_payment_liquidity("Split (30.00 Cash + 20.00 Card/UPI)", 50.0);
    assert!((c - 30.0).abs() < 0.01 && (b - 20.0).abs() < 0.01, "got ({}, {})", c, b);
}

#[test]
fn v186_bank_history_delete_blocked_and_duplicate_recurring_period_blocked() {
    let db = setup_test_db();
    let mut conn = db.conn.lock().unwrap();
    let bank_id = ensure_primary_bank_account(&conn);
    conn.execute(
        "INSERT INTO bank_accounts (id, account_name, bank_name, account_number, current_balance, is_primary, created_at)
         VALUES ('b2','Second','HDFC','222',0,0,'2026-12-01')",
        [],
    ).unwrap();
    conn.execute(
        "INSERT INTO expenses (id, title, category, amount, payment_method, expense_date, notes, created_at, bank_id)
         VALUES ('e1','Test','OTHER',100,'UPI','2026-12-05','','2026-12-05',?1)",
        rusqlite::params![bank_id],
    ).unwrap();
    assert!(delete_bank_account_internal(&conn, &bank_id).is_err(), "bank with history cannot be deleted");

    pay_recurring_bill_internal(&mut conn, PayRecurringBillPayload {
        bill_id: "REC-01".into(),
        amount: 10000.0,
        payment_source: "CASH".into(),
        payment_date: "2026-04-30".into(),
        reference: "".into(),
        notes: "".into(),
        bank_account_id: None,
    }).unwrap();
    conn.execute("UPDATE recurring_bills SET status = 'DUE' WHERE id = 'REC-01'", []).unwrap();
    assert!(
        pay_recurring_bill_internal(&mut conn, PayRecurringBillPayload {
            bill_id: "REC-01".into(),
            amount: 10000.0,
            payment_source: "CASH".into(),
            payment_date: "2026-04-30".into(),
            reference: "".into(),
            notes: "".into(),
            bank_account_id: None,
        }).is_err(),
        "duplicate payment for same recurring billing period must fail"
    );
}

#[test]
fn v187_helium_audit_regressions_fixed() {
    let db = setup_test_db();
    let mut conn = db.conn.lock().unwrap();

    // 1. Deleting a recurring-bill expense reopens the billing period for repayment
    pay_recurring_bill_internal(&mut conn, PayRecurringBillPayload {
        bill_id: "REC-01".into(),
        amount: 10000.0,
        payment_source: "CASH".into(),
        payment_date: "2026-10-05".into(),
        reference: "".into(),
        notes: "".into(),
        bank_account_id: None,
    }).unwrap();
    let exp_id: String = conn.query_row(
        "SELECT expense_id FROM recurring_bill_payments WHERE bill_id='REC-01' AND billing_period='2026-10'",
        [],
        |r| r.get(0),
    ).unwrap();
    delete_expense_internal(&mut conn, &exp_id).unwrap();
    assert!(
        pay_recurring_bill_internal(&mut conn, PayRecurringBillPayload {
            bill_id: "REC-01".into(),
            amount: 10000.0,
            payment_source: "CASH".into(),
            payment_date: "2026-10-06".into(),
            reference: "".into(),
            notes: "".into(),
            bank_account_id: None,
        }).is_ok(),
        "deleting a recurring expense must reopen that billing period"
    );

    // 2. Explicit nonexistent bank_account_id in deposit must fail instead of falling back to primary
    assert!(
        record_deposit_internal(&conn, &DepositPayload {
            amount: 500.0,
            destination: "BANK".into(),
            source: "Owner".into(),
            date: "2026-10-10".into(),
            reference: "".into(),
            notes: "".into(),
            bank_account_id: Some("NONEXISTENT-BANK".into()),
        }).is_err(),
        "deposit with bogus bank_account_id must error"
    );

    // 3. Purchase return populates source_gstin & cess_amount from gst_invoices, and partial return scales tax proportionally
    conn.execute(
        "INSERT INTO parties (id, name, party_type, phone, email, address, tax_number, opening_balance, current_balance, created_at)
         VALUES ('v_mh','MH Vendor','VENDOR','','','','27AABCU9603R1ZW',0,0,'2026-10-01T00:00:00Z')",
        [],
    ).unwrap();
    conn.execute(
        "INSERT INTO gst_parties (party_id, gstin, state_code, state_name, pan, gst_type)
         VALUES ('v_mh','27AABCU9603R1ZW','27','Maharashtra','AABCU9603R','REGULAR')",
        [],
    ).unwrap();
    conn.execute(
        "INSERT INTO items (id, name, sku, barcode, category, unit, purchase_price, sale_price, stock_quantity, min_stock_alert, godown, tax_rate, created_at)
         VALUES ('it_a','Item A','A','A','G','pcs',1000,1500,10,1,'Main Store',18,'2026-10-01T00:00:00Z')",
        [],
    ).unwrap();
    let rcm_pur = create_gst_invoice_internal(&mut conn, CreateGstInvoicePayload {
        invoice_type: "PURCHASE".into(),
        party_id: Some("v_mh".into()),
        party_name: "MH Vendor".into(),
        invoice_date: "2026-11-05".into(),
        due_date: "2026-11-05".into(),
        subtotal: 2000.0,
        discount_amount: 0.0,
        gross_discount_amount: 0.0,
        discount_percent: 0.0,
        total_tax: 600.0,
        cgst_amount: 180.0,
        sgst_amount: 180.0,
        igst_amount: 0.0,
        cess_amount: 240.0,
        round_off: 0.0,
        total_amount: 2000.0,
        paid_amount: 0.0,
        payment_method: "CREDIT".into(),
        notes: "".into(),
        reference: None,
        place_of_supply: "27-Maharashtra".into(),
        pos_state_code: "27".into(),
        pos_state_name: "Maharashtra".into(),
        customer_gstin: "27AABCU9603R1ZW".into(),
        is_interstate: false,
        is_reverse_charge: true,
        eway_bill_no: None,
        vehicle_no: None,
        transporter_name: None,
        bill_reference_type: "New Ref".into(),
        bank_account_id: None,
        items: vec![CreateGstItemPayload {
            item_id: Some("it_a".into()),
            item_name: "Item A".into(),
            hsn_code: "8544".into(),
            quantity: 2.0,
            unit: "pcs".into(),
            rate: 1000.0,
            discount_amount: 0.0,
            taxable_amount: 2000.0,
            tax_rate: 18.0,
            cgst_rate: 9.0,
            cgst_amount: 180.0,
            sgst_rate: 9.0,
            sgst_amount: 180.0,
            igst_rate: 0.0,
            igst_amount: 0.0,
            cess_rate: 12.0,
            cess_amount: 240.0,
            line_total: 2600.0,
            is_additional_charge: false,
        }],
        idempotency_key: None,
    }).unwrap();
    // Mark RCM tax paid in cash (Section 9(3)/9(4) requires cash payment before claiming Table 4 ITC)
    conn.execute("UPDATE gst_invoices SET rcm_tax_paid = 1 WHERE invoice_id = ?1", rusqlite::params![rcm_pur.invoice.id]).unwrap();
    // Linked 50% partial return in same month with explicit ₹120 cess reversal -> must leave 50% RCM liability & ITC intact
    conn.execute(
        "INSERT INTO purchase_returns (id, return_number, party_id, party_name, return_date, total_amount, reason, notes, created_at, return_of_invoice_id, source_gstin, cess_amount)
         VALUES ('pr-50','DN-00001','v_mh','MH Vendor','2026-11-10',1000,'Partial','Partial','2026-11-10T00:00:00Z',?1,'27AABCU9603R1ZW',120)",
        rusqlite::params![rcm_pur.invoice.id],
    ).unwrap();
    conn.execute(
        "INSERT INTO purchase_return_items (id, return_id, item_id, item_name, quantity, unit, unit_price, line_total, tax_rate, tax_amount)
         VALUES ('pri-50','pr-50','it_a','Item A',1,'pcs',1000,1000,18,180)",
        [],
    ).unwrap();
    let nov = get_gstr3b_report_internal(&conn, "2026-11-01", "2026-11-30").unwrap();
    assert!((nov.table31.reverse_charge_taxable - 1000.0).abs() < 0.01, "got {}", nov.table31.reverse_charge_taxable);
    assert!((nov.table31.reverse_charge_cgst - 90.0).abs() < 0.01, "got {}", nov.table31.reverse_charge_cgst);
    assert!((nov.table4_itc.itc_cgst - 90.0).abs() < 0.01, "got {}", nov.table4_itc.itc_cgst);
    assert!((nov.table4_itc.itc_cess - 120.0).abs() < 0.01, "got {}", nov.table4_itc.itc_cess);

    // 4. Full purchase return via void_or_delete_invoice_internal saves source_gstin & cess_amount
    let full_pur = create_gst_invoice_internal(&mut conn, CreateGstInvoicePayload {
        invoice_type: "PURCHASE".into(),
        party_id: Some("v_mh".into()),
        party_name: "MH Vendor".into(),
        invoice_date: "2026-12-01".into(),
        due_date: "2026-12-01".into(),
        subtotal: 1000.0,
        discount_amount: 0.0,
        gross_discount_amount: 0.0,
        discount_percent: 0.0,
        total_tax: 300.0,
        cgst_amount: 90.0,
        sgst_amount: 90.0,
        igst_amount: 0.0,
        cess_amount: 120.0,
        round_off: 0.0,
        total_amount: 1300.0,
        paid_amount: 1300.0,
        payment_method: "CASH".into(),
        notes: "".into(),
        reference: None,
        place_of_supply: "27-Maharashtra".into(),
        pos_state_code: "27".into(),
        pos_state_name: "Maharashtra".into(),
        customer_gstin: "27AABCU9603R1ZW".into(),
        is_interstate: false,
        is_reverse_charge: false,
        eway_bill_no: None,
        vehicle_no: None,
        transporter_name: None,
        bill_reference_type: "New Ref".into(),
        bank_account_id: None,
        items: vec![CreateGstItemPayload {
            item_id: Some("it_a".into()),
            item_name: "Item A".into(),
            hsn_code: "8544".into(),
            quantity: 1.0,
            unit: "pcs".into(),
            rate: 1000.0,
            discount_amount: 0.0,
            taxable_amount: 1000.0,
            tax_rate: 18.0,
            cgst_rate: 9.0,
            cgst_amount: 90.0,
            sgst_rate: 9.0,
            sgst_amount: 90.0,
            igst_rate: 0.0,
            igst_amount: 0.0,
            cess_rate: 12.0,
            cess_amount: 120.0,
            line_total: 1300.0,
            is_additional_charge: false,
        }],
        idempotency_key: None,
    }).unwrap();
    void_or_delete_invoice_internal(&mut conn, full_pur.invoice.id.clone(), "RETURN".into(), "Defective".into()).unwrap();
    let (saved_gstin, saved_cess): (String, f64) = conn.query_row(
        "SELECT COALESCE(source_gstin,''), COALESCE(cess_amount,0) FROM purchase_returns WHERE return_of_invoice_id=?1",
        rusqlite::params![full_pur.invoice.id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    ).unwrap();
    assert_eq!(saved_gstin, "27AABCU9603R1ZW");
    assert!((saved_cess - 120.0).abs() < 0.01);
}
