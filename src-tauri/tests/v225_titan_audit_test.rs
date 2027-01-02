//! LynTerminal v2.2.5 — Regression proofs for Codex CA + Grok Shopkeeper audit fixes.

use lynterminal_lib::commands::{create_purchase_return_internal, parse_payment_liquidity};
use lynterminal_lib::db::DatabaseManager;
use lynterminal_lib::gst::{
    CreateGstInvoicePayload, CreateGstItemPayload, create_gst_invoice_internal,
    get_gstr1_report_internal, get_gstr3b_report_internal,
};
use lynterminal_lib::models::{InvoiceItemPayload, PurchaseReturnPayload};
use rusqlite::params;

fn setup_gst_db() -> DatabaseManager {
    let db = DatabaseManager::in_memory().expect("in_memory db");
    let conn = db.conn.lock().unwrap();
    conn.execute_batch(
        "UPDATE settings SET business_name='V225 Store', currency_code='INR', currency_symbol='₹',
         tax_mode='EXCLUSIVE', tax_preset='INDIA_GST', default_tax_rate=18 WHERE id=1;
         INSERT OR REPLACE INTO gst_settings (id, is_enabled, gstin, legal_name, state_code, state_name, gst_composition)
         VALUES (1, 1, '29CCAPB5845A1Z1', 'V225 Store', '29', 'Karnataka', 0);
         INSERT INTO parties (id, name, party_type, phone, email, address, tax_number, opening_balance, current_balance, created_at)
         VALUES ('v1', 'Vendor KA', 'VENDOR', '', '', '', '29AABCV1111V1ZV', 0, 0, '2026-11-01T00:00:00Z'),
                ('c1', 'Buyer KA', 'CUSTOMER', '', '', '', '29AABCU9603R1ZJ', 0, 0, '2026-11-01T00:00:00Z');
         INSERT INTO gst_parties (party_id, gstin, gst_type, state_code, state_name, credit_limit, credit_period_days)
         VALUES ('v1', '29AABCV1111V1ZV', 'REGULAR', '29', 'Karnataka', 0, 0),
                ('c1', '29AABCU9603R1ZJ', 'REGULAR', '29', 'Karnataka', 0, 0);
         INSERT INTO items (id, name, sku, barcode, category, unit, sale_price, purchase_price, tax_rate, stock_quantity, min_stock_alert, godown, track_stock, created_at)
         VALUES ('it5', 'Sugar 5%', 'S5', '', 'Grocery', 'bag', 1200, 1000, 5, 0, 1, 'Main', 1, '2026-11-01T00:00:00Z'),
                ('it18', 'LED 18%', 'L18', '', 'Elec', 'pcs', 1400, 1000, 18, 5, 1, 'Main', 1, '2026-11-01T00:00:00Z'),
                ('itwac', 'Cable', 'C1', '', 'Elec', 'pcs', 2500, 2000, 18, 0, 1, 'Main', 1, '2026-11-01T00:00:00Z');",
    )
    .unwrap();
    drop(conn);
    db
}

