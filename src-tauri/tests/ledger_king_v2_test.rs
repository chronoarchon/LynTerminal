use lynterminal_lib::{commands::*, db::DatabaseManager, ledger::*, models::*, notifications::*};
use rusqlite::Connection;
use serde_json::json;

fn setup() -> DatabaseManager {
    let db = DatabaseManager::in_memory().unwrap();
    db.conn.lock().unwrap().execute_batch("
    INSERT INTO items(id,name,sku,category,unit,purchase_price,sale_price,stock_quantity,min_stock_alert,godown,created_at)
    VALUES('a','Cable','A','General','pcs',100,1000,10,1,'Main','2026-01-01');
    INSERT INTO parties(id,name,party_type,phone,email,address,tax_number,opening_balance,current_balance,created_at)
    VALUES('r','Ramesh','CUSTOMER','','','','',0,0,'2026-01-01'),
    ('v','Vendor','VENDOR','','','','',0,0,'2026-01-01');").unwrap();
    db
}
fn draft(kind: &str, qty: f64, rate: f64, paid: f64) -> InvoiceMutation {
    serde_json::from_value(json!({
        "invoice_type":kind,"party_id":if kind=="SALE"{"r"}else{"v"},
        "invoice_date":"2026-01-31","due_date":"2026-01-31","paid_amount":paid,
        "payment_method":"CASH","items":[{"item_id":"a","item_name":"Cable","unit":"pcs","quantity":qty,"unit_price":rate}]
    })).unwrap()
}
fn number(c: &Connection, sql: &str) -> f64 {
    c.query_row(sql, [], |r| r.get(0)).unwrap()
}
fn balance(c: &Connection) -> f64 {
    number(c, "SELECT current_balance FROM parties WHERE id='r'")
}
fn return_qty(
    c: &mut Connection,
    id: &str,
    line: &str,
    qty: f64,
) -> Result<LedgerInvoiceDetail, String> {
    create_partial_sales_return_internal(
        c,
        serde_json::from_value(
            json!({"invoice_id":id,"items":[{"source_invoice_item_id":line,"quantity":qty}]}),
        )
        .unwrap(),
    )
}
#[test]
fn ramesh_previous_dues_are_allocated_once() {
    for (payment, remaining) in [(9000., 0.), (4500., 4500.)] {
        let db = setup();
        let mut c = db.conn.lock().unwrap();
        let sale =
            commit_invoice_mutation_internal(&mut c, draft("SALE", 10., 1000., 5000.)).unwrap();
        assert_eq!(balance(&c), 5000.);
        let id = &sale.invoice.id;
        return_qty(&mut c, id, &sale.items[0].line.id, 3.).unwrap();
        let old = get_ledger_invoice_internal(&c, id).unwrap();
        assert_eq!(
            (
                old.cash_paid_amount,
                old.credit_adjusted_amount,
                old.balance_due
            ),
            (5000., 3000., 2000.)
        );
        assert_eq!(balance(&c), 2000.);
        let mut next = draft("SALE", 2., 3500., payment);
        next.previous_invoice_ids.push(id.clone());
        let new = checkout_with_previous_balance_internal(&mut c, next).unwrap();
        assert_eq!(new.invoice.total_amount, 7000.);
        assert_eq!(new.previous_due_paise, 200000);
        assert_eq!(new.balance_due, remaining);
        assert_eq!(get_ledger_invoice_internal(&c, id).unwrap().balance_due, 0.);
        assert_eq!(balance(&c), remaining);
        assert_eq!(number(&c, "SELECT count(*) FROM payments"), 2.);
        assert_eq!(
            number(&c, "SELECT sum(amount) FROM payments"),
            5000. + payment
        );
    }
}
#[test]
fn partial_returns_are_line_limited_and_leave_an_advance() {
    let db = setup();
    let mut c = db.conn.lock().unwrap();
    let mut p = draft("SALE", 3., 100., 300.);
    p.items[0].tax_rate = 18.;
    let sale = commit_invoice_mutation_internal(&mut c, p).unwrap();
    let id = &sale.invoice.id;
    let line = &sale.items[0].line.id;
    return_qty(&mut c, id, line, 1.).unwrap();
    assert!(return_qty(&mut c, id, line, 3.).is_err());
    assert!(
        void_or_delete_invoice_internal(&mut c, id.clone(), "RETURN".into(), "".into()).is_err()
    );
    assert_eq!(
        get_ledger_invoice_internal(&c, id).unwrap().items[0].returnable_qty,
        2.
    );
    return_qty(&mut c, id, line, 2.).unwrap();
    assert!(return_qty(&mut c, id, line, 1.).is_err());
    assert_eq!(balance(&c), -300.);
    assert_eq!(number(&c, "SELECT stock_quantity FROM items"), 10.);
    assert_eq!(
        number(
            &c,
            "SELECT sum(cgst_amount+sgst_amount) FROM gst_invoices WHERE invoice_id IN (SELECT id FROM invoices WHERE invoice_type='RETURN')"
        ),
        54.
    );
}
#[test]
fn purchase_preview_edit_and_replay() {
    let db = setup();
    let mut c = db.conn.lock().unwrap();
    let mut p = draft("PURCHASE", 10., 200., 0.);
    p.items[0].tax_rate = 18.;
    p.items[0].sale_price = Some(1100.);
    p.supplier_bill_no = Some("ABC".into());
    let preview = preview_invoice_mutation_internal(&c, &p).unwrap();
    assert_eq!(preview.changes[0].cost_after_paise, 15000);
    assert_eq!(number(&c, "SELECT stock_quantity FROM items"), 10.);
    assert_eq!(number(&c, "SELECT count(*) FROM invoices"), 0.);
    let bill = commit_invoice_mutation_internal(&mut c, p.clone()).unwrap();
    assert_eq!(bill.invoice.total_amount, 2360.);
    assert_eq!(bill.supplier_bill_no.as_deref(), Some("ABC"));
    assert_eq!(number(&c, "SELECT purchase_price FROM items"), 150.);
    assert_eq!(number(&c, "SELECT sale_price FROM items"), 1100.);
    commit_invoice_mutation_internal(&mut c, draft("PURCHASE", 10., 300., 0.)).unwrap();
    p.invoice_id = Some(bill.invoice.id);
    p.revision = Some(1);
    p.items[0].quantity = 5.;
    p.items[0].unit_price = 100.;
    let edited = full_edit_invoice_internal(&mut c, p.clone()).unwrap();
    assert_eq!(edited.revision, 2);
    assert!(full_edit_invoice_internal(&mut c, p).is_err());
    assert_eq!(number(&c, "SELECT stock_quantity FROM items"), 25.);
    assert_eq!(number(&c, "SELECT purchase_price FROM items"), 180.);
    assert_eq!(
        number(&c, "SELECT current_balance FROM parties WHERE id='v'"),
        -3590.
    );
}

#[test]
fn supplier_terms_advance_on_payment_and_close_on_settlement() {
    for (freq, next) in [
        ("DAILY", "2026-02-01"),
        ("EVERY_3_DAYS", "2026-02-03"),
        ("WEEKLY", "2026-02-07"),
        ("MONTHLY", "2026-02-28"),
        ("CUSTOM", "2026-02-05"),
        ("ONCE", "2026-01-31"),
    ] {
        let db = setup();
        let mut c = db.conn.lock().unwrap();
        let mut p = draft("PURCHASE", 3., 100., 0.);
        p.schedule = Some(ScheduleInput {
            frequency: freq.into(),
            first_due_date: "2026-01-31".into(),
            interval_days: Some(5),
            installment_paise: Some(10000),
            anchor_day: None,
        });
        let bill = commit_invoice_mutation_internal(&mut c, p).unwrap();
        let pay = |c: &mut Connection| {
            pay_supplier_bill_internal(
                c,
                SupplierPaymentPayload {
                    party_id: "v".into(),
                    party_name: "Vendor".into(),
                    invoice_id: Some(bill.invoice.id.clone()),
                    amount: 100.,
                    payment_method: "CASH".into(),
                    payment_date: Some("2026-01-31".into()),
                    reference: String::new(),
                    notes: String::new(),
                    bank_account_id: None,
                },
            )
            .unwrap()
        };
        let read = |c: &Connection| {
            list_supplier_credit_schedules_internal(c, Some("v"))
                .unwrap()
                .remove(0)
        };
        assert_eq!(read(&c).next_due_date, "2026-01-31");
        assert_eq!(
            list_business_alerts_internal(&c, "2026-01-31").unwrap()[0].event_type,
            "SUPPLIER_DUE"
        );
        assert_eq!(
            list_business_alerts_internal(&c, "2026-02-01").unwrap()[0].event_type,
            "SUPPLIER_OVERDUE"
        );
        pay(&mut c);
        assert_eq!(read(&c).next_due_date, next);
        pay(&mut c);
        if freq == "MONTHLY" {
            assert_eq!(read(&c).next_due_date, "2026-03-31")
        }
        pay(&mut c);
        assert_eq!(read(&c).status, "PAID");
        assert!(
            list_business_alerts_internal(&c, "2026-05-01")
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
fn delivery_is_once_per_episode_and_retries_failures() {
    let db = setup();
    let mut c = db.conn.lock().unwrap();
    commit_invoice_mutation_internal(&mut c, draft("SALE", 9., 100., 10.)).unwrap();
    let count = |c: &Connection, day: &str| dispatch_internal(c, day, |_| Ok(())).unwrap();
    assert_eq!(
        dispatch_internal(&c, "2026-01-31", |_| Err("offline".into())).unwrap(),
        0
    );
    assert_eq!(count(&c, "2026-01-31"), 2);
    assert_eq!(count(&c, "2026-01-31"), 0);
    assert_eq!(count(&c, "2026-02-01"), 1);
    assert_eq!(count(&c, "2026-02-02"), 0);
    c.execute("UPDATE items SET stock_quantity=10", []).unwrap();
    assert_eq!(count(&c, "2026-02-02"), 0);
    c.execute("UPDATE items SET stock_quantity=0", []).unwrap();
    assert_eq!(count(&c, "2026-02-02"), 1);
    c.execute(
        "INSERT INTO gst_items(item_id,is_service) VALUES('a',1)",
        [],
    )
    .unwrap();
    let alerts = list_business_alerts_internal(&c, "2026-02-02").unwrap();
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].event_type, "PAYMENT_OVERDUE");
}

#[test]
fn edits_validate_stock_revisions_and_rollback_on_failed_audit() {
    let db = setup();
    let mut c = db.conn.lock().unwrap();
    let mut p = draft("SALE", 4., 100., 100.);
    let bill = commit_invoice_mutation_internal(&mut c, p.clone()).unwrap();
    p.invoice_id = Some(bill.invoice.id);
    p.revision = Some(1);
    p.items[0].quantity = 11.;
    assert!(full_edit_invoice_internal(&mut c, p.clone()).is_err());
    p.items[0].quantity = 5.;
    p.items[0].unit_price = 200.;
    p.items[0].tax_rate = 18.;
    p.is_interstate = Some(true);
    p.items.push(MutationLine {
        item_name: "Shipping".into(),
        is_additional_charge: true,
        quantity: 1.,
        unit_price: 10.,
        ..Default::default()
    });
    c.execute_batch("CREATE TRIGGER fail_audit BEFORE INSERT ON audit_logs BEGIN SELECT raise(ABORT,'audit unavailable'); END;").unwrap();
    assert!(
        full_edit_invoice_internal(&mut c, p.clone())
            .unwrap_err()
            .contains("audit unavailable")
    );
    assert_eq!(number(&c, "SELECT stock_quantity FROM items"), 6.);
    assert_eq!(balance(&c), 300.);
    c.execute_batch("DROP TRIGGER fail_audit").unwrap();
    let bill = full_edit_invoice_internal(&mut c, p).unwrap();
    assert_eq!(bill.invoice.total_amount, 1190.);
    assert_eq!(bill.balance_due, 1090.);
    assert_eq!(balance(&c), 1090.);
    assert_eq!(number(&c, "SELECT igst_amount FROM gst_invoices"), 180.);
    assert_eq!(number(&c, "SELECT stock_quantity FROM items"), 5.);
}

#[test]
fn v200_restore_preserves_links_costs_and_delivery_guard() {
    let db = setup();
    let mut c = db.conn.lock().unwrap();
    let mut p = draft("PURCHASE", 3., 100., 0.);
    p.supplier_bill_no = Some("V-12".into());
    p.schedule = Some(ScheduleInput {
        frequency: "DAILY".into(),
        first_due_date: "2026-01-31".into(),
        interval_days: None,
        installment_paise: None,
        anchor_day: None,
    });
    commit_invoice_mutation_internal(&mut c, p).unwrap();
    let sale = commit_invoice_mutation_internal(&mut c, draft("SALE", 4., 100., 0.)).unwrap();
    for _ in 0..2 {
        return_qty(&mut c, &sale.invoice.id, &sale.items[0].line.id, 1.).unwrap();
    }
    let day = "2026-02-01";
    assert_eq!(dispatch_internal(&c, day, |_| Ok(())).unwrap(), 2);
    let path = std::env::temp_dir().join(format!("ledger-{}.db", uuid::Uuid::new_v4()));
    DatabaseManager::vacuum_into_verified(&c, &path).unwrap();
    let dest = setup();
    let mut other = dest.conn.lock().unwrap();
    restore_database_backup_conn(path.to_str().unwrap(), &mut other).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(number(&other, "PRAGMA user_version"), 200.);
    for table in [
        "supplier_credit_schedules",
        "notification_events",
        "inventory_cost_events",
        "bill_settlements",
    ] {
        let sql = format!("SELECT count(*) FROM {table}");
        assert_eq!(number(&other, &sql), number(&c, &sql));
    }
    assert_eq!(
        number(
            &other,
            "SELECT count(*) FROM invoices WHERE supplier_bill_no='V-12'"
        ),
        1.
    );
    assert_eq!(
        number(
            &other,
            "SELECT count(*) FROM bill_settlements WHERE settlement_kind='CREDIT_NOTE' AND source_credit_note_id IS NOT NULL"
        ),
        2.
    );
    assert_eq!(dispatch_internal(&other, day, |_| Ok(())).unwrap(), 0);
    assert_eq!(
        get_ledger_invoice_internal(&other, &sale.invoice.id)
            .unwrap()
            .items[0]
            .returnable_qty,
        2.
    );
}

#[test]
fn legacy_sale_edit_and_partial_credit_keep_ids_and_oldest_first_order() {
    let db = setup();
    let mut c = db.conn.lock().unwrap();
    let payload=serde_json::from_value(json!({
        "invoice_type":"SALE","party_id":"r","party_name":"Ramesh","invoice_date":"2026-01-02","due_date":"2026-01-10",
        "subtotal":300,"discount_amount":0,"tax_amount":0,"total_amount":300,"paid_amount":0,
        "payment_method":"CREDIT","notes":"","items":[{"item_id":"a","item_name":"Cable","quantity":3,"unit":"pcs","unit_price":100,"discount_percent":0,"tax_rate":0,"line_total":300}]
    })).unwrap();
    let old = create_invoice_internal(&mut c, payload).unwrap();
    let id = old.invoice.id;
    let line = &old.items[0].id;
    return_qty(&mut c, &id, line, 1.).unwrap();
    let mut edit = draft("SALE", 0.5, 100., 0.);
    edit.items[0].id = Some(line.clone());
    edit.invoice_id = Some(id.clone());
    edit.invoice_date = "2026-01-02".into();
    edit.revision = Some(2);
    assert!(full_edit_invoice_internal(&mut c, edit.clone()).is_err());
    edit.items[0].quantity = 4.;
    let updated = full_edit_invoice_internal(&mut c, edit).unwrap();
    assert_eq!(updated.items[0].returnable_qty, 3.);
    assert_eq!(updated.balance_due, 300.);
    let second = commit_invoice_mutation_internal(&mut c, draft("SALE", 1., 100., 0.)).unwrap();
    let mut p = draft("SALE", 1., 50., 325.);
    p.payment_method = "UPI".into();
    p.idempotency_key = Some("unique-checkout".into());
    p.previous_invoice_ids = vec![second.invoice.id.clone(), id.clone()];
    let sale = checkout_with_previous_balance_internal(&mut c, p.clone()).unwrap();
    assert_eq!(
        checkout_with_previous_balance_internal(&mut c, p)
            .unwrap()
            .invoice
            .id,
        sale.invoice.id
    );
    assert_eq!(sale.balance_due, 50.);
    assert_eq!(
        get_ledger_invoice_internal(&c, &id).unwrap().balance_due,
        0.
    );
    assert_eq!(
        get_ledger_invoice_internal(&c, &second.invoice.id)
            .unwrap()
            .balance_due,
        75.
    );
    assert_eq!(
        number(&c, "SELECT sum(current_balance) FROM bank_accounts"),
        325.
    );
    assert_eq!(balance(&c), 125.);
}

#[test]
fn migrated_unique_index_is_replaced_and_schema_reopens() {
    let db = setup();
    let c = db.conn.lock().unwrap();
    c.execute_batch("DROP INDEX idx_invoices_return_source;
        CREATE UNIQUE INDEX idx_invoices_return_source ON invoices(return_of_invoice_id) WHERE return_of_invoice_id IS NOT NULL;
        PRAGMA user_version=184;").unwrap();
    for _ in 0..2 {
        DatabaseManager::init_schema_on_conn(&c, None).unwrap();
    }
    assert_eq!(
        number(
            &c,
            "SELECT [unique] FROM pragma_index_list('invoices') WHERE name='idx_invoices_return_source'"
        ),
        0.
    );
    assert_eq!(number(&c, "PRAGMA user_version"), 200.);
}

#[test]
fn purchase_presentation_and_no_tax_mode() {
    let db = setup();
    let mut c = db.conn.lock().unwrap();
    let mut p = draft("PURCHASE", 2., 100., 50.);
    p.items[0].tax_rate = 18.;
    p.tax_preset = "NO_TAX".into();
    p.supplier_bill_no = Some("V-12".into());
    let result = commit_invoice_mutation_internal(&mut c, p).unwrap();
    assert_eq!(result.invoice.tax_amount, 0.);
    assert_eq!(result.balance_due, 150.);
    let detail = get_invoice_detail_internal(&c, &result.invoice.id).unwrap();
    let settings = Settings::default();
    let pdf = generate_native_invoice_pdf(&detail, &settings, "");
    let receipt:ReceiptPrintPayload=serde_json::from_value(json!({
        "invoice_number":"P-1","invoice_date":"2026-01-31","invoice_type":"PURCHASE","party_name":"Vendor",
        "payment_method":"Cash","subtotal":200,"discount_amount":0,"tax_amount":36,"round_off":0,"total_amount":236,
        "paid_amount":50,"items":[],"cgst_amount":18,"sgst_amount":18
    })).unwrap();
    let raw = lynterminal_lib::printer::format_escpos_receipt(&settings, &receipt);
    for data in [&pdf, &raw] {
        let text = String::from_utf8_lossy(data);
        for label in [
            "SUPPLIER / FROM",
            "Supplier Bill No.",
            "Purchase Cost before GST",
            "Paid to Supplier",
            "Credit Payable",
        ] {
            assert!(text.contains(label), "{label}");
        }
        assert!(!text.contains("Thank you") && !text.contains("BILLED TO"));
    }
    assert!(String::from_utf8_lossy(&raw).contains("CGST:"));
}

#[test]
fn account_only_adjustments_do_not_create_cash_or_sweep_opening_payments() {
    let db = setup();
    let mut c = db.conn.lock().unwrap();
    c.execute("UPDATE parties SET current_balance=-60 WHERE id='r'", []).unwrap();
    let mut sale = draft("SALE", 1., 100., 40.);
    sale.advance_paise = 6000;
    let result = commit_invoice_mutation_internal(&mut c, sale.clone()).unwrap();
    assert_eq!(result.credit_adjusted_amount, 60.);
    assert_eq!(result.cash_paid_amount, 40.);
    assert_eq!(balance(&c), 0.);
    assert!(commit_invoice_mutation_internal(&mut c, sale).is_err());
    assert_eq!(number(&c, "SELECT sum(amount) FROM payments"), 40.);
    c.execute("UPDATE parties SET current_balance=80 WHERE id='r'", []).unwrap();
    let mut next = draft("SALE", 1., 100., 90.);
    next.opening_due_paise = 8000;
    let result = checkout_with_previous_balance_internal(&mut c, next).unwrap();
    assert_eq!(result.previous_due_paise, 8000);
    assert_eq!(result.balance_due, 90.);
    assert_eq!(balance(&c), 90.);
}

#[test]
fn advance_only_checkout_and_expected_inventory_snapshot_guards() {
    let db = setup();
    let mut c = db.conn.lock().unwrap();
    let first = commit_invoice_mutation_internal(&mut c, draft("SALE", 1., 10000., 10000.)).unwrap();
    return_qty(&mut c, &first.invoice.id, &first.items[0].line.id, 0.3).unwrap();
    assert_eq!(balance(&c), -3000.);

    // F-01: Checkout with advance credit and NO open invoices must succeed via CHECKOUT op
    let mut next = draft("SALE", 1., 7000., 4000.);
    next.advance_paise = 300000;
    let res = checkout_with_previous_balance_internal(&mut c, next).unwrap();
    assert_eq!(res.credit_adjusted_amount, 3000.);
    assert_eq!(res.cash_paid_amount, 4000.);
    assert_eq!(res.balance_due, 0.);
    assert_eq!(balance(&c), 0.);

    // F-11: Stale expected_inventory snapshot must reject concurrent commit
    let mut buy = draft("PURCHASE", 2., 200., 0.);
    buy.expected_inventory = vec![ExpectedItemSnapshot {
        item_id: "a".into(),
        stock_before: 999.,
        cost_before_paise: 10000,
        sale_before_paise: 100000,
    }];
    assert!(commit_invoice_mutation_internal(&mut c, buy).is_err());
}

#[test]
fn inclusive_discount_carry_forward_and_no_tax_gst_isolation() {
    let db = setup();
    let mut c = db.conn.lock().unwrap();
    let mut open = draft("SALE", 1., 100., 0.);
    open.tax_preset = "INDIA_GST".into();
    let open = commit_invoice_mutation_internal(&mut c, open).unwrap();

    // F-02: Rs. 60 inclusive @ 18% GST with Rs. 10 gross discount (taxable disc 8.48, round_off 0.00) -> Rs. 50.00 exact
    let mut next = draft("SALE", 1., 60., 150.);
    next.tax_mode = "INCLUSIVE".into();
    next.tax_preset = "INDIA_GST".into();
    next.items[0].tax_rate = 18.;
    next.discount_amount = 8.48;
    next.previous_invoice_ids = vec![open.invoice.id.clone()];
    let res = checkout_with_previous_balance_internal(&mut c, next).unwrap();
    assert_eq!(res.invoice.total_amount, 50.);
    assert_eq!(res.balance_due, 0.);

    // F-05: NO_TAX bill committed via ledger stays excluded from GSTR-1 and Table 3.1(a)/(c),
    // and reports strictly under GSTR-3B Table 3.1(e) Non-GST outward supplies.
    let db2 = setup();
    let mut c2 = db2.conn.lock().unwrap();
    let mut nt = draft("SALE", 1., 500., 500.);
    nt.tax_mode = "NO_TAX".into();
    nt.tax_preset = "NO_TAX".into();
    commit_invoice_mutation_internal(&mut c2, nt).unwrap();
    let g1 = lynterminal_lib::gst::get_gstr1_report_internal(&c2, "2026-01-01", "2026-12-31").unwrap();
    let g3 = lynterminal_lib::gst::get_gstr3b_report_internal(&c2, "2026-01-01", "2026-12-31").unwrap();
    assert_eq!(g1.total_taxable, 0.);
    assert_eq!(g1.ngsup_intrab2c, 500.);
    assert_eq!(g1.total_turnover, 500.);
    assert_eq!(g3.table31.nil_exempt_taxable, 0.);
    assert_eq!(g3.table31.non_gst_taxable, 500.);
}

#[test]
fn schedule_anchor_preserved_and_reopened_on_payment_reversal() {
    let db = setup();
    let mut c = db.conn.lock().unwrap();
    let mut buy = draft("PURCHASE", 1., 1000., 0.);
    buy.schedule = Some(ScheduleInput {
        frequency: "MONTHLY".into(),
        first_due_date: "2026-01-31".into(),
        interval_days: None,
        installment_paise: Some(50000),
        anchor_day: Some(31),
    });
    let inv = commit_invoice_mutation_internal(&mut c, buy).unwrap();
    c.execute("UPDATE invoices SET paid_amount=500, status='PARTIAL' WHERE id=?1", [&inv.invoice.id]).unwrap();
    let s1 = list_supplier_credit_schedules_internal(&c, Some("v")).unwrap();
    assert_eq!(s1[0].next_due_date, "2026-02-28");
    assert_eq!(s1[0].terms.anchor_day, Some(31));

    // F-07: Editing installment keeps anchor_day = 31
    update_supplier_credit_schedule_internal(&c, &inv.invoice.id, &ScheduleInput {
        frequency: "MONTHLY".into(),
        first_due_date: "2026-02-28".into(),
        interval_days: None,
        installment_paise: Some(25000),
        anchor_day: Some(31),
    }).unwrap();
    c.execute("UPDATE invoices SET paid_amount=750, status='PARTIAL' WHERE id=?1", [&inv.invoice.id]).unwrap();
    let s2 = list_supplier_credit_schedules_internal(&c, Some("v")).unwrap();
    assert_eq!(s2[0].next_due_date, "2026-03-31");

    // F-09: Reversing a PAID bill back to PARTIAL reopens schedule to ACTIVE
    c.execute("UPDATE invoices SET paid_amount=1000, status='PAID' WHERE id=?1", [&inv.invoice.id]).unwrap();
    assert_eq!(list_supplier_credit_schedules_internal(&c, Some("v")).unwrap()[0].status, "PAID");
    c.execute("UPDATE invoices SET paid_amount=500, status='PARTIAL' WHERE id=?1", [&inv.invoice.id]).unwrap();
    assert_eq!(list_supplier_credit_schedules_internal(&c, Some("v")).unwrap()[0].status, "ACTIVE");
}

#[test]
fn stale_sending_notification_reclaimed_and_scale_indexes_exist() {
    let db = setup();
    let c = db.conn.lock().unwrap();
    c.execute("UPDATE items SET stock_quantity=0 WHERE id='a'", []).unwrap();
    // F-06: Stale SENDING row older than 5 min gets reclaimed and delivered
    c.execute(
        "INSERT INTO notification_events(event_key,event_type,entity_id,occurrence_date,delivery_status,notified_at,windows_tag)
         VALUES('LOW_STOCK:a:','LOW_STOCK','a','2026-01-31','SENDING',datetime('now','-10 minutes'),'tag1')",
        [],
    ).unwrap();
    let mut sent = 0;
    let delivered = dispatch_internal(&c, "2026-01-31", |_| { sent += 1; Ok(()) }).unwrap();
    assert_eq!((sent, delivered), (1, 1));

    // F-14: Verify new scale indexes exist
    for idx in [
        "idx_bill_settlements_payment",
        "idx_supplier_schedules_party",
        "idx_notification_unresolved",
        "idx_items_track_stock",
        "idx_invoices_open_sales",
    ] {
        let exists: bool = c.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='index' AND name=?1)",
            [idx],
            |r| r.get(0),
        ).unwrap();
        assert!(exists, "Missing index {idx}");
    }
}

#[test]
fn token_payment_does_not_advance_monthly_schedule_and_cash_refund_moves_drawer() {
    // H2: Rs. 1 payment against Rs. 500 installment must NOT advance next_due_date
    let db = setup();
    let mut c = db.conn.lock().unwrap();
    let mut buy = draft("PURCHASE", 1., 1000., 0.);
    buy.schedule = Some(ScheduleInput {
        frequency: "MONTHLY".into(),
        first_due_date: "2027-01-31".into(),
        interval_days: None,
        installment_paise: Some(50000),
        anchor_day: Some(31),
    });
    let inv = commit_invoice_mutation_internal(&mut c, buy).unwrap();
    c.execute("UPDATE invoices SET paid_amount=1, status='PARTIAL' WHERE id=?1", [&inv.invoice.id]).unwrap();
    assert_eq!(list_supplier_credit_schedules_internal(&c, Some("v")).unwrap()[0].next_due_date, "2027-01-31");
    c.execute("UPDATE invoices SET paid_amount=501, status='PARTIAL' WHERE id=?1", [&inv.invoice.id]).unwrap();
    assert_eq!(list_supplier_credit_schedules_internal(&c, Some("v")).unwrap()[0].next_due_date, "2027-02-28");

    // H3: Partial return with CASH refund moves cash out and leaves zero customer advance
    let db2 = setup();
    let mut c2 = db2.conn.lock().unwrap();
    let mut sale = draft("SALE", 2., 100., 236.);
    sale.items[0].tax_rate = 18.;
    let sale = commit_invoice_mutation_internal(&mut c2, sale).unwrap();
    create_partial_sales_return_internal(
        &mut c2,
        PartialReturn {
            invoice_id: sale.invoice.id.clone(),
            items: vec![ReturnQuantity {
                source_invoice_item_id: sale.items[0].line.id.clone(),
                quantity: 1.,
            }],
            reason: Some("Cash refund".into()),
            idempotency_key: Some("cash-ref-1".into()),
            refund_method: Some("CASH".into()),
        },
    ).unwrap();
    let (cash, _bank) = calculate_liquidity_internal(&c2).unwrap();
    assert_eq!(cash, 118.);
    assert_eq!(balance(&c2), 0.);

    // M4: Inclusive manual debit note rounds tax_amount to exact paise
    let db3 = setup();
    let mut c3 = db3.conn.lock().unwrap();
    c3.execute("UPDATE settings SET tax_mode='INCLUSIVE' WHERE id=1", []).unwrap();
    create_purchase_return_internal(
        &mut c3,
        PurchaseReturnPayload {
            party_id: Some("v".into()),
            party_name: "Vendor".into(),
            return_date: "2026-01-31".into(),
            reason: "Damaged".into(),
            notes: "".into(),
            return_of_invoice_id: None,
            source_gstin: None,
            cess_amount: 0.0,
            is_reverse_charge: false,
            items: vec![InvoiceItemPayload {
                item_id: Some("a".into()),
                item_name: "Cable".into(),
                quantity: 1.,
                unit: "pcs".into(),
                unit_price: 100.,
                discount_percent: 0.,
                tax_rate: 18.,
                line_total: 100.,
                is_additional_charge: false,
            }],
        },
    ).unwrap();
    let tax: f64 = c3.query_row("SELECT tax_amount FROM purchase_returns JOIN purchase_return_items ON return_id=purchase_returns.id LIMIT 1", [], |r| r.get(0)).unwrap();
    assert_eq!(tax, 15.25);
}
