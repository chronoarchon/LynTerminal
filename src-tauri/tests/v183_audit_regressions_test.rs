#![recursion_limit = "256"]

use lynterminal_lib::{commands::*, db::DatabaseManager, gst::*, models::*};

fn setup_gst_db() -> DatabaseManager {
    let db = DatabaseManager::in_memory().unwrap();
    db.conn
        .lock()
        .unwrap()
        .execute_batch(
            "UPDATE settings SET currency_code='INR', currency_symbol='₹', tax_mode='EXCLUSIVE' WHERE id=1;
             UPDATE gst_settings SET is_enabled=1, gstin='27AABCU9603R1ZN', legal_name='WinterShogun Demo', state_code='27', state_name='Maharashtra' WHERE id=1;
             INSERT INTO items (id,name,sku,category,unit,purchase_price,sale_price,stock_quantity,min_stock_alert,godown,tax_rate,created_at)
             VALUES ('goods','Widget','W1','General','pcs',100,150,10,2,'Main',18,'2026-12-01'),
                    ('svc','Consulting','S1','Services','hrs',500,1000,0,0,'Main',18,'2026-12-01');
             INSERT INTO gst_items (item_id,hsn_code,is_service)
             VALUES ('goods','8471',0),
                    ('svc','9983',1);
             INSERT INTO parties (id,name,party_type,phone,email,address,tax_number,opening_balance,current_balance,created_at)
             VALUES ('sup_inter','Interstate Vendor','SUPPLIER','','','','29AABCU9603R1ZJ',0,0,'2026-12-01'),
                    ('cust_local','Local Customer','CUSTOMER','','','','27AABCU9603R1ZN',0,0,'2026-12-01');
             INSERT INTO gst_parties (party_id,gstin,state_code,state_name,credit_limit,credit_period_days,tally_ledger_group)
             VALUES ('sup_inter','29AABCU9603R1ZJ','29','Karnataka',0,30,'Sundry Creditors'),
                    ('cust_local','27AABCU9603R1ZN','27','Maharashtra',0,30,'Sundry Debtors');",
        )
        .unwrap();
    db
}

#[test]
fn gstr3b_interstate_non_gst_purchase_and_service_stock_guard() {
    let db = setup_gst_db();
    let mut conn = db.conn.lock().unwrap();

    // Bug #1: Non-GST-table PURCHASE from an interstate vendor (state 29 vs 27) should go into IGST ITC.
    let purchase_payload: InvoicePayload = serde_json::from_value(serde_json::json!({
        "invoice_type":"PURCHASE",
        "party_id":"sup_inter",
        "party_name":"Interstate Vendor",
        "invoice_date":"2026-12-05",
        "due_date":"2026-12-05",
        "subtotal":1000,
        "discount_amount":0,
        "tax_amount":180,
        "total_amount":1180,
        "paid_amount":0,
        "payment_method":"CREDIT",
        "notes":"",
        "items":[{"item_id":"goods","item_name":"Widget","quantity":10,"unit":"pcs",
            "unit_price":100,"discount_percent":0,"tax_rate":18,"line_total":1000}]
    }))
    .unwrap();
    create_invoice_internal(&mut conn, purchase_payload).unwrap();

    let report = get_gstr3b_report_internal(&conn, "2026-12-01", "2026-12-31").unwrap();
    assert!((report.table4_itc.itc_igst - 180.0).abs() < 0.01, "expected IGST ITC 180, got {}", report.table4_itc.itc_igst);
    assert!((report.table4_itc.itc_cgst).abs() < 0.01);
    assert!((report.table4_itc.itc_sgst).abs() < 0.01);

    // Bug #9: Service item purchased via GST invoice must NOT increment stock_quantity.
    let gst_svc_purchase: CreateGstInvoicePayload = serde_json::from_value(serde_json::json!({
        "invoice_type":"PURCHASE",
        "party_id":"sup_inter",
        "party_name":"Interstate Vendor",
        "invoice_date":"2026-12-06",
        "due_date":"2026-12-06",
        "subtotal":500,
        "discount_amount":0,
        "total_tax":90,
        "cgst_amount":0,
        "sgst_amount":0,
        "igst_amount":90,
        "cess_amount":0,
        "round_off":0,
        "total_amount":590,
        "paid_amount":590,
        "payment_method":"CASH",
        "notes":"",
        "reference":null,
        "place_of_supply":"27-Maharashtra",
        "pos_state_code":"27",
        "pos_state_name":"Maharashtra",
        "customer_gstin":"29AABCU9603R1ZJ",
        "is_interstate":true,
        "is_reverse_charge":false,
        "eway_bill_no":null,
        "vehicle_no":null,
        "transporter_name":null,
        "bill_reference_type":"New Ref",
        "items":[{
            "item_id":"svc","item_name":"Consulting","hsn_code":"9983",
            "quantity":2,"unit":"hrs","rate":250,"discount_amount":0,
            "taxable_amount":500,"tax_rate":18,
            "cgst_rate":0,"cgst_amount":0,"sgst_rate":0,"sgst_amount":0,
            "igst_rate":18,"igst_amount":90,"cess_rate":0,"cess_amount":0,"line_total":590
        }]
    }))
    .unwrap();
    create_gst_invoice_internal(&mut conn, gst_svc_purchase).unwrap();
    let svc_stock: f64 = conn
        .query_row("SELECT stock_quantity FROM items WHERE id='svc'", [], |r| r.get(0))
        .unwrap();
    assert!((svc_stock - 0.0).abs() < 0.001, "service stock should remain 0, got {}", svc_stock);
}

