use lynterminal_lib::commands::{
    calculate_card_balances_internal, calculate_gst_balance_sheet_internal,
    create_invoice_internal, get_dashboard_summary_internal, save_expense_internal,
};
use lynterminal_lib::db::DatabaseManager;
use lynterminal_lib::gst::{
    CreateGstInvoicePayload, CreateGstItemPayload, GstSettings, create_gst_invoice_internal,
    get_gstr1_report_internal, get_gstr3b_report_internal, mark_rcm_tax_paid_internal,
    save_gst_settings_internal, validate_gstin,
};
use lynterminal_lib::ledger::{
    commit_invoice_mutation_internal, create_partial_sales_return_internal,
};
use lynterminal_lib::models::{Expense, InvoiceItemPayload, InvoicePayload};
use rusqlite::params;
use serde_json::json;

fn setup_gst_db() -> DatabaseManager {
    let db = DatabaseManager::in_memory().unwrap();
    let conn = db.conn.lock().unwrap();
    conn.execute_batch(
        "UPDATE settings SET currency_code='INR', currency_symbol='₹', tax_name='GST',
         tax_mode='EXCLUSIVE', tax_preset='INDIA_GST', default_tax_rate=18,
         opening_cash=10000, opening_bank=0 WHERE id=1;",
    )
    .unwrap();
    save_gst_settings_internal(
        &conn,
        GstSettings {
            is_enabled: true,
            gstin: "27AABCU9603R1ZN".into(),
            legal_name: "Demon Secure Store".into(),
            trade_name: "Demon Secure Store".into(),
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
    drop(conn);
    db
}

#[test]
fn v357_walkin_full_return_preserves_cash_at_zero_delta() {
    let db = DatabaseManager::in_memory().unwrap();
    let mut conn = db.conn.lock().unwrap();
    conn.execute(
        "UPDATE settings SET currency_code='INR', currency_symbol='₹', tax_preset='NO_TAX',
         opening_cash=0, opening_bank=0 WHERE id=1",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO items (id, name, sku, barcode, category, unit, sale_price, purchase_price, tax_rate, stock_quantity, min_stock_alert, godown, track_stock, created_at)
         VALUES ('wk1', 'Cash Item', 'WK1', '', 'General', 'pcs', 1000, 600, 0, 10, 1, 'Main', 1, '2026-12-01T00:00:00')",
        [],
    )
    .unwrap();

    let sale = commit_invoice_mutation_internal(
        &mut conn,
        serde_json::from_value(json!({
            "invoice_type": "SALE",
            "party_id": null,
            "party_name": "Walk-in Customer",
            "invoice_date": "2026-12-01",
            "due_date": "2026-12-01",
            "items": [{
                "item_id": "wk1",
                "item_name": "Cash Item",
                "unit": "pcs",
                "quantity": 1.0,
                "unit_price": 1000.0
            }],
            "tax_mode": "EXCLUSIVE",
            "tax_preset": "NO_TAX",
            "paid_amount": 1000.0,
            "payment_method": "Cash",
            "idempotency_key": "wk-sale-1"
        }))
        .unwrap(),
    )
    .unwrap();

    let line_id = sale.items[0].line.id.clone();
    create_partial_sales_return_internal(
        &mut conn,
        serde_json::from_value(json!({
            "invoice_id": sale.invoice.id,
            "return_date": "2026-12-01",
            "reason": "Full return",
            "refund_method": "Cash",
            "items": [{
                "source_invoice_item_id": line_id,
                "quantity": 1.0
            }],
            "idempotency_key": "wk-ret-1"
        }))
        .unwrap(),
    )
    .unwrap();

    let summary = get_dashboard_summary_internal(&conn).unwrap();
    assert!(
        summary.cash_in_hand.abs() < 0.01,
        "Walk-in sale + full cash return must leave cash_in_hand = 0, got {}",
        summary.cash_in_hand
    );
}

#[test]
fn v357_credit_card_clearing_keeps_assets_and_liabilities_balanced() {
    let db = DatabaseManager::in_memory().unwrap();
    let mut conn = db.conn.lock().unwrap();
    conn.execute(
        "UPDATE settings SET currency_code='INR', currency_symbol='₹', tax_preset='NO_TAX',
         opening_cash=0, opening_bank=0 WHERE id=1",
        [],
    )
    .unwrap();

    create_invoice_internal(
        &mut conn,
        InvoicePayload {
            invoice_type: "SALE".into(),
            party_id: None,
            party_name: "Walk-in Card".into(),
            invoice_date: "2026-12-02".into(),
            due_date: "2026-12-02".into(),
            subtotal: 1000.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            tax_amount: 0.0,
            total_amount: 1000.0,
            paid_amount: 1000.0,
            payment_method: "Credit Card".into(),
            notes: "".into(),
            items: vec![InvoiceItemPayload {
                item_id: None,
                item_name: "Card Service".into(),
                quantity: 1.0,
                unit: "job".into(),
                unit_price: 1000.0,
                discount_percent: 0.0,
                tax_rate: 0.0,
                line_total: 1000.0,
                is_additional_charge: false,
            }],
            reference: None,
            bank_account_id: None,
            idempotency_key: None,
        },
    )
    .unwrap();

    save_expense_internal(
        &mut conn,
        Expense {
            id: "".into(),
            title: "Card Supplies".into(),
            category: "Supplies".into(),
            amount: 500.0,
            expense_date: "2026-12-02".into(),
            payment_method: "Credit Card".into(),
            notes: "".into(),
        },
    )
    .unwrap();

    let (card_rec, card_pay) = calculate_card_balances_internal(&conn).unwrap();
    let net_card = card_rec - card_pay;
    assert!(
        (net_card - 500.0).abs() < 0.01,
        "Net card clearing must be +500 (1000 sale - 500 expense), got rec={} pay={}",
        card_rec,
        card_pay
    );
    let summary = get_dashboard_summary_internal(&conn).unwrap();
    assert!((summary.net_worth - summary.net_profit).abs() < 0.01);
}

#[test]
fn v357_balance_sheet_gst_identity_and_rcm_audit_log_work() {
    let db = setup_gst_db();
    let mut conn = db.conn.lock().unwrap();

    create_gst_invoice_internal(
        &mut conn,
        CreateGstInvoicePayload {
            invoice_type: "SALE".into(),
            party_id: None,
            party_name: "GST Walk-in".into(),
            invoice_date: "2026-12-03".into(),
            due_date: "2026-12-03".into(),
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
            payment_method: "CASH".into(),
            notes: "".into(),
            reference: None,
            place_of_supply: "27-Maharashtra".into(),
            pos_state_code: "27".into(),
            pos_state_name: "Maharashtra".into(),
            customer_gstin: "".into(),
            is_interstate: false,
            is_reverse_charge: false,
            eway_bill_no: None,
            vehicle_no: None,
            transporter_name: None,
            bill_reference_type: "New Ref".into(),
            bank_account_id: None,
            items: vec![CreateGstItemPayload {
                item_id: None,
                item_name: "Service".into(),
                hsn_code: "998313".into(),
                quantity: 1.0,
                unit: "JOB".into(),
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
            idempotency_key: None,
        },
    )
    .unwrap();

    let (gst_out, _gst_itc, _gst_rcm) = calculate_gst_balance_sheet_internal(&conn).unwrap();
    assert!((gst_out - 180.0).abs() < 0.01);
    let summary = get_dashboard_summary_internal(&conn).unwrap();
    // Opening cash 10000 + net profit 1000 == net worth 11000 (cash 11180 - GST output liability 180)
    assert!(
        (summary.net_worth - (10000.0 + summary.net_profit)).abs() < 0.01,
        "Accounting identity broken: net_worth={}, opening+profit={}",
        summary.net_worth,
        10000.0 + summary.net_profit
    );

    // Mod-36 GSTIN check rejects forged GSTINs
    assert!(validate_gstin("27AABCU9603R1ZN"));
    assert!(!validate_gstin("99ABCDE1234F0Z0"));
    assert!(!validate_gstin("123456789012345"));

    // RCM mark paid writes rcm_paid_date + audit_logs entry cleanly (SEC-M12 + GST-H4)
    let rcm_inv = create_gst_invoice_internal(
        &mut conn,
        CreateGstInvoicePayload {
            invoice_type: "PURCHASE".into(),
            party_id: None,
            party_name: "GTA Transporter".into(),
            invoice_date: "2026-12-04".into(),
            due_date: "2026-12-04".into(),
            subtotal: 2000.0,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            total_tax: 100.0,
            cgst_amount: 50.0,
            sgst_amount: 50.0,
            igst_amount: 0.0,
            cess_amount: 0.0,
            round_off: 0.0,
            total_amount: 2000.0,
            paid_amount: 2000.0,
            payment_method: "CASH".into(),
            notes: "".into(),
            reference: None,
            place_of_supply: "27-Maharashtra".into(),
            pos_state_code: "27".into(),
            pos_state_name: "Maharashtra".into(),
            customer_gstin: "".into(),
            is_interstate: false,
            is_reverse_charge: true,
            eway_bill_no: None,
            vehicle_no: None,
            transporter_name: None,
            bill_reference_type: "New Ref".into(),
            bank_account_id: None,
            items: vec![CreateGstItemPayload {
                item_id: None,
                item_name: "Freight".into(),
                hsn_code: "996511".into(),
                quantity: 1.0,
                unit: "JOB".into(),
                rate: 2000.0,
                discount_amount: 0.0,
                taxable_amount: 2000.0,
                tax_rate: 5.0,
                cgst_rate: 2.5,
                cgst_amount: 50.0,
                sgst_rate: 2.5,
                sgst_amount: 50.0,
                igst_rate: 0.0,
                igst_amount: 0.0,
                cess_rate: 0.0,
                cess_amount: 0.0,
                line_total: 2100.0,
                is_additional_charge: false,
            }],
            idempotency_key: None,
        },
    )
    .unwrap();

    // Unpaid RCM tracked in pending_rcm_total, NOT in Sec 17(5) itc_ineligible
    let before = get_gstr3b_report_internal(&conn, "2026-12-01", "2026-12-31").unwrap();
    assert!((before.table4_itc.pending_rcm_total - 100.0).abs() < 0.01);

    mark_rcm_tax_paid_internal(&conn, &rcm_inv.invoice.id, true).unwrap();
    let paid_date: Option<String> = conn
        .query_row(
            "SELECT rcm_paid_date FROM gst_invoices WHERE invoice_id = ?1",
            params![rcm_inv.invoice.id],
            |r| r.get(0),
        )
        .unwrap();
    assert!(paid_date.as_deref().is_some_and(|s| s.len() == 10));

    let audit_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM audit_logs WHERE entity_id = ?1",
            params![rcm_inv.invoice.id],
            |r| r.get(0),
        )
        .unwrap();
    assert!(audit_count >= 1, "RCM tax paid toggle must write audit_logs entry");

    // GSTR-1 nil period omits "N/A" doc_summary rows (GST-H3)
    let g1_nil = get_gstr1_report_internal(&conn, "2025-01-01", "2025-01-31").unwrap();
    assert!(g1_nil.doc_summary.iter().all(|d| d.total_count > 0 && d.from_serial != "N/A"));
}