#[test]
fn v225_mixed_rate_partial_purchase_return_reverses_exact_50_not_108_30() {
    let db = setup_gst_db();
    let mut conn = db.conn.lock().unwrap();
    let pur = create_gst_invoice_internal(
        &mut conn,
        CreateGstInvoicePayload {
            invoice_type: "PURCHASE".into(),
            party_id: Some("v1".into()),
            party_name: "Vendor KA".into(),
            invoice_date: "2026-11-01".into(),
            due_date: "2026-11-01".into(),
            subtotal: 2000.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            total_tax: 230.0,
            cgst_amount: 115.0,
            sgst_amount: 115.0,
            igst_amount: 0.0,
            cess_amount: 0.0,
            round_off: 0.0,
            total_amount: 2230.0,
            paid_amount: 2230.0,
            payment_method: "BANK".into(),
            bank_account_id: None,
            notes: "".into(),
            reference: None,
            place_of_supply: "29-Karnataka".into(),
            pos_state_code: "29".into(),
            pos_state_name: "Karnataka".into(),
            customer_gstin: "29AABCV1111V1ZV".into(),
            is_interstate: false,
            is_reverse_charge: false,
            eway_bill_no: None,
            vehicle_no: None,
            transporter_name: None,
            bill_reference_type: "New Ref".into(),
            idempotency_key: None,
            items: vec![
                CreateGstItemPayload {
                    item_id: Some("it5".into()),
                    item_name: "Sugar 5%".into(),
                    hsn_code: "1701".into(),
                    quantity: 1.0,
                    unit: "bag".into(),
                    rate: 1000.0,
                    discount_amount: 0.0,
                    taxable_amount: 1000.0,
                    tax_rate: 5.0,
                    cgst_rate: 2.5,
                    cgst_amount: 25.0,
                    sgst_rate: 2.5,
                    sgst_amount: 25.0,
                    igst_rate: 0.0,
                    igst_amount: 0.0,
                    cess_rate: 0.0,
                    cess_amount: 0.0,
                    line_total: 1050.0,
                    is_additional_charge: false,
                },
                CreateGstItemPayload {
                    item_id: Some("it18".into()),
                    item_name: "LED 18%".into(),
                    hsn_code: "8504".into(),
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
                    cess_rate: 0.0,
                    cess_amount: 0.0,
                    line_total: 1180.0,
                    is_additional_charge: false,
                },
            ],
        },
    )
    .unwrap();

    // Return ONLY the 5% Sugar line (₹1,000 + ₹50 GST = ₹1,050)
    create_purchase_return_internal(
        &mut conn,
        PurchaseReturnPayload {
            party_id: Some("v1".into()),
            party_name: "Vendor KA".into(),
            return_date: "2026-11-05".into(),
            reason: "Damaged".into(),
            notes: "".into(),
            return_of_invoice_id: Some(pur.invoice.id.clone()),
            source_gstin: None,
            cess_amount: 0.0,
            is_reverse_charge: false,
            items: vec![InvoiceItemPayload {
                item_id: Some("it5".into()),
                item_name: "Sugar 5%".into(),
                quantity: 1.0,
                unit: "bag".into(),
                unit_price: 1000.0,
                discount_percent: 0.0,
                tax_rate: 5.0,
                line_total: 1050.0,
                is_additional_charge: false,
            }],
        },
    )
    .unwrap();

    let r3b = get_gstr3b_report_internal(&conn, "2026-11-01", "2026-11-30").unwrap();
    // Exact remaining ITC = ₹180 (90 CGST + 90 SGST), NOT ₹121.70!
    assert!((r3b.table4_itc.itc_cgst - 90.0).abs() < 0.01, "got CGST {}", r3b.table4_itc.itc_cgst);
    assert!((r3b.table4_itc.itc_sgst - 90.0).abs() < 0.01, "got SGST {}", r3b.table4_itc.itc_sgst);
}