#[test]
fn cancel_purchase_with_debit_note_preserves_vendor_credit_and_blocks_negative_stock() {
    let db = setup_gst_db();
    let mut conn = db.conn.lock().unwrap();

    // Create a credit PURCHASE of 10 Widgets (1180 total, unpaid)
    let purchase_payload: InvoicePayload = serde_json::from_value(serde_json::json!({
        "invoice_type":"PURCHASE",
        "party_id":"sup_inter",
        "party_name":"Interstate Vendor",
        "invoice_date":"2026-12-05",
        "due_date":"2026-12-05",
        "subtotal":1000,
        "discount_amount":0,
        "tax_amount":180,
        "total_amount":1180,
        "paid_amount":0,
        "payment_method":"CREDIT",
        "notes":"",
        "items":[{"item_id":"goods","item_name":"Widget","quantity":10,"unit":"pcs",
            "unit_price":100,"discount_percent":0,"tax_rate":18,"line_total":1000}]
    }))
    .unwrap();
    let purchase = create_invoice_internal(&mut conn, purchase_payload).unwrap();

    // Issue a Debit Note for 400 (settled with payment_id IS NULL in bill_settlements)
    let dn_payload: PurchaseReturnPayload = serde_json::from_value(serde_json::json!({
        "party_id":"sup_inter",
        "party_name":"Interstate Vendor",
        "return_date":"2026-12-06",
        "reason":"Damaged batch",
        "notes":"",
        "items":[{"item_id":"goods","item_name":"Widget","quantity":2,"unit":"pcs",
            "unit_price":200,"discount_percent":0,"tax_rate":0,"line_total":400}]
    }))
    .unwrap();
    create_purchase_return_internal(&mut conn, dn_payload).unwrap();

    // Now cancel the original PURCHASE bill -> vendor credit of +400 from the Debit Note must remain!
    void_or_delete_invoice_internal(
        &mut conn,
        purchase.invoice.id.clone(),
        "CANCEL".into(),
        "Duplicate entry".into(),
    )
    .unwrap();

    let vendor_bal: f64 = conn
        .query_row("SELECT current_balance FROM parties WHERE id='sup_inter'", [], |r| r.get(0))
        .unwrap();
    assert!((vendor_bal - 400.0).abs() < 0.01, "expected vendor credit 400.0, got {}", vendor_bal);

    // Bug #10: Create another PURCHASE of 5 units, sell 12 units (stock drops from 15 to 3), then try to CANCEL PURCHASE -> must fail instead of negative stock.
    let p2_payload: InvoicePayload = serde_json::from_value(serde_json::json!({
        "invoice_type":"PURCHASE",
        "party_id":"sup_inter",
        "party_name":"Interstate Vendor",
        "invoice_date":"2026-12-07",
        "due_date":"2026-12-07",
        "subtotal":500,
        "discount_amount":0,
        "tax_amount":90,
        "total_amount":590,
        "paid_amount":590,
        "payment_method":"CASH",
        "notes":"",
        "items":[{"item_id":"goods","item_name":"Widget","quantity":5,"unit":"pcs",
            "unit_price":100,"discount_percent":0,"tax_rate":18,"line_total":500}]
    }))
    .unwrap();
    let p2 = create_invoice_internal(&mut conn, p2_payload).unwrap();
    // Bug #8 check: paid PURCHASE created a bill_settlements row
    let bs_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bill_settlements WHERE invoice_id=?1",
            [&p2.invoice.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(bs_count, 1, "paid invoice should create bill_settlements row");

    // Sell all remaining stock (current stock is 10 - 2 + 5 = 13 -> sell 12 -> 1 left)
    let sale_payload: InvoicePayload = serde_json::from_value(serde_json::json!({
        "invoice_type":"SALE",
        "party_id":"cust_local",
        "party_name":"Local Customer",
        "invoice_date":"2026-12-08",
        "due_date":"2026-12-08",
        "subtotal":1800,
        "discount_amount":0,
        "tax_amount":324,
        "total_amount":2124,
        "paid_amount":2124,
        "payment_method":"CASH",
        "notes":"",
        "items":[{"item_id":"goods","item_name":"Widget","quantity":12,"unit":"pcs",
            "unit_price":150,"discount_percent":0,"tax_rate":18,"line_total":1800}]
    }))
    .unwrap();
    create_invoice_internal(&mut conn, sale_payload).unwrap();

    let cancel_err = void_or_delete_invoice_internal(
        &mut conn,
        p2.invoice.id,
        "CANCEL".into(),
        "Should fail".into(),
    )
    .unwrap_err();
    assert!(cancel_err.contains("Insufficient stock"), "unexpected error: {}", cancel_err);
}

#[test]
fn supplier_payment_validation_and_interest_only_loan_repayment() {
    let db = setup_gst_db();
    let mut conn = db.conn.lock().unwrap();

    // Create a SALE invoice and verify pay_supplier_bill_internal rejects it
    let sale_payload: InvoicePayload = serde_json::from_value(serde_json::json!({
        "invoice_type":"SALE",
        "party_id":"cust_local",
        "party_name":"Local Customer",
        "invoice_date":"2026-12-05",
        "due_date":"2026-12-05",
        "subtotal":150,
        "discount_amount":0,
        "tax_amount":27,
        "total_amount":177,
        "paid_amount":0,
        "payment_method":"CREDIT",
        "notes":"",
        "items":[{"item_id":"goods","item_name":"Widget","quantity":1,"unit":"pcs",
            "unit_price":150,"discount_percent":0,"tax_rate":18,"line_total":150}]
    }))
    .unwrap();
    let sale_inv = create_invoice_internal(&mut conn, sale_payload).unwrap();

    let bad_pay = pay_supplier_bill_internal(
        &mut conn,
        SupplierPaymentPayload {
            party_id: "sup_inter".into(),
            party_name: "Interstate Vendor".into(),
            invoice_id: Some(sale_inv.invoice.id),
            amount: 100.0,
            payment_method: "CASH".into(),
            payment_date: Some("2026-12-06".into()),
            reference: "".into(),
            notes: "".into(),
            bank_account_id: None,
        },
    )
    .unwrap_err();
    assert!(bad_pay.contains("not a purchase bill"), "unexpected error: {}", bad_pay);

    // Bug #11: Interest-only loan repayment (amount = 0.0, interest_amount = 250.0) succeeds
    let loan = create_business_loan_with_drawdown_internal(
        &mut conn,
        CreateBusinessLoanPayload {
            loan_name: "Working Capital".into(),
            lender_name: "HDFC".into(),
            principal_amount: 10000.0,
            interest_rate: 12.0,
            monthly_emi: 1000.0,
            disbursed_date: "2026-12-01".into(),
            due_date: "2027-12-01".into(),
            notes: "".into(),
            account_type: "CASH".into(),
            bank_account_id: None,
        },
    )
    .unwrap();

    record_loan_transaction_internal(
        &mut conn,
        LoanTransactionPayload {
            loan_id: loan.id.clone(),
            transaction_type: "REPAYMENT".into(),
            amount: 0.0,
            interest_amount: 250.0,
            account_type: "CASH".into(),
            bank_account_id: None,
            notes: "Interest-only servicing".into(),
        },
    )
    .unwrap();

    let bal_after: f64 = conn
        .query_row("SELECT current_balance FROM business_loans WHERE id=?1", [&loan.id], |r| r.get(0))
        .unwrap();
    assert!((bal_after - 10000.0).abs() < 0.01);
}

#[test]
fn convert_estimate_to_exclusive_invoice_stores_tax_exclusive_lines() {
    let db = setup_gst_db();
    let mut conn = db.conn.lock().unwrap();

    conn.execute_batch(
        "INSERT INTO estimates (id,estimate_number,party_id,party_name,estimate_date,expiry_date,subtotal,tax_amount,total_amount,status,notes,created_at)
         VALUES ('est-1','QT-00001','cust_local','Local Customer','2026-12-05','2026-12-15',300,54,354,'PENDING','','2026-12-05T10:00:00Z');
         INSERT INTO estimate_items (id,estimate_id,item_id,item_name,quantity,unit,unit_price,discount_percent,tax_rate,line_total)
         VALUES ('ei-1','est-1','goods','Widget',2,'pcs',150,0,18,354);"
    )
    .unwrap();

    let inv = convert_estimate_to_invoice_internal(&mut conn, "est-1".into(), "CASH".into()).unwrap();
    let line_tot: f64 = conn
        .query_row(
            "SELECT line_total FROM invoice_items WHERE invoice_id=?1",
            [&inv.id],
            |r| r.get(0),
        )
        .unwrap();
    assert!((line_tot - 300.0).abs() < 0.01, "expected exclusive line_total 300.0, got {}", line_tot);
}