#[test]
fn v225_purchase_return_preserves_wac_and_rcm_requires_cash_payment() {
    let db = setup_gst_db();
    let mut conn = db.conn.lock().unwrap();
    // 1. Purchase 2 pcs @ ₹2,000 + RCM
    let pur = create_gst_invoice_internal(
        &mut conn,
        CreateGstInvoicePayload {
            invoice_type: "PURCHASE".into(),
            party_id: Some("v1".into()),
            party_name: "Vendor KA".into(),
            invoice_date: "2026-11-02".into(),
            due_date: "2026-11-02".into(),
            subtotal: 4000.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            total_tax: 720.0,
            cgst_amount: 360.0,
            sgst_amount: 360.0,
            igst_amount: 0.0,
            cess_amount: 0.0,
            round_off: 0.0,
            total_amount: 4000.0,
            paid_amount: 0.0,
            payment_method: "CREDIT".into(),
            bank_account_id: None,
            notes: "".into(),
            reference: None,
            place_of_supply: "29-Karnataka".into(),
            pos_state_code: "29".into(),
            pos_state_name: "Karnataka".into(),
            customer_gstin: "29AABCV1111V1ZV".into(),
            is_interstate: false,
            is_reverse_charge: true,
            eway_bill_no: None,
            vehicle_no: None,
            transporter_name: None,
            bill_reference_type: "New Ref".into(),
            idempotency_key: None,
            items: vec![CreateGstItemPayload {
                item_id: Some("itwac".into()),
                item_name: "Cable".into(),
                hsn_code: "8544".into(),
                quantity: 2.0,
                unit: "pcs".into(),
                rate: 2000.0,
                discount_amount: 0.0,
                taxable_amount: 4000.0,
                tax_rate: 18.0,
                cgst_rate: 9.0,
                cgst_amount: 360.0,
                sgst_rate: 9.0,
                sgst_amount: 360.0,
                igst_rate: 0.0,
                igst_amount: 0.0,
                cess_rate: 0.0,
                cess_amount: 0.0,
                line_total: 4720.0,
                is_additional_charge: false,
            }],
        },
    )
    .unwrap();

    // Unpaid RCM must claim 0 eligible ITC!
    let unpaid = get_gstr3b_report_internal(&conn, "2026-11-01", "2026-11-30").unwrap();
    assert!((unpaid.table4_itc.itc_cgst + unpaid.table4_itc.itc_sgst).abs() < 0.01);

    // Once RCM tax is paid in cash, ITC unlocks cleanly
    conn.execute("UPDATE gst_invoices SET rcm_tax_paid = 1 WHERE invoice_id = ?1", params![pur.invoice.id]).unwrap();
    let paid = get_gstr3b_report_internal(&conn, "2026-11-01", "2026-11-30").unwrap();
    assert!((paid.table4_itc.itc_cgst - 360.0).abs() < 0.01);

    // Return 1 pc @ ₹2,000 -> remaining 1 pc must keep exact ₹2,000 WAC
    conn.execute("UPDATE items SET stock_quantity = 2, purchase_price = 2000 WHERE id = 'itwac'", []).unwrap();
    let pr = create_purchase_return_internal(
        &mut conn,
        PurchaseReturnPayload {
            party_id: Some("v1".into()),
            party_name: "Vendor KA".into(),
            return_date: "2026-11-06".into(),
            reason: "Excess".into(),
            notes: "".into(),
            return_of_invoice_id: Some(pur.invoice.id),
            source_gstin: None,
            cess_amount: 0.0,
            is_reverse_charge: true,
            items: vec![InvoiceItemPayload {
                item_id: Some("itwac".into()),
                item_name: "Cable".into(),
                quantity: 1.0,
                unit: "pcs".into(),
                unit_price: 2000.0,
                discount_percent: 0.0,
                tax_rate: 18.0,
                line_total: 2360.0,
                is_additional_charge: false,
            }],
        },
    )
    .unwrap();
    // Under RCM, GST is owed to government, NOT the supplier -> debit note credits ₹2,000.00 (not ₹2,360.00)!
    assert!((pr.total_amount - 2000.0).abs() < 0.01, "expected RCM debit note ₹2000, got {}", pr.total_amount);
    let (rem_stock, rem_cost): (f64, f64) = conn
        .query_row("SELECT stock_quantity, purchase_price FROM items WHERE id = 'itwac'", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert!((rem_stock - 1.0).abs() < 0.001);
    assert!((rem_cost - 2000.0).abs() < 0.01, "expected WAC ₹2000, got {}", rem_cost);
}

#[test]
fn v225_credit_card_isolated_from_bank_and_gstr1_emits_credit_note_sign() {
    assert_eq!(parse_payment_liquidity("Credit Card", 5000.0), (0.0, 0.0));
    assert_eq!(parse_payment_liquidity("Debit Card", 1200.0), (0.0, 1200.0));
    assert_eq!(parse_payment_liquidity("Card", 800.0), (0.0, 800.0));

    let db = setup_gst_db();
    let mut conn = db.conn.lock().unwrap();
    let sale = create_gst_invoice_internal(
        &mut conn,
        CreateGstInvoicePayload {
            invoice_type: "SALE".into(),
            party_id: Some("c1".into()),
            party_name: "Buyer KA".into(),
            invoice_date: "2026-11-10".into(),
            due_date: "2026-11-10".into(),
            subtotal: 1000.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            total_tax: 180.0,
            cgst_amount: 90.0,
            sgst_amount: 90.0,
            igst_amount: 0.0,
            cess_amount: 0.0,
            round_off: 0.0,
            total_amount: 1180.0,
            paid_amount: 1180.0,
            payment_method: "UPI".into(),
            bank_account_id: None,
            notes: "".into(),
            reference: None,
            place_of_supply: "29-Karnataka".into(),
            pos_state_code: "29".into(),
            pos_state_name: "Karnataka".into(),
            customer_gstin: "29AABCU9603R1ZJ".into(),
            is_interstate: false,
            is_reverse_charge: false,
            eway_bill_no: None,
            vehicle_no: None,
            transporter_name: None,
            bill_reference_type: "New Ref".into(),
            idempotency_key: None,
            items: vec![CreateGstItemPayload {
                item_id: Some("it18".into()),
                item_name: "LED 18%".into(),
                hsn_code: "8504".into(),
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
                cess_rate: 0.0,
                cess_amount: 0.0,
                line_total: 1180.0,
                is_additional_charge: false,
            }],
        },
    )
    .unwrap();
    lynterminal_lib::commands::void_or_delete_invoice_internal(
        &mut conn,
        sale.invoice.id,
        "RETURN".into(),
        "Defective".into(),
    )
    .unwrap();
    let g1 = get_gstr1_report_internal(&conn, "2026-11-01", "2027-01-31").unwrap();
    assert!(g1.b2b.iter().any(|r| r.invoice_type == "Credit Note" && r.taxable_value < 0.0));
}
